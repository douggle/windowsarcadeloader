//! Sega RingEdge (Virtua Tennis 4, Let's Go Island 3D...).
//!
//! The games link Sega's amLib and talk to the cabinet's kernel drivers (SRAM, SMBus EEPROM),
//! its system services (keychip, master: PCP over TCP) and a JVS I/O board.
//! They import no driver DLL: the payload is loaded by `wal-loader`.
//!
//! Payload options (profile `env`):
//! - `WAL_RINGEDGE_BOARD`: `ringedge2` for RingEdge 2 games (platform id `AAL2`)
//! - `WAL_RINGEDGE_DIPSW`: the main board's DIP switches on, hex (default `FF`: all on); games
//!   read their monitor resolution there
//! - `WAL_RINGEDGE_SAVE`: folder of the SRAM and EEPROM files (default `sv`)
//! - `WAL_RINGEDGE_PCP`: keychip / master answers `key=value;...` (e.g. the game id)
//! - `WAL_RINGEDGE_FOREGROUND`: arguments of the cabinet's applications the game hands over
//!   to (relaunch), `<n>=<arguments>;...` (default `3=-t`: the test menu); `exe=<file>
//!   <arguments>` runs another executable of the game directory (a separate test menu)
//! - `WAL_RINGEDGE_AMLOG`, `WAL_RINGEDGE_AMLOG_LEVELS`: amLib's log in the payload log
//! - `WAL_TYPEX_JVS_PORT`: port(s) of the JVS board, comma separated (default `mxjvs`, the JVS
//!   driver; `COM4`: games using the serial port)
//! - `WAL_RINGEDGE_TOUCH=<port>`: a CTR-251500 serial touch panel on that port
//! - `WAL_RINGEDGE_SILENT_PORTS`: other serial ports, present but silent (`!COMn`: absent)
//! - `WAL_RINGEDGE_CWD`: the game's working directory, relative to its own
//! - `WAL_PATCHES`: game code patches `<rva>:<hex bytes>,...`
//! - `WAL_PACKED_IMPORTS=<dll>,...`: a packed executable (Teratoma): the payload's hooks on these
//!   DLLs patch the functions themselves, its import table is the packer's
//! - `WAL_SERIAL_PENDING_READS=1`: overlapped reads of an emulated serial port wait for the
//!   board's reply (a reader that reads only after receiving); `WAL_TYPEX_JVS_PORT` `COM*`: the
//!   board on any COM port the game opens
//! - `WAL_IGNORE_TERMINATE_FROM=<rva>`: the process ends asked from the executable's code at that
//!   return address are ignored (Teratoma's protector watchdog); `WAL_TRACE_EXIT=1`: who ends the
//!   process (`exit:` lines)
//! - `WAL_LOADER_TERATOMA=1` (wal-loader): Teratoma's packed TT.exe started through its unpacker
//! - `WAL_RINGEDGE_PAIR=<ip>`: the cabinet link (Initial D's offline pair play), see
//!   [`pair_link`]; `WAL_RINGEDGE_SEAT`: this cabinet's seat (`A1`, `B1`...)

use std::path::Path;

use anyhow::{Context, Result};

use super::{Payload, System};
use crate::config::Profile;

pub struct RingEdge;

impl System for RingEdge {
    fn name(&self) -> &'static str {
        "ringedge"
    }

    fn payloads(&self) -> &'static [Payload] {
        &[Payload { file: "wal_ringedge.dll", install_as: "wal_ringedge.dll" }]
    }

    fn loader(&self) -> Option<&'static str> {
        Some("wal_ringedge.dll")
    }

    fn data_dirs(&self) -> &'static [&'static str] {
        &["sv"]
    }

    fn configure(&self, profile: &Profile, run_dir: &Path) -> Result<()> {
        pair_link(profile, run_dir)
    }
}

