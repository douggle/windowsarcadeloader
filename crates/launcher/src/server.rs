//! TCP server the game payload connects to (127.0.0.1 only).

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use wal_protocol::{InputFrame, Message, Output, VERSION};

pub struct Server {
    clients: Arc<Mutex<Vec<TcpStream>>>,
    last: Arc<Mutex<InputFrame>>,
    outputs: Receiver<Output>,
    relaunch: Arc<Mutex<Option<String>>>,
    camera_seq: Arc<AtomicU32>,
}

/// Sends camera frames to the game ([`Message::Camera`]), from the capture thread.
#[derive(Clone)]
pub struct CameraSender {
    clients: Arc<Mutex<Vec<TcpStream>>>,
    seq: Arc<AtomicU32>,
}

impl CameraSender {
    /// One RGB32 frame, in the chunks the wire format's 16-bit length needs. Dropped while no
    /// game is connected (the payload connects when the game starts).
    pub fn send(&self, width: u16, height: u16, frame: &[u8]) {
        let mut clients = self.clients.lock().unwrap();
        if clients.is_empty() {
            return;
        }
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        for chunk in wal_protocol::camera_chunks(seq, width, height, frame) {
            let bytes = Message::Camera(chunk).encode();
            clients.retain_mut(|c| c.write_all(&bytes).is_ok());
        }
    }
}

impl Server {
    pub fn start(port: u16) -> Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", port)).with_context(|| format!("binding 127.0.0.1:{port}"))?;
        let clients: Arc<Mutex<Vec<TcpStream>>> = Arc::default();
        let last: Arc<Mutex<InputFrame>> = Arc::default();
        let (c, l) = (clients.clone(), last.clone());
        let (tx, outputs) = channel();
        let relaunch: Arc<Mutex<Option<String>>> = Arc::default();
        let r = relaunch.clone();
        let camera_seq: Arc<AtomicU32> = Arc::default();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_nodelay(true);
                let mut writer = match stream.try_clone() {
                    Ok(w) => w,
                    Err(_) => continue,
                };
                let hello = Message::Hello { version: VERSION, name: "wal-launcher".into() };
                let frame = Message::Input(*l.lock().unwrap());
                if writer.write_all(&[hello.encode(), frame.encode()].concat()).is_ok() {
                    c.lock().unwrap().push(writer);
                    let (tx, r) = (tx.clone(), r.clone());
                    std::thread::spawn(move || read_client(stream, tx, r));
                }
            }
        });
        Ok(Server { clients, last, outputs, relaunch, camera_seq })
    }

    /// The camera frames' sender (profile `camera`).
    pub fn camera_sender(&self) -> CameraSender {
        CameraSender { clients: self.clients.clone(), seq: self.camera_seq.clone() }
    }

    pub fn broadcast(&self, frame: &InputFrame) {
        *self.last.lock().unwrap() = *frame;
        let bytes = Message::Input(*frame).encode();
        self.clients.lock().unwrap().retain_mut(|c| c.write_all(&bytes).is_ok());
    }

    /// The touch points to the game (`input.touch`).
    pub fn broadcast_touch(&self, points: &[(u16, u16)]) {
        let bytes = Message::Touch(points.to_vec()).encode();
        self.clients.lock().unwrap().retain_mut(|c| c.write_all(&bytes).is_ok());
    }

    /// Outputs received from the game since the last call.
    pub fn outputs(&self) -> Vec<Output> {
        self.outputs.try_iter().collect()
    }

    /// The game's latest relaunch request (arguments added to the profile's), cleared.
    pub fn take_relaunch(&self) -> Option<String> {
        self.relaunch.lock().unwrap().take()
    }

    /// A relaunch is asked: the game ending is not a crash.
    pub fn relaunch_pending(&self) -> bool {
        self.relaunch.lock().unwrap().is_some()
    }
}

fn read_client(mut stream: TcpStream, outputs: Sender<Output>, relaunch: Arc<Mutex<Option<String>>>) {
    while let Ok(msg) = Message::read_from(&mut stream) {
        match msg {
            Message::Hello { version, name } => eprintln!("server: payload '{name}' connected (protocol v{version})"),
            Message::Output(o) => {
                let _ = outputs.send(o);
            }
            Message::Relaunch { args } => {
                eprintln!("server: relaunch requested: {args}");
                *relaunch.lock().unwrap() = Some(args);
            }
            Message::Input(_) | Message::Touch(_) | Message::Camera(_) => {}
        }
    }
    eprintln!("server: payload disconnected");
}
