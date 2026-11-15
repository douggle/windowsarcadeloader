//! Force feedback: evdev effects on a wheel's node (`ffb.rs`). Windows drives force feedback
//! through DirectInput, which the launcher does not have yet: the payloads' outputs reach
//! gamepads as SDL rumble only (`input.rs`), not wheels.

use crate::config::FfbConfig;

pub struct Wheel;

impl Wheel {
    /// None: no wheel to play effects on.
    pub fn open(_path: &str, cfg: &FfbConfig) -> Option<Wheel> {
        if cfg.enabled {
            eprintln!("input: wheel force feedback needs evdev (Linux): gamepads rumble only");
        }
        None
    }

    pub fn set(&mut self, _id: u16, _value: i32) {}
}
