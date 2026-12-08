//! Command-line control: `ytminamp --next` and the like steer the running app, as Winamp's
//! switches and control plugins did. A second launch hands its arguments to the first through
//! Limusic's single-instance plugin and exits, so this is one way: nothing comes back (`--search`,
//! which does answer, never goes to the running app: `cli_search.rs`).
//!
//! [`launch`] runs in the new process before anything else, [`second_launch`] in the running one.
//! The verbs call the `AppState` methods the UI's commands call, so Listen Together guests are
//! refused as they are there.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::cli_search::{self, Kind, Query};
use crate::state::{AppState, RepeatMode};
use crate::winamp;

/// `tauri.conf.json`'s identifier, which names the single-instance lock. Needed before the app is
/// built; a test holds the two together.
const IDENTIFIER: &str = "com.ytminamp.desktop";

/// Options Limusic reads itself, left in the arguments.
const UPSTREAM_FLAGS: [&str; 1] = ["--autostart"];

/// Tells the UI there are links to queue ([`ytminamp_queued_links`]).
const QUEUE_EVENT: &str = "ytminamp-queue";
/// The UI's `STOPPED_EVENT` (skinApi.js): the Winamp windows draw themselves stopped.
const STOPPED_EVENT: &str = "winamp-stopped";

const HELP: &str = "\
Usage: ytminamp [options] [link | skin.wsz]

Options steer the running app, in the order given:
  --play  --pause  --play-pause  --stop  --next  --prev
  --play <link | playlist.m3u>                play it now, in place of the queue
  --seek <seconds | m:ss | +seconds | -seconds>
  --volume <0-100 | +n | -n>
  --shuffle <on | off | toggle>
  --repeat <off | all | one>
  --stop-after-current <on | off | toggle>    (with Winamp mode open)
  --add <link | playlist.m3u>                 add to the queue
  --play-next <link | playlist.m3u>           queue after the current track
  --mode <winamp | limusic>
  --raise                                     bring the app to the front
  --quit
  -h, --help    -V, --version

A link (YouTube, YouTube Music, Spotify, internet radio) is played; a .wsz skin is offered for
installing. If the app isn't running, --play, --add, --play-next, --mode, --raise, links and
skins start it; the others do nothing and exit with status 1.

Search, printed as JSON whether or not the app is running (signed out):
  --search <words>
  --type <all | songs | videos | albums | artists | playlists>
  --limit <n>
Exits with status 1 if nothing is found.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Switch {
    On,
    Off,
    Toggle,
}