/// `WAL_RINGEDGE_PAIR=<peer's address>`: the run directory's `initialD.ini` set for the
/// cabinets' link (Initial D Arcade Stage 6/7/8). Two cabinets in the same network race each
/// other when each has the other's address: the game's offline pair mode, `PAIR_CABINET_ADDR`
/// (the ini's own "OFFLINE (PAIR)" row: `USE_SERVER_BOX = 0`, the pair's address and the seat
/// from `initialD.ini`). `WAL_RINGEDGE_SEAT`: this cabinet's seat (`A1`, `B1`...; default: the
/// profile's value, `STANDALONE`, the pair's own seat). `WAL_RINGEDGE_INI`: the file (default
/// `initialD.ini`), relative to the run directory. Nothing is written without
/// `WAL_RINGEDGE_PAIR`, so a cabinet alone starts as before.
fn pair_link(profile: &Profile, run_dir: &Path) -> Result<()> {
    let Some(peer) = profile.env.get("WAL_RINGEDGE_PAIR").map(|v| v.trim()).filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    let name = profile.env.get("WAL_RINGEDGE_INI").map_or("initialD.ini", String::as_str);
    let file = run_dir.join(name);
    // the ini's own sections: the pair's address in [ Network ], the server box off and the seat
    // in [ Assignments ]
    let mut keys: Vec<(&str, String)> = vec![("Network/PAIR_CABINET_ADDR", peer.to_string()), ("Assignments/USE_SERVER_BOX", "0".to_string())];
    if let Some(seat) = profile.env.get("WAL_RINGEDGE_SEAT").map(|v| v.trim()).filter(|v| !v.is_empty()) {
        keys.push(("Assignments/SEAT_NUMBER", seat.to_string()));
    }
    edit_copy(&file, &keys)?;
    let keys: Vec<String> = keys.iter().map(|(k, v)| format!("{k}={v}")).collect(); // k: section/key
    eprintln!("ringedge: cabinet link {peer} ({}): {}", keys.join(", "), file.display());
    Ok(())
}

/// The ini's text with `keys` (`<section>/<key>`) set, written back as a real file. The run
/// directory's `initialD.ini` links the game's own (a symlink on Linux, a hard link on Windows:
/// the dumps of Initial D 6 and 7 keep their ini in the game's folder), and writing through it
/// would edit the dump — the entry is removed and this launch's copy written in its place.
fn edit_copy(file: &Path, keys: &[(&str, String)]) -> Result<()> {
    let bytes = std::fs::read(file).with_context(|| format!("reading {} (the cabinet link's settings)", file.display()))?;
    // the ini's text is Shift-JIS: edited as Latin-1 (bytes kept)
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let mut edited = text;
    for (at, value) in keys {
        let (section, key) = at.split_once('/').expect("<section>/<key>");
        edited = set_keys(&edited, section, &[(key, value.as_str())]);
    }
    let out: Vec<u8> = edited.chars().map(|c| c as u32 as u8).collect();
    // removing the entry never writes through it: a symlink's target and a hard link's file
    // keep their bytes
    let _ = std::fs::remove_file(file);
    std::fs::write(file, out).with_context(|| format!("writing {}", file.display()))
}

