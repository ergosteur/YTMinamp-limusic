//! The stricter look at a skin file before it's installed. [`load`](crate::load) is forgiving, as
//! Winamp is, so that an old skin with a broken extra still draws; a file about to be copied into
//! the skins folder has to be whole and hold nothing a skin has no use for. Not a virus scan.

use crate::archive::SkinArchive;
use crate::error::Error;

/// The sheets Winamp mode draws from: one of these present but unreadable is worth saying.
const SHEETS: [&str; 20] = [
    "main", "titlebar", "cbuttons", "numbers", "nums_ex", "playpaus", "monoster", "posbar", "volume",
    "balance", "shufrep", "text", "pledit", "eqmain", "eq_ex", "gen", "genex", "avs", "mb", "video",
];
/// Winamp's main window, which `main.bmp` has to cover.
const MAIN_SIZE: (u32, u32) = (275, 116);

/// Check a `.wsz`'s bytes: every file in it unpacks intact and within the size limits, none is a
/// program or script, and it parses with a `main.bmp` of a main window's size. Returns the sheets
/// it has that can't be drawn (left out when it's used).
pub fn check(bytes: &[u8]) -> Result<Vec<String>, Error> {
    SkinArchive::open(bytes)?.verify()?;
    let skin = crate::load(bytes)?;
    let main = skin.sprite("main").ok_or(Error::MissingMainBmp)?;
    if main.width < MAIN_SIZE.0 || main.height < MAIN_SIZE.1 {
        return Err(Error::SmallMainBmp { width: main.width, height: main.height });
    }
    let archive = SkinArchive::open(bytes)?;
    Ok(SHEETS
        .iter()
        .filter(|sheet| skin.sprite(sheet).is_none())
        .map(|sheet| format!("{sheet}.bmp"))
        .filter(|file| archive.basenames().any(|name| name == file))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A black 24-bit BMP.
    fn bmp(width: u32, height: u32) -> Vec<u8> {
        let row = (width as usize * 3).div_ceil(4) * 4;
        let mut f = vec![0u8; 54 + row * height as usize];
        f[..2].copy_from_slice(b"BM");
        f[10..14].copy_from_slice(&54u32.to_le_bytes());
        f[14..18].copy_from_slice(&40u32.to_le_bytes());
        f[18..22].copy_from_slice(&width.to_le_bytes());
        f[22..26].copy_from_slice(&height.to_le_bytes());
        f[28..30].copy_from_slice(&24u16.to_le_bytes());
        f
    }

    /// A stored (uncompressed) zip, so a test can damage an entry's bytes.
    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn a_whole_skin_passes_and_names_what_cant_be_drawn() {
        let main = bmp(275, 116);
        let skin = zip(&[("Skin/main.bmp", &main), ("Skin/readme.txt", b"hi"), ("Skin/eqmain.bmp", b"junk")]);
        assert_eq!(check(&skin).unwrap(), ["eqmain.bmp"]);
    }

    #[test]
    fn programs_are_refused_by_name_or_content() {
        let main = bmp(275, 116);
        for (name, bytes) in [("setup.EXE", &b"x"[..]), ("run.bat. ", b"x"), ("a/x.vbs", b"x"), ("cursor.cur", b"MZ\x90\0"), ("notes.txt", b"\x7fELF")] {
            let err = check(&zip(&[("main.bmp", &main), (name, bytes)])).unwrap_err();
            assert!(matches!(err, Error::Program { .. }), "{name}: {err}");
        }
    }

    #[test]
    fn damage_anywhere_is_refused() {
        let main = bmp(275, 116);
        let mut skin = zip(&[("main.bmp", &main), ("readme.txt", b"unharmed words")]);
        assert!(check(&skin).is_ok());
        let at = skin.windows(8).position(|w| w == b"unharmed").unwrap();
        skin[at] ^= 1;
        assert!(matches!(check(&skin).unwrap_err(), Error::CorruptEntry { .. }));
        assert!(check(&skin[..skin.len() / 2]).is_err());
        assert!(check(b"not a zip").is_err());
    }

    #[test]
    fn a_main_window_is_needed() {
        assert!(matches!(check(&zip(&[("a.txt", b"x")])).unwrap_err(), Error::MissingMainBmp));
        let small = bmp(10, 10);
        assert!(matches!(check(&zip(&[("main.bmp", &small)])).unwrap_err(), Error::SmallMainBmp { .. }));
    }

    #[test]
    fn oversized_files_are_refused() {
        let main = bmp(275, 116);
        let text = vec![b' '; (crate::archive::MAX_TEXT + 1) as usize];
        let err = check(&zip(&[("main.bmp", &main), ("region.txt", &text)])).unwrap_err();
        assert!(matches!(err, Error::OversizedEntry { .. }), "{err}");
    }
}