/// A number, or a step from where things are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Amount {
    To(f64),
    By(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verb {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Prev,
    Seek(Amount),
    Volume(Amount),
    Shuffle(Switch),
    Repeat(RepeatMode),
    StopAfterCurrent(Switch),
    Add { link: String, next: bool },
    /// `--play <link>`.
    PlayLink(String),
    /// Winamp mode (true) or Limusic's window.
    Mode(bool),
    Raise,
    Quit,
}

impl Verb {
    /// Whether this verb is reason to start the app when it isn't running.
    fn starts_app(&self) -> bool {
        matches!(
            self,
            Verb::Play | Verb::PlayLink(_) | Verb::Add { .. } | Verb::Mode(_) | Verb::Raise
        )
    }
}

#[derive(Debug, PartialEq)]
pub enum Parsed {
    Help,
    Version,
    Search(Query),
    /// The verbs, and every other argument as it was.
    Run { verbs: Vec<Verb>, rest: Vec<String> },
}

/// Sort arguments (without the program's name) into verbs and the rest. `cwd` resolves a playlist
/// file's relative path. An unknown `--option` or a bad value is an error.
pub fn parse(args: &[String], cwd: &Path) -> Result<Parsed, String> {
    let (mut verbs, mut rest) = (Vec::new(), Vec::new());
    let (mut search, mut kind, mut limit) = (None, None, None);
    let mut args = args.iter().peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            _ => {}
        }
        // Anything else without two dashes is a link or a file, or the system's (macOS's `-psn_`).
        if !arg.starts_with("--") || UPSTREAM_FLAGS.contains(&arg.as_str()) {
            rest.push(arg.clone());
            continue;
        }
        let (name, mut given) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        // `--play` alone resumes; followed by something to play, it plays that.
        if name == "--play" {
            if given.is_none() {
                given = args.next_if(|next| playable(next)).cloned();
            }
            verbs.push(match given {
                None => Verb::Play,
                Some(v) if playable(&v) => Verb::PlayLink(link(v, cwd)),
                Some(v) => return Err(format!("--play takes a link or a playlist, not {v:?}")),
            });
            continue;
        }
        // The option's value: after `=`, or the next argument (which may start with `-`).
        let mut value = || {
            given
                .take()
                .or_else(|| args.next().cloned())
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match name {
            "--search" => {
                let words = value()?;
                if words.trim().is_empty() {
                    return Err(format!("{name} needs a value"));
                }
                search = Some(words);
                continue;
            }
            "--type" => {
                let given = value()?;
                kind = Some(Kind::parse(&given).ok_or_else(|| {
                    let kinds = "all, songs, videos, albums, artists or playlists";
                    format!("{name} takes {kinds}, not {given}")
                })?);
                continue;
            }
            "--limit" => {
                let given = value()?;
                let count = given.parse().ok().filter(|n: &usize| *n > 0);
                limit = Some(count.ok_or_else(|| format!("{name} can't take {given}"))?);
                continue;
            }
            _ => {}
        }
        let verb = match name {
            "--pause" => Verb::Pause,
            "--play-pause" => Verb::PlayPause,
            "--stop" => Verb::Stop,
            "--next" => Verb::Next,
            "--prev" => Verb::Prev,
            "--raise" => Verb::Raise,
            "--quit" => Verb::Quit,
            "--seek" => Verb::Seek(amount(name, &value()?, seconds)?),
            "--volume" => Verb::Volume(amount(name, &value()?, percent)?),
            "--shuffle" => Verb::Shuffle(switch(name, &value()?)?),
            "--stop-after-current" => Verb::StopAfterCurrent(switch(name, &value()?)?),
            "--repeat" => Verb::Repeat(match value()?.as_str() {
                "off" => RepeatMode::Off,
                "all" => RepeatMode::All,
                "one" => RepeatMode::One,
                other => return Err(format!("{name} takes off, all or one, not {other}")),
            }),
            "--mode" => Verb::Mode(match value()?.as_str() {
                "winamp" => true,
                "limusic" => false,
                other => return Err(format!("{name} takes winamp or limusic, not {other}")),
            }),
            "--add" => Verb::Add { link: link(value()?, cwd), next: false },
            "--play-next" => Verb::Add { link: link(value()?, cwd), next: true },
            _ => return Err(format!("unknown option {name}")),
        };
        if given.is_some() {
            return Err(format!("{name} takes no value"));
        }
        verbs.push(verb);
    }
    if let Some(text) = search {
        let others = rest.iter().any(|arg| !UPSTREAM_FLAGS.contains(&arg.as_str()));
        if !verbs.is_empty() || others {
            return Err("--search goes with --type and --limit only".to_owned());
        }
        let kind = kind.unwrap_or(Kind::All);
        return Ok(Parsed::Search(Query { text, kind, limit }));
    }
    if kind.is_some() || limit.is_some() {
        return Err("--type and --limit go with --search".to_owned());
    }
    Ok(Parsed::Run { verbs, rest })
}

/// Whether an argument after `--play` is something to play: a web or Spotify link (YouTube's also
/// without `https://`), or a playlist file.
fn playable(value: &str) -> bool {
    const STARTS: [&str; 9] = [
        "http://",
        "https://",
        "spotify:",
        "youtu.be/",
        "youtube.com/",
        "www.youtube.com/",
        "m.youtube.com/",
        "music.youtube.com/",
        "open.spotify.com/",
    ];
    let lower = value.to_ascii_lowercase();
    STARTS.iter().any(|start| lower.starts_with(start))
        || (!lower.starts_with('-') && is_playlist(&lower))
}

fn is_playlist(lower: &str) -> bool {
    [".m3u", ".m3u8", ".pls"].iter().any(|ext| lower.ends_with(ext))
}

fn switch(name: &str, value: &str) -> Result<Switch, String> {
    match value {
        "on" => Ok(Switch::On),
        "off" => Ok(Switch::Off),
        "toggle" => Ok(Switch::Toggle),
        other => Err(format!("{name} takes on, off or toggle, not {other}")),
    }
}

