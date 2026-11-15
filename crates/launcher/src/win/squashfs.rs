//! SquashFS dumps: an image mounted with squashfuse and an overlay (`squashfs.rs`), on Linux
//! only. A Windows build reads a game's dump folder; an image is reported as unsupported (the
//! frontend still lists it, its game id unread).

use std::path::Path;

use anyhow::{Result, bail};

pub const EXT: &str = "squashfs";

pub fn is_image(path: &Path) -> bool {
    path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// A `<gameid>.windowsloader` file of an image: the game id and its executable path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DumpFile {
    pub id: String,
    pub exe: String,
}

/// The `.windowsloader` files at the root of an image: SquashFS images are read on Linux only.
pub fn dump_files(image: &Path) -> Result<Vec<DumpFile>> {
    bail!("{}: SquashFS images are read on Linux only: extract the dump", image.display())
}

/// The image's only game id.
pub fn game_id(image: &Path) -> Result<String> {
    bail!("{}: SquashFS images are read on Linux only: extract the dump", image.display())
}

/// An image mounted with its overlay.
pub struct Mount;

impl Mount {
    pub fn new(image: &Path, _saves: &Path) -> Result<Mount> {
        bail!("{}: SquashFS images are mounted on Linux only: extract the dump", image.display())
    }

    pub fn dir(&self) -> std::path::PathBuf {
        std::path::PathBuf::new()
    }
}
