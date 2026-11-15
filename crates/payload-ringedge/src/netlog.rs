//! The cabinet link's datagrams, logged (`WAL_RINGEDGE_NETLOG=1`, on when `WAL_RINGEDGE_PAIR`
//! is set): whether two cabinets find each other is otherwise invisible — the game's network
//! init happens in its own sockets, and a cabinet that hears nothing looks like one that never
//! sent anything.
//!
//! Hooked in the game (`ws2_32.dll`): `sendto` / `WSASendTo` (each datagram out: the address, its
//! size and the start of its bytes), `recvfrom` / `WSARecvFrom` (each datagram in), `send` /
//! `recv` on connected sockets, `bind` (the port a socket listens on) and `connect` (the peer of
//! a connected socket). Each peer met is logged once as it appears, and counts of datagrams and
//! peers follow as the log fills, so a two-cabinet test shows whether the cabinets exchange
//! anything at all:
//!
//! ```text
//! netlog: bind port 40100 -> 0
//! netlog: sendto 192.168.1.189:40100 48 bytes 00 01 02 00 ...
//! netlog: first peer 192.168.1.189:40100 (out)
//! netlog: recvfrom 192.168.1.189:40100 48 bytes 00 02 ...
//! ```
//!
//! `WAL_RINGEDGE_NETLOG=0` turns it off (the log stays small for a cabinet alone).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use wal_payload_common::{iat, log};

/// A socket's buffers (`WSABUF`).
#[repr(C)]
struct WsaBuf {
    len: u32,
    buf: *mut u8,
}

static SEND_TO: AtomicUsize = AtomicUsize::new(0);
static RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static WSA_SEND_TO: AtomicUsize = AtomicUsize::new(0);
static WSA_RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static SEND: AtomicUsize = AtomicUsize::new(0);
static RECV: AtomicUsize = AtomicUsize::new(0);
static BIND: AtomicUsize = AtomicUsize::new(0);
static CONNECT: AtomicUsize = AtomicUsize::new(0);
static SOCKET: AtomicUsize = AtomicUsize::new(0);
static WSA_SOCKET_W: AtomicUsize = AtomicUsize::new(0);
static WSA_SOCKET_A: AtomicUsize = AtomicUsize::new(0);
static DATAGRAMS: AtomicUsize = AtomicUsize::new(0);
/// Sockets opened: the first [`SOCKETS`] logged, then one in [`EVERY_SOCKET`] (a game that probes
/// in a loop fills the log otherwise).
static SOCKETS_OPENED: AtomicUsize = AtomicUsize::new(0);
/// The peers met: (address:port, out) logged once each (the first 16).
static PEERS: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
/// Connected sockets' peers: (socket handle, address:port).
static CONNECTED: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());

fn endpoint(address: *const u8, length: i32) -> Option<(String, [u8; 4], u16)> {
    if address.is_null() || length < 8 {
        return None;
    }
    let a = unsafe { std::slice::from_raw_parts(address, 8) };
    if a[0] != 2 {
        return None;
    }
    let port = u16::from_be_bytes([a[2], a[3]]);
    let ip = [a[4], a[5], a[6], a[7]];
    Some((format!("{}.{}.{}.{}:{port}", ip[0], ip[1], ip[2], ip[3]), ip, port))
}

/// The first bytes of a datagram: hex, then what reads as text.
fn preview(buf: *const u8, len: i32) -> String {
    if buf.is_null() || len <= 0 {
        return String::new();
    }
    let n = (len as usize).min(32);
    let bytes = unsafe { std::slice::from_raw_parts(buf, n) };
    let mut text = String::with_capacity(n * 3 + 4);
    for b in bytes {
        text.push_str(&format!("{b:02x} "));
    }
    if len as usize > n {
        text.push_str("... ");
    }
    let ascii: String = bytes.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
    text.push('"');
    text.push_str(&ascii);
    text.push('"');
    text
}

/// Whether a datagram of this one is logged: the first [`FULL`], then one in [`EVERY`].
const FULL: usize = 200;
const EVERY: usize = 50;

