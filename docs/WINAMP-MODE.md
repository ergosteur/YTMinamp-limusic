# Winamp skin mode

ytminamp is Limusic plus one feature: a window that plays through Limusic's own playback stack
but looks and behaves like classic Winamp 2.x, drawn from a real `.wsz` skin file.

It follows the same pattern as Limusic's mini player (`src-tauri/src/mini.rs`): a second window
that loads the same SPA, which branches on the window label. There is no second copy of playback
state — the Winamp window reads the same `playback` store and calls the same commands as the rest
of the app. Opening it hides the main window. ✕ in the skin's titlebar, Alt+F4 or a WM close go
to the tray when Limusic's "Close to system tray" is on (the default; Options ▸ ✕ closes to tray
is the same setting), and quit when it's off, as Winamp's ✕ did; Close to tray (Ctrl+W, ⌘W on
macOS) always goes there. In the tray, every Winamp window is hidden (`winamp::hide_to_tray`) and
playback goes on. With no tray to come back to, ✕ quits and Close to tray says so.

While Winamp mode is open, every way back to the app brings it forward (from the tray, as the
windows were): the tray icon and its Show item, MPRIS Raise (a media widget's click), Limusic's
show-app hotkey, a second launch and `--raise` (`tray::show_main`, `winamp::come_back`). Only
**Switch to Limusic mode** and `--mode limusic` leave it, closing the Winamp windows and showing
Limusic's (`winamp::switch_to_limusic`).

## Links from outside the app

A link can be given to the running app on the command line (`ytminamp <link>`) or, on Linux, by
MPRIS `OpenUri` (`playerctl -p ytminamp open <link>`). With Winamp mode open, on screen or in the
tray, it plays there as Open URL (Ctrl+L) would play it: YouTube, YouTube Music, Spotify and
internet radio links. The title ticker says why one couldn't be. A second launch, with or without
a link, also brings Winamp mode to the front (from the tray too) rather than switching to Limusic's
window; `OpenUri` leaves the windows where they are. With Winamp mode closed, both bring up
Limusic's window and open a link as Limusic does (YouTube and Spotify links only).

The path is `winamp::take_links` to `followOpenLinks` (`ui/src/lib/skin/playlistActions.js`), on an
event of its own, `winamp-open-link`. The MPRIS library lists no `SupportedUriSchemes`. A link on a
cold launch still goes to Limusic's window, as upstream has it.

## Command line

`ytminamp --next` and the like steer the running app on every platform (`src-tauri/src/cli.rs`;
`ytminamp --help` lists them):

| Option | Does |
|---|---|
| `--play`, `--pause`, `--play-pause` | `--play` never pauses; it loads a stopped or restored track |
| `--play <link>` | Play it now: a song in a new queue (then radio, if autoplay is on), an album or playlist, an artist's radio, a radio stream or `.m3u`/`.pls` file |
| `--stop` | Winamp's Stop in Winamp mode; with Limusic's window, pause |
| `--next`, `--prev` | As the buttons |
| `--seek 90`, `1:30`, `+10`, `-10` | To a time, or by seconds |
| `--volume 50`, `+5`, `-5` | 0-100 |
| `--shuffle on\|off\|toggle`, `--repeat off\|all\|one` | |
| `--stop-after-current on\|off\|toggle` | Only with Winamp mode open |
| `--add <link>`, `--play-next <link>` | Queue a song, album, playlist (YouTube or Spotify track and album links), radio stream or `.m3u`/`.pls` file (its web streams) |
| `--mode winamp\|limusic`, `--raise`, `--quit` | |

`--option=value` works too. They run in the order given, then any link or skin file; links to queue
are resolved by the UI afterwards, so they don't hold up the rest. Verbs show and focus nothing
(`--raise`, `--mode` and a skin file aside; with Winamp mode closed, a link to play brings up
Limusic's window).

- **Not running:** `--play`, `--add`, `--play-next`, `--mode`, `--raise`, links and skin files
  start the app, which runs the verbs once the saved queue is back. A launch with only other verbs
  exits with status 1, asking the single-instance lock whether there's an app (`cli::running`).
- **One way:** the second launch hands its arguments over and exits 0, whatever comes of them
  (`--search`, below, never reaches the running app).
  Mistakes in the options themselves exit 2 with a message. To read the state, on Linux, use
  MPRIS (`playerctl`).
- **Listen Together** guests are refused as the UI refuses them.

### Search

`ytminamp --search <words>` prints what the app's search page would list, as a JSON array with a
result to a line (`src-tauri/src/cli_search.rs`):

```json
[
  {"artist": "…", "album": null, "title": null, "length": null, "type": "artist", "link": "https://music.youtube.com/channel/UC…"},
  {"artist": "…", "album": "…", "title": "…", "length": "3:12", "type": "song", "link": "https://youtu.be/…"}
]
```

By default the sections and order are the All tab's: top result, five songs, albums, artists, four
videos, playlists. `--type songs|videos|albums|artists|playlists` lists one kind, `--limit <n>`
cuts the list. Every key is always there, `null` where there's nothing. The links work with
`--play`, `--add` and `--play-next` (an artist can only be played):

```sh
ytminamp --play "$(ytminamp --search 'words' --type songs --limit 1 | jq -r '.[0].link')"
```

- It runs in the process the command started and exits, so the app needn't be running and isn't
  touched.
- **Signed out:** no cookie is read, so nothing goes into the account's search history, results
  aren't personalised, and no session cookie can be rotated under the running app. The language,
  proxy, blocked artists and "hide music videos" settings apply, read from the app's database.
- Control and bidirectional characters are stripped from YouTube's text.
- Exits 1 on an empty list (`[]`, rare: YouTube matches loosely) or a failed search, with the
  reason on standard error; 2 for bad options. `--search` takes `--type` and `--limit` only.

## Where things live

| Piece | Path |
|---|---|
| `.wsz` parser (zip, BMP incl. RLE8/RLE4, `region.txt`, `viscolor.txt`, `pledit.txt`) | `crates/skin` |
| Check a folder of skins: `cargo run -p skin --example check_skins -- <dir>` | `crates/skin/examples` |
| Window open/close/resize, skins folder, remembered skin, and their Tauri commands (`open_winamp`, `close_winamp`, `resize_winamp`, `*_wsz_skin(s)`, `open_skins_dir`) | `src-tauri/src/winamp.rs` |
| Svelte host component (window label `winamp`) | `ui/src/lib/components/WinampSkin.svelte` |
| Canvas renderer, sprite tables, hit-testing | `ui/src/lib/skin/` |
| Right-click / options-button menu, laid out like WACUP's | `ui/src/lib/skin/menu.js` |
| Keyboard shortcuts | `ui/src/lib/skin/keys.js` |
| Remembered UI state | `ui/src/lib/skin/prefs.js` |
| Docked panel layout (search, album art, playlist) and hit-testing | `ui/src/lib/skin/layout.js` |
| Media Library window (label `winamp-library`), its colours | `ui/src/lib/components/MediaLibraryWindow.svelte`, `ui/src/lib/skin/library.js`, `libraryTheme.js` |
| `genex.bmp`'s palette | `crates/skin/src/genex.rs` |
| Readable text colours from a skin's | `ui/src/lib/skin/contrast.js` |
| Generic-frame windows' titlebar drag, ✕, edge resizing, frame right-click | `ui/src/lib/skin/frameWindow.js` |
| Lyrics panel (Limusic's lyrics view in the frame) | `ui/src/lib/components/WinampLyricsView.svelte` |
| Analyzer audio capture + FFT | `src-tauri/src/viz.rs` |
| Titlebar button | `ui/src/lib/components/Titlebar.svelte` |
| Test skins | `fixtures/skins/` |

Sprite coordinates in `ui/src/lib/skin/render/sprites.js` come from
[Webamp](https://github.com/captbaritone/webamp)'s `skinSprites.ts` / CSS (MIT) — numeric layout
facts, not copied code.

## Touch points in upstream files

Kept small so upstream merges stay easy. After a merge, run `ui/`'s self-checks (`pnpm test`):
`ytminamp-chrome.check.ts` among them says whether the Media Library's hidden pieces moved. If a
merge conflicts, these are the places:

- `src-tauri/src/lib.rs` — `mod winamp`, command registration, the `only_ui` window allowlist, the
  close-request handler (its `winamp::LABEL` arm, `close_hides` made `pub(crate)`), the window-state plugin's filter,
  which tracks the Winamp windows too (restored by `winamp::restore_place`, not by the plugin), and the
  single-instance callback (with Winamp mode open, a launch brings it forward, with any link,
  instead of tearing it down: [Links from outside the app](#links-from-outside-the-app)).
- `src-tauri/src/media.rs` — MPRIS `OpenUri`, one arm of `handle_event`.
- Opening skin files: `lib.rs` (taken out of the launch arguments, macOS's `RunEvent::Opened`,
  the command), `commands::show_main` (a waiting skin starts Winamp mode), `tauri.conf.json`
  (`fileAssociations`, and the MIME type's file in the deb and RPM).
- `ui/src/routes/+layout.svelte` — the Winamp window follows those links (`followOpenLinks`);
  it and Limusic's follow links to queue (`followQueuedLinks`).
- Command line: `lib.rs` (`cli::launch` on the launch arguments, `cli::second_launch` in the
  single-instance callback, `cli::startup` after `restore_queue`, the command). `cli.rs` refuses
  unknown `--options`: one upstream adds goes in its `UPSTREAM_FLAGS`.
- `src-tauri/src/tray.rs` — `show_main` asks `winamp::come_back` first; the rest of it is
  `show_limusic`, which also closes the Winamp window.
- `crates/player/src/lib.rs` — `Player::audio_info` (kbps/kHz/channels for the display),
  `set_extra_af` / `af_command` / `af_metadata` (the EQ and analyzer filters), `set_keep_open`
  (Stop after current).
- `src-tauri/src/lastfm.rs` — `unappimage` made `pub(crate)` so opening the skins folder can use it.
- `src-tauri/build.rs` — `mod ytminamp_build` and a call to `ytminamp_build::bundle_skins()`
  (`src-tauri/ytminamp-build.rs`, the skins compiled in).
- `src-tauri/capabilities/default.json` — every Winamp window's label in the window list
  (`winamp`, `winamp-<panel>`; without it a window can't listen to events, drag or resize, and
  nothing updates). `updater:default` is removed: YTMinamp only reads its GitHub releases
  (`brand.rs`), so the plugin's download-and-install, which trusts Limusic's signing key, is
  never reachable from a webview.
- `src-tauri/tauri.conf.json` — product name/identifier, and **updater endpoints emptied** so
  this fork can never self-update to vanilla Limusic; `tauri.macos.conf.json` repeats the title.
- `ui/src/lib/updater.svelte.ts` — `look()` is ours (`skin/updates.js`: YTMinamp's own GitHub
  releases, download link only); `SettingsDialog.svelte` hides the beta channel.
- `ui/src/lib/components/Titlebar.svelte`, `SettingsDialog.svelte` — the name and full version from
  `skin/brand.js`; the Winamp-mode button with the app icon.
- `ui/src/routes/+layout.svelte` — the `isWinamp…` branches; the Media Library's renders Limusic's
  `Sidebar` and pages inside `MediaLibraryWindow.svelte`, without `initTheme()`.
- `src-tauri/src/commands.rs` — `show_main`'s "Always start in Winamp mode" branch. Every other
  Winamp command that once lived here (added by us, so a merge conflict there was never real risk)
  has moved into `winamp.rs`, which isn't an upstream file and so isn't in this list at all.
- `ui/src/lib/api.ts`, `ui/src/lib/player.svelte.ts` — command wrappers.

## Spectrum analyzer

libmpv hands out no samples, but its audio runs through ffmpeg's filter graph, and a filter's
measurements come back as frame metadata (mpv's `af-metadata/<label>` property). So the first
time the Winamp window opens, `src-tauri/src/viz.rs` appends a labelled filter, `@viz`, to the end
of the player's chain (`Player::set_extra_af` in `crates/player`), after the EQ (see
[Equalizer](#equalizer)), and leaves it there for the session; it's read only while the Winamp
window is open:

```
aformat=stereo, asplit → [music] + [mono copy] → asplit into 19 → bandpass per bar
→ amerge(music, 19 bands) → astats (RMS per channel, per frame) → pan back to the music's two channels
```

The audio passes through untouched; the band levels ride along as metadata, read about 60
times a second (mpv runs the graph as its audio output asks for more: about 60 Hz on PipeWire,
47 on PulseAudio). It's the same on Linux, Windows and macOS, and it shows only this app's audio.
It costs roughly 7% of one core, mostly `astats` measuring 21 channels, from the first time the
Winamp window opens until the app quits.

The 19 bands sit on the 19 bars Winamp draws (75 columns in fours, with Webamp's mostly-logarithmic
column mapping: 69 Hz to 20 kHz), and each band's level is scaled to what Winamp's own FFT
(Nullsoft vis_classic, via Webamp's port) shows for it. Two mappings, picked from the analyzer's
right-click menu (**Analyser levels**, remembered as `vizLevels`):

- **Winamp** (the default): column = A × amplitude^P per bar, fitted so that on real music the
  drawn bars match Winamp's: distributions matched per bar over 24 tracks (1960s to now, quiet to
  loud) against that FFT port run on the same audio. Bars land within about a pixel of Winamp's
  median, and sit at the top about as often as Winamp's do.
- **Linear**: one linear factor per band, measured with pink noise against the same FFT port
  (within a few percent on white noise too). Right for noise, but music fills every band-pass at
  once, so dense mixes read about two pixels higher and pin the top two to three times as often.
  What builds 5 to 7 showed.

Both measure the music before the volume control, as Winamp's analyzer does. mpv filters
ahead of its output buffer, so the levels are held back 0.2 s to line up with what plays.
Falloff and peak hold run at 60 steps a second in `ui/src/lib/skin/render/visualizer.js`, coloured
from the skin's `viscolor.txt` (stock Winamp palette for missing slots). Paused, the bars and peaks
hold where they were, as Winamp's do, instead of falling. Click the analyzer to turn it off/on;
off (and with no MilkDrop window), nothing is read from mpv or sent to the page.

The analyzer's right-click menu has Winamp's **Refresh rate** (remembered as `vizRefresh`): Full
(~60 fps, whatever the display's rate), Half, Quarter or Eighth. Bars fall at the same speed at
any of them; only the number of frames drawn changes. On Linux that's most of the analyzer's
cost: every frame costs WebKitGTK about the same however small the change, about a fifth of a
core at Full on a fast desktop (the app's main thread copying the window to the screen) and
three quarters of one on a 4-core VM with software GL (WebKit compositing on the CPU), against a
third of one at Quarter. Rust sends levels only as often as they're drawn.

The analysis filter (`@viz`) is in mpv's chain only while something shows its levels, the
analyzer or a MilkDrop window: `astats` measuring 21 channels costs about 3% of a core on a recent
desktop CPU and a quarter of one on an older server one. Turning the analyzer off, or closing the
Winamp window, takes it out (the chain is rebuilt, the one moment audio can hiccup); the EQ stays.

If mpv refuses the filter (a libmpv whose ffmpeg lacks one of them), no levels arrive and the
analyzer plays test patterns while music plays rather than sitting empty: sweeps at different
speeds, a travelling wave, random bars, a staircase, a pulse, a new one every six seconds
(`ui/src/lib/skin/testPattern.js`). The analyzer's right-click menu, Analyser levels ▸ Test
patterns, shows any one of them instead of the live levels, even paused or stopped, until Off
(live levels) is picked again (for that session only).

On macOS the analyzer also shows test patterns while any menu is open (the main menu or a
right-click one), and goes back to live levels once the menu closes. This is expected. Off Linux,
menus are Tauri's (muda), whose popup runs modally on the main thread
(`popUpMenuPositioningItem`), so Tauri delivers no events while a menu is up. Windows has not been
checked: its modal menu loop still dispatches posted messages, so events may keep coming there. The `winamp-viz` frames pile up undelivered, the page's columns go
stale after 0.5 s, and it treats that as "no feed", the same as a libmpv without the filters. The
page itself keeps rendering, which is why the patterns animate. Linux is unaffected: its menus are
the non-modal GTK popup (`winamp.rs`). Holding the last frame instead would be a small change in
`testPattern.js`, but nothing needs it.

Limits: 19 bands, not a full FFT (exactly what the classic analyzer shows, but no oscilloscope
mode, which needs the waveform).

## MilkDrop (Butterchurn)

Main menu ▸ Visualisation ▸ MilkDrop window, or Ctrl+Shift+K (Winamp's start/stop visualization
plug-in key), opens `MilkdropWindow.svelte` in a window of its own (`winamp-milkdrop`):
[Butterchurn](https://github.com/jberg/butterchurn), the WebGL port of MilkDrop Webamp uses,
playing the [butterchurn-presets](https://github.com/jberg/butterchurn-presets) pack, both MIT and
loaded only when the window opens. mpv plays outside the webview, so there's no WebAudio to
analyse, nor any samples from mpv: `viz.rs` makes a waveform from the 19 band levels (a tone per
band at its level, phases carried on between frames) and sends it as `winamp-wave` (1024 bytes,
silence at 128, only while the window is open). Butterchurn's `render()` takes it directly (no
AudioContext at all), and its bass/mid/treble, which most presets react to, follow the music.
Only the shape of the wave drawn is made up. With no levels at all, the window makes up its own
signal while music plays.

It sits in the skin's generic frame, titled MILKDROP; fullscreen drops the frame. Presets
change automatically with a blend, every 20 seconds unless the right-click menu says otherwise
(off, 10 s to 5 min). N / P next and previous, L the preset browser (MilkDrop's own key: a
filterable list over the picture in the skin's playlist colours; click or Enter picks, Esc
(wherever the focus is) closes it; L types in its filter box), F or a double-click fullscreen, Esc leaves it. Drag to move, the frame's corner to resize
(remembered). Two on-screen texts, each shown on change (for five seconds), always, or never from
the right-click menu: the preset's name (bottom left) and the track's artist, title and time
(top left, on every track change). **Album art overlay** draws the playing track's cover over the
picture, fitted whole and 35% opaque (clicks go through it). The other Winamp keys work here too;
all the settings are remembered.

## Playlist editor

The PL button docks Winamp's playlist editor under the main window (the window grows by 232 px),
drawn from `pledit.bmp` with `pledit.txt`'s colours and font, showing Limusic's real queue.
Double-click plays a track, the wheel or scrollbar handle scrolls, the bottom-right mini
transport works, ✕ undocks it. Code: `ui/src/lib/skin/render/playlist.js`.

### Playlist buttons

One short menu each, kept to what Limusic's queue can do (`ui/src/lib/skin/playlistActions.js`):

| Button | Does |
|---|---|
| ADD | **Search YouTube Music** (opens search; if it's open, focuses its box and flashes it), **Open URL (YouTube Music, Spotify, radio)…**, **Open playlist file (.m3u, .pls)…** ([Internet radio](#internet-radio)), **Import from Spotify…** (Limusic's importer, over the Media Library), or **Browse library…** (the Media Library at its Library page). Open URL is a small dialog (`OpenUrlWindow.svelte`; Enter or OK, the supported links listed under the box) that takes any link Limusic's `parseYtLink` reads (youtu.be, youtube.com, music.youtube.com) and plays it: a song now, a playlist or album in place of the queue, an artist's radio. A Spotify track, album or artist is found on YouTube Music first (Limusic's `importResolve`) and played the same way. A Spotify playlist isn't played: matching it is the import, so the dialog points there |
| REM | Remove the selected track, or clear the queue |
| SEL | Select all, none, or invert the selection, as in Winamp (Ctrl/Shift+click selects several) |
| MISC | Sort what plays next by title or artist, or reverse it; Autoplay (Limusic's: more like it when the queue runs out) |
| LIST | **Load ▸** a playlist file (.m3u, .pls: internet radio) or a playlist (local and YouTube Music sections; replaces the queue), or **Save ▸** the queue as one, in the YouTube Music library (signed in) or only on this machine. Some skins label it LOAD LIST |

LIST and the main menu's Play ▸ never wait on YouTube Music: they show the playlists as last
fetched and refresh them behind the menu for next time (`libraryPlaylists` in
`playlistActions.js`). The Winamp window fetches them when it opens; until that comes back, a menu
shows the local playlists (SQLite, instant) and `[Retrieving playlists]` under YouTube Music.

Only upcoming tracks can be removed or moved: the playing row and the history stay put, the
same rule as Limusic's queue panel. A saved queue is named for when it was saved.

## Search (eject)

Eject toggles a search panel, like the PL button toggles the playlist. It docks directly under the main window (above the playlist when both are
open), drawn with the playlist editor's chrome. The text box is a real HTML `<input>` laid over
the canvas, so typing, paste and IME input work. Enter searches YouTube Music songs; arrows pick
a result; Enter (or double-click) plays it now, with YouTube Music's radio after it, like a click
in Limusic; Shift+Enter adds it to the queue; right-click a result for Play / Play next / Add to
queue; Esc closes the panel.

**What it searches for** is the **Songs ▾** button at the right end of the box
(`searchKinds.js`, remembered as `searchKind`): Songs, Videos, Albums, Artists, Playlists, or All
(Limusic's own searches: `search`, `searchVideos`, `searchCards`, `searchAll`). All comes in
sections (Top result, Songs, Albums, Artists, Playlists) under header rows that can't be picked.
Albums, artists and playlists read "Title — details"; double-click (or Play) does what a click
does in Limusic, short of opening a page: an album or playlist replaces the queue, an artist starts
its radio. Play next and Add to queue take an album's or playlist's tracks; artists can't be
queued. Ratings, the library and playlists take only the song rows; File info shows any row, with
its own YouTube Music link.

Its bottom bar counts the results ("20 RESULTS"). Its buttons, after the playlist's:

| Button | Does |
|---|---|
| ADD | The playlist's ADD menu, then, with results selected, Play / Play next / Add to queue and the rest of the right-click menu |
| REM | Clear results, Clear search box |
| SEL | Select all / none / Invert selection |
| MISC | Sort the results by title, artist or length, or reverse them |
| LIST | Recent searches (the last ten, remembered as `searchHistory`): pick one to run it again |

### Selecting rows, the mini time

The playlist and search lists select the way OS lists do (`ui/src/lib/skin/selection.js`): a
click picks a row, Ctrl+click toggles one, Shift+click selects the range from the last click,
Ctrl+Shift+click adds that range. Delete removes every selected track still to come; the search
menus act on every selected result (played first then the rest next, or queued in order).

Both panels show the playing time in the small box beside their mini transport buttons, in the
skin's text font (Webamp's MiniTime: elapsed, or remaining with a minus). Paused, it blinks
with the main window's clock, as Winamp's do: 1.2 s shown, 1.2 s hidden, WACUP's timing
(`PAUSE_BLINK_MS` in `render/numbers.js`; Options ▸ **Blink time display while paused**, on by
default, remembered as `pauseBlink`). Click it to
switch, as with the main window's clock.

## Context menus

Modelled on real Winamp's (WACUP's) menus, in their order and wording, keeping what applies:

| Right-click | Menu |
|---|---|
| A playlist row | Play, Play next (moves it up), Add to queue (another copy at the end); Remove selected (Delete), Crop to selected (Ctrl+Delete); View file info... (Alt+3); Rate items ▸, Add to library, Add to existing playlist ▸, Add to new playlist...; then Limusic's: Show in Media Library (its album), Show artist in Media Library, Start radio, Copy link, Open in YouTube Music |
| A search result | Play, Shuffle play (one album, playlist or artist: an artist's top songs), Play next, Add to queue; View file info... (Alt+3); Rate items ▸ (songs), Add to library, Add to existing playlist ▸, Add to new playlist... (songs, albums, playlists); then Limusic's: Show in Media Library (its page; a song's album), Show artist in Media Library (songs), Subscribe (artists), Start radio (songs, albums, playlists), Copy link, Open in YouTube Music |
| The song title | View file info... (Alt+3 or double-click), Lyrics; Jump to file... (J, our search); Autoscroll songname; Rating ▸, Add to library, Add to existing playlist ▸, Add to new playlist...; then Limusic's, for the playing track |
| The analyzer | Start/Stop plug-in (Ctrl+Shift+K, MilkDrop); Run the plug-in on start-up; the plug-in list (MilkDrop); Spectrum analyser / Off |
| The Stop button | Stop (V), Stop w/ fadeout (Shift+V), Stop after current (Ctrl+V; Ctrl+click Stop does it too) |
| File info | Bigger text, Smaller text, Normal size; Copy link, Open in browser |
| The album art | View file info... (Alt+3); Show full-size artwork (the biggest YouTube serves, in the browser); Show album name (a strip under the picture, any script, remembered as `artCaption`, in every window); Height ▸ (beside the player: Main window, or Main window and equaliser); Placement ▸; Copy link, Open in YouTube Music |
| The lyrics | Romanization, Translations (Limusic's own switches); Bigger / Smaller / Normal size |
| Any window's frame | The main menu, from every Winamp window (a floating one asks the Winamp window, which shows it over the window clicked: `requestMainMenu`); inside, the window's own menu |
| Anywhere else | The main menu: About; Play ▸ (YouTube Music / Spotify URL..., Search..., Playlist from Library ▸); Listen Together... (ticked in a room; Limusic's dialog, over the Media Library); View file info... (the playing track); Import from Spotify... (Limusic's importer, over the Media Library); Media Library (Alt+L), Limusic window (Alt+M), the panels; Options ▸ (Preferences... first, Ctrl+P: Limusic's settings, in its window; Always on top, Double size, Time remaining, Blink time display while paused, Use bitmap font for main title display, Show track number and length in title; Always start in Winamp mode, ✕ closes to tray), Playback ▸, Visualisation ▸, Skins ▸ (Skin browser... first, Alt+S), Window Settings ▸; Close to tray (Ctrl+W), Switch to Limusic mode, Exit (Ctrl+Q) |

Hovering a song title (a playlist or search row, or the main window's title) shows it in full:
title, then artist, album and length, a line each. A playlist or search row too long for its line
then scrolls like the title, 1.2 s after the pointer stops on it (about when the tooltip comes up),
until the pointer moves off it or the list scrolls (`uiState.rowHover`).

What Limusic says in a toast (added to a playlist, partly or not at all, a library change, an
error) shows on the song title too, for 6 s (an error 10 s): every Winamp window passes its toasts
to the Winamp window's ticker (`tickerToast`), and the Media Library still shows them as toasts
as well. The menus leave the telling to Limusic where its call does it.

Winamp's own entries come first, in its order; what Limusic adds follows in a group of its own.
Show in Media Library opens the Media Library at the item's page; a song has none, so it's the
song's album (Limusic's Go to album), and Show artist in Media Library its artist's (Go to artist). Limusic's Share lives in its own window, so here it's Copy link and Open in YouTube Music.

A right-click inside a selection acts on all of it; outside, it selects that row first. Rate
items ▸ (Rating ▸ on the title) holds Like / Dislike / No rating (`setRating`). Beside it, Add to
(or Remove from) library and Add to existing playlist ▸ are Limusic's own (`toggleSongLibrary`,
`addSongsToPlaylists`; for albums and playlists its card menu's `addToLibrary` /
`removeFromLibrary`, and their tracks, fetched when a playlist is picked), so they show in Limusic
too. A song's library move needs the token YouTube sends with a row, so it's greyed out for rows
without one, and songs mixed with albums can't move together. Only playlists that take songs are
offered to add to (`addablePlaylists`): this machine's and yours by Limusic's owner-name check
(`ownedByUser`) at once, and the rest as their own page says (`owned` or `collaborative`), asked
two at a time behind the menus when the library list comes in and remembered for the run; a menu
waits 0.8 s at most for answers still coming. Never ones saved from others, On Repeat or Liked
Music. The Winamp windows start without loading the account (Limusic's mini-window path), so
the menus load it first (`knowAccount`). Add to new playlist... asks for a name in a small window of its
own (`NewPlaylistWindow.svelte`; the window whose menu asked makes it, `newPlaylist.js`), and
where: the account or this machine, a pick it shares with Limusic's New playlist dialog (this
machine only, signed out or with files on disk). An artist's Shuffle and
Subscribe are its page's (its whole top-songs list; the subscribe button's channel). The Winamp
logo at the bottom right opens About.

**File info** (`FileInfoWindow.svelte`, window `winamp-fileinfo`): the cover, title, artist,
album, release (Album, EP or Single, and the year), track number ("3 of 12"), length, play count,
who added or queued it, and the video ID, with Copy link and Open in browser. A song also gets a
like heart (Limusic's `toggleRating`, no dislike here) and its library state with Add to / Remove
from library (Limusic's `toggleSongLibrary`), when YouTube sent the token for it with the row or
the song's album page row. It leaves that out for a song already in one of the user's playlists (its
own apps show no "Save to library" then either), so without one File info shows nothing; its artist and
album open their pages in the Media Library. A song with a
linked album gets those from the album's page (fetched once per album); a music video has no
album, so it shows what its row carries. Its right-click menu (Bigger text, Smaller text, Normal
size), Ctrl+= / Ctrl+- / Ctrl+0, Ctrl+wheel or a pinch zoom the text, the window growing with it
(remembered as `fileInfoZoom`); its right and bottom edges resize it too, as About's do. Pinches arrive as Safari's gesture events on macOS and as
Ctrl+wheel on Windows (`pixels.js` `onPinch`); lyrics take them too. The track reaches the window
through localStorage (`showFileInfo` in `skinApi.js`), which every window shares, so an open File
info window follows the next one shown.

**Stop** (V, the Stop button) is Winamp's, not a pause: `winamp::winamp_stop` unloads the track
(mpv's `stop`, so mpv goes idle) and the queue keeps its place. Every Winamp window hears it
(`winamp-stopped`) and shows it stopped until playback moves again: the clocks, kbps/kHz,
mono/stereo and the seek thumb blank, the stop mark in `playpaus.bmp`, the analyzer falling.
Play starts the track again from the top (Limusic's play/pause loads the current track when mpv
has nothing loaded, as after a launch); Pause does nothing while stopped. Limusic's own window and
the system's media controls show it as paused at 0:00, having no stopped state of their own.

**Stop after current** (Playback ▸, the Stop button's right-click menu, Ctrl+click on Stop, or
Ctrl+V) pauses at the end of the playing track instead of going on: mpv's `keep-open=always`
(`winamp::stop_after_current`), so nothing of the next track is heard; crossfade is suspended
while it's set. It's spent once it fires ("Stopped after current" in the title), and Play then goes
on to the next track. **Stop w/ fadeout** (Shift+V) brings the volume down over a second and a
half, then Stops, and puts the volume back.

**Crossfade** and **Crossfade length** (Playback ▸, last; 1 to 10 seconds) are Limusic's own
settings (Settings > Playback), so the two always agree.

## Clutterbar, double size, always on top

Options ▸ **Always start in Winamp mode** (winamp.json's `startInWinamp`, on unless
unticked) opens the app in Winamp mode instead of the full window: Rust's `show_main`, which the
page calls once to reveal the hidden main window at launch, opens the Winamp window instead.
"Start minimized to tray" still wins. Limusic's window is a key away (Alt+M, the main menu's
**Limusic window**), and unticking this starts there again.

The O A I D V strip left of the time display (sprites from `titlebar.bmp`): **O** opens the main
menu, **A** keeps every Winamp window above others (`winamp::set_always_on_top`, new windows too),
**I** shows album art, **D** is double size, **V** turns the analyzer on or off. Letters light
while their thing is on. Double size zooms the Winamp window's webview to 2x on top of the DPI fix
(`pixels.js`), so every coordinate inside stays the same and the canvas is drawn with
`image-rendering: pixelated`; menus open at the click by multiplying it by the zoom. The floating
windows follow it (all but MilkDrop's, which has no pixel art to double): the Winamp window
publishes it in localStorage and an event (`announceDoubleSize`), and each window zooms itself and
asks for twice its size (`followDoubleSize`, `doubleFactor`).

## Keyboard shortcuts

`keys.js`, in every Winamp window, never while typing in a text box, and only keys Limusic's own
shortcuts (which run in these windows too) leave free: its Ctrl+D/F/S/R/M/Q, Ctrl+, Ctrl+. and
Space keep their meaning.

| Keys | |
|---|---|
| Z X C V B | Previous, Play, Pause, Stop, Next |
| Shift+V, Ctrl+V | Stop with fadeout, Stop after current |
| ← → | Back / forward 5 seconds (held: keeps going) |
| ↑ ↓ | Volume |
| S, R | Shuffle, repeat |
| J or Ctrl+J, Ctrl+L | Search (opens the panel and puts the cursor in its box), Open URL |
| Alt+E, Alt+G, Alt+A, Alt+Y, Alt+K | Playlist editor, equalizer, album art, lyrics, search panel (show/hide) |
| Alt+L | Media Library: opens it, or closes it (in the library window too) |
| Alt+S | Skin Browser: opens it, or closes it (in its window) |
| Alt+M | Limusic's own window, shown where it was or hidden again (Winamp mode stays open) |
| Ctrl+P | Preferences: Limusic's settings, in its window |
| Ctrl+W, Ctrl+Q | Close to tray (⌘W on macOS; Alt+W is kept for shade mode), Exit (Limusic's own quit key, ⌘Q) |
| Ctrl+A, Ctrl+2, Ctrl+T | Always on top, double size (Winamp's Ctrl+D is Limusic's previous track), time remaining |
| Delete, Ctrl+Delete, Enter | Remove the selected playlist tracks, crop to them (remove every other upcoming one), play the selected one |
| Alt+3 | File info: the selected row when the playlist or search panel is the active window, otherwise what's playing |
| Ctrl+= (or +, numpad +), Ctrl+-, Ctrl+0 | Lyrics text bigger, smaller, back to normal (while they're showing); the same keys Limusic zooms its own window with |
| Ctrl+Shift+K | MilkDrop window |

A floating panel forwards them to the Winamp window (`winamp-key`), bar Delete/Enter on its own
playlist.

## Equalizer

`render/equalizer.js`: Winamp's EQ window from `eqmain.bmp`, docked under the main window (or
floating), with ON/AUTO, the preamp and ten bands, the response curve (a natural cubic spline,
coloured from the skin's colour strip), and PRESETS with Winamp's built-in presets. It's real:
`src-tauri/src/viz.rs` puts an `@eq` filter into mpv's chain (a `volume` preamp, then a
one-octave `equalizer` per band at Winamp's 60 Hz-16 kHz, ±12 dB), and every slider move retunes
it live through mpv's `af-command` (`Player::af_command`), so nothing rebuilds and nothing clicks.
OFF flattens it. AUTO (loading a preset per track) is remembered but not acted on.

PRESETS lists the user's own presets first (click to load), then Winamp's built-in ones in a submenu,
**Save current as preset...** (a small naming dialog in the skin's frame, `EqPresetWindow.svelte`,
window `winamp-eqsave`; an existing name is replaced), **Delete preset** and **Reset (flat)**.
Saved presets are kept in `winamp.json` as `eqPresets` (name, preamp and ten bands, 0-100 like
the sliders). The dialog writes them straight away (`flushPrefs`) rather than in the usual
batch, since it closes at once.

The EQ and the analyzer's filter go in the first time the Winamp window opens and stay until the
app quits, so the EQ goes on sounding the same in the full Limusic window, and switching back
and forth never rebuilds the chain. After a restart a saved EQ applies from the first time the
Winamp window opens. A crossfade's second deck copies the chain as first built, so the EQ is sent
again twice a second to put it right.

## Lyrics

`WinampLyricsView.svelte`: Limusic's own lyrics view (`LyricsView.svelte`, unchanged) inside the
generic frame titled LYRICS that `render/lyrics.js` draws, its theme tokens set from the playlist
colours for that view alone: the sung line in the current-track colour, the rest in the normal
one, on the playlist background, in the skin's font (each nudged until it reads, `contrast.js`).
So it's Limusic's: the word-by-word sweep, a click on a line seeks there, its scrollbar, and its
bar with the source picker (pin a provider, nudge the timing, search with a corrected title),
romanization, translation and size. Docked, lyrics sit to the right of the whole stack, as tall
as the classic main + EQ + playlist (464 px) or the stack if taller, 275 px wide until dragged
wider or narrower from their right edge (150–1200 px); album art can't take the right side then.
Or floating, resizable. Ctrl+wheel over them (or the keys above) sizes them, 75–300%, in every
window at once (`zoomLyrics` in `skinApi.js`, broadcast as `winamp-lyrics-zoom`), as a CSS zoom
of the whole view. The width and size are remembered. The right-click menu's Romanization and
Translations are Limusic's own switches (the same localStorage keys as its view), so on in one
place is on in both. Popovers from the view (the source picker) open in Limusic's theme, not the
skin's.

## Remembered state

`winamp.json`'s `ui` object (`prefs.js`, `winamp::merge_ui_prefs`): where each panel is
(`panel-<kind>`, the Media Library's included), the EQ, double size, always on top, the time
display, the analyzer, each floating window's size. Each window saves the keys it changes and
Rust merges per key.

Window positions are Limusic's window-state plugin's (`.window-state.json`), which now tracks the
Winamp windows as well; `winamp::restore_place` puts each back when it opens. Only where an app
can place its windows: on native Wayland the compositor decides. A floating window that opens
bigger than its screen (a size from a bigger monitor) is shrunk to fit (`winamp::fit_on_screen`).

## Album art

The clutterbar's **I**, Alt+A, or right-click → **Album Art** shows the playing track's cover: hidden, left or right of the
player (at its height, or with the EQ docked under the main window, theirs together: its bottom
edge snaps between the two, as does its menu's Height ▸, remembered as `artTall`; the picture
stays square, so it widens too), below the stack (at its width), or in a floating window (the
default). Winamp
5's Album Art window is drawn with the generic window frame (`gen.bmp`); most older skins don't
have one, so they get the playlist editor's frame instead (`pledit.bmp`: its top bar with the
window's own title in place of the playlist's, its side tiles without the scrollbar groove, and
only the plain bottom edge, none of its buttons). Either way it's titled ALBUM ART (just ART when
it's too narrow). The other generic windows (lyrics, MilkDrop, Open URL, File info, EQ preset,
About, Update, Media Library) use the same frame. A right-click on the frame is the main menu;
on the picture, the art's own. A skin that's missing other sheets (`cbuttons.bmp`, `numbers.bmp`, ...) gets
the base skin's, as in Winamp. The cover is always square:
video thumbnails (16:9) are cropped to a centred square. Double-clicking docked art moves it on
(right → below → left); dragging it moves the window. Docked left, the main window and the stack
shift right inside the window: on Wayland an app can't move its own window, so the player itself
jumps right on screen. Code: `ui/src/lib/skin/render/albumArt.js`, `ui/src/lib/skin/art.js`.

## Titlebars

Like Winamp, the active window's titlebar is lit and the rest are dimmed: main window
(`titlebar.bmp` y 0 / 15), playlist editor and search (`pledit.bmp` y 0 / 21), equalizer
(`eqmain.bmp` y 134 / 149), generic frames (`gen.bmp` y 0 / 21). Several of Winamp's windows
share the one Winamp window here, so the active one is the one last clicked; a floating panel's
is lit while its window has focus, and nothing is lit while the app isn't focused
(`ui/src/lib/skin/focus.js`).

Generic frames (album art, lyrics, MilkDrop, Open URL, Media Library and the rest) carry their title in `gen.bmp`'s own
alphabet, A-Z in a lit row (y 88) and a dim one (y 96), each letter its own width, separated by
1 px columns of the colour at x 0: measured per skin, as Webamp does. The title sits on the
titlebar's centre fill between its end caps. A `gen.bmp` without those letters, or a skin with no
`gen.bmp` (the playlist editor's frame then), falls back to `text.bmp`'s letters.

## Floating panels

Album art, the playlist editor and search can each float in a window of their own
(`winamp-art`, `winamp-playlist`, `winamp-search`; `winamp::open_panel`), from the right-click
menu or by double-clicking a docked panel's titlebar. A floating panel's titlebar double-click
docks it back; its ✕ hides it. Drag the bottom-right corner to resize: the playlist and search
in Winamp's 25×29 px steps (from 275×116), album art keeping its picture square. The Winamp
window owns where each panel lives; floating windows ask it to dock, hide or toggle panels
through `winamp-panel-dock` / `winamp-panel-toggle` events, and Rust tells it when one closes
(`winamp-panel-closed`, Alt+F4 included). They don't dock by dragging yet (KDE's edge snapping is
KWin's own), and on Wayland the compositor decides where a floating window opens; elsewhere each
opens where it was last left. A right-click on a floating window's frame is the main menu. Search results don't carry over between docked and floating.
Code: `ui/src/lib/components/AlbumArtWindow.svelte`, `FloatingListPanel.svelte`.

## Media Library

Not Winamp's own library re-created, on purpose: Limusic's pages are the library
(`LibraryPages.svelte`: its titlebar as a toolbar, its sidebar and pages), in the skin's generic
frame titled MEDIA LIBRARY. Alt+L, the main menu's **Media Library**, Show (artist) in Media
Library, File info's links, the playlist's Browse library…, Import from Spotify… and Listen
Together… show it where it was last: floating (the
default) or docked. The Winamp window owns where it is, like every panel (`setPanelOpen`); other
windows ask it (`library.js`). It reopens with Winamp mode if it was showing when the app quit.

- **Floating:** a window of its own (`winamp-library`, `MediaLibraryWindow.svelte`), always opened
  at 760×520 (smaller on a smaller screen). Dragged by its titlebar, resized from its right and
  bottom edges (`frameWindow.js` sizes it each frame, like the floating panels' corner; resizable
  to GTK, Tauri would add a border on every side, the titlebar's top included), closed with ✕,
  Escape or Alt+L.
- **Docked:** a titlebar double-click either way moves it, at the page it shows. Docked, it's
  drawn in the Winamp window right of the stack and left of docked lyrics, exactly as tall as the
  stack (docking opens search and the playlist for the room), 760 px wide (its floating window's)
  until dragged from its right edge (480–1600, remembered as `libraryWidth`). Too wide for the
  screen, docked lyrics narrow first, to 380, then the library, to 480 (`dockedLayout`, from
  the screen's work area as of the last resize; the widths asked for stay); album art can't sit right of the main
  window then. The Winamp window renders its own route's page in it (`+layout.svelte` hands
  `children` to `WinampSkin.svelte`), at normal size in double size.
- **Colours:** Limusic's theme tokens set from the skin's `genex.bmp` (`libraryTheme.js`): lists
  and pages in the item colours, the sidebar and popovers in the window's, the selection colour
  as the accent, square corners, Limusic's dark styles when the lists are dark. Each text colour
  is nudged toward black or white just far enough to read (`contrast.js`), since some skins'
  palettes don't. A skin without `genex.bmp` leaves Limusic's own default theme, dark or light as
  the skin's `main.bmp` averages (`SkinPayload.mainDark`).
- **What's Limusic's in it:** the account, library, saved albums and artists, playlist marks and
  blocked artists, loaded as its window loads them (`initLibraryPages`), and a Spotify import or
  Listen Together room under way (Rust's); its dialogs (Add to
  playlist, New playlist, Share, Open link, Import from Spotify, Listen Together, the channel
  picker, the command palette, the keys list) and toasts; Ctrl+K, Ctrl+H, F5. Its titlebar is the
  toolbar: back, forward, refresh, the account, Open link, Listen Together, Discord, Last.fm.
  Its sidebar starts compact and remembers its own state (`ytminamp_library_sidebar_collapsed`),
  leaving Limusic's window's (`sidebar_collapsed`) as it was.
- **Left out** (Limusic's window's): the Limusic wordmark and light/dark switch, Settings (Ctrl+P
  opens them there), theater, the mini player, the player bar.
  Hidden by CSS from `LibraryPages.svelte`, by position in `Sidebar.svelte`, `Titlebar.svelte`
  and `AccountMenu.svelte`. `ui/src/lib/ytminamp-chrome.check.ts` reads those three and fails
  when what the CSS counts on moves; it runs with Limusic's own self-checks (`pnpm test`, or
  `node src/lib/run-checks.mjs` in `ui/`), after every upstream merge.

## First run

Winamp mode is where the app starts unless **Always start in Winamp mode** is unticked. With
nothing remembered yet (`winamp.json` empty), it opens Winamp's usual set: the EQ, search and
playlist docked, and the Media Library docked right of them, as Winamp 5 shows its library on a
first start (floating, it couldn't be placed on Wayland and opened over the stack). Into an empty queue it cues Winamp's welcome, the llama
intro (a YouTube upload, video `HaF-nRS_CWM`, never shipped with the app) under the name Winamp's
playlist gave it, "DJ Mike Llama - Llama Whippin' Intro", paused until Play: `winamp_queue_intro`
loads it the way a saved queue comes back at launch, since an ordinary add to an empty queue
starts playing. About's **Cue the Llama** puts it back (onto the end of a queue that has
something). With nothing playing, or the llama cued and not started, the title scrolls a welcome
and where to start; empty search results say the same in a few lines (`searchWelcome`, wrapped to the panel's width
in the skin's font), the Media Library named as the YouTube Music browser, with
"or just hit Play!" while something's cued and a sign-in hint until there's an account.

## Updates

Limusic's update check reads YTMinamp's own GitHub releases (`ui/src/lib/skin/updates.js`, full
releases only; builds aren't signed, so it only ever offers the download page). Limusic's window
shows its banner; in Winamp mode, the Winamp window runs the same check when it opens and every six
hours (`watchForUpdates` in `skinApi.js`; Limusic's "update banner" setting turns it off). A newer
build shows as "Update available: …" in the title for 20 seconds when the window opens, then
every half minute while paused or with nothing playing, never over a playing song, and first in
the main menu. Clicking either opens the update dialog (`UpdateWindow.svelte`): the new version and
yours, Download (the release page) or Later. The About window has Check for updates too.

## Name and icon

People see **YTMinamp (limusic)**: tray, window titles, media controls, notifications, the About
box and the desktop entry (`packaging/linux/ytminamp.desktop`, a Tauri desktop template). One
constant, `src-tauri/src/brand.rs`, so each upstream file showing a name changes by one
identifier. Its `ID`, `ytminamp`, is also the tray and MPRIS (media controls) id and the
`.desktop` name sleep inhibition reports, so YTMinamp and Limusic can run side by side. Package
and file names stay `ytminamp` (`productName`): a name with spaces and brackets doesn't belong
there. Limusic's own UI keeps its name; it's still Limusic.

The icon, `packaging/icon/ytminamp.svg`, is YouTube Music's red play disc with Winamp's lightning
bolt in the play button. `src-tauri/icons/` is generated from it:

```bash
magick -background none -density 900 rsvg:packaging/icon/ytminamp.svg -resize 1024x1024 /tmp/ytminamp-1024.png
podman run --rm -v "$PWD":/src:Z -v /tmp:/icon:Z -w /src ytminamp-fedora-build tauri icon /icon/ytminamp-1024.png -o src-tauri/icons
rm -rf src-tauri/icons/android src-tauri/icons/ios
```

## Internet radio

Internet radio streams play as queue rows (`src-tauri/src/radio.rs`, `ui/src/lib/skin/radio.js`).
A station's videoId is `RADIO:<stream url>`, the way a local file's is `LOCAL:<path>`, and
`AppState::resolve` hands mpv the URL itself.

**Opening stations**
- **From a playlist file:** LIST ▸ Load ▸ **Playlist file (.m3u, .pls)…**, ADD, or the main
  menu's Play ▸ opens a .m3u, .m3u8 or .pls file. Its http entries replace the queue as stations,
  named from `#EXTINF` or `TitleN`.
- **From a pasted link:** Open URL (Ctrl+L) also takes any web link that isn't YouTube or Spotify.
  - A playlist link (.m3u, .pls, SHOUTcast's `tunein-station.m3u`, TuneIn's `Tune.ashx`) is
    fetched and played as its stations.
  - Any other link plays as one stream.

**While a station plays**
- **Titles:** the stream's ICY title (mpv's `metadata/by-key/icy-title`) is shown as the song,
  with the station name as the artist. It updates in the title, the playlist, Discord and the
  window title.
- **Time and seeking:** the time counts up, and the position bar has no thumb.
- **Caching:** mpv's disk cache is off, so a long listen doesn't grow it.

**Kept out of the YouTube Music features**
- Stations aren't preloaded or crossfaded into.
- They aren't scrobbled to Last.fm or ListenBrainz, and aren't added to the listening history.
- No YouTube Music lyrics, ratings or Start radio for stations. LRCLIB is still asked, by the
  ICY title.
- Autoplay doesn't extend a queue that ends on a station.
- LIST ▸ Save ▸ to the YouTube Music library refuses a queue with a station in it, and the title
  says to save it as a local playlist instead. A local playlist keeps stations.

**When a stream drops:** it reconnects after 2 seconds instead of moving to the next row. After 5
drops within a minute it stops and asks the user to press play.

Requests send a `YTMinamp/1.0 (Winamp-compatible; like WACUP)` User-Agent, since some stations
turn away unknown players.

## Title, kbps, kHz

The title area shows "2. Artist - Title (2:54)", as Winamp's does: the track's place in the
playlist and its length (Options ▸ **Show track number and length in title**, on by default,
remembered as `titleNumbers`; off, "Artist - Title" alone), in the playlist editor's font (`pledit.txt`) instead of
`text.bmp`, so it can show any script (`text.bmp` has only ASCII), in `text.bmp`'s own colour (the
commonest colour of its letters that isn't the background, as Winamp's title takes it), so a skin
with a light playlist over a dark display still shows its title; `pledit.txt`'s Normal is the
fallback. Options ▸ **Use bitmap font for main title display** (Winamp 5's option, off by
default, remembered as `bitmapTitle`) draws it in `text.bmp` itself whenever every character is in
`text.bmp`, scrolling a cell at a time, and in the TrueType font otherwise (Korean, Japanese,
accents `text.bmp` lacks). It scrolls when it's too long.
Both sit where Winamp and WACUP draw them: the text row at y 27 (Webamp's `#marquee`, top 24,
plus its 3px padding), the TrueType line's baseline under that row. Its 154×6 row is filled with
`text.bmp`'s blank cell first, as Winamp's bitmap title fills all its
cells, so credits or a logo a skin paints there in `main.bmp` don't show through (the kbps and kHz
digits are `text.bmp` cells already).
kbps, kHz and mono/stereo come from mpv's decoded stream (`audio-bitrate`,
`audio-params/samplerate`, `audio-params/channel-count`), read through `Player::audio_info` (a
small addition to `crates/player`) and polled once a second by the Winamp window.

## Shuffle and repeat

The skin's shuffle and repeat buttons drive Limusic's own queue modes. Winamp's repeat is
on/off, Limusic's is off/all/one, so the button cycles all three and lights for both "all" and
"one"; the marquee shows the new mode for two seconds, as Winamp 5 does.

## Skins

Right-click anywhere on the skin (or click the titlebar's options button, top left) for Winamp's
main menu. On Linux it's a GTK menu built in Rust (`winamp::popup_menu`) that pops up and returns
at once, a pick coming back as a `winamp-menu` event. Not Tauri's menu API there: its popup is
modal (muda spins the GTK loop until the menu reports closing), a menu Wayland dismisses can
never report it, and while that loop spins Tauri delivers no events and the popup holds a lock —
the whole UI froze that way, twice. Windows and macOS use Tauri's menu (see `menu.js`). **Skins** lists every `.wsz`/`.zip` in `<app data>/skins`
(`~/.local/share/com.ytminamp.desktop/skins` on Linux) plus the built-in skin: those at the top,
then a submenu per folder in it holding the skins anywhere inside (a few levels down; hidden and
symlinked folders skipped), so a set of skins can be dropped in, or unzipped there, as a folder.
Unpacked skins (a folder of a skin's bitmaps) aren't read. **Load skin…** checks the file parses,
copies it into the top of that folder and switches to it. The choice is remembered
in `<app data>/winamp.json` (not in Limusic's settings, to keep upstream untouched); a skin that
has since gone missing or broken falls back to the built-in one.

The app also ships skins, as Winamp's installer does: every `skins/*/YTMinamp-*.wsz` (original
skins, each made by the `gen_skin.py` beside it, such as YTMinamp-Ember and
YTMinamp-Frutiger-Aero), plus any a build
adds (see [Bundled skins](#bundled-skins)). They're compiled in and copied into the skins folder
the first time it's used (`winamp::place_bundled`), each once: one the user deletes stays deleted,
a file of the user's by the same name is left alone, and a later build's newer copy replaces the
old one only while that is unchanged (`winamp.json`'s `bundled` keeps each name and a hash of what
was written). The built-in default stays Winamp 2.91's base skin.

**Skin browser…** (Alt+S, Winamp's key; first in Skins ▸) opens the Skin Browser
(`SkinBrowserWindow.svelte`, `skin/skinBrowser.js`), a resizable window in the generic frame and
the playlist's colours, as Winamp's: a search box (every word typed, anywhere in the name), group
chips (a skin's folder in the skins folder, or else its name's first word: "ARTMS", "iPod",
"Windows"…, two skins or more), and the list, each row with a thumbnail of its main window and the current skin ticked, beside a preview
of the picked one: its main window (lit, playing), EQ and a short playlist, drawn by the app's own
renderer from that skin's sprites (`winamp::preview`, which loads a skin without making it
current), at 1x or smaller to fit. Arrow keys move through the list and the preview follows;
typing goes to the search box; Enter, a double-click or **Apply** switches, through the Winamp
window, which owns the skin (`winamp-skin-select`); **Random**, **Load skin…** and **Open skins
folder** as in the menu. Thumbnails are drawn as their rows scroll into view, two at a time, and
kept for the window's life; the last few previews' sprites are kept too.

### The one skin extension: see-through EQ sliders

Winamp draws each EQ slider's background (eqmain.bmp's 28 frames from x 13, y 164) and thumb
(x 0, y 164 and 176) opaque, and all eleven sliders share them, so a picture in the EQ's background
is always cut into by eleven boxes. A skin may name a colour in pledit.txt's `[Text]` section,
`YTMinampTransparent=#rrggbb`; YTMinamp then draws that exact colour see-through in those slider
frames and thumbs only (eqmain.bmp x 0-222, y 164-292; `spritesheet.js`
`keyOutEqSliders`, applied in `skinApi.js` `skinSprites` by the windows that draw the EQ), and the
eqmain background shows between the slider marks. The same colour anywhere else in the skin is
drawn as usual. Real Winamp and WACUP ignore the unknown key and draw the colour as it is, so a
skin should key its backdrop colour: there it looks like flat columns of that colour.
Options ▸ **Allow skin transparency (YTMinamp)** (on; `skinTransparency` in winamp.json) turns it
off for skins drawn exactly as Winamp draws them; the Winamp window reloads the skin and the
others follow (`winamp-skin-reload`, then `winamp-skin-changed`).

### Installing a skin file

A skin file arrives by the Skins menu's or the Skin Browser's **Load skin…** (.wsz or .zip), or is
opened with the app: a `.wsz` double-clicked in the file manager, or given on the command line
(`ytminamp skin.wsz`, to the running app too), which opens Winamp mode (`winamp::take_skin_args`;
of several, the first; web addresses aren't fetched). All three go through
`ui/src/lib/skin/installSkin.js`:

1. **Check** (`winamp_check_skin`, `skin::check`). Refused: not a zip, or one with overlapping
   entries; more than 1000 files; a file that doesn't unpack with its checksum right (damaged or
   encrypted) or is over the size limits; a program, script, shortcut or MAKI file, by extension
   or by an `MZ` / ELF header; no `main.bmp`, or one smaller than 275×116. Sheets that can't be
   drawn are named in the question and left out. It isn't a virus scan.
2. **Ask**: "Install … and switch to it?", saying to install only trusted skins. This matters for
   opened files: a browser can be set to open its downloads by itself. One already in the skins
   folder is switched to (asked about first if opened from outside).
3. **Install** (`import_wsz_skin`): only the bytes that were checked (by digest), checked again.

The Skin Browser's **Ask before installing skins** (on; `skinInstallAsk` in winamp.json) turns the
questions off; the check stays, and replacing a different skin of the same file name is still asked
about. Skins already in the folder, or copied there by hand, aren't checked this way: they load as
Winamp would load them, within the parser's limits.

The installers register `.wsz` as `application/x-winamp-skin` (a zip subtype:
`packaging/linux/ytminamp-mime.xml`; the desktop entry's `Exec` takes files with `%F`).

Text from a skin file shown in a dialog goes through `installSkin.js`'s `shown`: on Linux the
dialog library passes the message to GTK as a printf format.

## Window shape

`region.txt` is a list of polygons Winamp ORs together (rounded corners are typically several
overlapping rectangles, each a step in). The canvas gets a CSS `clip-path: path(...)`
with every polygon wound the same way, so the nonzero rule unions them, plus a rectangle for the
docked playlist.

## Pixel-exact rendering

WebKitGTK scales page content by the desktop's font DPI / text-scaling factor, so a 275 px canvas
in a 275 px window can come out ~4.5% (or much more) too big: the skin overflows the window and
every click lands in the wrong place. `WinampSkin.svelte` measures the real CSS-px-to-screen-px
ratio on open and cancels it with the webview zoom. Don't remove that.

Double size zooms the page on top of that (`pixels.js` `setScale`). The zoom alone would leave
WebKitGTK to upscale each canvas itself, smoothed (`image-rendering` doesn't apply: no canvas is
scaled by CSS), so every skin canvas is sized through `pixels.js` `prepareCanvas`: its backing
store at the zoom's device pixels, a context scaled to draw in CSS px, smoothing off. Sprites come
out doubled nearest-neighbour, as Winamp's, and TrueType text is drawn at full resolution. Clicks
map through the canvas's CSS size (`input.js` `canvasPoint`), not its buffer; the album cover is
scaled at device resolution so it stays a photo. Windows that draw on demand redraw on a zoom
change (`onScale`).

## Drawing and CPU

Each Winamp window is one canvas, redrawn whole by `ui/src/lib/skin/render/loop.js`, but only
when it can change: every frame for half a second after input (mouse, wheel, keys, focus,
resize) or a pick in our GTK menu (`wake()`), and while something moves; otherwise once per marquee step (220 ms), which covers the scrolling title, the
clocks and whatever the backend changed. So with no input, a change can show up to 220 ms late.

The analyzer is the one thing that moves every frame while music plays, so it has a canvas of
its own over main.bmp's vis box (`WinampSkin.svelte`), drawn from a pixel buffer; the main
canvas stays at the slow rate. Other per-frame work is cached: the album cover scaled once per
size (`albumArt.js`), the playlist's running times once per queue (`playlist.js`), MilkDrop's
frame redrawn only when it changes. `viz.rs` sends silence five times a second, not sixty.

Measured on the dev machine (i9-10850K, Fedora 44 KDE), main window with the EQ, search,
playlist, album art and lyrics docked, as % of one core (`top`, 20 s):

| | Before | After |
|---|---|---|
| Stopped: page (WebKitWebProcess) + app | 22% + 5.5% | 2.5% + 1% |
| Playing: page + app | 25.5% + 16% | 10% + 16% |

The app process while playing is mpv plus the analyzer's 19 band filters, untouched so far.

## Development

```bash
cd ui && pnpm install && cd ..
TAURI_FRONTEND_PATH=ui cargo tauri dev
```

`TAURI_FRONTEND_PATH=ui` matters: the repo also contains Limusic's marketing site (`website/`),
and tauri-cli's frontend auto-detection can pick that instead, which serves the wrong
Vite server.

### A native Fedora binary (no Nix)

```bash
scripts/build-fedora.sh      # rootless podman, Fedora 45 image → dist/ytminamp (symbols kept)
./dist/ytminamp
scripts/build-fedora.sh rpm  # Fedora 44 image, stripped, plus dist/ytminamp-<version>-<N>.x86_64.rpm
```

`FEDORA=<release>` overrides the release. The test build defaults to 45 (the dev machine) and the
release RPM to 44: a binary built on 45 links `libnettle.so.9`, glibc 2.44 and the like, so it does
not run on 44, while a 44 one asks for `libnettle.so.8` and `libssl.so.3` and resolves them on 45
through the `nettle3.10` and `openssl3-libs` compat packages. The RPM names the OpenSSL sonames in
`rpm.depends` (`tauri.conf.json`), as Tauri's bundler does not scan the binary for libraries: without
them a clean 45 installs it and it fails to start. Each release has its own image (`ytminamp-fedora-build`, `-f45`) and
cargo target volume, so the two never mix. `FEDORA=45 scripts/build-fedora.sh rpm` makes a 45 RPM
under the same file name: do not upload it in place of the 44 one.

The plain build also packs the same unstripped binary as `dist/ytminamp-debug.x86_64.rpm`, to
install on another Fedora (`packaging/fedora/ytminamp-debug.spec`, which reads its version,
descriptions and dependencies from `tauri.conf.json`). It's made by `rpmbuild`, in seconds:
Tauri's bundler took over eight minutes on the 170 MB binary. Release RPMs stay Tauri's. It is
unsigned, and Fedora 45's rpm refuses it without `--nosignature` (the digests are still checked);
`--replacepkgs --replacefiles` install it over a build with the same N:

```sh
sudo rpm -Uvh --nosignature --replacepkgs --replacefiles dist/ytminamp-debug.x86_64.rpm
```

N is the build number (see [Releases](#releases)). Cargo's build directory is a podman volume
per checkout (`ytminamp-target-<directory name>`): every checkout mounts at the same path in the
container, and a shared one would hand one checkout another's newer build of a crate.

It links against the distro's own webkit2gtk4.1 and mpv-libs (both present on a
stock Fedora 44 or 45 desktop). App data lives under the `com.ytminamp.desktop` identifier, separate
from an installed Limusic. The default skin, Winamp 2.91's own, is compiled in
(`src-tauri/skins/base-2.91.wsz`).

#### Bundled skins

`YTMINAMP_SKINS` adds skins to the ones a build ships (the public ones always), for a build of one's own
with a set of skins in it. It's a list separated like `PATH` (`:`; `;` on Windows) of `.wsz`/`.zip`
files or folders, a folder meaning every skin in it and its subfolders (generators' `out/` folders
skipped); relative paths are from the repo. `scripts/build-fedora.sh` passes it into the container,
which only sees the repo, so the skins must be inside it:

```bash
YTMINAMP_SKINS=skins/mine:extra/Some-Skin.wsz scripts/build-fedora.sh
```

A missing path or two skins with the same file name stop the build (`src-tauri/ytminamp-build.rs`).
Changing the list rebuilds just the app crate.

### Driving the GUI from scripts

Wayland compositors drop synthetic (XTest) input, so automated testing runs the app on a private
Xvfb display. With Nix, the flake's `gui-test` dev shell has the tools:

```bash
nix develop .#gui-test --command Xvfb :99 -screen 0 1280x800x24 &
DISPLAY=:99 GDK_BACKEND=x11 TAURI_FRONTEND_PATH=ui nix develop --command cargo tauri dev
nix develop .#gui-test --command env DISPLAY=:99 xdotool mousemove 50 97 click 1
nix develop .#gui-test --command env DISPLAY=:99 import -window root shot.png
```

Don't destroy windows with `xdotool windowclose` there — with no window manager GTK hits an X
error and the app aborts.

## Not done yet

- Shade mode; oscilloscope; EQ AUTO (per-track presets); Jump to time.
- Docking floating windows by dragging them to the stack: needs window positions, so Windows,
  macOS and X11 only; on native Wayland the titlebar double-click stays the way.
- Search typeahead.
- Fractional desktop scaling (e.g. 125%) blurs the skin evenly: GTK3 renders the window at 1x and
  the compositor scales it. Pixel art can't be both sharp and evenly sized at 1.25x.

## Publishing

Development happens in a private git repository, synced to
[ergosteur/YTMinamp-limusic](https://github.com/ergosteur/YTMinamp-limusic), a GitHub fork of
Limusic: its `ytminamp` branch (the default) carries Winamp mode, one commit per sync;
`upstream-master` is Limusic as this is based on it (1.5.0) and `upstream-dev` Limusic's `dev`.

### Releases

Tags are `v<Limusic version>-ytminamp.<N>` (`v1.3.0-ytminamp.3`: built on Limusic 1.3.0, our
third). The app's own `version` stays Limusic's; `scripts/set-ytminamp-release.py N` puts N
everywhere else a version shows:

| Where | Becomes | Why |
|---|---|---|
| RPM Release field | `ytminamp-1.3.0-3` | dnf sees each build as an upgrade |
| MSI version | `1.3.3` (patch × 1000 + N; Limusic 1.3.1 build 1 would be `1.3.1001`) | Windows Installer compares only major.minor.build, the build at most 65535 |
| About box | `1.3.0 (ytminamp.3)` | `ui/src/lib/skin/release.js` |
| Release file names | `ytminamp_1.3.0-ytminamp.3_x64-setup.exe` | renamed by the upload step |

The workflows refuse a tag that doesn't match N in all of those. N starts again from 1 when the
Limusic version changes. On Windows the setup .exe upgrades in place either way.

Builds are unsigned and there's no updater (its endpoints are emptied in `tauri.conf.json`), so a
release is just installers:

1. `scripts/set-ytminamp-release.py N`, and commit it to `ytminamp`.
2. `gh release create <tag> --target <sha> --prerelease`, with the notes: a pre-release until its
   installers are attached, so nobody sees a Latest release with nothing to download.
3. `gh workflow run ytminamp-{linux,windows,macos}.yml --ref ytminamp -f tag=<tag>`: AppImage + deb,
   NSIS + MSI, Apple Silicon DMG, each attached to the release by its own run.
4. The RPM, built on Fedora while those run: `scripts/build-fedora.sh rpm`, then
   `gh release upload <tag> dist/ytminamp-<version>-<N>.x86_64.rpm`.
5. Once all six installers are on the release, `gh release edit <tag> --prerelease=false --latest`.
   The app's update check only counts full releases, so this is what tells people on older builds.

If a workflow fails, fix it and re-run that one (`gh run rerun <id> --failed`, or dispatch it
again) before step 5.

The three workflows are generated from upstream's release workflows by
`scripts/make-release-workflows.py` (tag check, no signing or `latest.json`, our names, a plain
upload step), so upstream's platform fixes carry over: re-run it after merging upstream changes
to those files, never edit the generated ones.

## Credits

ytminamp stands on other people's work:

- **[Limusic](https://github.com/SimoHypers/limusic)** by SimoHypers: the whole player this is a
  fork of (YouTube Music client, playback, library, everything outside Winamp mode).
  GPL-3.0-or-later, and so is this fork.
- **[Webamp](https://github.com/captbaritone/webamp)** by Jordan Eldredge and contributors (MIT):
  the reference for how classic skins are laid out. Sprite coordinates and window layout
  (`skinSprites.ts` and its CSS) are transcribed into `ui/src/lib/skin/render/sprites.js`,
  `playlist.js` and `albumArt.js`; the title marquee follows its `Marquee.tsx`; the analyzer's bar
  drawing (`visualizer.js`) ports its `VisPainter.ts`, and the FFT in `src-tauri/src/viz.rs`
  ports its `FFTNullsoft.ts`. Webamp's documentation of Winamp 2.9's behaviour is what made
  pixel-accurate rendering possible without guessing.
- **[vis_classic](https://github.com/WACUP/vis_classic)**, the Classic Spectrum Analyzer Winamp
  plug-in by Mike Lynch, as released by WACUP (MIT): where Webamp's FFT comes from, so ours too.
- **Nullsoft Winamp**, whose 2.x skin format (`.wsz`) and look this recreates. Winamp is a
  trademark of its owner; ytminamp is an unofficial fan project, not affiliated with or endorsed
  by Winamp or Nullsoft. The built-in default skin, `src-tauri/skins/base-2.91.wsz`, is
  Nullsoft's Winamp 2.91 base skin, the copy [Webamp ships](https://github.com/captbaritone/webamp/tree/master/packages/webamp/assets/skins)
  (taken from its repository at commit `3664324b`). It is not under an open licence: as Webamp's
  README puts it, the Winamp name and interface are surely property of Nullsoft; it is included
  in the same spirit as Webamp includes it.
- **[Butterchurn](https://github.com/jberg/butterchurn)** and
  **[butterchurn-presets](https://github.com/jberg/butterchurn-presets)** by Jordan Berg (MIT):
  the MilkDrop window. MilkDrop itself is Ryan Geiss's, and the presets are their authors'.
- **Skin authors.** The test skins in `fixtures/skins` are freely licensed (see its README):
  *Debian 1.0* by Jesper Schultz (Artistic License) and *Antarès 1a* by Jérôme Villette (GPL),
  from the XMMS skin collection.

<details>
<summary>MIT licence notices</summary>

Webamp — https://github.com/captbaritone/webamp

```
The MIT License (MIT)

Copyright (c) [2015] [Jordan Eldredge]

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

vis_classic (WACUP) — https://github.com/WACUP/vis_classic — MIT, "Copyright (c) 1998-2018 Mike
Lynch (original plug-in author)" and "Copyright (c) 2018 WACUP - WinAmp Community Update Project",
with the same terms as above.

Butterchurn and butterchurn-presets — https://github.com/jberg/butterchurn — MIT, "Copyright (c)
2013-2018 Jordan Berg", with the same terms as above.

The app carries these notices itself (`ui/static/third-party-notices.txt`, on the About window's
*Third-party notices* tab), since the bundled code doesn't keep the packages' LICENSE files.

</details>