/// `+n` / `-n` is a step, anything else a place; `number` reads the digits.
fn amount(name: &str, value: &str, number: fn(&str) -> Option<f64>) -> Result<Amount, String> {
    let parsed = if let Some(up) = value.strip_prefix('+') {
        number(up).map(Amount::By)
    } else if let Some(down) = value.strip_prefix('-') {
        number(down).map(|n| Amount::By(-n))
    } else {
        number(value).map(Amount::To)
    };
    parsed.ok_or_else(|| format!("{name} can't take {value}"))
}

/// Digits, with a fraction if wanted: no signs, exponents, `inf` or `nan`.
fn plain_number(text: &str) -> Option<f64> {
    let plain = text.chars().all(|c| c.is_ascii_digit() || c == '.');
    text.parse().ok().filter(|n: &f64| plain && n.is_finite())
}

/// `90`, `1:30` or `1:02:03`, in seconds.
fn seconds(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    parts.iter().try_fold(0.0, |total, part| Some(total * 60.0 + plain_number(part)?))
}

fn percent(text: &str) -> Option<f64> {
    plain_number(text).filter(|n| *n <= 100.0)
}

/// A link as given, except a playlist file's relative path: made absolute here, where it was typed.
fn link(value: String, cwd: &Path) -> String {
    let playlist = is_playlist(&value.to_ascii_lowercase());
    if playlist && !value.contains("://") && cwd.join(&value).is_file() {
        return cwd.join(&value).to_string_lossy().into_owned();
    }
    value
}

/// Whether a launch is reason to start the app, if it isn't running: no verbs at all, a verb that
/// needs it, or something to open.
fn starts_app(verbs: &[Verb], rest: &[String]) -> bool {
    verbs.is_empty()
        || verbs.iter().any(Verb::starts_app)
        || rest.iter().any(|arg| !arg.starts_with('-'))
}

/// Verbs waiting for the app to be ready for them: those it was started with.
static STARTUP: Mutex<Vec<Verb>> = Mutex::new(Vec::new());

/// The new process, before anything else (lib.rs, not on a restart, which replays the
/// arguments). Answers `--help`, `--version` and `--search` and refuses bad options here; ends
/// quietly a launch that only steers an app that isn't running; keeps the verbs for [`startup`]
/// (or, with the app running, lets the single-instance plugin hand everything over). Returns the
/// arguments left for Limusic's link handling.
pub fn launch(args: Vec<String>) -> Vec<String> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let (verbs, mut rest) = match parse(&args, &cwd) {
        Ok(Parsed::Run { verbs, rest }) => (verbs, rest),
        Ok(Parsed::Help) => say(HELP, 0),
        Ok(Parsed::Version) => say(&version(), 0),
        Ok(Parsed::Search(query)) => match cli_search::run(&query, IDENTIFIER) {
            // Nothing found is still JSON, on standard output, with a status of its own.
            Ok((json, found)) => finish(&json, false, i32::from(found == 0)),
            Err(e) => say(&format!("ytminamp: search failed: {e}"), 1),
        },
        Err(e) => say(&format!("ytminamp: {e}\nTry ytminamp --help."), 2),
    };
    if !starts_app(&verbs, &rest)
        && std::env::var_os("LIMUSIC_MULTI").is_none()
        && running() == Some(false)
    {
        std::process::exit(1);
    }
    // A skin file opens in Winamp mode, not Limusic's link dialog.
    winamp::take_skin_args(&mut rest, &cwd);
    let mut startup = STARTUP.lock().unwrap_or_else(|e| e.into_inner());
    for verb in verbs {
        match verb {
            // Which window to start with; the launch shows it anyway.
            Verb::Mode(on) => winamp::start_as(on),
            Verb::Raise => {}
            other => startup.push(other),
        }
    }
    rest
}

/// Print and exit: to standard output when all went well, else to standard error.
fn say(text: &str, code: i32) -> ! {
    finish(text, code != 0, code)
}

fn finish(text: &str, to_stderr: bool, code: i32) -> ! {
    // A release build has no console of its own on Windows: write to the one it was run from.
    #[cfg(target_os = "windows")]
    unsafe {
        windows_api::AttachConsole(windows_api::ATTACH_PARENT_PROCESS);
    }
    use std::io::Write;
    // A closed pipe (`--help | head -1`) is no reason to panic.
    let _ = if to_stderr {
        writeln!(std::io::stderr(), "{text}")
    } else {
        writeln!(std::io::stdout(), "{text}")
    };
    std::process::exit(code)
}