fn should_log() -> bool {
    let n = DATAGRAMS.fetch_add(1, Ordering::Relaxed);
    n < FULL || n % EVERY == 0
}

const SOCKETS: usize = 20;
const EVERY_SOCKET: usize = 200;

fn socket_log() -> bool {
    let n = SOCKETS_OPENED.fetch_add(1, Ordering::Relaxed);
    n < SOCKETS || n % EVERY_SOCKET == 0
}

/// A peer met for the first time (the first 16), logged once: the cabinets seeing each other
/// means these both ways.
fn peer(name: &str, out: bool) {
    let mut peers = PEERS.lock().unwrap();
    if peers.len() >= 16 || peers.iter().any(|(p, o)| p == name && *o == out) {
        return;
    }
    peers.push((name.to_string(), out));
    log!("netlog: first peer {name} ({})", if out { "out" } else { "in" });
}

fn connected(socket: usize) -> Option<String> {
    CONNECTED.lock().unwrap().iter().find(|(s, _)| *s == socket).map(|(_, p)| p.clone())
}

/// A socket opened: none at all means the game's network is not Winsock's (the cabinet's own
/// service or driver does it), and the datagram log cannot see it.
unsafe extern "system" fn socket(af: i32, kind: i32, protocol: i32) -> usize {
    type F = unsafe extern "system" fn(i32, i32, i32) -> usize;
    let real: F = unsafe { std::mem::transmute(SOCKET.load(Ordering::Relaxed)) };
    let s = unsafe { real(af, kind, protocol) };
    if socket_log() {
        log!("netlog: socket af={af} type={kind} protocol={protocol} -> {s}");
    }
    s
}

unsafe extern "system" fn wsa_socket_w(af: i32, kind: i32, protocol: i32, info: *const u8, group: u32, flags: u32) -> usize {
    type F = unsafe extern "system" fn(i32, i32, i32, *const u8, u32, u32) -> usize;
    let real: F = unsafe { std::mem::transmute(WSA_SOCKET_W.load(Ordering::Relaxed)) };
    let s = unsafe { real(af, kind, protocol, info, group, flags) };
    if socket_log() {
        log!("netlog: WSASocketW af={af} type={kind} protocol={protocol} -> {s}");
    }
    s
}

unsafe extern "system" fn wsa_socket_a(af: i32, kind: i32, protocol: i32, info: *const u8, group: u32, flags: u32) -> usize {
    type F = unsafe extern "system" fn(i32, i32, i32, *const u8, u32, u32) -> usize;
    let real: F = unsafe { std::mem::transmute(WSA_SOCKET_A.load(Ordering::Relaxed)) };
    let s = unsafe { real(af, kind, protocol, info, group, flags) };
    if socket_log() {
        log!("netlog: WSASocketA af={af} type={kind} protocol={protocol} -> {s}");
    }
    s
}

unsafe extern "system" fn bind(socket: usize, address: *const u8, length: i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *const u8, i32) -> i32;
    let real: F = unsafe { std::mem::transmute(BIND.load(Ordering::Relaxed)) };
    let r = unsafe { real(socket, address, length) };
    if let Some((name, _, _)) = endpoint(address, length) {
        log!("netlog: bind port {name} -> {r}");
    }
    r
}

unsafe extern "system" fn connect(socket: usize, address: *const u8, length: i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *const u8, i32) -> i32;
    let real: F = unsafe { std::mem::transmute(CONNECT.load(Ordering::Relaxed)) };
    let r = unsafe { real(socket, address, length) };
    if let Some((name, _, _)) = endpoint(address, length) {
        if r == 0 {
            {
                let mut peers = CONNECTED.lock().unwrap();
                peers.retain(|(s, _)| *s != socket);
                peers.push((socket, name.clone()));
            }
            log!("netlog: connect {name}");
            peer(&name, true);
        } else {
            // a cabinet looking for its pair that cannot reach it: the attempt matters
            log!("netlog: connect {name} failed: {}", std::io::Error::last_os_error());
        }
    }
    r
}

