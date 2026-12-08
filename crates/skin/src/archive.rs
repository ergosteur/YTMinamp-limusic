use std::collections::HashMap;
use std::io::{Cursor, Read};

use crate::error::Error;

/// The most one file in a skin is read to: a 2048×2048 32-bit BMP (`bmp::MAX_SIDE`) is 16 MiB,
/// classic sprites are a few KiB. Bounds a zip bomb, and a declared size that lies.
const MAX_ENTRY: u64 = 17 << 20;
/// The most read out of one skin altogether: a classic skin is well under a megabyte unpacked.
/// Bounds the work a skin of many entries at the per-entry limit can cause.
const MAX_TOTAL: u64 = 64 << 20;
/// The most a settings file (`region.txt` and the like) is read to: real ones are a few KiB.
pub const MAX_TEXT: u64 = 256 << 10;
/// The most files an installed skin may hold: a classic one has a few dozen.
const MAX_ENTRIES: usize = 1000;
/// What a Winamp 2 skin has no use for: programs, scripts, shortcuts and Winamp 3's compiled MAKI.
const PROGRAMS: [&str; 24] = [
    "exe", "dll", "scr", "com", "pif", "bat", "cmd", "msi", "vbs", "vbe", "js", "jse", "wsf", "hta",
    "ps1", "jar", "sh", "lnk", "reg", "maki", "so", "dylib", "desktop", "appimage",
];

/// A `.wsz` is just a zip file. Real-world skins disagree on layout: some put every file at
/// the zip root, others nest everything under a folder named after the skin (e.g. `Excel and
/// Menchi/main.bmp`). Lookup is therefore always by basename, case-insensitive, regardless of
/// nesting depth — never by a path assumed to start at the root.
pub struct SkinArchive {
    archive: zip::ZipArchive<Cursor<Vec<u8>>>,
    /// lowercase basename -> index into `archive`. First match wins if a name somehow repeats
    /// under multiple directories (not expected for a single skin).
    index_by_basename: HashMap<String, usize>,
    /// Bytes read so far, against `MAX_TOTAL`.
    read_total: u64,
}

impl SkinArchive {
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec()))?;
        // Entries sharing one stretch of compressed data would let a small file name many big
        // ones: no real zip does that.
        if archive.has_overlapping_files()? {
            return Err(Error::OverlappingEntries);
        }
        let mut index_by_basename = HashMap::new();
        for i in 0..archive.len() {
            // Raw: only the name is needed, and an entry this crate can't decompress (encrypted,
            // or an unusual method) is just one file the skin can't use, not a broken skin.
            let file = archive.by_index_raw(i)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().to_owned();
            drop(file);
            if let Some(base) = name.rsplit(['/', '\\']).next() {
                index_by_basename.entry(base.to_lowercase()).or_insert(i);
            }
        }
        Ok(SkinArchive { archive, index_by_basename, read_total: 0 })
    }

    /// Read a file's bytes by basename (e.g. `"main.bmp"`, `"region.txt"`), case-insensitive.
    /// `None` if the skin doesn't include that file — most of these files are optional in the
    /// original Winamp spec, so a missing one is not an error, just a gap the caller decides
    /// how to fill.
    pub fn read(&mut self, filename: &str) -> Option<Vec<u8>> {
        let idx = *self.index_by_basename.get(&filename.to_lowercase())?;
        let file = self.archive.by_index(idx).ok()?;
        let left = MAX_TOTAL.saturating_sub(self.read_total);
        if file.size() > MAX_ENTRY || file.size() > left {
            return None;
        }
        let limit = MAX_ENTRY.min(left);
        let mut buf = Vec::with_capacity(file.size() as usize);
        file.take(limit + 1).read_to_end(&mut buf).ok()?;
        self.read_total += buf.len() as u64;
        (buf.len() as u64 <= limit).then_some(buf)
    }

    /// Read every file through, for [`check`](crate::check): each has to unpack, with its
    /// checksum right, within the limits, and not be a program.
    pub fn verify(&mut self) -> Result<(), Error> {
        if self.archive.len() > MAX_ENTRIES {
            return Err(Error::TooManyEntries);
        }
        let mut total = 0u64;
        for i in 0..self.archive.len() {
            // For the messages: printable, and short.
            let name: String = self.archive.by_index_raw(i)?.name().chars().filter(|c| !c.is_control()).take(80).collect();
            let corrupt = |reason: String| Error::CorruptEntry { name: name.clone(), reason };
            let file = self.archive.by_index(i).map_err(|e| corrupt(e.to_string()))?;
            if file.is_dir() {
                continue;
            }
            // Windows drops trailing dots and spaces, so "a.exe." is a program too.
            let base = name.rsplit(['/', '\\']).next().unwrap_or(&name).trim_end_matches(['.', ' ']).to_lowercase();
            let extension = base.rsplit_once('.').map_or("", |(_, extension)| extension);
            if PROGRAMS.contains(&extension) {
                return Err(Error::Program { name });
            }
            let text = matches!(base.as_str(), "region.txt" | "viscolor.txt" | "pledit.txt");
            let limit = if text { MAX_TEXT } else { MAX_ENTRY }.min(MAX_TOTAL - total);
            let mut bytes = Vec::new();
            file.take(limit + 1).read_to_end(&mut bytes).map_err(|e| corrupt(e.to_string()))?;
            if bytes.len() as u64 > limit {
                return Err(Error::OversizedEntry { name });
            }
            if bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF") {
                return Err(Error::Program { name });
            }
            total += bytes.len() as u64;
        }
        Ok(())
    }

    /// Every basename present (lowercase), so callers can discover e.g. all `*.bmp` files
    /// without hardcoding a fixed list of sprite sheet names.
    pub fn basenames(&self) -> impl Iterator<Item = &str> {
        self.index_by_basename.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip of `(name, bytes)` entries, deflated.
    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn an_entry_past_the_limit_is_not_read() {
        // 18 MiB of zeros deflates to a few KiB: a small bomb.
        let bomb = vec![0u8; 18 << 20];
        let bytes = zip(&[("Skin/main.bmp", b"BM"), ("Skin/eqmain.bmp", &bomb)]);
        assert!(bytes.len() < 1 << 20);
        let mut archive = SkinArchive::open(&bytes).unwrap();
        assert_eq!(archive.read("MAIN.BMP").as_deref(), Some(&b"BM"[..]));
        assert_eq!(archive.read("eqmain.bmp"), None);
    }
}
