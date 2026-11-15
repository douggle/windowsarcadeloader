//! The game's runtime on Windows: the Windows build of the launcher, no Wine.
//!
//! The same interface as `wine.rs` (the Linux build), so `main.rs` is one code path: the run
//! directory holds links (hard links, junctions) to the game's files with the payloads in place,
//! and `wal-loader.exe` starts the game with its payload in the process. What Wine provides on
//! Linux — a prefix, winetricks verbs, DLL overrides, drive letters, cabinet drive mappings —
//! has no meaning here and is skipped, reported once when a profile asks for it:
//!
//! * `tricks` / `prefix_tricks`: the Windows has its own DirectX, .NET and fonts.
//! * `graphics` (DXVK, dgVoodoo, d7vk, ReShade): the game directory's own DLLs still apply,
//!   the runner's replacements do not.
//! * `drives`, `c_folders`, `run_drives`, `registry`, `fonts`: cabinet paths of the dump stay
//!   where the game expects them only under Wine; the games that need them are Wine games.
//!
//! The run directory's root is `%LOCALAPPDATA%\WindowsArcadeLoader` (`WAL_NATIVE_ROOT` overrides
//! it), so a game's files and its own settings stay together there.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use crate::config::{Graphics, Profile};

pub struct Wine {
    /// The Linux build's wine runner: unused (kept for the profiles' `{runner}` files).
    pub runner: PathBuf,
    /// The run directories' root.
    pub prefix: PathBuf,
    /// Compute everything but change nothing on disk.
    pub dry_run: bool,
    env: Vec<(String, String)>,
    overrides: Vec<String>,
    /// The drive letters this launch mapped with `subst`, unmapped when it ends.
    drives: std::cell::RefCell<Vec<char>>,
}