unsafe extern "system" fn send_to(_socket: usize, buf: *const u8, len: i32, flags: i32, to: *const u8, to_len: i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *const u8, i32, i32, *const u8, i32) -> i32;
    let real: F = unsafe { std::mem::transmute(SEND_TO.load(Ordering::Relaxed)) };
    let r = unsafe { real(_socket, buf, len, flags, to, to_len) };
    if let Some((name, _, _)) = endpoint(to, to_len) {
        peer(&name, true);
        if r < 0 {
            log!("netlog: sendto {name} {len} bytes failed: {}", std::io::Error::last_os_error());
        } else if should_log() {
            log!("netlog: sendto {name} {len} bytes ({r} sent) {}", preview(buf, len));
        }
    }
    r
}

unsafe extern "system" fn recv_from(_socket: usize, buf: *mut u8, len: i32, flags: i32, from: *mut u8, from_len: *mut i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *mut u8, i32, i32, *mut u8, *mut i32) -> i32;
    let real: F = unsafe { std::mem::transmute(RECV_FROM.load(Ordering::Relaxed)) };
    let r = unsafe { real(_socket, buf, len, flags, from, from_len) };
    if r > 0 && !from.is_null() && !from_len.is_null() && unsafe { *from_len } >= 8 {
        if let Some((name, _, _)) = endpoint(from, unsafe { *from_len }) {
            peer(&name, false);
            if should_log() {
                log!("netlog: recvfrom {name} {r} bytes {}", preview(buf, r));
            }
        }
    }
    r
}

unsafe extern "system" fn wsa_send_to(
    _socket: usize,
    buffers: *const WsaBuf,
    count: u32,
    sent: *mut u32,
    _flags: u32,
    to: *const u8,
    to_len: i32,
    _overlapped: *mut std::ffi::c_void,
    _completion: *const std::ffi::c_void,
) -> i32 {
    type F = unsafe extern "system" fn(usize, *const WsaBuf, u32, *mut u32, u32, *const u8, i32, *mut std::ffi::c_void, *const std::ffi::c_void) -> i32;
    let real: F = unsafe { std::mem::transmute(WSA_SEND_TO.load(Ordering::Relaxed)) };
    let r = unsafe { real(_socket, buffers, count, sent, _flags, to, to_len, _overlapped, _completion) };
    if !buffers.is_null()
        && let Some((name, _, _)) = endpoint(to, to_len)
    {
        peer(&name, true);
        if r != 0 {
            log!("netlog: WSASendTo {name} failed: {}", std::io::Error::last_os_error());
        } else if should_log() {
            let b = unsafe { &*buffers };
            log!("netlog: WSASendTo {name} {} bytes {}", b.len, preview(b.buf, b.len as i32));
        }
    }
    r
}

unsafe extern "system" fn wsa_recv_from(
    _socket: usize,
    buffers: *mut WsaBuf,
    count: u32,
    received: *mut u32,
    flags: *mut u32,
    from: *mut u8,
    from_len: *mut i32,
    _overlapped: *mut std::ffi::c_void,
    _completion: *const std::ffi::c_void,
) -> i32 {
    type F = unsafe extern "system" fn(usize, *mut WsaBuf, u32, *mut u32, *mut u32, *mut u8, *mut i32, *mut std::ffi::c_void, *const std::ffi::c_void) -> i32;
    let real: F = unsafe { std::mem::transmute(WSA_RECV_FROM.load(Ordering::Relaxed)) };
    let r = unsafe { real(_socket, buffers, count, received, flags, from, from_len, _overlapped, _completion) };
    if r == 0 && !received.is_null() && unsafe { *received } > 0 && !from.is_null() && !from_len.is_null() && unsafe { *from_len } >= 8 {
        if let Some((name, _, _)) = endpoint(from, unsafe { *from_len }) {
            peer(&name, false);
            if should_log() {
                let b = unsafe { &*buffers };
                log!("netlog: WSARecvFrom {name} {} bytes {}", unsafe { *received }, preview(b.buf, b.len as i32));
            }
        }
    }
    r
}

