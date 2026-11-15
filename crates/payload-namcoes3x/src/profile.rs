//! The card server built into the loader: the per-card profile store shared with the
//! standalone `mkdx-card-server`, on the redirected card server address.
//!
//! The card is the one the payload inserts (`BngRwReqWaitTouch`), so its identity is the
//! record's chip id (`WAL_NAMCOES3_CARD_ID`) or, without one, its access code
//! (`WAL_NAMCOES3_ACCESS_CODE`). `WAL_NAMCOES3_CARD_DATA` is the cards directory;
//! `WAL_NAMCOES3_PROFILE_NAME` names a card that does not have a profile yet.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

use wal_mkdx_card::Store;
use wal_payload_common::log;

/// Starts the server on `addr` (`host:port`) in the background.
pub(crate) fn start(addr: String) {
    wal_mkdx_card::set_logger(|message| log!("{message}"));
    let store = Arc::new(Store::new(data_dir(), name()));
    log!("profile: per-card server on http://{addr}/, cards in {}", store.dir().display());
    std::thread::spawn(move || {
        let listener = match TcpListener::bind(&addr) {
            Ok(listener) => listener,
            Err(e) => {
                log!("profile: cannot listen on {addr}: {e}");
                return;
            }
        };
        for mut stream in listener.incoming().flatten() {
            let store = store.clone();
            std::thread::spawn(move || {
                wal_mkdx_card::serve_connection(&mut stream, &store, &|_, _, _| wal_mkdx_card::card_key(&crate::card_record()));
            });
        }
    });
}

fn name() -> String {
    let name = std::env::var("WAL_NAMCOES3_PROFILE_NAME").unwrap_or_default();
    let name: String = name.trim().chars().filter(|c| *c != '"' && *c != '\\' && !c.is_control()).take(32).collect();
    if name.is_empty() { "Unlocked".into() } else { name }
}

/// The cards directory: `WAL_NAMCOES3_CARD_DATA`, else `%LOCALAPPDATA%/wal/...`, else temp.
fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("WAL_NAMCOES3_CARD_DATA") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir.trim());
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join("wal").join("namcoes3").join("mario-kart-arcade-gp-dx").join("cards");
        }
    }
    std::env::temp_dir().join("wal-mkdx-cards")
}
