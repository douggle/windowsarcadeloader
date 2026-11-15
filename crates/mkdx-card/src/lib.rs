//! Mario Kart Arcade GP DX's card server, with one profile per card.
//!
//! The game's card-server client sends `GET /<region>/<api>/<function>` requests and reads
//! JSON-like arrays back; only the four calls a card login makes need an answer, every other
//! call gets `[0]` (success, no data).
//!
//! A card is a directory of records: `player.json` and `judgement.json`. The first time a card
//! is seen they are seeded from the MKDX-Unlocked-Profile data (Harm), and a request that
//! carries a record in its body is stored for that card, so the next login gets it back. Every
//! upload is also kept verbatim under `uploads/<api>_<function>.json` and appended to the
//! card's `session.log`, so a real session's requests are recorded whatever their shape.
//!
//! The loader uses this in process, with the inserted card as the identity; the
//! `wal-mkdx-card-server` binary uses it over the network, with the identity the game's
//! request carries.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// A card seen for the first time: the unlocked profile, `{NAME}` replaced by the profile name.
pub const PLAYER_SEED: &str = include_str!("mkdx_player.json");

/// A card seen for the first time: its unlocked grades.
pub const JUDGEMENT_SEED: &str = concat!(
    r#"[0,[[[0,0,3]],[[0,2],[10,1]],[[18,3],[22,1],[39,1],[41,2],[56,2]],"#,
    r#"[[1,0,7,2],[2,0,7,2],[10,0,3,6],[11,0,5,5],[15,0,2,0],[16,0,1,0]],"#,
    r#""66666666666666666666666666666666666666666666666666"]]"#,
);

/// `amid/getAmidInfo_bf`: the card's AM/ID record.
pub const AMID: &str = r#"[0,0,1,1234567890,1007,"JPN",1234567890,"JPN",0,0,1,0,"","","","",""]"#;

static LOGGER: OnceLock<fn(&str)> = OnceLock::new();

/// Sets the log sink (the first call wins): the loader's log file, or the server's stderr.
pub fn set_logger(logger: fn(&str)) {
    let _ = LOGGER.set(logger);
}

fn log(message: impl AsRef<str>) {
    if let Some(logger) = LOGGER.get() {
        logger(message.as_ref());
    }
}

/// Where the cards are kept, and the name a card's first profile gets.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
    name: String,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>, name: impl Into<String>) -> Store {
        let name: String = name
            .into()
            .trim()
            .chars()
            .filter(|c| *c != '"' && *c != '\\' && !c.is_control())
            .take(32)
            .collect();
        Store { dir: dir.into(), name: if name.is_empty() { "Unlocked".into() } else { name } }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn card_dir(&self, card: &str) -> PathBuf {
        self.dir.join(card)
    }

    /// The answer to one request. `card` identifies the profile; a request that is not a read
    /// (the game telling the server about the card) stores its record for that card.
    pub fn respond(&self, card: &str, method: &str, path: &str, body: &str) -> String {
        let dir = self.card_dir(card);
        announce(card, &dir);
        if method.eq_ignore_ascii_case("GET") {
            let path = path.split('?').next().unwrap_or("");
            let parts: Vec<&str> = path.split('/').collect();
            if parts.len() != 4 {
                return "[0]".into();
            }
            return match (parts[2], parts[3]) {
                ("server", "getStatus") => "[0,9]".into(),
                ("amid", "getAmidInfo_bf") => AMID.into(),
                ("player", "getData") => read_or_seed(&dir, "player.json", &PLAYER_SEED.trim_end().replace("{NAME}", &self.name)),
                ("judgement", "getData") => read_or_seed(&dir, "judgement.json", JUDGEMENT_SEED),
                _ => "[0]".into(),
            };
        }
        // Not a read: the game is telling the card server about this card. Keep the record it
        // sends, verbatim, under the endpoint that sent it, so whatever a real session uploads
        // is recorded even when its shape is not one the reads answer with.
        let record = body.trim();
        if !record.is_empty() {
            let file = upload_file(path);
            record_session(&dir, method, path, record);
            store(&dir, &file, record);
            // The two endpoints a login reads back also keep their plain record, so the next
            // login answers with what the game last uploaded.
            if record.starts_with("[0,[[[") {
                store(&dir, "judgement.json", record);
            } else if record.starts_with("[0,[") {
                store(&dir, "player.json", record);
            }
            log(format!("card server: {method} {path}: kept {} bytes in {}", record.len(), file));
        }
        "[0]".into()
    }
}

/// Logs which card is being served, when it changes.
fn announce(card: &str, dir: &Path) {
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if last.as_deref() == Some(card) {
        return;
    }
    log(format!("card server: card {card} -> {}", dir.display()));
    *last = Some(card.into());
}

fn preview(text: &str) -> String {
    text.chars().take(200).collect()
}

fn read_or_seed(dir: &Path, file: &str, seed: &str) -> String {
    let path = dir.join(file);
    match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => text,
        _ => {
            store(dir, file, seed);
            log(format!("card server: new profile {}", path.display()));
            seed.to_string()
        }
    }
}