unsafe extern "system" fn send(socket: usize, buf: *const u8, len: i32, flags: i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *const u8, i32, i32) -> i32;
    let real: F = unsafe { std::mem::transmute(SEND.load(Ordering::Relaxed)) };
    let r = unsafe { real(socket, buf, len, flags) };
    if r >= 0
        && let Some(peer) = connected(socket)
        && should_log()
    {
        log!("netlog: send {peer} {len} bytes ({r} sent) {}", preview(buf, len));
    }
    r
}

unsafe extern "system" fn recv(socket: usize, buf: *mut u8, len: i32, flags: i32) -> i32 {
    type F = unsafe extern "system" fn(usize, *mut u8, i32, i32) -> i32;
    let real: F = unsafe { std::mem::transmute(RECV.load(Ordering::Relaxed)) };
    let r = unsafe { real(socket, buf, len, flags) };
    if r > 0
        && let Some(peer) = connected(socket)
        && should_log()
    {
        log!("netlog: recv {peer} {r} bytes {}", preview(buf, r));
    }
    r
}

/// `WAL_RINGEDGE_NETLOG`: "1" (or unset with `WAL_RINGEDGE_PAIR` set), "0" off.
pub(crate) fn init() {
    let on = match std::env::var("WAL_RINGEDGE_NETLOG").map(|v| v.trim().to_string()) {
        Ok(v) if !v.is_empty() => v != "0",
        _ => std::env::var("WAL_RINGEDGE_PAIR").is_ok_and(|p| !p.trim().is_empty()),
    };
    if !on {
        return;
    }
    log!(
        "netlog: the cabinet link's datagrams (peer {})",
        std::env::var("WAL_RINGEDGE_PAIR").unwrap_or_else(|_| "none".into())
    );
    let exe = iat::game_module();
    // imported by ordinal first (as the game's amLib imports them), else by name
    let hooks: [(u16, &str, usize, &AtomicUsize); 11] = [
        (2, "bind", bind as *const () as usize, &BIND),
        (4, "connect", connect as *const () as usize, &CONNECT),
        (16, "recv", recv as *const () as usize, &RECV),
        (17, "recvfrom", recv_from as *const () as usize, &RECV_FROM),
        (19, "send", send as *const () as usize, &SEND),
        (20, "sendto", send_to as *const () as usize, &SEND_TO),
        (23, "socket", socket as *const () as usize, &SOCKET),
        (0, "WSASocketW", wsa_socket_w as *const () as usize, &WSA_SOCKET_W),
        (0, "WSASocketA", wsa_socket_a as *const () as usize, &WSA_SOCKET_A),
        (0, "WSASendTo", wsa_send_to as *const () as usize, &WSA_SEND_TO),
        (0, "WSARecvFrom", wsa_recv_from as *const () as usize, &WSA_RECV_FROM),
    ];
    let mut hooked: Vec<&str> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for (ordinal, name, f, slot) in hooks {
        // the game's amLib imports Winsock 2's functions by ordinal, so by ordinal first, then
        // by name, then the 16-bit sockets library's forwarding
        let orig = if ordinal > 0 {
            unsafe { iat::hook_ordinal(exe, "WS2_32.dll", ordinal, f) }.or_else(|| unsafe { iat::hook("ws2_32.dll", name, f) })
        } else {
            unsafe { iat::hook("ws2_32.dll", name, f) }
        }
        .or_else(|| (ordinal > 0).then(|| unsafe { iat::hook("wsock32.dll", name, f) }).flatten())
        // the overlapped functions live in mswsock for some games
        .or_else(|| unsafe { iat::hook("mswsock.dll", name, f) });
        match orig {
            Some(orig) => {
                slot.store(orig, Ordering::Relaxed);
                hooked.push(name);
            }
            None => missing.push(name),
        }
    }
    if !hooked.is_empty() {
        log!("netlog: hooked {}", hooked.join(", "));
    }
    if !missing.is_empty() {
        log!("netlog: not imported: {}", missing.join(", "));
    }
}
