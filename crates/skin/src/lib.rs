//! Classic Winamp 2.x `.wsz` skin parser.
//!
//! Pure Rust, no Tauri/UI dependency — mirrors how `innertube`/`player` (the limusic crates
//! this project reuses) stay decoupled from any particular runtime, so this crate is
//! unit-testable on its own and a future second skin format (modern Winamp, WMP) can sit
//! alongside it without the two being forced into a shared trait today. There is exactly one
//! format implemented here; no `trait Skin`/`trait SkinRenderer` abstraction has been added,
//! since a trait with a single implementation is speculative generality — add one once a
//! second format's actual shape is known.

mod archive;
mod bmp;
mod check;
mod error;
mod genex;
mod pledit;
mod region;
mod viscolor;

use std::collections::HashMap;

pub use bmp::Image as Sprite;
pub use check::check;
pub use error::Error;
pub use genex::{colors as genex_colors, Genex};
pub use pledit::Pledit;
pub use region::Region;

use archive::SkinArchive;

/// Pixels decoded across a whole skin before the rest of its bitmaps are skipped: 64 MiB of RGBA.
/// A real skin's sprites come to well under a megapixel; a hostile one could otherwise ship
/// hundreds of tiny files each claiming `bmp::MAX_SIDE` squared.
const MAX_PIXELS: usize = 16 << 20;
/// Bitmaps decoded per skin at most. A classic skin has 15 or so (main.bmp leads the list);
/// a hostile one could otherwise ship thousands, each costing a decode however small its output.
const MAX_BMPS: usize = 64;

/// A fully parsed classic skin: every `*.bmp` found in the archive, decoded, keyed by its
/// lowercase filename without extension (`"main"`, `"cbuttons"`, `"eqmain"`, ...); the window
/// shape from `region.txt` (`None` if the skin doesn't have one — callers fall back to a plain
/// rectangle); the visualization palette; and the playlist editor's colors/font.
#[derive(Debug, Clone)]
pub struct Skin {
    pub sprites: HashMap<String, Sprite>,
    pub region: Option<Region>,
    pub viscolor: Vec<(u8, u8, u8)>,
    pub pledit: Pledit,
}

impl Skin {
    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        self.sprites.get(name)
    }
}

/// Parse a `.wsz` file's raw bytes into a [`Skin`]. Takes bytes, not a path — the seam that
/// lets a future skin source (a different archive format, a directory instead of a zip) hand
/// this crate input differently without touching anything else.
pub fn load(bytes: &[u8]) -> Result<Skin, Error> {
    let mut archive = SkinArchive::open(bytes)?;

    let mut bmp_names: Vec<String> =
        archive.basenames().filter(|name| name.ends_with(".bmp")).map(str::to_owned).collect();
    // main.bmp first, so the budget below never skips it.
    bmp_names.sort_by_key(|name| name != "main.bmp");
    bmp_names.truncate(MAX_BMPS);

    let mut sprites = HashMap::new();
    let mut pixels = 0usize;
    for name in bmp_names {
        if pixels >= MAX_PIXELS {
            break;
        }
        let Some(data) = archive.read(&name) else { continue };
        match bmp::decode(&name, &data) {
            Ok(image) => {
                pixels += image.width as usize * image.height as usize;
                let key = name.trim_end_matches(".bmp").to_owned();
                sprites.insert(key, image);
            }
            // `main.bmp` is the one sprite every classic skin needs (it sizes the window) —
            // propagate a decode failure on it. Every other sprite is optional per the original
            // Winamp spec ("WinAmp supplies the behavior for anything you don't include"), so a
            // corrupt extra bitmap (e.g. a skin-specific bonus graphic this app never reads)
            // doesn't take down the whole skin.
            Err(e) if name == "main.bmp" => return Err(e),
            Err(_) => continue,
        }
    }

    if !sprites.contains_key("main") {
        return Err(Error::MissingMainBmp);
    }

    // An absurdly big settings file is left out: its parse would be work, and data for the UI,
    // out of all proportion.
    let mut text = |name| {
        let bytes = archive.read(name).filter(|b| b.len() as u64 <= archive::MAX_TEXT)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let region = text("region.txt").map(|t| region::parse(&t));
    let viscolor = text("viscolor.txt").map(|t| viscolor::parse(&t)).unwrap_or_default();
    let pledit = text("pledit.txt").map(|t| pledit::parse(&t)).unwrap_or_default();

    Ok(Skin { sprites, region, viscolor, pledit })
}
