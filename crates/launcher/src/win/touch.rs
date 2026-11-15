//! Multi-touch surfaces: the kernel's multi-touch protocol read with evdev (`touch.rs`). The
//! Windows side of the reader does not exist yet: games reading a touch panel get no touches.

/// The fingers down on the touch surface.
#[derive(Clone, Default)]
pub struct Touches;

impl Touches {
    pub fn get(&self) -> Vec<(u16, u16)> {
        Vec::new()
    }
}

pub fn start() -> Touches {
    eprintln!("input: touch surfaces are read on Linux only (evdev): no touch points");
    Touches
}
