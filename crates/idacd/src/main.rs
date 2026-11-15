//! `wal-idacd`: Initial D THE ARCADE's game server (the players' Aime cards, profiles, cars,
//! records) as a standalone program, for cabinets whose ALL.Net host field points at it
//! (`WAL_ALLS_TITLE_HOST`) instead of at the payload in the cabinet's own process. The players'
//! documents live on this machine, one JSON file per Aime user id, so every cabinet that points
//! at the server shares them.
//!
//! The answers are the payload's own (`crates/payload-alls/src/idac.rs` and `idac/`: ARTEMiS's
//! IDAC title server reimplemented, WTFPL); this program only supplies the listener, the
//! storage directory and the clock the payload takes from its process.
//!
//! ```text
//! wal-idacd --bind 0.0.0.0:31080 --players /var/lib/wal-idac
//! ```
//!
//! A cabinet then sets `WAL_ALLS_TITLE_HOST: http://<this host>:31080/310/` (the game posts to
//! `<host>initiald/<category>/<endpoint>`), in its `userprofiles/alls/` file, and keeps its
//! ALL.Net amdaemon local: only the title server moves here.

use std::net::{Ipv4Addr, TcpListener};
use std::sync::Mutex;

/// The payload's game server, compiled without its Windows half: `Ctx`, `reply` and the endpoint
/// modules answer exactly as the cabinet's payload does.
#[allow(dead_code)]
#[path = "../../payload-alls/src/idac.rs"]
mod idac;

/// The JSON value the answers are built from (`wal-json`, as in `wal-payload-common::json`).
pub(crate) use wal_json::Json;

/// The payload's log: here, the server's stdout.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::logging::write(format_args!($($arg)*)) };
}

mod logging {
    use std::io::Write;

    /// One line, `hh:mm:ss` (UTC) and the message.
    pub fn write(args: std::fmt::Arguments) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let s = now % 86_400;
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{:02}:{:02}:{:02} {args}", s / 3600, (s / 60) % 60, s % 60);
        let _ = out.flush();
    }
}

/// The cabinet's clock (`crate::clock::unix_now` in the payload): the system's.
mod clock {
    pub(crate) fn unix_now() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }
}

/// The cabinet's ALL.Net router (`crate::netenv::router` in the payload): `Boot/GetConfigData`
/// answers its API's base as `http://<router>/<version>/`, and the game posts every later request
/// there. A cabinet is redirected to its payload there, so this must be the cabinet's *virtual*
/// router (the profiles' 192.168.158.254), not this machine's address.
mod netenv {
    use std::sync::Mutex;

    static ROUTER: Mutex<[u8; 4]> = Mutex::new([0, 0, 0, 0]);

    pub(crate) fn set_router(ip: [u8; 4]) {
        *ROUTER.lock().unwrap_or_else(|e| e.into_inner()) = ip;
    }

    pub(crate) fn router() -> [u8; 4] {
        *ROUTER.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The store name the games show with the players (`store_name` in the answers, ALL.Net's place
/// name): `WAL_ALLS_STORE_NAME`, else the payload's name. This is what a card's screen and the
/// rankings display, and it comes from here rather than from the cabinet whenever the cabinets
/// take their cards from this server.
pub(crate) fn store_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        std::env::var("WAL_ALLS_STORE_NAME")
            .ok()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "WindowsArcadeLoader".to_string())
    })
}

/// The game's API base, the URL its later requests go to (`wal-idacd --api`): this server, when
/// the cabinets must use it for the cards too (else they use their router's, their own payload).
static API: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn api_base() -> Option<String> {
    API.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `crate::gs::port` in the payload: its game server's port (`WAL_PORT` in the cabinet).
mod gs {
    pub(crate) fn port() -> u16 {
        std::env::var("WAL_PORT").ok().and_then(|p| p.parse::<u16>().ok()).unwrap_or(33700) + 104
    }
}

const USAGE: &str = "\
wal-idacd: Initial D THE ARCADE's game server (the players' Aime cards)

  --bind <address>     the address to listen on (default 0.0.0.0:31080)
  --players <dir>      the players' directory, one <aime id>.json per card (default ./players)
  --router <ipv4>      the cabinets' ALL.Net router, as their profiles report it to the game
                       (default 192.168.158.254, or WAL_ALLS_SUBNET + WAL_ALLS_ROUTER)
  --api <host:port>    the URL the game posts its cards and results to: this server, reachable
                       from the cabinets (e.g. douggle.us:31080). Unset: each cabinet's own
                       payload answers (only the boot goes here)
  --help               this

The cabinet points its title server at this program: WAL_ALLS_TITLE_HOST=http://<host>:<port>/310/
in its userprofiles/alls/initial-d-the-arcade-season-5.yaml (the game posts to
<host>initiald/<category>/<endpoint>).";

/// The cabinets' virtual router: `--router`, else the profile's `WAL_ALLS_SUBNET` /
/// `WAL_ALLS_ROUTER` (192.168.158.0 and .254 in every ALLS profile here).
fn router_from(args: Option<String>) -> Ipv4Addr {
    let asked = args
        .or_else(|| std::env::var("WAL_IDACD_ROUTER").ok())
        .or_else(|| {
            let subnet = std::env::var("WAL_ALLS_SUBNET").unwrap_or_else(|_| String::from("192.168.158.0"));
            let last = std::env::var("WAL_ALLS_ROUTER").unwrap_or_else(|_| String::from("254"));
            let mut o = subnet.trim().split('.').take(3).collect::<Vec<_>>();
            if o.len() == 3 {
                o.push(last.trim());
                Some(o.join("."))
            } else {
                None
            }
        })
        .unwrap_or_else(|| String::from("192.168.158.254"));
    asked.trim().parse().unwrap_or(Ipv4Addr::new(192, 168, 158, 254))
}

fn main() {
    let mut bind = String::from("0.0.0.0:31080");
    let mut players = String::from("players");
    let mut router = None;
    let mut api = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => bind = args.next().unwrap_or_default(),
            "--players" => players = args.next().unwrap_or_default(),
            "--router" => router = args.next(),
            "--api" => api = args.next(),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            other => {
                eprintln!("wal-idacd: unknown argument {other}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = std::fs::create_dir_all(&players) {
        eprintln!("wal-idacd: {players}: {e}");
        std::process::exit(1);
    }
    let players = std::fs::canonicalize(&players).map(|p| p.to_string_lossy().into_owned()).unwrap_or(players);
    idac::set_dir(&players);
    let router = router_from(router);
    netenv::set_router(router.octets());
    let api = api.map(|a| a.trim().trim_end_matches('/').to_string()).filter(|a| !a.is_empty());
    if let Some(api) = &api {
        *API.lock().unwrap_or_else(|e| e.into_inner()) = Some(api.clone());
    }
    let listener = match TcpListener::bind(&bind) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("wal-idacd: {bind}: {e}");
            std::process::exit(1);
        }
    };
    match &api {
        Some(api) => log!("idacd: Initial D THE ARCADE's game server on {bind}, the players in {players}, the cabinets' API http://{api}/"),
        None => log!("idacd: Initial D THE ARCADE's game server on {bind}, the players in {players}, the cabinets' router {router} (their own payloads answer the cards)"),
    }
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = idac::client(stream);
        });
    }
}
