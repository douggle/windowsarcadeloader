//! The cabinet's camera, captured on the Linux side (profile `camera`).
//!
//! The game's camera (Mario Kart GP DX's NamCam) is emulated in the payload as a Media
//! Foundation device, but Wine has no video capture device to give it and its DirectShow
//! SampleGrabber crashes the graph, so no frames ever reached the game. Here the launcher opens
//! the V4L2 device itself, converts each frame to RGB32 and sends it to the payload
//! ([`wal_protocol::Message::Camera`]): the payload's Media Foundation objects hand the frames to
//! the game, whatever Wine does with capture devices.
//!
//! `device` is a path (`/dev/video6`) or part of the device's name, case insensitive
//! ("1080P Pro Stream"): the first `/dev/videoN` whose name contains it.

use std::fs::OpenOptions;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use crate::config::CameraConfig;

// ------------------------------------------------------------------ V4L2 ABI (videodev2.h)

/// `struct v4l2_capability`
#[repr(C)]
#[derive(Clone, Copy)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

impl Default for Capability {
    fn default() -> Self {
        Self { driver: [0; 16], card: [0; 32], bus_info: [0; 32], version: 0, capabilities: 0, device_caps: 0, reserved: [0; 3] }
    }
}

/// `struct v4l2_pix_format`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    priv_flags: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
union FormatUnion {
    pix: PixFormat,
    raw: [u8; 200],
}

/// `struct v4l2_format`: the union is 200 bytes, as in the kernel
#[repr(C)]
struct Format {
    type_: u32,
    pad: u32,
    fmt: FormatUnion,
}

impl Default for Format {
    fn default() -> Self {
        Self { type_: 0, pad: 0, fmt: FormatUnion { raw: [0; 200] } }
    }
}

impl Format {
    fn pix(&self) -> PixFormat {
        unsafe { self.fmt.pix }
    }

    fn pix_mut(&mut self) -> &mut PixFormat {
        unsafe { &mut self.fmt.pix }
    }
}

/// `struct v4l2_requestbuffers`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RequestBuffers {
    count: u32,
    type_: u32,
    memory: u32,
    capabilities: u32,
    reserved: [u32; 1],
}

/// `struct v4l2_timecode`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timecode {
    type_: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

/// `struct v4l2_buffer` (its `m` union's `offset` member, the one mmap uses)
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Buffer {
    index: u32,
    type_: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp_sec: i64,
    timestamp_usec: i64,
    timecode: Timecode,
    sequence: u32,
    memory: u32,
    offset: u32,
    offset_pad: u32,
    length: u32,
    reserved2: u32,
    request_fd: i32,
    request_pad: u32,
}

const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

/// `_IOC(dir, 'V', nr, size)`, Linux's ioctl number layout.
const fn vidioc(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((b'V' as u32) << 8) | nr | ((size as u32) << 16)) as libc::c_ulong
}

const VIDIOC_QUERYCAP: libc::c_ulong = vidioc(IOC_READ, 0, size_of::<Capability>());
const VIDIOC_S_FMT: libc::c_ulong = vidioc(IOC_WRITE | IOC_READ, 5, size_of::<Format>());
const VIDIOC_REQBUFS: libc::c_ulong = vidioc(IOC_WRITE | IOC_READ, 8, size_of::<RequestBuffers>());
const VIDIOC_QUERYBUF: libc::c_ulong = vidioc(IOC_WRITE | IOC_READ, 9, size_of::<Buffer>());
const VIDIOC_QBUF: libc::c_ulong = vidioc(IOC_WRITE | IOC_READ, 15, size_of::<Buffer>());
const VIDIOC_DQBUF: libc::c_ulong = vidioc(IOC_WRITE | IOC_READ, 17, size_of::<Buffer>());
const VIDIOC_STREAMON: libc::c_ulong = vidioc(IOC_WRITE, 18, 4);
const VIDIOC_STREAMOFF: libc::c_ulong = vidioc(IOC_WRITE, 19, 4);

const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const FIELD_NONE: u32 = 1;

/// `V4L2_PIX_FMT_YUYV`, `V4L2_PIX_FMT_RGB24`
const FOURCC_YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const FOURCC_RGB24: u32 = u32::from_le_bytes(*b"RGB3");

const NB_BUFFERS: u32 = 4;