fn version() -> String {
    let conf: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default();
    let build = conf["bundle"]["linux"]["rpm"]["release"].as_str().unwrap_or("?");
    format!("{} {}-ytminamp.{build}", crate::brand::NAME, env!("CARGO_PKG_VERSION"))
}

/// Whether an instance is running, asked of the single-instance plugin's lock without disturbing
/// it; `None` when that can't be told.
#[cfg(target_os = "linux")]
fn running() -> Option<bool> {
    let connection = zbus::blocking::Connection::session().ok()?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &(format!("{IDENTIFIER}.SingleInstance"),),
        )
        .ok()?;
    reply.body().deserialize().ok()
}

#[cfg(target_os = "windows")]
mod windows_api {
    pub const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    #[link(name = "kernel32")]
    extern "system" {
        pub fn AttachConsole(process: u32) -> i32;
        pub fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> *mut core::ffi::c_void;
        pub fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }
}

#[cfg(target_os = "windows")]
fn running() -> Option<bool> {
    let name: Vec<u16> = format!("{IDENTIFIER}-sim").encode_utf16().chain([0]).collect();
    // SAFETY: a nul-terminated name that outlives the call; the handle is closed at once.
    unsafe {
        let mutex = windows_api::OpenMutexW(windows_api::SYNCHRONIZE, 0, name.as_ptr());
        if mutex.is_null() {
            return Some(false);
        }
        windows_api::CloseHandle(mutex);
    }
    Some(true)
}

/// Connecting reaches the running app as a launch with no arguments at all, which
/// [`second_launch`] ignores.
#[cfg(target_os = "macos")]
fn running() -> Option<bool> {
    let socket = format!("/tmp/{}_si.sock", IDENTIFIER.replace(['.', '-'], "_"));
    Some(std::os::unix::net::UnixStream::connect(socket).is_ok())
}

/// The single-instance callback, in the running app. True when the launch carried verbs, which are
/// carried out without bringing any window forward (`--raise` aside), then any skin or link.
pub fn second_launch(app: &AppHandle, args: &[String], cwd: &str) -> bool {
    // [`running`]'s probe on macOS: no program name even.
    if args.len() == 1 && args[0].is_empty() {
        return true;
    }
    let cwd = Path::new(cwd);
    let (verbs, mut rest) = match parse(args.get(1..).unwrap_or_default(), cwd) {
        Ok(Parsed::Run { verbs, rest }) if !verbs.is_empty() => (verbs, rest),
        Ok(_) => return false,
        // The new process refuses these itself; one of another version might not.
        Err(e) => {
            tracing::warn!("command line from a second launch: {e}");
            return true;
        }
    };
    let skin = winamp::take_skin_args(&mut rest, cwd);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        run(&app, verbs).await;
        if skin {
            winamp::show_opened_skin(&app);
        } else if rest.iter().any(|arg| !arg.starts_with('-')) {
            winamp::open_links(&app, &rest);
        }
    });
    true
}

/// The verbs the app was started with, once the saved queue is back (lib.rs).
pub async fn startup(app: &AppHandle) {
    let verbs = std::mem::take(&mut *STARTUP.lock().unwrap_or_else(|e| e.into_inner()));
    run(app, verbs).await;
}

async fn run(app: &AppHandle, verbs: Vec<Verb>) {
    let Some(state) = app.try_state::<Arc<AppState>>().map(|s| s.inner().clone()) else {
        // Still starting: [`startup`] will take them.
        STARTUP.lock().unwrap_or_else(|e| e.into_inner()).extend(verbs);
        return;
    };
    for verb in verbs {
        apply(app, &state, verb).await;
    }
}

