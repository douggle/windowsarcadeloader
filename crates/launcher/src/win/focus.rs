//! The game's window to the front: `_NET_ACTIVE_WINDOW` on X11 (`focus.rs`), where a frontend
//! (Batocera's EmulationStation) keeps the focus. A game started on Windows creates its own
//! window as the active one: nothing to bring to the front.

pub struct Focus;

impl Focus {
    /// None: no focus to follow.
    pub fn new(_group: u32) -> Option<Focus> {
        None
    }

    pub fn poll(&mut self) {}
}
