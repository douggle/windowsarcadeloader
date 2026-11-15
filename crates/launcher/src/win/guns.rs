//! Lightguns and mice: evdev on Linux (`guns.rs`). Windows has no evdev: aiming with a mouse or
//! a gun needs the Windows side of the reader, which the launcher does not have yet. Games
//! reading a gun get the input script or the keyboard mapping instead.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::mapping::RawKey;

/// A device update: (pointer index, input, value).
pub type PointerEvent = (usize, RawKey, i32);

pub struct Pointer {
    pub path: PathBuf,
    pub name: String,
    pub is_gun: bool,
    pub player: usize,
}

/// No udev on Windows.
pub fn udev_property(_path: &Path, _key: &str) -> Option<String> {
    None
}

pub fn start(_use_mice: bool, _max_mice: usize, _mouse_screen: [u32; 2], _wrap: bool, _tx: Sender<PointerEvent>) -> Vec<Pointer> {
    eprintln!("input: lightguns and mice are read on Linux only (evdev): no pointer device");
    Vec::new()
}
