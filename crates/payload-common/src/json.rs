//! A small JSON value: parsed from text, built, written back. Numbers keep their text (64-bit
//! ids stay exact); objects keep their keys' order. The implementation is `wal-json`, shared with
//! the standalone game servers (`wal-idacd`): what a payload answer is, a server answers too.

pub use wal_json::*;
