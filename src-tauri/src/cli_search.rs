//! `ytminamp --search`: the app's search, printed as JSON. It runs in the process the command
//! started, which prints and exits, so the running app isn't involved and none needs to be.
//!
//! Anonymous: the account's cookie is never read, so nothing lands in its search history, and a
//! second process can't rotate the session cookie under the running app. The language, proxy,
//! blocked artists and "hide music videos" settings apply as they do in the app, read from its
//! database without writing to it.
//!
//! The sections and their order are the search page's All tab (`routes/search/+page.svelte`, and
//! our Winamp panel's `searchKinds.js`): top result, five songs, albums, artists, four videos,
//! playlists.

use innertube::{BrowseItem, Clients, InnerTube, Locale, SearchResults, Session, SongItem};

use crate::db::Db;

/// Songs and videos listed among the other sections, as the All tab has them.
const ALL_SONGS: usize = 5;
const ALL_VIDEOS: usize = 4;

/// The search page's tabs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "all" => Self::All,
            "songs" => Self::Songs,
            "videos" => Self::Videos,
            "albums" => Self::Albums,
            "artists" => Self::Artists,
            "playlists" => Self::Playlists,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct Query {
    pub text: String,
    pub kind: Kind,
    /// At most this many results.
    pub limit: Option<usize>,
}

/// One line of the output, in the order its keys are printed.
#[derive(Debug, PartialEq)]
struct Row {
    artist: Option<String>,
    album: Option<String>,
    title: Option<String>,
    length: Option<String>,
    kind: &'static str,
    link: String,
}

/// Search, and return the JSON with the number of results in it.
pub fn run(query: &Query, identifier: &str) -> Result<(String, usize), String> {
    let it = client(identifier)?;
    let mut rows = tauri::async_runtime::block_on(search(&it, query))?;
    if let Some(limit) = query.limit {
        rows.truncate(limit);
    }
    Ok((json(&rows), rows.len()))
}

/// A signed-out client with the app's settings. A database that is there but can't be read is an
/// error, not a reason to search without them: one of them is the proxy.
fn client(identifier: &str) -> Result<InnerTube, String> {
    let path = dirs::data_dir().map(|dir| dir.join(identifier).join("limusic.sqlite"));
    let db = match path.filter(|path| path.exists()) {
        Some(path) => Some(
            Db::open_read_only(&path)
                .map_err(|e| format!("can't read the settings in {}: {e}", path.display()))?,
        ),
        // Never run: the defaults.
        None => None,
    };
    let setting = |key: &str| db.as_ref().and_then(|db| db.get_setting(key));
    // As lib.rs picks it: the variable over the setting, and an unusable one means none.
    let proxy = std::env::var("LIMUSIC_PROXY")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .or_else(|| setting("proxy").filter(|p| !p.trim().is_empty()))
        .filter(|p| reqwest::Proxy::all(p.as_str()).is_ok());
    let session = Session {
        locale: Locale::default(),
        visitor_data: setting("visitor_data").filter(|s| !s.is_empty()),
        data_sync_id: None,
        cookie: None,
        page_id: None,
    };
    let it = InnerTube::new(session, proxy.as_deref()).map_err(|e| e.to_string())?;
    if let Some(language) = setting("locale") {
        it.set_locale(&language);
    }
    it.set_hide_videos(setting("hide_videos").as_deref() == Some("true"));
    if let Some(db) = &db {
        it.set_blocked(crate::blocked::block_list(db));
    }
    Ok(it)
}

/// The requests the search page makes, none of them recorded.
async fn search(it: &InnerTube, query: &Query) -> Result<Vec<Row>, String> {
    let clients = Clients::bundled();
    let client = clients.get(innertube::METADATA_CLIENT).ok_or("metadata client missing")?;
    let text = query.text.as_str();
    let failed = |e: innertube::Error| e.to_string();
    Ok(match query.kind {
        Kind::Songs => {
            let found = it.search_songs(client, text, false).await.map_err(failed)?;
            found.items.into_iter().map(|song| song_row(song, "song")).collect()
        }
        Kind::Videos => {
            let found = it.search_videos(client, text).await.map_err(failed)?;
            found.items.into_iter().map(|song| song_row(song, "video")).collect()
        }
        Kind::Albums | Kind::Artists | Kind::Playlists => {
            let category = match query.kind {
                Kind::Albums => "albums",
                Kind::Artists => "artists",
                _ => "playlists",
            };
            let found = it.search_cards(client, text, category).await.map_err(failed)?;
            found.into_iter().map(card_row).collect()
        }
        Kind::All => {
            let (all, songs, videos) = tokio::join!(
                it.search_all(client, text, false),
                it.search_songs(client, text, false),
                it.search_videos(client, text),
            );
            // As the page does it: only the mixed search failing fails the whole.
            all_rows(
                all.map_err(failed)?,
                songs.map(|found| found.items).unwrap_or_default(),
                videos.map(|found| found.items).unwrap_or_default(),
            )
        }
    })
}