async fn apply(app: &AppHandle, state: &Arc<AppState>, verb: Verb) {
    let winamp_open = app.get_webview_window(winamp::LABEL).is_some();
    match verb {
        // Nothing loaded (stopped, or restored at launch): `resume_or_toggle` loads the track.
        Verb::Play if state.player.is_idle() => state.resume_or_toggle().await,
        Verb::Play => {
            if !state.lt.is_guest().await {
                let _ = state.player.play();
            }
        }
        Verb::Pause => {
            if !state.player.is_idle() && !state.lt.is_guest().await {
                let _ = state.player.pause();
            }
        }
        Verb::PlayPause => state.resume_or_toggle().await,
        // Winamp's Stop in Winamp mode; Limusic has none, so its window pauses, as for MPRIS.
        Verb::Stop => {
            if state.lt.is_guest().await {
                return;
            }
            if !winamp_open {
                let _ = state.player.pause();
            } else if state.player.stop().is_ok() {
                let _ = app.emit(STOPPED_EVENT, true);
            }
        }
        Verb::Next => state.next_in_queue().await,
        Verb::Prev => state.prev_in_queue().await,
        Verb::Seek(amount) => {
            let to = match amount {
                Amount::To(seconds) => seconds,
                Amount::By(step) => state.current_position() + step,
            };
            if let Err(e) = state.user_seek(to.max(0.0)).await {
                tracing::warn!("--seek: {e}");
            }
        }
        Verb::Volume(amount) => crate::hotkeys::change_volume(state, app, |now| match amount {
            Amount::To(level) => level.round() as i64,
            Amount::By(step) => now + step.round() as i64,
        }),
        Verb::Shuffle(want) => {
            let on = state.queue_snapshot().await["shuffle"] == true;
            if want == Switch::Toggle || (want == Switch::On) != on {
                state.toggle_shuffle().await;
            }
        }
        Verb::Repeat(mode) => state.set_repeat(mode).await,
        // The Winamp window watches for the stop and clears it (skinApi.js), so it's asked to
        // toggle, as a floating panel asks it.
        Verb::StopAfterCurrent(want) => {
            if !winamp_open {
                tracing::warn!("--stop-after-current needs Winamp mode open");
            } else if want == Switch::Toggle || (want == Switch::On) != winamp::stop_after_current_set() {
                let _ = app.emit_to(winamp::LABEL, "winamp-key", "stopAfter");
            }
        }
        Verb::Add { link, next } => send_link(app, QueuedLink { link, next, play: false }),
        Verb::PlayLink(link) => send_link(app, QueuedLink { link, next: false, play: true }),
        Verb::Mode(true) => winamp::show_mode(app),
        Verb::Mode(false) => winamp::switch_to_limusic(app),
        Verb::Raise => crate::tray::show_main(app),
        Verb::Quit => app.exit(0),
    }
}

fn send_link(app: &AppHandle, link: QueuedLink) {
    QUEUED.lock().unwrap_or_else(|e| e.into_inner()).push(link);
    let _ = app.emit(QUEUE_EVENT, ());
}

/// A link to play or to add to the queue: reading links is the UI's.
#[derive(Debug, Clone, Serialize)]
pub struct QueuedLink {
    link: String,
    /// Right after the current track, instead of at the end.
    next: bool,
    /// Play it now instead, in place of the queue.
    play: bool,
}

static QUEUED: Mutex<Vec<QueuedLink>> = Mutex::new(Vec::new());

