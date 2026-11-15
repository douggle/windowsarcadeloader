//! The players' documents: one JSON object per Aime user id in `Y:\idac\<id>.json`, holding
//! what ARTEMiS keeps in its `idac_*` tables (`profile`, `avatar`, `config`, `mode_rank`,
//! `stock`, `tickets`, `cars`, `courses`, `trials`, `stories`, `challenges`, `vs_info`,
//! `theory*`, `tips`, `stamps`, `lottery`). Requests merge into it; the server's lock covers a
//! whole request (load, change, save). Also the car id helpers ARTEMiS's titles counts use.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::Json;

/// Held for each request.
pub(super) static LOCK: Mutex<()> = Mutex::new(());

/// The cards in play, by Aime id: the cabinet holding one, and when it last touched it. A real
/// cabinet locks the card while it plays it, and another cabinet is refused; with the players'
/// documents on one server (`wal-idacd`) nothing else stops two cabinets overwriting the same
/// card's saves.
static CARDS: Mutex<Option<HashMap<u64, (String, u64)>>> = Mutex::new(None);

/// How long a card stays locked after its cabinet's last request (`WAL_IDACD_LOCK_TTL`, seconds):
/// a cabinet that was killed, or left the card in the reader, does not hold it for ever.
fn lock_ttl() -> u64 {
    std::env::var("WAL_IDACD_LOCK_TTL").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(300)
}

/// `WAL_IDACD_LOCK=1`: another cabinet's card is refused (`lock_result` 0) instead of played (the
/// log says who held it). Off: the request goes through, last writer wins, and the log says so.
pub(super) fn locks_enforced() -> bool {
    std::env::var("WAL_IDACD_LOCK").is_ok_and(|v| v.trim() == "1")
}

fn cards<T>(f: impl FnOnce(&mut HashMap<u64, (String, u64)>) -> T) -> T {
    let mut held = CARDS.lock().unwrap_or_else(|e| e.into_inner());
    f(held.get_or_insert_with(HashMap::new))
}

/// The cabinet at `peer` takes `user`'s card; the cabinet still holding it, if another one does
/// (and has not let go for `lock_ttl`).
pub(super) fn claim(user: u64, peer: &str, now: u64) -> Option<String> {
    cards(|held| match held.get(&user) {
        Some((holder, at)) if holder != peer && *at + lock_ttl() > now => Some(holder.clone()),
        _ => {
            held.insert(user, (peer.to_string(), now));
            None
        }
    })
}

/// `user`'s card let go (the cabinet logged out, or left the card in the reader).
pub(super) fn release(user: u64, peer: &str) {
    cards(|held| {
        if held.get(&user).is_some_and(|(h, _)| h == peer) {
            held.remove(&user);
        }
    })
}

/// The cards still locked whose cabinets have not been heard from for `lock_ttl`.
#[allow(dead_code)]
pub(super) fn locked(now: u64) -> Vec<u64> {
    cards(|held| held.iter().filter(|(_, (_, at))| *at + lock_ttl() > now).map(|(id, _)| *id).collect())
}

/// The cabinet's own: `Y:` is the run directory's `AppData` (the profile's drives).
const CABINET_DIR: &str = "Y:\\idac";

/// Set by a standalone server (`wal-idacd --players`): the players' files then live there.
static DIR: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn set_dir(dir: &str) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.to_string());
}

pub(super) fn dir() -> String {
    DIR.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| CABINET_DIR.to_string())
}

fn path(user: u64) -> std::path::PathBuf {
    std::path::Path::new(&dir()).join(format!("{user}.json"))
}

pub(super) fn load(user: u64) -> Option<Json> {
    std::fs::read_to_string(path(user)).ok().and_then(|t| Json::parse(&t)).filter(|d| matches!(d, Json::Obj(_)))
}

pub(super) fn save(user: u64, doc: &Json) {
    let _ = std::fs::create_dir_all(dir());
    let tmp = path(user).with_extension("json.tmp");
    if std::fs::write(&tmp, doc.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, path(user));
    }
}

/// Every player (the rankings, the theory rivals), `current` in place of its saved file.
pub(super) fn players(current: Option<(u64, &Json)>) -> Vec<(u64, Json)> {
    let mut out = Vec::new();
    if let Ok(dir) = std::fs::read_dir(dir()) {
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".json").and_then(|n| n.parse::<u64>().ok()) else { continue };
            if current.is_some_and(|(c, _)| c == id) {
                continue;
            }
            if let Some(doc) = load(id) {
                out.push((id, doc));
            }
        }
    }
    if let Some((id, doc)) = current {
        out.push((id, doc.clone()));
    }
    out
}