/// The All tab's sections, one after the other.
fn all_rows(all: SearchResults, songs: Vec<SongItem>, videos: Vec<SongItem>) -> Vec<Row> {
    let mut top = all.top;
    // YouTube leaves the artist off the top result's songs when the artist card is above them.
    if let Some(artist) = top.first().filter(|c| c.kind == "artist").map(|c| c.title.clone()) {
        for item in &mut top {
            if item.kind == "song" && item.subtitle.as_deref().unwrap_or("").is_empty() {
                item.subtitle = Some(artist.clone());
            }
        }
    }
    let mut rows: Vec<Row> = top.into_iter().map(card_row).collect();
    // The mixed search's songs are only the fallback: they lack lengths and albums.
    if songs.is_empty() {
        rows.extend(all.songs.into_iter().take(ALL_SONGS).map(card_row));
    } else {
        rows.extend(songs.into_iter().take(ALL_SONGS).map(|song| song_row(song, "song")));
    }
    rows.extend(all.albums.into_iter().chain(all.artists).map(card_row));
    rows.extend(videos.into_iter().take(ALL_VIDEOS).map(|song| song_row(song, "video")));
    rows.extend(all.playlists.into_iter().map(card_row));
    rows
}

fn song_row(song: SongItem, kind: &'static str) -> Row {
    Row {
        artist: clean(&song.artists),
        album: song.album.as_deref().and_then(clean),
        title: clean(&song.title),
        length: song.duration.as_deref().and_then(clean),
        kind,
        link: song_link(&song.video_id),
    }
}

/// A row of the mixed search or of a card search: a song, video, album, artist or playlist.
fn card_row(item: BrowseItem) -> Row {
    let title = clean(&item.title);
    let subtitle = item.subtitle.as_deref().and_then(clean);
    let length = item.duration.as_deref().and_then(clean);
    let (artist, album, title, kind) = match item.kind {
        "song" => (subtitle, None, title, if item.is_video { "video" } else { "song" }),
        "artist" => (title, None, None, "artist"),
        "album" => (subtitle.as_deref().and_then(credit), title, None, "album"),
        _ => (subtitle.as_deref().and_then(credit), None, title, "playlist"),
    };
    let link = match kind {
        "song" | "video" => song_link(&item.id),
        "artist" => format!("https://music.youtube.com/channel/{}", item.id),
        // A podcast show's own page (`MPSP<playlist id>`) isn't a link the app opens; the same
        // show as a playlist is.
        _ => match item.id.strip_prefix("MPSP") {
            Some(playlist) => format!("https://music.youtube.com/browse/VL{playlist}"),
            None => format!("https://music.youtube.com/browse/{}", item.id),
        },
    };
    Row { artist, album, title, length, kind, link }
}

/// Short, and without a `?` for a shell to trip on.
fn song_link(video_id: &str) -> String {
    format!("https://youtu.be/{video_id}")
}

/// Who an album or playlist is by, from its line under the title: "Album • Artist • 2024",
/// "Playlist • Owner • 1.2M views", or less. The type word comes first and a year or a count last.
/// YouTube words the type in the app's language, so besides the English words, the first of three
/// parts that end in a figure is taken to be it.
fn credit(subtitle: &str) -> Option<String> {
    const TYPES: [&str; 5] = ["Album", "Single", "EP", "Playlist", "Podcast"];
    let mut parts: Vec<&str> = subtitle.split(" • ").map(str::trim).collect();
    let figure = |part: &str| part.chars().next().is_some_and(|c| c.is_ascii_digit());
    let typed = parts.len() > 2 && parts.last().is_some_and(|part| figure(part));
    if parts.len() > 1 && (typed || TYPES.contains(&parts[0])) {
        parts.remove(0);
    }
    // A name can start with a digit, so only what follows the first part is read as a figure.
    while parts.len() > 1 && parts.last().is_some_and(|part| figure(part)) {
        parts.pop();
    }
    clean(&parts.join(" • "))
}