/// Take the links waiting to be queued. One window gets them, once: the Winamp window when it's
/// open, so its title shows how it went, otherwise Limusic's.
#[tauri::command]
pub fn ytminamp_queued_links(window: WebviewWindow) -> Vec<QueuedLink> {
    let takes = if window.app_handle().get_webview_window(winamp::LABEL).is_some() {
        winamp::LABEL
    } else {
        "main"
    };
    if window.label() != takes {
        return Vec::new();
    }
    std::mem::take(&mut *QUEUED.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn parsed(list: &[&str]) -> (Vec<Verb>, Vec<String>) {
        match parse(&args(list), Path::new("/nowhere")) {
            Ok(Parsed::Run { verbs, rest }) => (verbs, rest),
            other => panic!("{list:?}: {other:?}"),
        }
    }

    #[test]
    fn verbs_and_values_are_taken_in_order_and_the_rest_left() {
        let (verbs, rest) = parsed(&[
            "--autostart", "--volume", "-5", "--seek=1:30", "https://youtu.be/x", "--shuffle", "on",
            "--play-next", "https://youtu.be/y", "-psn_0_1", "a.wsz", "--next",
        ]);
        assert_eq!(
            verbs,
            [
                Verb::Volume(Amount::By(-5.0)),
                Verb::Seek(Amount::To(90.0)),
                Verb::Shuffle(Switch::On),
                Verb::Add { link: "https://youtu.be/y".into(), next: true },
                Verb::Next,
            ]
        );
        assert_eq!(rest, args(&["--autostart", "https://youtu.be/x", "-psn_0_1", "a.wsz"]));
    }

    #[test]
    fn amounts() {
        let seek = |v| parsed(&["--seek", v]).0;
        assert_eq!(seek("+10"), [Verb::Seek(Amount::By(10.0))]);
        assert_eq!(seek("1:02:03"), [Verb::Seek(Amount::To(3723.0))]);
        assert_eq!(parsed(&["--volume=100"]).0, [Verb::Volume(Amount::To(100.0))]);
    }

    #[test]
    fn play_takes_a_link_when_one_follows() {
        let played = |link: &str| Verb::PlayLink(link.to_owned());
        assert_eq!(
            parsed(&["--play", "https://youtu.be/x", "--play=music.youtube.com/browse/MPREb"]).0,
            [played("https://youtu.be/x"), played("music.youtube.com/browse/MPREb")]
        );
        assert_eq!(parsed(&["--play", "spotify:track:1"]).0, [played("spotify:track:1")]);
        assert_eq!(parsed(&["--play", "list.m3u"]).0, [played("list.m3u")]);
        // Alone, before another option, or before something else it resumes.
        assert_eq!(parsed(&["--play"]).0, [Verb::Play]);
        assert_eq!(parsed(&["--play", "--next"]).0, [Verb::Play, Verb::Next]);
        let (verbs, rest) = parsed(&["--play", "a.wsz"]);
        assert_eq!((verbs, rest), (vec![Verb::Play], args(&["a.wsz"])));
        assert!(starts_app(&[played("https://youtu.be/x")], &[]));
    }

    #[test]
    fn a_search_stands_alone() {
        let search = |list: &[&str]| parse(&args(list), Path::new("/"));
        let query = |kind, limit| Ok(Parsed::Search(Query { text: "heejin".into(), kind, limit }));
        assert_eq!(search(&["--search", "heejin"]), query(Kind::All, None));
        assert_eq!(
            search(&["--limit=3", "--search=heejin", "--type", "songs"]),
            query(Kind::Songs, Some(3))
        );
        for bad in [
            &["--search"][..], &["--search", " "], &["--search", "x", "--next"],
            &["--search", "x", "--play"], &["--search", "x", "a.wsz"], &["--type", "songs"],
            &["--limit", "3"], &["--search", "x", "--type", "song"],
            &["--search", "x", "--limit", "0"],
        ] {
            assert!(search(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn mistakes_are_refused() {
        for bad in [
            &["--nxt"][..], &["--seek"], &["--seek", "soon"], &["--seek", "nan"], &["--seek", "1:2:3:4"],
            &["--volume", "101"], &["--volume", "1e1"], &["--shuffle", "--next"], &["--repeat", "two"],
            &["--next=2"], &["--mode", "mini"], &["--add="], &["--play="], &["--play=song"],
        ] {
            assert!(parse(&args(bad), Path::new("/")).is_err(), "{bad:?}");
        }
        assert_eq!(parse(&args(&["--next", "--help"]), Path::new("/")), Ok(Parsed::Help));
        assert_eq!(parse(&args(&["-V"]), Path::new("/")), Ok(Parsed::Version));
    }

    #[test]
    fn a_playlist_file_is_resolved_where_it_was_typed() {
        let dir = std::env::temp_dir().join(format!("ytminamp-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.m3u"), "").unwrap();
        assert_eq!(link("a.m3u".into(), &dir), dir.join("a.m3u").to_string_lossy());
        assert_eq!(link("missing.m3u".into(), &dir), "missing.m3u");
        assert_eq!(link("http://x/a.m3u".into(), &dir), "http://x/a.m3u");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_some_launches_start_the_app() {
        let starts = |list: &[&str]| {
            let (verbs, rest) = parsed(list);
            starts_app(&verbs, &rest)
        };
        for yes in [&[][..], &["--autostart"], &["--play"], &["--raise"], &["--add", "x"], &["--mode", "winamp"], &["--volume", "3", "--play"], &["--next", "a.wsz"]] {
            assert!(starts(yes), "{yes:?}");
        }
        for no in [&["--pause"][..], &["--next"], &["--stop"], &["--quit"], &["--prev"], &["--play-pause"], &["--seek", "3"], &["--volume", "3"], &["--shuffle", "on"], &["--repeat", "off"], &["--stop-after-current", "on"], &["--autostart", "--pause"]] {
            assert!(!starts(no), "{no:?}");
        }
    }

    #[test]
    fn the_identifier_is_tauri_confs() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], IDENTIFIER);
        assert!(version().contains("-ytminamp."));
    }
}
