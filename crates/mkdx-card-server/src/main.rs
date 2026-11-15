//! A standalone Mario Kart Arcade GP DX card server, one profile per card.
//!
//! The game's card server is plain HTTP with the requests `/<region>/<api>/<function>`, so the
//! server can be on another machine: point the profile's `WAL_NAMCOES3_CARD_SERVER` at it.
//!
//! Environment:
//! - `WAL_MKDX_CARD_ADDR`: `host:port` to listen on (default `0.0.0.0:49200`).
//! - `WAL_NAMCOES3_CARD_DATA`: the cards directory (default `mkdx-cards`).
//! - `WAL_NAMCOES3_PROFILE_NAME`: the name a card's first profile gets (default `Unlocked`).
//! - `WAL_MKDX_CARD_DEFAULT_ID`: the profile a request that names no card gets (default
//!   `default`).

use std::io::Write;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use wal_mkdx_card::{Store, card_from_request, serve_connection};

fn main() {
    wal_mkdx_card::set_logger(log_str);
    let addr = env_or("WAL_MKDX_CARD_ADDR", "0.0.0.0:49200");
    let store = Arc::new(Store::new(env_or("WAL_NAMCOES3_CARD_DATA", "mkdx-cards"), env_or("WAL_NAMCOES3_PROFILE_NAME", "Unlocked")));
    let default_card = env_or("WAL_MKDX_CARD_DEFAULT_ID", "default");
    let listener = match TcpListener::bind(&addr) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("mkdx-card-server: cannot listen on {addr}: {e}");
            std::process::exit(1);
        }
    };
    log_str(&format!(
        "mkdx-card-server: listening on http://{addr}/, cards in {}, a request with no card is {default_card}",
        store.dir().display()
    ));
    for stream in listener.incoming().flatten() {
        let store = store.clone();
        let default_card = default_card.clone();
        std::thread::spawn(move || {
            let mut stream = stream;
            serve_connection(&mut stream, &store, &|_method, path, body| {
                card_from_request(path, body).unwrap_or_else(|| default_card.clone())
            });
        });
    }
}

fn env_or(name: &str, default: &str) -> String {
    let value = std::env::var(name).unwrap_or_default();
    let value = value.trim();
    if value.is_empty() { default.to_string() } else { value.to_string() }
}

fn log_str(message: &str) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let _ = writeln!(std::io::stderr(), "[{}.{:03}] {message}", now.as_secs(), now.subsec_millis());
}