/// The file a card's upload is kept in: the request's last two path segments, so every endpoint
/// the game writes to keeps its own record (`uploads/player_setData.json`).
fn upload_file(path: &str) -> String {
    let path = path.split('?').next().unwrap_or("");
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let name = match parts.len() {
        0 => "root".to_string(),
        1 => sanitize_name(parts[0]),
        n => format!("{}_{}", sanitize_name(parts[n - 2]), sanitize_name(parts[n - 1])),
    };
    format!("uploads/{name}.json")
}

/// A path segment as a file name: letters, digits, `_` and `-`, 48 at most.
fn sanitize_name(text: &str) -> String {
    let name: String = text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(48).collect();
    if name.is_empty() { "unknown".into() } else { name }
}

/// Appends a request to the card's `session.log` verbatim, so a real session can be replayed:
/// a `METHOD path (n bytes)` line, the body, then a blank line.
fn record_session(dir: &Path, method: &str, path: &str, body: &str) {
    if let Err(e) = fs::create_dir_all(dir) {
        log(format!("card server: cannot create {}: {e}", dir.display()));
        return;
    }
    let line = format!("{method} {path} ({} bytes)\n{body}\n\n", body.len());
    let write = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("session.log"))
        .and_then(|mut file| file.write_all(line.as_bytes()));
    if let Err(e) = write {
        log(format!("card server: cannot append to {}: {e}", dir.join("session.log").display()));
    }
}

/// Writes a card's record, replacing the file in one step.
fn store(dir: &Path, file: &str, record: &str) {
    if let Err(e) = fs::create_dir_all(dir) {
        log(format!("card server: cannot create {}: {e}", dir.display()));
        return;
    }
    let path = dir.join(file);
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            log(format!("card server: cannot create {}: {e}", parent.display()));
            return;
        }
    }
    let temp = dir.join(format!("{file}.tmp"));
    let write = fs::write(&temp, record.trim()).and_then(|()| fs::rename(&temp, &path));
    if let Err(e) = write {
        log(format!("card server: cannot write {}: {e}", path.display()));
    }
}

/// The identity of a card from its 168-byte Banapass record: its chip id (bytes 44..76), else
/// its access code (bytes 80..100), else `default`.
pub fn card_key(record: &[u8]) -> String {
    let field = |range: std::ops::Range<usize>| -> String {
        let Some(bytes) = record.get(range) else { return String::new() };
        bytes.iter().take_while(|b| **b != 0).map(|b| *b as char).collect()
    };
    let mut key = sanitize(&field(44..76));
    if key.is_empty() {
        key = sanitize(&field(80..100));
    }
    if key.is_empty() { "default".into() } else { key }
}

/// The fields a request may carry a card's identity in, as `name=value` (query string, or a
/// form-encoded body).
const CARD_FIELDS: &[&str] = &[
    "card", "card_id", "cardid", "card_no", "chip", "chip_id", "idm", "access", "access_code", "accesscode", "am_id", "amid",
    "serial", "banapass", "banapass_id",
];

/// A card's identity from the request itself: what a server without a reader has to go on.
pub fn card_from_request(path: &str, body: &str) -> Option<String> {
    let query = path.split_once('?').map_or("", |(_, query)| query);
    identity_in(query).or_else(|| identity_in(body))
}

fn identity_in(text: &str) -> Option<String> {
    text.split('&').filter_map(|pair| pair.split_once('=')).find_map(|(name, value)| {
        let known = CARD_FIELDS.iter().any(|field| name.trim().eq_ignore_ascii_case(field));
        known.then(|| sanitize(value)).filter(|value| !value.is_empty())
    })
}

/// Letters and digits only, 40 at most: a card's identity is used as a directory name.
fn sanitize(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect()
}

/// One HTTP/1.1 exchange: read the request head (and any body), answer, close.
///
/// `card` resolves the request to a card's identity; `store` answers it.
pub fn serve_connection(stream: &mut TcpStream, store: &Store, card: &dyn Fn(&str, &str, &str) -> String) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let request = lines.next().unwrap_or("").to_string();
    let mut words = request.split_whitespace();
    let method = words.next().unwrap_or("GET").to_string();
    let path = words.next().unwrap_or("/").to_string();
    let length: usize = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or(0);
    // Read the request body so a card record the game uploads is kept.
    let mut body = buf[head_end..].to_vec();
    body.truncate(length.min(1 << 20));
    while body.len() < length.min(1 << 20) {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    let body = String::from_utf8_lossy(&body).into_owned();
    let (answer, who) = if path == "/" {
        (format!("mkdx card server, cards in {}", store.dir().display()), String::new())
    } else {
        let who = card(&method, &path, &body);
        (store.respond(&who, &method, &path, &body), format!(" [card {who}]"))
    };
    log(format!("card server: {request}{who} -> {} bytes", answer.len()));
    let reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.flush();
}
