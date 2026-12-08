#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a valid zip archive: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("io error reading skin archive: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a usable skin archive: entries share their data")]
    OverlappingEntries,
    #[error("{name} is damaged or can't be unpacked ({reason})")]
    CorruptEntry { name: String, reason: String },
    #[error("{name} is a program or script, which no skin needs")]
    Program { name: String },
    #[error("{name} is far too big for a skin file")]
    OversizedEntry { name: String },
    #[error("it holds too many files to be a skin")]
    TooManyEntries,
    #[error("main.bmp is {width}×{height}, smaller than Winamp's main window")]
    SmallMainBmp { width: u32, height: u32 },
    #[error("main.bmp is missing — every classic skin needs a main window background")]
    MissingMainBmp,
    #[error("{name}: not a BMP file (missing 'BM' magic)")]
    NotABmp { name: String },
    #[error("{name}: unsupported BMP variant (bpp={bpp}, compression={compression})")]
    UnsupportedBmp { name: String, bpp: u16, compression: u32 },
    #[error("{name}: {width}×{height} is no size for a skin bitmap")]
    BmpSize { name: String, width: u32, height: u32 },
    #[error("{name}: truncated or corrupt BMP data")]
    TruncatedBmp { name: String },
}