/// YouTube's text, fit for a terminal: no control characters, nothing that reorders a line.
fn clean(text: &str) -> Option<String> {
    // The bidirectional marks, embeddings, overrides and isolates.
    let reorders = |c| {
        matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let kept: String = text.chars().filter(|&c| !c.is_control() && !reorders(c)).collect();
    Some(kept.trim().to_owned()).filter(|kept| !kept.is_empty())
}

/// A JSON array with each result on a line of its own, keys in one order, `null` where there is
/// nothing.
fn json(rows: &[Row]) -> String {
    if rows.is_empty() {
        return "[]".to_owned();
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let fields = [
                ("artist", row.artist.as_deref()),
                ("album", row.album.as_deref()),
                ("title", row.title.as_deref()),
                ("length", row.length.as_deref()),
                ("type", Some(row.kind)),
                ("link", Some(row.link.as_str())),
            ];
            let fields: Vec<String> = fields
                .iter()
                .map(|(key, value)| format!("\"{key}\": {}", serde_json::json!(value)))
                .collect();
            format!("  {{{}}}", fields.join(", "))
        })
        .collect();
    format!("[\n{}\n]", lines.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(artist: Option<&str>, title: Option<&str>) -> Row {
        Row {
            artist: artist.map(str::to_owned),
            album: None,
            title: title.map(str::to_owned),
            length: None,
            kind: "song",
            link: "https://youtu.be/x".into(),
        }
    }

    #[test]
    fn one_result_a_line_as_valid_json() {
        let text = json(&[row(Some("A \"b\""), Some("희진")), row(None, None)]);
        assert_eq!(
            text.lines().nth(1),
            Some(
                "  {\"artist\": \"A \\\"b\\\"\", \"album\": null, \"title\": \"희진\", \
                 \"length\": null, \"type\": \"song\", \"link\": \"https://youtu.be/x\"},"
            )
        );
        assert_eq!(text.lines().count(), 4);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value[0]["artist"], "A \"b\"");
        assert_eq!(json(&[]), "[]");
    }

    #[test]
    fn an_album_or_playlist_is_credited_to_the_name_in_its_line() {
        assert_eq!(credit("Album • HeeJin • 2023").as_deref(), Some("HeeJin"));
        assert_eq!(credit("EP • 2NE1").as_deref(), Some("2NE1"));
        assert_eq!(credit("Playlist • Someone • 1.2M views").as_deref(), Some("Someone"));
        assert_eq!(credit("Podcast • Someone").as_deref(), Some("Someone"));
        assert_eq!(credit("앨범 • HeeJin • 2023").as_deref(), Some("HeeJin"));
        assert_eq!(credit("Someone • 50 songs").as_deref(), Some("Someone"));
        assert_eq!(credit("1975").as_deref(), Some("1975"));
        assert_eq!(credit(""), None);
    }

    #[test]
    fn settings_are_read_with_the_app_open_or_closed() {
        let dir = std::env::temp_dir().join(format!("ytminamp-search-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("limusic.sqlite");
        assert!(Db::open_read_only(&path).is_err(), "a missing database isn't created");
        assert!(!path.exists());

        let app = Db::open(&path).unwrap();
        app.set_setting("locale", "ko");
        let reader = Db::open_read_only(&path).unwrap();
        assert_eq!(reader.get_setting("locale").as_deref(), Some("ko"));
        reader.set_setting("locale", "en");
        assert_eq!(app.get_setting("locale").as_deref(), Some("ko"), "read only");
        drop((app, reader));
        let reader = Db::open_read_only(&path).unwrap();
        assert_eq!(reader.get_setting("locale").as_deref(), Some("ko"));

        std::fs::write(&path, b"not a database, and not to be moved aside").unwrap();
        for extra in ["limusic.sqlite-wal", "limusic.sqlite-shm"] {
            let _ = std::fs::remove_file(dir.join(extra));
        }
        assert!(Db::open_read_only(&path).is_err());
        assert!(path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn links_are_ones_the_app_opens() {
        let card = |kind, id: &str| BrowseItem {
            kind,
            id: id.into(),
            title: "t".into(),
            subtitle: None,
            thumbnail: None,
            duration: None,
            album_id: None,
            artist_runs: Vec::new(),
            play_count: None,
            is_video: false,
            is_upload: false,
            explicit: false,
        };
        for (kind, id, link) in [
            ("song", "abc", "https://youtu.be/abc"),
            ("artist", "UCx", "https://music.youtube.com/channel/UCx"),
            ("album", "MPREb_x", "https://music.youtube.com/browse/MPREb_x"),
            ("playlist", "VLPLx", "https://music.youtube.com/browse/VLPLx"),
            ("playlist", "MPSPPLx", "https://music.youtube.com/browse/VLPLx"),
        ] {
            assert_eq!(card_row(card(kind, id)).link, link);
        }
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        assert_eq!(clean("a\u{1b}[31mb\u{9b}c\u{202e}d\n").as_deref(), Some("a[31mbcd"));
        assert_eq!(clean(" \u{7f} "), None);
    }
}
