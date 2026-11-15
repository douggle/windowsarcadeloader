//! `WAL_D3D11_MAX_FPS=<n>`: `Present` waits so that frames come at most `n` per second, the
//! Direct3D 11 counterpart of `WAL_D3D9_MAX_FPS` (`screenshot.rs`). `n` may be fractional: an
//! arcade display's 59.94 (`WAL_D3D11_MAX_FPS=59.94`), not only a whole number of frames.
//!
//! A game whose speed follows its frame rate runs as fast as the display presents: Initial D
//! ARCADE STAGE Zero Ver.2 on a 144 Hz panel ran 2.4x too fast. DXVK's own limiters
//! (`DXVK_FRAME_RATE`, `dxgi.maxFrameRate`) had no effect on it, as on Elevator Action's
//! Direct3D 9 presents, so the frames are paced here instead.
//!
//! Registered as a `border_d3d11` presentation callback: it runs before each frame is presented,
//! in the game's own thread.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::log;

/// The length of a frame, nanoseconds (0: no limit).
static FRAME: AtomicU64 = AtomicU64::new(0);
/// When the next frame is due.
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

/// Paces the game's `Present` at `WAL_D3D11_MAX_FPS` frames per second (nothing is installed
/// without it).
pub fn init() {
    let Some(fps) = std::env::var("WAL_D3D11_MAX_FPS")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|fps| fps.is_finite() && (0.1..=1000.0).contains(fps))
    else {
        return;
    };
    FRAME.store((1e9 / fps).round().max(1.0) as u64, Ordering::Relaxed);
    crate::border_d3d11::register(pace);
    if std::env::var("WAL_D3D11_TRACE").is_ok_and(|v| v.trim() == "1") {
        TRACE.store(1, Ordering::Relaxed);
    }
    log!("d3d11: frames paced at {fps} per second");
}

/// `WAL_D3D11_TRACE=1`: the frames presented per second in the log (whether the game's presents
/// are the ones paced, and how many a frame of its own presents).
static TRACE: AtomicU64 = AtomicU64::new(0);

/// The trace's second count, and the frames in it.
static TRACED: Mutex<Option<(Instant, u32)>> = Mutex::new(None);

/// Sleeps until the frame is due: the game's next frame waits for the rest of the frame's time.
fn pace(_swap: *mut c_void) {
    let frame = FRAME.load(Ordering::Relaxed);
    if frame == 0 {
        return;
    }
    let mut next = NEXT.lock().unwrap();
    let now = Instant::now();
    // behind the schedule (a stall, the frame's work longer than the frame): no wait, the
    // schedule restarts from now
    let due = next.map_or(now, |due| due.max(now));
    if due > now {
        std::thread::sleep(due - now);
    }
    *next = Some(due + Duration::from_nanos(frame));
    if TRACE.load(Ordering::Relaxed) != 0 {
        let mut traced = TRACED.lock().unwrap();
        let (since, frames) = traced.get_or_insert_with(|| (Instant::now(), 0));
        *frames += 1;
        if since.elapsed() >= Duration::from_secs(1) {
            let fps = f64::from(*frames) / since.elapsed().as_secs_f64();
            log!("d3d11: {fps:.1} frames per second presented");
            *traced = Some((Instant::now(), 0));
        }
    }
}
