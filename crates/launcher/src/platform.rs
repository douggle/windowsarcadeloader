//! What the launcher asks of the operating system: the run directory's links to the game's
//! files, keyboard key codes, process groups and limits, the screen's size.
//!
//! The Linux build reads evdev key names (`KEY_UP`) from `/dev/input` and X11; the Windows
//! build takes the same names from SDL3's scancodes (the keyboard of the game window) and Win32.
//! The key codes are the launcher's own on each: profiles keep naming keys as evdev does.

#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use anyhow::Result;

/// The run directory's link to a file of the game: an existing entry is replaced.
#[cfg(unix)]
pub fn link_file(src: &Path, dst: &Path) -> Result<()> {
    remove(dst)?;
    std::os::unix::fs::symlink(src, dst).map_err(|e| anyhow::anyhow!("linking {}: {e}", dst.display()))
}

/// The run directory's link to a folder of the game: a junction on Windows (no administrator
/// right needed), else a folder symlink.
#[cfg(unix)]
pub fn link_dir(src: &Path, dst: &Path) -> Result<()> {
    link_file(src, dst)
}

/// Whether an entry of the run directory is one of the launcher's links (its contents belong to
/// the game): symlinks on Linux, hard links, junctions and symlinks on Windows.
#[cfg(unix)]
pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

#[cfg(unix)]
pub fn remove(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
            fs::remove_dir_all(path).map_err(|e| anyhow::anyhow!("removing {}: {e}", path.display()))
        }
        Ok(_) => fs::remove_file(path).map_err(|e| anyhow::anyhow!("removing {}: {e}", path.display())),
        Err(_) => Ok(()),
    }
}

#[cfg(unix)]
pub fn raise_open_files_limit() {
    let wanted: libc::rlim_t = std::fs::read_to_string("/proc/sys/fs/nr_open")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(1_048_576);
    let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 || lim.rlim_cur >= wanted {
        return;
    }
    let before = lim.rlim_cur;
    if lim.rlim_max < wanted {
        let raised = libc::rlimit { rlim_cur: wanted, rlim_max: wanted };
        // root only (CAP_SYS_RESOURCE)
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raised) } == 0 {
            eprintln!("launcher: open files limit {before} -> {wanted}");
            return;
        }
    }
    lim.rlim_cur = lim.rlim_max;
    if lim.rlim_cur > before && unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &lim) } == 0 {
        eprintln!("launcher: open files limit {before} -> {}", lim.rlim_cur);
    }
}

/// The game in a process group of its own: whatever it leaves (gamescope's reaper and its
/// children) is killed with it.
#[cfg(unix)]
pub fn process_group(cmd: &mut std::process::Command) {
    std::os::unix::process::CommandExt::process_group(cmd, 0);
}

/// The process' main thread has exited (zombie state) while it is not reaped yet.
#[cfg(unix)]
pub fn main_thread_dead(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit_once(')').map(|(_, rest)| rest.trim_start().starts_with('Z')))
        .unwrap_or(false)
}