/// `doc`'s object `key` (created empty).
pub(super) fn obj<'a>(doc: &'a mut Json, key: &str) -> &'a mut Json {
    if !matches!(doc.get(key), Some(Json::Obj(_))) {
        doc.set(key, Json::obj());
    }
    doc.get_mut(key).expect("idac: document is an object")
}

/// `doc`'s array `key` (created empty).
pub(super) fn arr<'a>(doc: &'a mut Json, key: &str) -> &'a mut Vec<Json> {
    if !matches!(doc.get(key), Some(Json::Arr(_))) {
        doc.set(key, Vec::<Json>::new());
    }
    match doc.get_mut(key) {
        Some(Json::Arr(items)) => items,
        _ => unreachable!("idac: document is an object"),
    }
}

/// Copies `src`'s fields into the object `dst` (nulls skipped, empty strings too with
/// `skip_empty`: ARTEMiS's stock never clears a list), except `except`.
pub(super) fn merge(dst: &mut Json, src: &Json, skip_empty: bool, except: &[&str]) {
    if let Json::Obj(fields) = src {
        for (k, v) in fields {
            if matches!(v, Json::Null) || (skip_empty && v.as_str() == Some("")) || except.contains(&k.as_str()) {
                continue;
            }
            dst.set(k, v.clone());
        }
    }
}

/// `src`'s `key`, or `default`.
pub(super) fn val(src: &Json, key: &str, default: impl Into<Json>) -> Json {
    match src.get(key) {
        None | Some(Json::Null) => default.into(),
        Some(v) => v.clone(),
    }
}

/// An object of `src`'s `fields` in that order (numbers, with their defaults).
pub(super) fn fields(src: &Json, fields: &[(&str, i64)]) -> Json {
    let mut out = Json::obj();
    for (k, d) in fields {
        out.set(k, val(src, k, *d));
    }
    out
}

/// An object of `src`'s `keys` that it has (no defaults: ARTEMiS's optional fields).
pub(super) fn pick(src: &Json, keys: &[&str]) -> Json {
    let mut out = Json::obj();
    for k in keys {
        if let Some(v) = src.get(k).filter(|v| !matches!(v, Json::Null)) {
            out.set(k, v.clone());
        }
    }
    out
}

/// The item of `list` whose `key` is `value`.
pub(super) fn find_mut<'a>(list: &'a mut [Json], key: &str, value: i64) -> Option<&'a mut Json> {
    list.iter_mut().find(|j| j.get(key).is_some() && j.i(key) == value)
}

/// Puts `item` in `list`, replacing the one with the same `keys` (a table's unique key).
pub(super) fn upsert(list: &mut Vec<Json>, keys: &[&str], item: Json) {
    match list.iter_mut().find(|j| keys.iter().all(|k| j.i(k) == item.i(k))) {
        Some(old) => *old = item,
        None => list.push(item),
    }
}

/// Saves `tickets` (`ticket_id`, `ticket_cnt`) over the player's.
pub(super) fn put_tickets(doc: &mut Json, tickets: &[Json]) {
    let list = arr(doc, "tickets");
    for t in tickets {
        upsert(list, &["ticket_id"], Json::obj().with("ticket_id", val(t, "ticket_id", 0)).with("ticket_cnt", val(t, "ticket_cnt", 0)));
    }
}

/// Takes `count` tickets of `id` (a full tune ticket, avatar tokens...).
pub(super) fn use_tickets(doc: &mut Json, id: i64, count: i64) {
    let list = arr(doc, "tickets");
    match find_mut(list, "ticket_id", id) {
        Some(t) => {
            let left = (t.i("ticket_cnt") - count).max(0);
            t.set("ticket_cnt", left);
        }
        None => list.push(Json::obj().with("ticket_id", id).with("ticket_cnt", 0i64)),
    }
}

/// The request's stock lists and tickets (ARTEMiS's `update_inventory`).
pub(super) fn update_inventory(doc: &mut Json, req: &Json) {
    if let Some(stock) = req.get("stock_obj") {
        merge(obj(doc, "stock"), stock, true, &[]);
    }
    put_tickets(doc, req.a("ticket_data"));
}

/// A car's numbers (ARTEMiS's `CarDto`; the use counts and mileage start at 0, the pickup and
/// purchase orders at 1).
const CAR_NUMS: [&str; 23] = [
    "car_id",
    "style_car_id",
    "color",
    "bureau",
    "kana",
    "s_no",
    "l_no",
    "car_flag",
    "tune_point",
    "tune_level",
    "tune_parts",
    "infinity_tune",
    "online_vs_win",
    "pickup_seq",
    "purchase_seq",
    "use_count",
    "story_use_count",
    "timetrial_use_count",
    "vs_use_count",
    "net_vs_use_count",
    "theory_use_count",
    "car_mileage",
    "equip_parts_count",
];