impl Wine {
    pub fn new(_config: &Profile, dry_run: bool) -> Result<Wine> {
        let prefix = std::env::var_os("WAL_NATIVE_ROOT")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("WindowsArcadeLoader")))
            .unwrap_or_else(|| std::env::temp_dir().join("WindowsArcadeLoader"));
        if !dry_run {
            std::fs::create_dir_all(&prefix)?;
        }
        eprintln!("native: Windows build, no Wine: game files run from {}", prefix.display());
        Ok(Wine { runner: PathBuf::new(), prefix, dry_run, env: Vec::new(), overrides: Vec::new(), drives: std::cell::RefCell::new(Vec::new()) })
    }

    /// The run directory of a game: the payloads and the links to its files.
    pub fn run_dir(&self, system: &str, game: &str) -> PathBuf {
        self.prefix.join("wal").join(system).join(game)
    }

    pub fn set_env(&mut self, key: &str, value: &str) {
        self.env.retain(|(k, _)| k != key);
        self.env.push((key.into(), value.into()));
    }

    pub fn env(&self) -> Vec<(String, String)> {
        self.env.clone()
    }

    /// `program <args>`: the game, its loader or a background program of the game directory.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.envs(self.env());
        cmd
    }

    /// A Windows path as a path: the game's own (`Z:\` paths of the profiles included, which
    /// Windows does not know: the dump's own path is used).
    pub fn unix_path(&self, win: &str) -> Result<PathBuf> {
        Ok(PathBuf::from(win))
    }

    /// The path as the game's processes see it.
    pub fn windows_path(&self, path: &Path) -> String {
        path.display().to_string().replace('/', "\\")
    }

    /// Nothing to wait for: no wineserver.
    pub fn finish(&self) -> Result<()> {
        Ok(())
    }

    /// The game's process tree is ended by the launcher (`main.rs`): no wine session to stop.
    pub fn stop(&self) {}

    /// The Windows has its own libraries and registry: a prefix is not created.
    pub fn prepare_prefix(&self) -> Result<()> {
        Ok(())
    }

    /// The Windows ships its own DirectX, .NET and fonts: no winetricks verb applies.
    pub fn apply_tricks(&self, tricks: &[String]) -> Result<()> {
        if !tricks.is_empty() {
            eprintln!("native: winetricks verbs ignored ({})", tricks.join(", "));
        }
        Ok(())
    }

    /// The game directory's own DLLs (ReShade, dgVoodoo) load as Windows does; there is no
    /// runner DXVK to install.
    pub fn setup_d3d(&mut self, dxvk: bool, _game_first: &[String]) -> Result<()> {
        if dxvk {
            eprintln!("native: DXVK is a Wine component: the Windows Direct3D is used");
        }
        Ok(())
    }

    pub fn setup_ddraw(&mut self, graphics: Graphics) -> Result<()> {
        if graphics != Graphics::Wine {
            eprintln!("native: {graphics:?} is a Wine component: the Windows DirectDraw is used");
        }
        Ok(())
    }

    pub fn override_dll(&mut self, spec: &str) {
        self.overrides.push(spec.to_string());
    }

    pub fn builtin_unlisted_tricks(&mut self, _prefix_tricks: &[String], _tricks: &[String], _keep: &[&str]) {}

    /// A cabinet drive: a real drive letter of this machine (`subst`), so the game's own absolute
    /// paths (`E:\ICF1`, `E:\sysfile.dat`, `Y:\...`) resolve the way they do under Wine. `subst`
    /// needs no administrator right and the letters are unmapped when the launch ends.
    fn map_drive(&self, letter: &str, target: &Path) -> Result<()> {
        let Some(c) = letter.chars().next().map(|c| c.to_ascii_uppercase()) else { return Ok(()) };
        if !c.is_ascii_alphabetic() {
            anyhow::bail!("drive {letter}: not a letter");
        }
        if self.dry_run {
            eprintln!("native: {c}: -> {} (dry run)", target.display());
            return Ok(());
        }
        std::fs::create_dir_all(target)?;
        let mut out = Command::new("subst").arg(format!("{c}:")).arg(target).output();
        if !out.as_ref().is_ok_and(|o| o.status.success()) {
            // the letter is still mapped by an earlier launch (the builds before this one never
            // unmapped): drop that mapping and take it again; `subst /D` on a real drive fails
            // harmlessly and the mapping attempt below reports the real reason
            let _ = Command::new("subst").arg(format!("{c}:")).arg("/D").output();
            out = Command::new("subst").arg(format!("{c}:")).arg(target).output();
        }
        match out {
            Ok(out) if out.status.success() => {
                self.drives.borrow_mut().push(c);
                eprintln!("native: {c}: -> {}", target.display());
                Ok(())
            }
            // a letter Windows already uses (a DVD drive, another subst): the game keeps its
            // own path and the payload reports the missing file
            Ok(out) => {
                eprintln!("native: {c}: not mapped to {}: {}", target.display(), String::from_utf8_lossy(&out.stdout).trim());
                Ok(())
            }
            Err(e) => {
                eprintln!("native: {c}: not mapped to {}: {e}", target.display());
                Ok(())
            }
        }
    }

    /// The cabinet's drives (`E:` the AMFS with the ICF files and `sysfile.dat`, `Y:` the game's
    /// data): the dump's own folders, as drive letters.
    pub fn map_game_drives(&self, drives: &std::collections::BTreeMap<String, PathBuf>, game_root: &Path) -> Result<()> {
        for (letter, path) in drives {
            let target = if path.is_absolute() { path.clone() } else { game_root.join(path) };
            // the AMFS by its folder as well: the payload reads and writes the ICF files and
            // `sysfile.dat` there whatever the drive letter did (`WAL_ALLS_AMFS`)
            if letter.eq_ignore_ascii_case("e") {
                // SAFETY: the launcher sets this before the game's processes start, and nothing
                // else here reads the environment from another thread
                unsafe { std::env::set_var("WAL_ALLS_AMFS", &target) };
            }
            self.map_drive(letter, &target)?;
        }
        Ok(())
    }

    /// The run directory's drives: the same letters, pointed at what the game writes this run.
    pub fn map_run_drives(&self, drives: &std::collections::BTreeMap<String, PathBuf>, run_dir: &Path) -> Result<()> {
        for (letter, path) in drives {
            let target = if path.is_absolute() { path.clone() } else { run_dir.join(path) };
            self.map_drive(letter, &target)?;
        }
        Ok(())
    }

    pub fn map_c_folders(&self, folders: &std::collections::BTreeMap<String, PathBuf>, _run_dir: &Path, _game_root: &Path) -> Result<()> {
        if !folders.is_empty() {
            eprintln!("native: C:\\ folders {} are Wine prefix links: not mapped", folders.keys().cloned().collect::<Vec<_>>().join(", "));
        }
        Ok(())
    }

    pub fn link_game_fonts(&self, fonts: &[PathBuf], _game_root: &Path) -> Result<()> {
        if !fonts.is_empty() {
            eprintln!("native: the game's fonts are installed in the Wine prefix: not installed");
        }
        Ok(())
    }

    pub fn import_registry(&self, files: &[PathBuf]) -> Result<()> {
        if !files.is_empty() {
            eprintln!("native: registry files {} are imported in the Wine prefix: not imported", files.len());
        }
        Ok(())
    }
}

impl Drop for Wine {
    fn drop(&mut self) {
        for letter in self.drives.borrow_mut().drain(..) {
            let _ = Command::new("subst").arg(format!("{letter}:")).arg("/D").status();
            eprintln!("native: {letter}: unmapped");
        }
    }
}