fn ioctl(fd: i32, request: libc::c_ulong, arg: &mut impl Sized, what: &str) -> anyhow::Result<()> {
    // SAFETY: every request above takes a pointer to its own struct, which is what `arg` is.
    let r = unsafe { libc::ioctl(fd, request, arg as *mut _) };
    if r < 0 {
        return Err(anyhow::anyhow!("{what}: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// The camera's device node: `device` as a path, else the first `/dev/videoN` whose V4L2 name
/// contains it (case insensitive). Empty: the first camera node that is not a Rift sensor.
pub fn locate(device: &str) -> Option<PathBuf> {
    let device = device.trim();
    if device.starts_with('/') {
        let path = Path::new(device);
        return path.exists().then(|| path.to_path_buf());
    }
    let wanted = device.to_ascii_lowercase();
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/sys/class/video4linux")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    nodes.sort();
    for node in nodes {
        let Ok(name) = std::fs::read_to_string(node.join("name")) else { continue };
        let name = name.trim();
        let matches = if wanted.is_empty() { !name.to_ascii_lowercase().contains("rift") } else { name.to_ascii_lowercase().contains(&wanted) };
        if !matches {
            continue;
        }
        let Some(node_name) = node.file_name() else { continue };
        let dev = Path::new("/dev").join(node_name);
        if dev.exists() {
            return Some(dev);
        }
    }
    None
}

/// Opens the camera in a thread; each frame (RGB32, `width * height * 4` bytes) goes to `sink`
/// with its size. The thread ends when the device does.
pub fn start<F>(config: &CameraConfig, mut sink: F)
where
    F: FnMut(u16, u16, &[u8]) + Send + 'static,
{
    let Some(path) = locate(&config.device) else {
        eprintln!("camera: no camera found (device {:?})", config.device);
        return;
    };
    let (width, height, fps) = (config.width.max(16), config.height.max(16), config.fps.max(1));
    eprintln!("camera: {} ({width}x{height} at {fps} fps) -> the game's payload", path.display());
    std::thread::spawn(move || {
        if let Err(e) = capture(&path, width, height, fps, &mut sink) {
            eprintln!("camera: {}: {e:#}", path.display());
        }
    });
}

/// One frame converted to RGB32: `width * height * 4` bytes, top row first.
fn to_rgb32(format: u32, width: u32, height: u32, data: &[u8], out: &mut Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    out.clear();
    out.resize(w * h * 4, 0xff);
    match format {
        FOURCC_RGB24 => {
            for (i, px) in out.chunks_exact_mut(4).enumerate() {
                let at = i * 3;
                if at + 2 < data.len() {
                    px[0] = data[at];
                    px[1] = data[at + 1];
                    px[2] = data[at + 2];
                }
            }
        }
        // YUYV: four bytes hold two pixels (Y0 U Y1 V)
        _ => {
            for (row, line) in out.chunks_exact_mut(w * 4).enumerate() {
                for (x, px) in line.chunks_exact_mut(4).enumerate() {
                    let at = (row * w + x / 2 * 2) * 2;
                    let (y0, u, y1, v) = match (data.get(at), data.get(at + 1), data.get(at + 2), data.get(at + 3)) {
                        (Some(&y0), Some(&u), Some(&y1), Some(&v)) => (y0, u, y1, v),
                        _ => (0, 128, 0, 128),
                    };
                    let y = if x % 2 == 0 { y0 } else { y1 };
                    let c = y as i32 - 16;
                    let d = u as i32 - 128;
                    let e = v as i32 - 128;
                    px[0] = ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
                    px[1] = ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
                    px[2] = ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
                }
            }
        }
    }
}

/// Requests `width`x`height`, mmaps the buffers and streams frames to `sink`.
fn capture(path: &Path, width: u32, height: u32, fps: u32, sink: &mut impl FnMut(u16, u16, &[u8])) -> anyhow::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let fd = file.as_raw_fd();

    let mut capability = Capability::default();
    ioctl(fd, VIDIOC_QUERYCAP, &mut capability, "VIDIOC_QUERYCAP")?;
    let card = String::from_utf8_lossy(&capability.card);
    let card = card.trim_end_matches('\0');

    let mut format = Format::default();
    format.type_ = BUF_TYPE_VIDEO_CAPTURE;
    {
        let pix = format.pix_mut();
        pix.width = width;
        pix.height = height;
        pix.pixelformat = FOURCC_YUYV;
        pix.field = FIELD_NONE;
    }
    // a driver may refuse YUYV: try RGB24 before giving up
    if ioctl(fd, VIDIOC_S_FMT, &mut format, "VIDIOC_S_FMT (YUYV)").is_err() {
        *format.pix_mut() = PixFormat { width, height, pixelformat: FOURCC_RGB24, field: FIELD_NONE, ..Default::default() };
        ioctl(fd, VIDIOC_S_FMT, &mut format, "VIDIOC_S_FMT (RGB24)")?;
    }
    let pix = format.pix();
    let (w, h) = (pix.width, pix.height);
    let fourcc = pix.pixelformat;
    eprintln!(
        "camera: {card}: {w}x{h} {}",
        match fourcc {
            FOURCC_YUYV => "YUYV".to_string(),
            FOURCC_RGB24 => "RGB24".to_string(),
            other => format!("{other:#010x}"),
        }
    );

    let mut request = RequestBuffers { count: NB_BUFFERS, type_: BUF_TYPE_VIDEO_CAPTURE, memory: MEMORY_MMAP, ..Default::default() };
    ioctl(fd, VIDIOC_REQBUFS, &mut request, "VIDIOC_REQBUFS")?;
    if request.count == 0 {
        anyhow::bail!("the driver gave no capture buffers");
    }

    struct Mapping {
        ptr: *mut libc::c_void,
        len: usize,
    }
    let mut mappings: Vec<Mapping> = Vec::with_capacity(request.count as usize);
    for index in 0..request.count {
        let mut buffer = Buffer { type_: BUF_TYPE_VIDEO_CAPTURE, memory: MEMORY_MMAP, index, ..Default::default() };
        ioctl(fd, VIDIOC_QUERYBUF, &mut buffer, "VIDIOC_QUERYBUF")?;
        let len = buffer.length as usize;
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, buffer.offset as i64)
        };
        if ptr == libc::MAP_FAILED {
            anyhow::bail!("mmap: {}", std::io::Error::last_os_error());
        }
        mappings.push(Mapping { ptr, len });
        ioctl(fd, VIDIOC_QBUF, &mut buffer, "VIDIOC_QBUF")?;
    }

    let mut stream: libc::c_int = BUF_TYPE_VIDEO_CAPTURE as libc::c_int;
    ioctl(fd, VIDIOC_STREAMON, &mut stream, "VIDIOC_STREAMON")?;

    let mut frame: Vec<u8> = Vec::new();
    let mut grabbed: u64 = 0;
    // the game's rate: a camera running faster has its extra frames dropped here
    let interval = std::time::Duration::from_millis(1000 / fps as u64);
    let mut last_sent = std::time::Instant::now() - interval;
    loop {
        let mut buffer = Buffer { type_: BUF_TYPE_VIDEO_CAPTURE, memory: MEMORY_MMAP, ..Default::default() };
        if let Err(e) = ioctl(fd, VIDIOC_DQBUF, &mut buffer, "VIDIOC_DQBUF") {
            let _ = ioctl(fd, VIDIOC_STREAMOFF, &mut stream, "VIDIOC_STREAMOFF");
            for m in &mappings {
                unsafe { libc::munmap(m.ptr, m.len) };
            }
            return Err(e);
        }
        let index = buffer.index as usize;
        let used = (if buffer.bytesused == 0 { buffer.length } else { buffer.bytesused } as usize).min(mappings.get(index).map_or(0, |m| m.len));
        if let Some(mapping) = mappings.get(index).filter(|_| last_sent.elapsed() >= interval) {
            // SAFETY: the driver owns this buffer until QBUF; it is at least `used` bytes.
            let data = unsafe { std::slice::from_raw_parts(mapping.ptr as *const u8, used) };
            to_rgb32(fourcc, w, h, data, &mut frame);
            sink(w as u16, h as u16, &frame);
            last_sent = std::time::Instant::now();
            grabbed += 1;
            if grabbed == 1 {
                eprintln!("camera: first frame ({used} bytes {fourcc:#010x} -> {} bytes RGB32)", frame.len());
            }
        }
        ioctl(fd, VIDIOC_QBUF, &mut buffer, "VIDIOC_QBUF")?;
    }
}