/// `text` with the `keys` of `section` set: a key the section has gets the new value (its
/// spacing and line ending kept), a key it lacks (or that is commented out) is added at the end
/// of the section. A section the text lacks is added at its end.
fn set_keys(text: &str, section: &str, keys: &[(&str, &str)]) -> String {
    let header = |line: &str| -> Option<String> {
        let t = line.trim();
        Some(t.strip_prefix('[')?.strip_suffix(']')?.trim().to_ascii_lowercase())
    };
    let want = section.trim().to_ascii_lowercase();
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    if !lines.last().is_some_and(|l| l.ends_with('\n')) {
        lines.push(String::new());
    }
    let mut missing: Vec<(&str, &str)> = keys.to_vec();
    let (start, end) = match lines.iter().position(|l| header(l).as_deref() == Some(want.as_str())) {
        Some(start) => {
            let end = lines.iter().skip(start + 1).position(|l| header(l).is_some()).map_or(lines.len(), |i| start + 1 + i);
            (Some(start), end)
        }
        None => (None, lines.len()),
    };
    if let Some(start) = start {
        for line in &mut lines[start + 1..end] {
            let Some((head, rest)) = line.split_once('=') else { continue };
            let name = head.trim();
            if name.is_empty() || name.starts_with(';') || name.starts_with('#') {
                continue;
            }
            let Some((i, (_, value))) = missing.iter().enumerate().find(|(_, (n, _))| n.eq_ignore_ascii_case(name)) else {
                continue;
            };
            let ending = if rest.ends_with("\r\n") { "\r\n" } else if rest.ends_with('\n') { "\n" } else { "" };
            let space = if rest.starts_with(' ') { " " } else { "" };
            *line = format!("{head}={space}{value}{ending}");
            missing.remove(i);
        }
    }
    let newline = if lines.iter().any(|l| l.ends_with("\r\n")) { "\r\n" } else { "\n" };
    let Some(start) = start else {
        lines.push(format!("[ {section} ]{newline}"));
        lines.extend(missing.into_iter().map(|(name, value)| format!("{name} = {value}{newline}")));
        return lines.concat();
    };
    // a key the section lacks: a line of the section, before its trailing blank lines
    let mut at = end;
    while at > start + 1 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    for (i, (name, value)) in missing.into_iter().enumerate() {
        lines.insert(at + i, format!("{name} = {value}{newline}"));
    }
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::{edit_copy, set_keys};

    /// The dumps of Initial D 6 and 7 keep their ini in the game's folder: the run directory's
    /// link to it must never be written through.
    #[test]
    fn edits_a_copy_leaving_the_dumps_file() {
        #[cfg(unix)]
        {
            let dir = std::env::temp_dir().join(format!("wal-ringedge-edit-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let dump = dir.join("initialD.ini");
            let text = "[ Network ]\r\nPAIR_CABINET_ADDR     = 157.109.72.122\r\n\r\n[ Assignments ]\r\nSEAT_NUMBER = STANDALONE\r\n";
            std::fs::write(&dump, text).unwrap();
            let run = dir.join("run.ini");
            std::os::unix::fs::symlink(&dump, &run).unwrap();
            let keys = [("Network/PAIR_CABINET_ADDR", "192.168.1.189".to_string()), ("Assignments/SEAT_NUMBER", "A1".to_string())];
            edit_copy(&run, &keys).unwrap();
            assert_eq!(std::fs::read_to_string(&dump).unwrap(), text, "the dump's ini written");
            assert!(!std::fs::symlink_metadata(&run).unwrap().file_type().is_symlink());
            let edited = std::fs::read_to_string(&run).unwrap();
            assert!(edited.contains("PAIR_CABINET_ADDR     = 192.168.1.189"), "{edited:?}");
            assert!(edited.contains("SEAT_NUMBER = A1"), "{edited:?}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn replaces_and_adds_network_keys() {
        let text = "[ Graphics ]\r\nFullScreen = 0\r\n\r\n[ Network ]\r\nPAIR_CABINET_ADDR     = 157.109.72.80\r\n;;USE_SERVER_BOX = 1\r\n\r\n[ Credit ]\r\nCREDIT_BASE = 1\r\n";
        let out = set_keys(text, "Network", &[("PAIR_CABINET_ADDR", "192.168.1.3"), ("USE_SERVER_BOX", "0")]);
        assert_eq!(
            out,
            "[ Graphics ]\r\nFullScreen = 0\r\n\r\n[ Network ]\r\nPAIR_CABINET_ADDR     = 192.168.1.3\r\n;;USE_SERVER_BOX = 1\r\nUSE_SERVER_BOX = 0\r\n\r\n[ Credit ]\r\nCREDIT_BASE = 1\r\n"
        );
    }

    #[test]
    fn adds_a_missing_section() {
        let out = set_keys("[ Graphics ]\nFullScreen = 0\n", "Network", &[("PAIR_CABINET_ADDR", "10.0.0.2")]);
        assert!(out.ends_with("[ Network ]\nPAIR_CABINET_ADDR = 10.0.0.2\n"), "{out:?}");
    }

    #[test]
    fn seat_kept_unless_set() {
        let text = "[ Network ]\nSEAT_NUMBER = STANDALONE\n";
        assert!(set_keys(text, "Network", &[("SEAT_NUMBER", "B1")]).contains("SEAT_NUMBER = B1\n"));
    }
}