const CAR_STRS: [&str; 5] = ["color_stock_list", "color_stock_new_list", "parts_stock_list", "parts_stock_new_list", "parts_set_equip_list"];

/// A new car from a request's (`CreateAccount`'s `car_obj`, `BuyCarResult`).
pub(super) fn new_car(src: &Json) -> Json {
    let mut car = Json::obj();
    for k in CAR_NUMS {
        car.set(k, val(src, k, if matches!(k, "pickup_seq" | "purchase_seq") { 1i64 } else { 0 }));
    }
    for k in CAR_STRS {
        car.set(k, val(src, k, ""));
    }
    car.set("parts_list", val(src, "parts_list", Vec::<Json>::new()));
    car
}

/// A car for the game (`CarData`, `FactoryCarData` with `car_id`: no tune level), `id` the
/// player's.
pub(super) fn car_out(user: u64, car: &Json, with_car_id: bool) -> Json {
    let mut out = Json::obj().with("id", user);
    for k in CAR_NUMS {
        if k == "tune_level" || (k == "car_id" && !with_car_id) {
            continue;
        }
        out.set(k, val(car, k, if matches!(k, "pickup_seq" | "purchase_seq") { 1i64 } else { 0 }));
    }
    for k in CAR_STRS {
        out.set(k, val(car, k, ""));
    }
    out.set("parts_list", val(car, "parts_list", Vec::<Json>::new()));
    out
}

/// The player's car `style_car_id`.
pub(super) fn car_mut(doc: &mut Json, style_car_id: i64) -> Option<&mut Json> {
    find_mut(arr(doc, "cars"), "style_car_id", style_car_id)
}

// style_car_id: 2 bytes of tune style, maker, car

pub(super) fn car_id(style_car_id: i64) -> i64 {
    style_car_id & 0xffff
}

pub(super) fn car_maker(style_car_id: i64) -> i64 {
    (style_car_id & 0xff00) >> 8
}

/// DH 0, HC 1, AR 2 (the game's style byte has HC and AR swapped).
pub(super) fn car_style(style_car_id: i64) -> i64 {
    match (style_car_id & 0xff0000) >> 16 {
        0 => 0,
        1 => 2,
        _ => 1,
    }
}

/// The technical layout cars (ARTEMiS's `CAR_LAYOUT_MAPPING_FULL`), the others high speed.
const TECHNICAL: [i64; 28] = [
    0, 1, 2, 3, 4, 5, 9, 10, 13, 14, 258, 259, 261, 512, 513, 514, 515, 770, 771, 772, 1280, 1281, 1283, 1285, 1286, 1536, 1537, 1792,
];

pub(super) fn fulltune_count(cars: &[Json]) -> usize {
    cars.iter().filter(|c| c.i("tune_level") >= 16).count()
}

pub(super) fn car_layout_count(cars: &[Json]) -> Vec<Json> {
    let technical = cars.iter().filter(|c| TECHNICAL.contains(&car_id(c.i("style_car_id")))).count();
    vec![
        Json::obj().with("layout_id", 0u32).with("count", technical),
        Json::obj().with("layout_id", 1u32).with("count", cars.len() - technical),
    ]
}

pub(super) fn car_style_count(cars: &[Json]) -> Vec<Json> {
    (0..3i64)
        .map(|style| Json::obj().with("style_id", style).with("count", cars.iter().filter(|c| car_style(c.i("style_car_id")) == style).count()))
        .collect()
}

/// Cars per key, in first seen order.
fn count_by(cars: &[Json], name: &str, key: fn(i64) -> i64) -> Vec<Json> {
    let mut counts: Vec<(i64, usize)> = Vec::new();
    for c in cars {
        let k = key(c.i("style_car_id"));
        match counts.iter_mut().find(|(id, _)| *id == k) {
            Some(e) => e.1 += 1,
            None => counts.push((k, 1)),
        }
    }
    counts.into_iter().map(|(k, n)| Json::obj().with(name, k).with("count", n)).collect()
}

pub(super) fn car_use_count(cars: &[Json]) -> Vec<Json> {
    count_by(cars, "car_id", car_id)
}

pub(super) fn maker_use_count(cars: &[Json]) -> Vec<Json> {
    count_by(cars, "maker_id", car_maker)
}

/// A random number (the theory rivals, the CPU avatars).
pub(super) fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(crate::clock::unix_now());
    h.finish()
}