/// The X screen's size (`xrandr`'s current size), none without one.
#[cfg(unix)]
pub fn screen_size() -> Option<(u32, u32)> {
    let out = std::process::Command::new("xrandr").arg("--current").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    // "Screen 0: minimum 8 x 8, current 1600 x 1200, maximum ..."
    let current = text.lines().next()?.split(", ").find_map(|p| p.strip_prefix("current "))?;
    let (w, h) = current.split_once(" x ")?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// The launcher's code of a profile's key name (`KEY_UP`), as evdev names them.
#[cfg(unix)]
pub fn key_code(name: &str) -> Option<u16> {
    name.to_ascii_uppercase().parse::<evdev::KeyCode>().ok().map(|k| k.code())
}

/// The profile's name of the launcher's key code.
#[cfg(unix)]
pub fn key_name(code: u16) -> String {
    format!("{:?}", evdev::KeyCode::new(code))
}

/// Gamescope and its headless backend exist on Linux only.
#[cfg(unix)]
pub const HEADLESS: bool = true;

#[cfg(windows)]
mod win {
    use std::fs;
    use std::path::Path;

    use anyhow::{Context, Result};

    pub fn win_path(path: &Path) -> String {
        path.display().to_string().replace('/', "\\")
    }

    pub fn remove(path: &Path) -> Result<()> {
        match fs::symlink_metadata(path) {
            // a junction (or a folder symlink) is a directory reparse point: `remove_dir` drops
            // the link itself, while `remove_file` fails on it ("Access is denied"), which left a
            // relaunch unable to clear the run directory's folder links
            Ok(meta) if meta.is_dir() && is_link(&meta) => {
                fs::remove_dir(path).with_context(|| format!("removing {}", path.display()))
            }
            Ok(meta) if meta.is_dir() => {
                fs::remove_dir_all(path).with_context(|| format!("removing {}", path.display()))
            }
            Ok(_) => fs::remove_file(path).with_context(|| format!("removing {}", path.display())),
            Err(_) => Ok(()),
        }
    }

    /// The run directory's link to a file of the game: a hard link (no administrator right, no
    /// space, same volume), else a copy when the dump is on another drive.
    pub fn link_file(src: &Path, dst: &Path) -> Result<()> {
        remove(dst)?;
        if fs::hard_link(src, dst).is_ok() {
            return Ok(());
        }
        fs::copy(src, dst).map(|_| ()).with_context(|| format!("copying {} to {}", src.display(), dst.display()))
    }

    /// The run directory's link to a folder of the game: a junction (`mklink /J` needs no
    /// administrator right), else a folder symlink (developer mode).
    pub fn link_dir(src: &Path, dst: &Path) -> Result<()> {
        remove(dst)?;
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dst)
            .arg(src)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if status.is_ok_and(|s| s.success()) {
            return Ok(());
        }
        std::os::windows::fs::symlink_dir(src, dst)
            .with_context(|| format!("linking the folder {} (a junction needs cmd.exe; a symlink needs developer mode)", dst.display()))
    }

    pub fn is_link(meta: &fs::Metadata) -> bool {
        use std::os::windows::fs::FileTypeExt;
        let kind = meta.file_type();
        kind.is_symlink() || kind.is_symlink_dir()
    }

    pub fn raise_open_files_limit() {}

    pub fn process_group(cmd: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }

    /// `Child::try_wait` reports the game's end on Windows.
    pub fn main_thread_dead(_pid: u32) -> bool {
        false
    }

    pub fn screen_size() -> Option<(u32, u32)> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        (w > 0 && h > 0).then_some((w as u32, h as u32))
    }

    /// The keyboard's keys, by the evdev names the profiles use, as SDL's scancodes (the
    /// launcher's own code on Windows).
    pub const KEYS: &[(&str, sdl3::keyboard::Scancode)] = {
        use sdl3::keyboard::Scancode::*;
        &[
            ("KEY_A", A), ("KEY_B", B), ("KEY_C", C), ("KEY_D", D), ("KEY_E", E), ("KEY_F", F),
            ("KEY_G", G), ("KEY_H", H), ("KEY_I", I), ("KEY_J", J), ("KEY_K", K), ("KEY_L", L),
            ("KEY_M", M), ("KEY_N", N), ("KEY_O", O), ("KEY_P", P), ("KEY_Q", Q), ("KEY_R", R),
            ("KEY_S", S), ("KEY_T", T), ("KEY_U", U), ("KEY_V", V), ("KEY_W", W), ("KEY_X", X),
            ("KEY_Y", Y), ("KEY_Z", Z),
            ("KEY_1", _1), ("KEY_2", _2), ("KEY_3", _3), ("KEY_4", _4), ("KEY_5", _5),
            ("KEY_6", _6), ("KEY_7", _7), ("KEY_8", _8), ("KEY_9", _9), ("KEY_0", _0),
            ("KEY_ENTER", Return), ("KEY_ESC", Escape), ("KEY_BACKSPACE", Backspace), ("KEY_TAB", Tab),
            ("KEY_SPACE", Space), ("KEY_CAPSLOCK", CapsLock), ("KEY_MINUS", Minus), ("KEY_EQUAL", Equals),
            ("KEY_LEFTBRACE", LeftBracket), ("KEY_RIGHTBRACE", RightBracket), ("KEY_BACKSLASH", Backslash),
            ("KEY_SEMICOLON", Semicolon), ("KEY_APOSTROPHE", Apostrophe), ("KEY_GRAVE", Grave),
            ("KEY_COMMA", Comma), ("KEY_DOT", Period), ("KEY_SLASH", Slash),
            ("KEY_LEFTCTRL", LCtrl), ("KEY_LEFTSHIFT", LShift), ("KEY_LEFTALT", LAlt), ("KEY_LEFTMETA", LGui),
            ("KEY_RIGHTCTRL", RCtrl), ("KEY_RIGHTSHIFT", RShift), ("KEY_RIGHTALT", RAlt), ("KEY_RIGHTMETA", RGui),
            ("KEY_F1", F1), ("KEY_F2", F2), ("KEY_F3", F3), ("KEY_F4", F4), ("KEY_F5", F5), ("KEY_F6", F6),
            ("KEY_F7", F7), ("KEY_F8", F8), ("KEY_F9", F9), ("KEY_F10", F10), ("KEY_F11", F11), ("KEY_F12", F12),
            ("KEY_PRINT", PrintScreen), ("KEY_SCROLLLOCK", ScrollLock), ("KEY_PAUSE", Pause),
            ("KEY_INSERT", Insert), ("KEY_HOME", Home), ("KEY_PAGEUP", PageUp), ("KEY_DELETE", Delete),
            ("KEY_END", End), ("KEY_PAGEDOWN", PageDown), ("KEY_RIGHT", Right), ("KEY_LEFT", Left),
            ("KEY_DOWN", Down), ("KEY_UP", Up), ("KEY_NUMLOCK", NumLockClear),
            ("KEY_KPSLASH", KpDivide), ("KEY_KPASTERISK", KpMultiply), ("KEY_KPMINUS", KpMinus),
            ("KEY_KPPLUS", KpPlus), ("KEY_KPENTER", KpEnter), ("KEY_KPDOT", KpPeriod),
            ("KEY_KP1", Kp1), ("KEY_KP2", Kp2), ("KEY_KP3", Kp3), ("KEY_KP4", Kp4), ("KEY_KP5", Kp5),
            ("KEY_KP6", Kp6), ("KEY_KP7", Kp7), ("KEY_KP8", Kp8), ("KEY_KP9", Kp9), ("KEY_KP0", Kp0),
        ]
    };

    pub fn key_code(name: &str) -> Option<u16> {
        let name = name.to_ascii_uppercase();
        KEYS.iter().find(|(n, _)| *n == name).map(|(_, sc)| sc.to_i32() as u16)
    }

    pub fn key_name(code: u16) -> String {
        KEYS.iter()
            .find(|(_, sc)| sc.to_i32() as u16 == code)
            .map_or_else(|| format!("scancode {code}"), |(n, _)| (*n).to_string())
    }
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
pub const HEADLESS: bool = false;
