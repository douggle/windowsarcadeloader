//! The cabinet's NamCam for Mario Kart GP DX, from a real USB camera.
//!
//! The game takes the players' photos with Media Foundation (`MF.dll!MFEnumDeviceSources`,
//! `MFReadWrite.dll!MFCreateSourceReaderFromMediaSource`), which Wine implements without any
//! video capture device: the enumeration is empty, the boot check polls its camera state for
//! ~600 frames and raises E??=0x47 ("namcam error") on the error screen.
//!
//! This module supplies that device. The game executable's two imports are hooked: the first
//! returns one [`Activate`] object, the second a [`Reader`] delivering RGB32 samples.
//!
//! The frames are captured on the Linux side: the launcher opens the camera through V4L2 and
//! sends each frame to the payload ([`wal_protocol::Message::Camera`]), which arrives here at
//! [`on_frame`] and is handed to the game as the reader's samples. Wine's own capture path, an
//! in-process DirectShow graph, stays as an experiment (`WAL_NAMCOES3_CAMERA_CAPTURE=1`): its
//! SampleGrabber crashes the graph, which is why the frames come from the launcher instead.
//!
//! `WAL_NAMCOES3_CAMERA=0` leaves the game on Wine's (empty) Media Foundation. The camera the
//! launcher captures is the profile's `camera` (`camera.device`: part of its name, or a
//! `/dev/videoN`); `WAL_NAMCOES3_CAMERA_DEVICE` only picks it for the experimental in-Wine graph
//! (default there: the first device that is not a Rift sensor or a Sinden lightgun's).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::core::GUID;

use wal_payload_common::{iat, log};

type P = *mut c_void;
type HRESULT = i32;

const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002_u32 as i32;
const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001_u32 as i32;
const E_INVALIDARG: HRESULT = 0x8007_0057_u32 as i32;
const MF_E_ATTRIBUTENOTFOUND: HRESULT = 0xC00D_36E6_u32 as i32;
const MF_E_NO_MORE_TYPES: HRESULT = 0xC00D_36B9_u32 as i32;
const CLSCTX_INPROC_SERVER: u32 = 1;

const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
const IID_ICREATE_DEV_ENUM: GUID = GUID::from_u128(0x29840822_5b84_11d0_bd3b_00a0c911ce86);
const CLSID_VIDEO_INPUT_DEVICE_CATEGORY: GUID = GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);
const IID_IPROPERTY_BAG: GUID = GUID::from_u128(0x55272a00_42cb_11ce_8135_00aa004bb851);
const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const CLSID_FILTER_GRAPH: GUID = GUID::from_u128(0xe436ebb3_524f_11ce_9f53_0020af0ba770);
const IID_IGRAPH_BUILDER: GUID = GUID::from_u128(0x56a868a9_0ad4_11ce_b03a_0020af0ba770);
const IID_IBASE_FILTER: GUID = GUID::from_u128(0x56a86895_0ad4_11ce_b03a_0020af0ba770);
const CLSID_SAMPLE_GRABBER: GUID = GUID::from_u128(0xc1f400a0_3f08_11d3_9f0b_006008039e37);
const IID_ISAMPLE_GRABBER: GUID = GUID::from_u128(0x6b652fff_11fe_4fce_92ad_0266b5d7c78f);
const CLSID_NULL_RENDERER: GUID = GUID::from_u128(0xc1f400a4_3f08_11d3_9f0b_006008039e37);
const IID_IAM_STREAM_CONFIG: GUID = GUID::from_u128(0xc6e13340_30ac_11d0_a18c_00a0c9118956);
const IID_IMEDIA_CONTROL: GUID = GUID::from_u128(0x56a868b1_0ad4_11ce_b03a_0020af0ba770);
const IID_IMFMEDIASOURCE: GUID = GUID::from_u128(0x279a808d_aec7_40c8_9c27_a6b492c3accc);
const IID_IMFSOURCE_READER: GUID = GUID::from_u128(0x70ae66f2_c809_4e4f_8916_bd5bd4b71ce0);
const IID_IMFACTIVATE: GUID = GUID::from_u128(0x7fee9e9a_899a_45a6_89c2_24e9b2c1b4db);
const IID_IMFATTRIBUTES: GUID = GUID::from_u128(0x2cd2d921_c447_44a7_a13b_4adfc1524a11);
const IID_IMFSAMPLE: GUID = GUID::from_u128(0xc40a00f2_b93a_4d80_ae8c_5a1c634f58e4);

// DirectShow media types
const MEDIATYPE_VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00aa00389b71);
const MEDIASUBTYPE_RGB24: GUID = GUID::from_u128(0xe436eb7d_524f_11ce_9f53_0020af0ba770);
const MEDIASUBTYPE_RGB32: GUID = GUID::from_u128(0xe436eb7e_524f_11ce_9f53_0020af0ba770);
const MEDIASUBTYPE_YUY2: GUID = GUID::from_u128(0x32595559_0000_0010_8000_00aa00389b71);
const FORMAT_VIDEOINFO: GUID = GUID::from_u128(0x05589f80_c356_11ce_bf01_00aa0055595a);

// Media Foundation types and attributes
const MFMEDIATYPE_VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00aa00389b71);
const MFVIDEOFORMAT_RGB32: GUID = GUID::from_u128(0x00000016_0000_0010_8000_00aa00389b71);
const MF_MT_MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const MF_MT_SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const MF_MT_FRAME_SIZE: GUID = GUID::from_u128(0x1652c33d_d6b2_4012_b834_72030849a37d);
const MF_MT_FRAME_RATE: GUID = GUID::from_u128(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const MF_MT_DEFAULT_STRIDE: GUID = GUID::from_u128(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const MF_MT_INTERLACE_MODE: GUID = GUID::from_u128(0xe2724bb8_e676_4806_b4b2_a8d6efb44ccd);
const MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE: GUID = GUID::from_u128(0xc60ac5fe_252a_478f_a0ef_bc8fa5f7cad3);
const MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP: GUID = GUID::from_u128(0x8ac3587a_4ae7_42d8_99e0_0a6013eef90f);
const MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME: GUID = GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0);
const MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK: GUID = GUID::from_u128(0x58f0aad8_22bf_4f8a_bb3d_d2c4978c6e2f);

/// A DirectShow-style device interface path, in the shape a USB camera's symbolic link has.
/// The game carries it as the device's identity; it does not open anything by it.
const SYMBOLIC_LINK: &str =
    r"\\?\usb#vid_0c45&pid_6366&mi_00#6&1a2f3b4c&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\global";

/// `VT_LPWSTR`, the type the string attributes report.
const VT_LPWSTR: u32 = 31;
const MF_SOURCE_READER_ASYNC_CALLBACK: GUID = GUID::from_u128(0x1e3dbeac_bb43_4c35_b507_cd644464c965);

/// The camera's frame rate and size requested from it.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const FPS: u32 = 30;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, coinit: u32) -> HRESULT;
    fn CoCreateInstance(clsid: *const GUID, outer: P, ctx: u32, iid: *const GUID, out: *mut P) -> HRESULT;
    fn CoTaskMemAlloc(size: usize) -> P;
    fn CoTaskMemFree(p: P);
}

fn function(dll: &str, name: &str) -> Option<usize> {
    let module = unsafe { LoadLibraryA(format!("{dll}\0").as_ptr()) };
    if module.is_null() {
        return None;
    }
    unsafe { GetProcAddress(module, format!("{name}\0").as_ptr()) }.map(|f| f as usize)
}

unsafe fn method(object: P, slot: usize) -> usize {
    unsafe { *(*(object as *const *const usize)).add(slot) }
}

unsafe fn release(object: P) {
    if !object.is_null() {
        let f: unsafe extern "system" fn(P) -> u32 = unsafe { std::mem::transmute(method(object, 2)) };
        unsafe { f(object) };
    }
}

unsafe fn query(object: P, iid: &GUID) -> Option<P> {
    if object.is_null() {
        return None;
    }
    let f: unsafe extern "system" fn(P, *const GUID, *mut P) -> HRESULT =
        unsafe { std::mem::transmute(method(object, 0)) };
    let mut out: P = std::ptr::null_mut();
    (unsafe { f(object, iid, &mut out) } >= 0 && !out.is_null()).then_some(out)
}

fn guid_eq(a: *const GUID, b: &GUID) -> bool {
    if a.is_null() {
        return false;
    }
    let a = unsafe { &*a };
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

// ---------------------------------------------------------------- the frame store

/// The newest frame from the camera, RGB32, top row first.
static FRAME: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static FRAME_SEQ: AtomicUsize = AtomicUsize::new(0);
static CAPTURE_OK: AtomicBool = AtomicBool::new(false);
static CAPTURE_WIDTH: AtomicUsize = AtomicUsize::new(0);
static CAPTURE_HEIGHT: AtomicUsize = AtomicUsize::new(0);
static START: OnceLock<std::time::Instant> = OnceLock::new();

/// A frame from the launcher's camera (profile `camera`, V4L2 on the Linux side): RGB32, top
/// row first, kept as the reader's newest sample.
fn launcher_frame(width: u32, height: u32, data: &[u8]) {
    if data.is_empty() {
        return;
    }
    static LOGGED: std::sync::Once = std::sync::Once::new();
    LOGGED.call_once(|| log!("camera: frames from the launcher, {width}x{height} RGB32"));
    let mut frame = FRAME.lock().unwrap();
    frame.clear();
    frame.extend_from_slice(data);
    drop(frame);
    CAPTURE_WIDTH.store(width as usize, Ordering::Relaxed);
    CAPTURE_HEIGHT.store(height as usize, Ordering::Relaxed);
    CAPTURE_OK.store(true, Ordering::Relaxed);
    FRAME_SEQ.fetch_add(1, Ordering::Relaxed);
}

/// The camera's pixel size, once open.
fn size() -> (u32, u32) {
    let w = CAPTURE_WIDTH.load(Ordering::Relaxed);
    let h = CAPTURE_HEIGHT.load(Ordering::Relaxed);
    if w == 0 { (WIDTH, HEIGHT) } else { (w as u32, h as u32) }
}

/// `SampleGrabber`'s buffer callback: the frame is YUY2, RGB24 or RGB32; kept as RGB32.
unsafe extern "system" fn on_frame(buffer: *mut c_void, buffer_size: i32, _time: f64, sample_size: i32, _user: usize, _flags: i32) -> HRESULT {
    if buffer.is_null() || buffer_size <= 0 || sample_size <= 0 {
        return S_OK;
    }
    let (w, h) = size();
    let src = unsafe { std::slice::from_raw_parts(buffer as *const u8, buffer_size.max(sample_size) as usize) };
    let mut frame = FRAME.lock().unwrap();
    let needed = (w * h * 4) as usize;
    if frame.len() != needed {
        frame.resize(needed, 0);
    }
    match frame_kind() {
        PixelFormat::Rgb32 => {
            let n = frame.len().min(src.len());
            frame[..n].copy_from_slice(&src[..n]);
        }
        PixelFormat::Rgb24 => {
            for (i, out) in frame.chunks_exact_mut(4).enumerate() {
                let at = i * 3;
                if at + 2 < src.len() {
                    out[0] = src[at];
                    out[1] = src[at + 1];
                    out[2] = src[at + 2];
                    out[3] = 0xff;
                }
            }
        }
        PixelFormat::Yuy2 => {
            let w = w as usize;
            for (row, out) in frame.chunks_exact_mut(w * 4).enumerate() {
                for (x, px) in out.chunks_exact_mut(4).enumerate() {
                    // two pixels per 4 byte macropixel
                    let at = (row * w + x / 2 * 2) * 2;
                    let (y0, u, y1, v) = match (src.get(at), src.get(at + 1), src.get(at + 2), src.get(at + 3)) {
                        (Some(&y0), Some(&u), Some(&y1), Some(&v)) => (y0, u, y1, v),
                        _ => (0, 128, 0, 128),
                    };
                    let (y, u, v) = if x % 2 == 0 { (y0, u, v) } else { (y1, u, v) };
                    let c = y as i32 - 16;
                    let d = u as i32 - 128;
                    let e = v as i32 - 128;
                    let r = (298 * c + 409 * e + 128) >> 8;
                    let g = (298 * c - 100 * d - 208 * e + 128) >> 8;
                    let b = (298 * c + 516 * d + 128) >> 8;
                    px[0] = r.clamp(0, 255) as u8;
                    px[1] = g.clamp(0, 255) as u8;
                    px[2] = b.clamp(0, 255) as u8;
                    px[3] = 0xff;
                }
            }
        }
    }
    FRAME_SEQ.fetch_add(1, Ordering::Relaxed);
    S_OK
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PixelFormat {
    Rgb32,
    Rgb24,
    Yuy2,
}

static PIXEL_FORMAT: Mutex<Option<PixelFormat>> = Mutex::new(None);

fn frame_kind() -> PixelFormat {
    PIXEL_FORMAT.lock().unwrap().unwrap_or(PixelFormat::Rgb24)
}

// ---------------------------------------------------------------- DirectShow capture

/// `AM_MEDIA_TYPE`
#[repr(C)]
struct AmMediaType {
    major: GUID,
    subtype: GUID,
    fixed_size: i32,
    temporal_compression: i32,
    sample_size: u32,
    format_type: GUID,
    unknown: P,
    format_size: u32,
    format: P,
}

/// `VIDEOINFOHEADER` (rcSource, rcTarget, dwBitRate, dwBitErrorRate, AvgTimePerFrame) and the
/// `BITMAPINFOHEADER` after it.
fn video_info(format: PixelFormat) -> Vec<u8> {
    let bits = match format {
        PixelFormat::Rgb32 => 32u16,
        PixelFormat::Rgb24 => 24,
        PixelFormat::Yuy2 => 16,
    };
    let stride = WIDTH * bits as u32 / 8;
    let mut info = vec![0u8; 88];
    info[32..36].copy_from_slice(&(WIDTH * HEIGHT * bits as u32 / 8 * FPS * 8).to_le_bytes()); // dwBitRate
    info[40..48].copy_from_slice(&(10_000_000i64 / FPS as i64).to_le_bytes()); // AvgTimePerFrame
    let bmi = 48;
    info[bmi..bmi + 4].copy_from_slice(&40u32.to_le_bytes());
    info[bmi + 4..bmi + 8].copy_from_slice(&WIDTH.to_le_bytes());
    info[bmi + 8..bmi + 12].copy_from_slice(&HEIGHT.to_le_bytes());
    info[bmi + 12..bmi + 14].copy_from_slice(&1u16.to_le_bytes());
    info[bmi + 14..bmi + 16].copy_from_slice(&bits.to_le_bytes());
    let fourcc: u32 = match format {
        PixelFormat::Yuy2 => u32::from_le_bytes(*b"YUY2"),
        _ => 0,
    };
    info[bmi + 16..bmi + 20].copy_from_slice(&fourcc.to_le_bytes());
    info[bmi + 20..bmi + 24].copy_from_slice(&(stride * HEIGHT).to_le_bytes());
    info
}

fn am_type(format: PixelFormat) -> (AmMediaType, Vec<u8>) {
    let mut info = video_info(format);
    let subtype = match format {
        PixelFormat::Rgb32 => MEDIASUBTYPE_RGB32,
        PixelFormat::Rgb24 => MEDIASUBTYPE_RGB24,
        PixelFormat::Yuy2 => MEDIASUBTYPE_YUY2,
    };
    let mt = AmMediaType {
        major: MEDIATYPE_VIDEO,
        subtype,
        fixed_size: 1,
        temporal_compression: 0,
        sample_size: 0,
        format_type: FORMAT_VIDEOINFO,
        unknown: std::ptr::null_mut(),
        format_size: info.len() as u32,
        format: info.as_mut_ptr().cast(),
    };
    (mt, info)
}

/// The device's `FriendlyName`.
unsafe fn friendly_name(moniker: P) -> String {
    let bind: unsafe extern "system" fn(P, P, P, *const GUID, *mut P) -> HRESULT =
        unsafe { std::mem::transmute(method(moniker, 9)) };
    let mut bag: P = std::ptr::null_mut();
    if unsafe { bind(moniker, std::ptr::null_mut(), std::ptr::null_mut(), &IID_IPROPERTY_BAG, &mut bag) } < 0 || bag.is_null() {
        return String::new();
    }
    #[repr(C)]
    struct Variant {
        vt: u16,
        reserved: [u16; 3],
        value: *const u16,
        extra: usize,
    }
    let read: unsafe extern "system" fn(P, *const u16, *mut Variant, P) -> HRESULT =
        unsafe { std::mem::transmute(method(bag, 3)) };
    let key: Vec<u16> = "FriendlyName\0".encode_utf16().collect();
    let mut var = Variant { vt: 0, reserved: [0; 3], value: std::ptr::null(), extra: 0 };
    let mut name = String::new();
    if unsafe { read(bag, key.as_ptr(), &mut var, std::ptr::null_mut()) } >= 0 && var.vt == 8 && !var.value.is_null() {
        let len = (0..).take_while(|&i| unsafe { *var.value.add(i) } != 0).count();
        name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(var.value, len) });
    }
    unsafe { release(bag) };
    name
}

/// The camera filter's first output pin.
unsafe fn output_pin(filter: P) -> Option<P> {
    let enum_pins: unsafe extern "system" fn(P, *mut P) -> HRESULT =
        unsafe { std::mem::transmute(method(filter, 10)) };
    let mut pins: P = std::ptr::null_mut();
    if unsafe { enum_pins(filter, &mut pins) } < 0 || pins.is_null() {
        return None;
    }
    let next: unsafe extern "system" fn(P, u32, *mut P, *mut u32) -> HRESULT =
        unsafe { std::mem::transmute(method(pins, 3)) };
    let mut found = None;
    loop {
        let mut pin: P = std::ptr::null_mut();
        let mut got = 0u32;
        if unsafe { next(pins, 1, &mut pin, &mut got) } != S_OK || got == 0 || pin.is_null() {
            break;
        }
        let direction: unsafe extern "system" fn(P, *mut i32) -> HRESULT =
            unsafe { std::mem::transmute(method(pin, 9)) };
        let mut dir = 0i32;
        if unsafe { direction(pin, &mut dir) } >= 0 && dir == 1 {
            found = Some(pin);
            break;
        }
        unsafe { release(pin) };
    }
    unsafe { release(pins) };
    found
}

/// An input pin of `filter`.
unsafe fn input_pin(filter: P) -> Option<P> {
    let enum_pins: unsafe extern "system" fn(P, *mut P) -> HRESULT =
        unsafe { std::mem::transmute(method(filter, 10)) };
    let mut pins: P = std::ptr::null_mut();
    if unsafe { enum_pins(filter, &mut pins) } < 0 || pins.is_null() {
        return None;
    }
    let next: unsafe extern "system" fn(P, u32, *mut P, *mut u32) -> HRESULT =
        unsafe { std::mem::transmute(method(pins, 3)) };
    let mut found = None;
    loop {
        let mut pin: P = std::ptr::null_mut();
        let mut got = 0u32;
        if unsafe { next(pins, 1, &mut pin, &mut got) } != S_OK || got == 0 || pin.is_null() {
            break;
        }
        let direction: unsafe extern "system" fn(P, *mut i32) -> HRESULT =
            unsafe { std::mem::transmute(method(pin, 9)) };
        let mut dir = 0i32;
        if unsafe { direction(pin, &mut dir) } >= 0 && dir == 0 {
            found = Some(pin);
            break;
        }
        unsafe { release(pin) };
    }
    unsafe { release(pins) };
    found
}

/// Opens the camera and starts its graph; the frames land in [`FRAME`].
fn start_capture() {
    unsafe {
        let init = CoInitializeEx(std::ptr::null(), 2); // COINIT_MULTITHREADED (S_FALSE if already)
        let mut enumerator: P = std::ptr::null_mut();
        let mut created = CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ICREATE_DEV_ENUM, &mut enumerator);
        if created < 0 {
            created = CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, std::ptr::null_mut(), 23, &IID_ICREATE_DEV_ENUM, &mut enumerator);
        }
        if created < 0 {
            log!("camera: no DirectShow device enumerator (CoInitializeEx {init:#x}, CoCreateInstance {created:#x})");
            return;
        }
        let create_enum: unsafe extern "system" fn(P, *const GUID, *mut P, u32) -> HRESULT =
            std::mem::transmute(method(enumerator, 3));
        let mut monikers: P = std::ptr::null_mut();
        if create_enum(enumerator, &CLSID_VIDEO_INPUT_DEVICE_CATEGORY, &mut monikers, 0) != S_OK || monikers.is_null() {
            log!("camera: no video input devices");
            release(enumerator);
            return;
        }
        let wanted = std::env::var("WAL_NAMCOES3_CAMERA_DEVICE").unwrap_or_default().to_ascii_lowercase();
        let next: unsafe extern "system" fn(P, u32, *mut P, *mut u32) -> HRESULT = std::mem::transmute(method(monikers, 3));
        let mut chosen: P = std::ptr::null_mut();
        let mut chosen_name = String::new();
        loop {
            let mut moniker: P = std::ptr::null_mut();
            let mut got = 0u32;
            if next(monikers, 1, &mut moniker, &mut got) != S_OK || got == 0 || moniker.is_null() {
                break;
            }
            let name = friendly_name(moniker);
            let lower = name.to_ascii_lowercase();
            let skip = lower.contains("rift") || lower.contains("sinden");
            let matches = if wanted.is_empty() { !skip } else { lower.contains(&wanted) };
            log!("camera: device {name}{}", if matches { " (chosen)" } else { "" });
            if matches && chosen.is_null() {
                chosen = moniker;
                chosen_name = name;
                continue;
            }
            release(moniker);
        }
        release(monikers);
        release(enumerator);
        if chosen.is_null() {
            log!("camera: no camera to use (WAL_NAMCOES3_CAMERA_DEVICE={wanted:?})");
            return;
        }
        let bind: unsafe extern "system" fn(P, P, P, *const GUID, *mut P) -> HRESULT = std::mem::transmute(method(chosen, 8));
        let mut filter: P = std::ptr::null_mut();
        if bind(chosen, std::ptr::null_mut(), std::ptr::null_mut(), &IID_IBASE_FILTER, &mut filter) < 0 || filter.is_null() {
            log!("camera: {chosen_name}: no capture filter");
            release(chosen);
            return;
        }
        release(chosen);
        log!("camera: bound {chosen_name}");

        let mut graph: P = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_FILTER_GRAPH, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IGRAPH_BUILDER, &mut graph) < 0 {
            log!("camera: no filter graph");
            return;
        }
        log!("camera: filter graph created");
        let add_filter: unsafe extern "system" fn(P, P, *const u16) -> HRESULT = std::mem::transmute(method(graph, 3));
        let connect: unsafe extern "system" fn(P, P, P, *const AmMediaType) -> HRESULT = std::mem::transmute(method(graph, 6));
        let name: Vec<u16> = "NamCam\0".encode_utf16().collect();
        if add_filter(graph, filter, name.as_ptr()) < 0 {
            log!("camera: the capture filter was refused by the graph");
            return;
        }
        log!("camera: capture filter added to the graph");
        let Some(out) = output_pin(filter) else {
            log!("camera: the capture filter has no output pin");
            return;
        };
        log!("camera: capture output pin found");
        // the size and pixel format to ask the camera for
        let config = query(out, &IID_IAM_STREAM_CONFIG);
        let mut format = PixelFormat::Rgb24;
        let mut configured = false;
        if let Some(config) = config {
            let set_format: unsafe extern "system" fn(P, *const AmMediaType) -> HRESULT = std::mem::transmute(method(config, 3));
            for candidate in [PixelFormat::Rgb24, PixelFormat::Yuy2, PixelFormat::Rgb32] {
                let (mt, info) = am_type(candidate);
                let hr = set_format(config, &mt);
                let _ = info;
                if hr >= 0 {
                    format = candidate;
                    configured = true;
                    break;
                }
            }
            release(config);
        }
        if !configured {
            format = PixelFormat::Yuy2;
        }
        log!("camera: format {:?} ({})", format, if configured { "accepted" } else { "default" });

        // Wine's qedit SampleGrabber crashes the graph when it is added, so nothing here
        // receives samples yet: the filter is rendered so the graph runs and the camera opens.
        let mut renderer: P = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_NULL_RENDERER, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_IBASE_FILTER, &mut renderer) < 0 {
            log!("camera: no NullRenderer");
            return;
        }
        let renderer_name: Vec<u16> = "NamCam out\0".encode_utf16().collect();
        if add_filter(graph, renderer, renderer_name.as_ptr()) < 0 {
            log!("camera: the NullRenderer was refused by the graph");
            return;
        }
        let Some(render_in) = input_pin(renderer) else {
            log!("camera: the NullRenderer has no input pin");
            return;
        };
        let hr = connect(graph, out, render_in, std::ptr::null());
        release(render_in);
        release(out);
        if hr < 0 {
            log!("camera: the capture filter did not connect ({hr:#x})");
            return;
        }
        log!("camera: capture filter connected to the renderer ({format:?})");
        let kind = format;
        if CAPTURE_WIDTH.load(Ordering::Relaxed) == 0 {
            CAPTURE_WIDTH.store(WIDTH as usize, Ordering::Relaxed);
            CAPTURE_HEIGHT.store(HEIGHT as usize, Ordering::Relaxed);
        }
        *PIXEL_FORMAT.lock().unwrap() = Some(kind);
        FRAME.lock().unwrap().resize((size().0 * size().1 * 4) as usize, 0);
        START.get_or_init(std::time::Instant::now);

        let control = query(graph, &IID_IMEDIA_CONTROL);
        if let Some(control) = control {
            let run: unsafe extern "system" fn(P) -> HRESULT = std::mem::transmute(method(control, 3));
            log!("camera: starting the graph");
            let hr = run(control);
            log!("camera: {chosen_name} {}x{} {:?} running ({hr:#x})", size().0, size().1, kind);
            release(control);
        } else {
            log!("camera: the graph has no IMediaControl");
            return;
        }
        CAPTURE_OK.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------- Media Foundation objects

/// The reader the game was given (`MFCreateSourceReaderFromMediaSource`): its callback and state.
struct Reader {
    refs: AtomicUsize,
    callback: AtomicUsize,
    pending: Mutex<Option<u32>>,
    next_time: AtomicI64,
}

static READER: OnceLock<Option<&'static Reader>> = OnceLock::new();

fn reader() -> Option<&'static Reader> {
    *READER.get_or_init(|| {
        let reader = Box::leak(Box::new(Reader {
            refs: AtomicUsize::new(1),
            callback: AtomicUsize::new(0),
            pending: Mutex::new(None),
            next_time: AtomicI64::new(0),
        }));
        start_delivery(reader);
        Some(reader)
    })
}

/// Delivers a sample to the game's `OnReadSample` for every pending `ReadSample`, at the
/// camera's rate.
fn start_delivery(reader: &'static Reader) {
    std::thread::spawn(move || {
        let mut last = 0;
        loop {
            std::thread::sleep(Duration::from_millis(1000 / FPS as u64));
            let waiting = reader.pending.lock().unwrap().is_some();
            if !waiting {
                continue;
            }
            let seq = FRAME_SEQ.load(Ordering::Relaxed);
            if seq == last || !CAPTURE_OK.load(Ordering::Relaxed) {
                continue;
            }
            last = seq;
            let Some(stream) = reader.pending.lock().unwrap().take() else { continue };
            let callback = reader.callback.load(Ordering::Relaxed);
            if callback == 0 {
                continue;
            }
            let time = reader.next_time.load(Ordering::Relaxed);
            reader.next_time.store(time + 10_000_000 / FPS as i64, Ordering::Relaxed);
            let sample = build_sample(time);
            // `S_OK` promises a sample; with none to give, report the stream's end instead of
            // handing the game a null it would call through.
            let (status, flags) = if sample.is_null() {
                (E_FAIL, 2) // MF_SOURCE_READERF_ENDOFSTREAM
            } else {
                (S_OK, 0)
            };
            let on_read_sample: unsafe extern "system" fn(usize, i32, u32, u32, i64, P) -> HRESULT =
                unsafe { std::mem::transmute(method(callback as P, 3)) };
            static FIRST_DELIVERY: std::sync::Once = std::sync::Once::new();
            FIRST_DELIVERY.call_once(|| {
                log!("camera: first sample delivered to the game ({status:#x}, {flags})")
            });
            unsafe { on_read_sample(callback, status, stream, flags, time, sample) };
            if !sample.is_null() {
                let release_sample: unsafe extern "system" fn(P) -> u32 = unsafe { std::mem::transmute(method(sample, 2)) };
                unsafe { release_sample(sample) };
            }
        }
    });
}

/// An `IMFSample` holding the newest frame, RGB32.
fn build_sample(time: i64) -> P {
    let Some(api) = mf_api() else { return std::ptr::null_mut() };
    let frame = FRAME.lock().unwrap();
    if frame.is_empty() {
        return std::ptr::null_mut();
    }
    let mut buffer: P = std::ptr::null_mut();
    if unsafe { (api.create_buffer)(frame.len() as u32, &mut buffer) } < 0 || buffer.is_null() {
        return std::ptr::null_mut();
    }
    let lock: unsafe extern "system" fn(P, *mut *mut u8, *mut u32, *mut u32) -> HRESULT = unsafe { std::mem::transmute(method(buffer, 3)) };
    let unlock: unsafe extern "system" fn(P) -> HRESULT = unsafe { std::mem::transmute(method(buffer, 4)) };
    let set_length: unsafe extern "system" fn(P, u32) -> HRESULT = unsafe { std::mem::transmute(method(buffer, 6)) };
    let mut data: *mut u8 = std::ptr::null_mut();
    let (mut max, mut current) = (0u32, 0u32);
    if unsafe { lock(buffer, &mut data, &mut max, &mut current) } >= 0 && !data.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), data, frame.len().min(max as usize)) };
        unsafe { set_length(buffer, frame.len() as u32) };
        unsafe { unlock(buffer) };
    }
    drop(frame);
    let mut sample: P = std::ptr::null_mut();
    if unsafe { (api.create_sample)(&mut sample) } < 0 || sample.is_null() {
        unsafe { release(buffer) };
        return std::ptr::null_mut();
    }
    let add_buffer: unsafe extern "system" fn(P, P) -> HRESULT = unsafe { std::mem::transmute(method(sample, 42)) };
    let set_time: unsafe extern "system" fn(P, i64) -> HRESULT = unsafe { std::mem::transmute(method(sample, 36)) };
    let set_duration: unsafe extern "system" fn(P, i64) -> HRESULT = unsafe { std::mem::transmute(method(sample, 38)) };
    unsafe { add_buffer(sample, buffer) };
    unsafe { set_time(sample, time) };
    unsafe { set_duration(sample, 10_000_000 / FPS as i64) };
    unsafe { release(buffer) };
    sample
}

/// The Media Foundation functions used.
struct Api {
    create_media_type: unsafe extern "system" fn(*mut P) -> HRESULT,
    create_sample: unsafe extern "system" fn(*mut P) -> HRESULT,
    create_buffer: unsafe extern "system" fn(u32, *mut P) -> HRESULT,
    create_stream_descriptor: unsafe extern "system" fn(u32, u32, *const P, *mut P) -> HRESULT,
    create_presentation_descriptor: unsafe extern "system" fn(u32, *const P, *mut P) -> HRESULT,
}

fn mf_api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let startup: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(function("mfplat.dll", "MFStartup")?);
        startup(0x0002_0070, 0);
        Some(Api {
            create_media_type: std::mem::transmute(function("mfplat.dll", "MFCreateMediaType")?),
            create_sample: std::mem::transmute(function("mfplat.dll", "MFCreateSample")?),
            create_buffer: std::mem::transmute(function("mfplat.dll", "MFCreateMemoryBuffer")?),
            create_stream_descriptor: std::mem::transmute(function("mfplat.dll", "MFCreateStreamDescriptor")?),
            create_presentation_descriptor: std::mem::transmute(function("mfplat.dll", "MFCreatePresentationDescriptor")?),
        })
    })
    .as_ref()
}

/// The RGB32 media type the reader reports.
fn media_type() -> P {
    let Some(api) = mf_api() else { return std::ptr::null_mut() };
    let mut mt: P = std::ptr::null_mut();
    if unsafe { (api.create_media_type)(&mut mt) } < 0 || mt.is_null() {
        return std::ptr::null_mut();
    }
    let set_guid: unsafe extern "system" fn(P, *const GUID, *const GUID) -> HRESULT = unsafe { std::mem::transmute(method(mt, 24)) };
    let set_u32: unsafe extern "system" fn(P, *const GUID, u32) -> HRESULT = unsafe { std::mem::transmute(method(mt, 21)) };
    let set_u64: unsafe extern "system" fn(P, *const GUID, u64) -> HRESULT = unsafe { std::mem::transmute(method(mt, 22)) };
    let (w, h) = size();
    unsafe {
        set_guid(mt, &MF_MT_MAJOR_TYPE, &MFMEDIATYPE_VIDEO);
        set_guid(mt, &MF_MT_SUBTYPE, &MFVIDEOFORMAT_RGB32);
        set_u64(mt, &MF_MT_FRAME_SIZE, ((w as u64) << 32) | h as u64);
        set_u64(mt, &MF_MT_FRAME_RATE, ((FPS as u64) << 32) | 1);
        set_u32(mt, &MF_MT_INTERLACE_MODE, 2); // progressive
        set_u32(mt, &MF_MT_DEFAULT_STRIDE, w * 4);
    }
    mt
}

// ------------------------------------------------ IMFActivate: the camera's device entry

#[repr(C)]
struct Activate {
    vtable: *const usize,
    refs: AtomicUsize,
}

// the objects are COM objects reached by pointer from the game and its callback threads
unsafe impl Send for Activate {}
unsafe impl Sync for Activate {}

static ACTIVATE_VTABLE: OnceLock<[usize; 36]> = OnceLock::new();
static ACTIVATE: Mutex<Option<&'static Activate>> = Mutex::new(None);

fn activate() -> &'static Activate {
    let vtable = ACTIVATE_VTABLE.get_or_init(|| {
        [
            query_interface_activate as *const () as usize,
            add_ref_activate as *const () as usize,
            release_activate as *const () as usize,
            attr3 as *const () as usize,             // GetItem
            attribute_item_type as *const () as usize, // GetItemType
            attr3 as *const () as usize,             // CompareItem
            attr3 as *const () as usize,             // Compare
            attr3 as *const () as usize,             // GetUINT32
            attr3 as *const () as usize,             // GetUINT64
            attr3 as *const () as usize,             // GetDouble
            attribute_get_guid as *const () as usize, // GetGUID
            attribute_string_length as *const () as usize, // GetStringLength
            attribute_get_string as *const () as usize, // GetString
            attribute_get_name as *const () as usize, // GetAllocatedString
            attr3 as *const () as usize,             // GetBlobSize
            attr4 as *const () as usize,             // GetBlob
            attr4 as *const () as usize,             // GetAllocatedBlob
            attr4 as *const () as usize,             // GetUnknown
            attr3 as *const () as usize,             // SetItem
            attr2 as *const () as usize,             // DeleteItem
            attr1 as *const () as usize,             // DeleteAllItems
            attr3 as *const () as usize,             // SetUINT32
            attr64 as *const () as usize,            // SetUINT64
            attr64 as *const () as usize,            // SetDouble
            attr3 as *const () as usize,             // SetGUID
            attr4 as *const () as usize,             // SetString
            attr4 as *const () as usize,             // SetBlob
            attr4 as *const () as usize,             // SetUnknown
            attr_ok1 as *const () as usize,          // LockStore
            attr_ok1 as *const () as usize,          // UnlockStore
            attribute_count as *const () as usize,   // GetCount
            attr4 as *const () as usize,             // GetItemByIndex
            attr2 as *const () as usize,             // CopyAllItems
            activate_object as *const () as usize,
            detach_object as *const () as usize,
            shutdown_object as *const () as usize,
        ]
    });
    *ACTIVATE.lock().unwrap().get_or_insert_with(|| {
        Box::leak(Box::new(Activate { vtable: vtable.as_ptr(), refs: AtomicUsize::new(1) }))
    })
}

unsafe extern "system" fn query_interface_activate(this: P, iid: *const GUID, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    for known in [IID_IUNKNOWN, IID_IMFATTRIBUTES, IID_IMFACTIVATE] {
        if guid_eq(iid, &known) {
            unsafe { *out = this };
            unsafe { add_ref_activate(this) };
            return S_OK;
        }
    }
    unsafe { *out = std::ptr::null_mut() };
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref_activate(this: P) -> u32 {
    let activate = unsafe { &*(this as *const Activate) };
    activate.refs.fetch_add(1, Ordering::Relaxed) as u32 + 1
}

unsafe extern "system" fn release_activate(this: P) -> u32 {
    let activate = unsafe { &*(this as *const Activate) };
    activate.refs.fetch_sub(1, Ordering::Relaxed).saturating_sub(1) as u32
}

/// Every attribute but the device identities: absent. Each has its own argument count: an
/// stdcall callee pops its arguments, so a stub called with a different width would move the
/// caller's stack.
unsafe extern "system" fn attr1(_this: P) -> HRESULT {
    MF_E_ATTRIBUTENOTFOUND
}

unsafe extern "system" fn attr2(_this: P, _a: P) -> HRESULT {
    MF_E_ATTRIBUTENOTFOUND
}

unsafe extern "system" fn attr3(_this: P, _a: P, _b: P) -> HRESULT {
    MF_E_ATTRIBUTENOTFOUND
}

unsafe extern "system" fn attr4(_this: P, _a: P, _b: P, _c: P) -> HRESULT {
    MF_E_ATTRIBUTENOTFOUND
}

/// `SetUINT64`/`SetDouble`: the value is 8 bytes on the stack.
unsafe extern "system" fn attr64(_this: P, _a: P, _lo: u32, _hi: u32) -> HRESULT {
    MF_E_ATTRIBUTENOTFOUND
}

unsafe extern "system" fn attr_ok1(_this: P) -> HRESULT {
    S_OK
}

unsafe extern "system" fn attribute_get_guid(_this: P, key: *const GUID, value: *mut GUID) -> HRESULT {
    if value.is_null() {
        return E_INVALIDARG;
    }
    if guid_eq(key, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE) {
        unsafe { *value = MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP };
        return S_OK;
    }
    MF_E_ATTRIBUTENOTFOUND
}

/// The strings the NamCam exposes on its activate object. The game reads the friendly name,
/// and asks for the symbolic link straight after `ActivateObject` (`GetAllocatedString`, slot
/// 13, with the link's key): with no link it aborts the camera init before it ever creates a
/// source reader, which is why the boot camera check could never finish on its own.
///
/// The link is behind `WAL_NAMCOES3_CAMERA_SYMBOLIC_LINK=1` for now: with it answered the game
/// finishes its camera init (reader, native media type, frame buffer, no retries) yet never asks
/// the reader for a frame, so the camera object stays in its initial "waiting" state and the game
/// dies in its own camera path about 100 s later — with or without the forced boot state. Until
/// that is understood, the boot check's forced state keeps the cabinet running instead.
fn attribute_string(key: *const GUID) -> Option<&'static str> {
    if guid_eq(key, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME) {
        Some("NamCam")
    } else if guid_eq(key, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
        && std::env::var("WAL_NAMCOES3_CAMERA_SYMBOLIC_LINK").is_ok_and(|v| v.trim() == "1")
    {
        Some(SYMBOLIC_LINK)
    } else {
        None
    }
}

unsafe extern "system" fn attribute_item_type(_this: P, key: *const GUID, value: *mut u32) -> HRESULT {
    if value.is_null() {
        return E_INVALIDARG;
    }
    if attribute_string(key).is_none() {
        return MF_E_ATTRIBUTENOTFOUND;
    }
    unsafe { *value = VT_LPWSTR };
    S_OK
}

unsafe extern "system" fn attribute_string_length(_this: P, key: *const GUID, value: *mut u32) -> HRESULT {
    let Some(text) = attribute_string(key) else {
        return MF_E_ATTRIBUTENOTFOUND;
    };
    if !value.is_null() {
        // characters plus the terminator
        unsafe { *value = (text.encode_utf16().count() + 1) as u32 };
    }
    S_OK
}

unsafe extern "system" fn attribute_get_string(_this: P, key: *const GUID, value: *mut u16, size: *mut u32) -> HRESULT {
    let Some(text) = attribute_string(key) else {
        return MF_E_ATTRIBUTENOTFOUND;
    };
    if value.is_null() || size.is_null() || unsafe { *size } == 0 {
        return E_INVALIDARG;
    }
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    let capacity = unsafe { *size } as usize;
    let copied = utf16.len().min(capacity - 1);
    utf16.truncate(copied);
    utf16.push(0);
    unsafe {
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), value, utf16.len());
        *size = utf16.len() as u32;
    }
    S_OK
}

unsafe extern "system" fn attribute_get_name(_this: P, key: *const GUID, value: *mut *const u16, length: *mut u32) -> HRESULT {
    if value.is_null() {
        return E_INVALIDARG;
    }
    let Some(text) = attribute_string(key) else {
        return MF_E_ATTRIBUTENOTFOUND;
    };
    let name: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let size = name.len() * 2;
    let memory = unsafe { CoTaskMemAlloc(size) } as *mut u16;
    if memory.is_null() {
        return E_FAIL;
    }
    unsafe { std::ptr::copy_nonoverlapping(name.as_ptr(), memory, name.len()) };
    unsafe { *value = memory };
    if !length.is_null() {
        unsafe { *length = name.len() as u32 };
    }
    S_OK
}

unsafe extern "system" fn attribute_count(_this: P, count: *mut u32) -> HRESULT {
    if !count.is_null() {
        unsafe { *count = 1 };
    }
    S_OK
}

unsafe extern "system" fn activate_object(this: P, iid: *const GUID, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let source = media_source();
    unsafe { *out = source as *const MediaSource as P };
    log!("camera: the game activated the NamCam device for {}", guid_str(iid));
    S_OK
}

/// A GUID as its canonical groups, for the log.
fn guid_str(g: *const GUID) -> String {
    if g.is_null() {
        return "null".into();
    }
    let g = unsafe { &*g };
    format!("{:08x}-{:04x}-{:04x}", g.data1, g.data2, g.data3)
}

unsafe extern "system" fn detach_object(this: P, _iid: *const GUID, _out: *mut P) -> HRESULT {
    S_OK
}

unsafe extern "system" fn shutdown_object(_this: P) -> HRESULT {
    S_OK
}

// ------------------------------------------------ IMFMediaSource: an opaque handle

#[repr(C)]
struct MediaSource {
    vtable: *const usize,
    refs: AtomicUsize,
}

unsafe impl Send for MediaSource {}
unsafe impl Sync for MediaSource {}

static SOURCE_VTABLE: OnceLock<[usize; 13]> = OnceLock::new();
static SOURCE: OnceLock<&'static MediaSource> = OnceLock::new();

fn media_source() -> &'static MediaSource {
    let vtable = SOURCE_VTABLE.get_or_init(|| {
        [
            query_interface_source as *const () as usize,
            add_ref_source as *const () as usize,
            release_source as *const () as usize,
            get_event as *const () as usize,           // GetEvent
            begin_get_event as *const () as usize,     // BeginGetEvent
            end_get_event as *const () as usize,       // EndGetEvent
            queue_event as *const () as usize,         // QueueEvent
            get_characteristics as *const () as usize, // GetCharacteristics
            create_pd as *const () as usize,           // CreatePresentationDescriptor
            source_start as *const () as usize,        // Start
            source_stop as *const () as usize,         // Stop
            src1ok as *const () as usize,              // Pause
            src1ok as *const () as usize,              // Shutdown
        ]
    });
    *SOURCE.get_or_init(|| Box::leak(Box::new(MediaSource { vtable: vtable.as_ptr(), refs: AtomicUsize::new(1) })))
}

unsafe extern "system" fn query_interface_source(this: P, iid: *const GUID, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    log!("camera: the game asked the source for {}", guid_str(iid));
    if guid_eq(iid, &IID_IUNKNOWN) || guid_eq(iid, &IID_IMFMEDIASOURCE) {
        unsafe { *out = this };
        unsafe { add_ref_source(this) };
        return S_OK;
    }
    unsafe { *out = std::ptr::null_mut() };
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref_source(this: P) -> u32 {
    let source = unsafe { &*(this as *const MediaSource) };
    source.refs.fetch_add(1, Ordering::Relaxed) as u32 + 1
}

unsafe extern "system" fn release_source(this: P) -> u32 {
    let source = unsafe { &*(this as *const MediaSource) };
    source.refs.fetch_sub(1, Ordering::Relaxed).saturating_sub(1) as u32
}

/// The media source is only a handle: the reader is handed out by the hook.
unsafe extern "system" fn src1(_this: P) -> HRESULT {
    E_NOTIMPL
}

/// `MF_E_NO_EVENTS_AVAILABLE`
const NO_EVENTS: HRESULT = 0xC00D_3E80u32 as i32;

unsafe extern "system" fn get_event(_this: P, _flags: u32, out: *mut P) -> HRESULT {
    if !out.is_null() {
        unsafe { *out = std::ptr::null_mut() };
    }
    NO_EVENTS
}

unsafe extern "system" fn begin_get_event(_this: P, _callback: P, _state: P) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn end_get_event(_this: P, _result: P, _out: P) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn queue_event(_this: P, _event: P, _kind: u32, _extended: P, _status: P, _value: P) -> HRESULT {
    S_OK
}

unsafe extern "system" fn get_characteristics(_this: P, flags: *mut u32) -> HRESULT {
    log!("camera: source GetCharacteristics");
    if !flags.is_null() {
        // live, and it can be paused
        unsafe { *flags = 1 | 4 };
    }
    S_OK
}

unsafe extern "system" fn create_pd(_this: P, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let pd = presentation_descriptor();
    unsafe { *out = pd };
    log!("camera: source CreatePresentationDescriptor -> {}", if pd.is_null() { "failed" } else { "one video stream" });
    if pd.is_null() { E_FAIL } else { S_OK }
}

/// The presentation descriptor of the single video stream: Wine builds the descriptor objects,
/// only the source is ours.
fn presentation_descriptor() -> P {
    let Some(api) = mf_api() else { return std::ptr::null_mut() };
    let mt = media_type();
    if mt.is_null() {
        return std::ptr::null_mut();
    }
    let mut stream: P = std::ptr::null_mut();
    let hr = unsafe { (api.create_stream_descriptor)(0, 1, &mt, &mut stream) };
    unsafe { release(mt) };
    if hr < 0 || stream.is_null() {
        log!("camera: MFCreateStreamDescriptor failed ({hr:#x})");
        return std::ptr::null_mut();
    }
    let mut pd: P = std::ptr::null_mut();
    let hr = unsafe { (api.create_presentation_descriptor)(1, &stream, &mut pd) };
    unsafe { release(stream) };
    if hr < 0 || pd.is_null() {
        log!("camera: MFCreatePresentationDescriptor failed ({hr:#x})");
        return std::ptr::null_mut();
    }
    pd
}

unsafe extern "system" fn source_start(_this: P, _pd: P, _format: *const GUID, _start: *const i64) -> HRESULT {
    log!("camera: source Start");
    S_OK
}

unsafe extern "system" fn source_stop(_this: P) -> HRESULT {
    log!("camera: source Stop");
    S_OK
}

unsafe extern "system" fn src1ok(_this: P) -> HRESULT {
    S_OK
}

unsafe extern "system" fn src2(_this: P, _a: P) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn src3(_this: P, _a: P, _b: P) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn src4ok(_this: P, _a: P, _b: P, _c: P) -> HRESULT {
    S_OK
}

// ------------------------------------------------ IMFSourceReader

#[repr(C)]
struct ReaderObject {
    vtable: *const usize,
    refs: AtomicUsize,
}

unsafe impl Send for ReaderObject {}
unsafe impl Sync for ReaderObject {}

static READER_VTABLE: OnceLock<[usize; 12]> = OnceLock::new();
static READER_OBJECT: OnceLock<&'static ReaderObject> = OnceLock::new();

fn reader_object() -> &'static ReaderObject {
    let vtable = READER_VTABLE.get_or_init(|| {
        [
            query_interface_reader as *const () as usize,
            add_ref_reader as *const () as usize,
            release_reader as *const () as usize,
            reader_get_stream_selection as *const () as usize,
            reader_set_stream_selection as *const () as usize,
            reader_get_native_media_type as *const () as usize,
            reader_get_current_media_type as *const () as usize,
            reader_set_current_media_type as *const () as usize,
            reader_read_sample as *const () as usize,
            reader_flush as *const () as usize,
            reader_get_presentation_attribute as *const () as usize,
            reader_set_current_position as *const () as usize,
        ]
    });
    *READER_OBJECT.get_or_init(|| Box::leak(Box::new(ReaderObject { vtable: vtable.as_ptr(), refs: AtomicUsize::new(1) })))
}

unsafe extern "system" fn query_interface_reader(this: P, iid: *const GUID, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    if guid_eq(iid, &IID_IUNKNOWN) || guid_eq(iid, &IID_IMFSOURCE_READER) {
        unsafe { *out = this };
        unsafe { add_ref_reader(this) };
        return S_OK;
    }
    unsafe { *out = std::ptr::null_mut() };
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref_reader(this: P) -> u32 {
    let reader = unsafe { &*(this as *const ReaderObject) };
    reader.refs.fetch_add(1, Ordering::Relaxed) as u32 + 1
}

unsafe extern "system" fn release_reader(this: P) -> u32 {
    let reader = unsafe { &*(this as *const ReaderObject) };
    reader.refs.fetch_sub(1, Ordering::Relaxed).saturating_sub(1) as u32
}

unsafe extern "system" fn reader_get_stream_selection(_this: P, _index: u32, selected: *mut i32) -> HRESULT {
    if !selected.is_null() {
        unsafe { *selected = 1 };
    }
    S_OK
}

unsafe extern "system" fn reader_set_stream_selection(_this: P, _index: u32, _selected: i32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn reader_get_native_media_type(_this: P, _index: u32, type_index: u32, mt: *mut P) -> HRESULT {
    if mt.is_null() {
        return E_INVALIDARG;
    }
    log!("camera: the game asked for native media type (stream {_index:#x}, type {type_index})");
    if type_index > 0 {
        return MF_E_NO_MORE_TYPES;
    }
    let kind = media_type();
    unsafe { *mt = kind };
    if kind.is_null() { E_FAIL } else { S_OK }
}

unsafe extern "system" fn reader_get_current_media_type(_this: P, _index: u32, mt: *mut P) -> HRESULT {
    if mt.is_null() {
        return E_INVALIDARG;
    }
    let kind = media_type();
    unsafe { *mt = kind };
    if kind.is_null() { E_FAIL } else { S_OK }
}

unsafe extern "system" fn reader_set_current_media_type(_this: P, _index: u32, mt: P) -> HRESULT {
    if !mt.is_null() {
        let get_guid: unsafe extern "system" fn(P, *const GUID, *mut GUID) -> HRESULT = unsafe { std::mem::transmute(method(mt, 10)) };
        let mut subtype = MFVIDEOFORMAT_RGB32;
        if unsafe { get_guid(mt, &MF_MT_SUBTYPE, &mut subtype) } >= 0 {
            log!("camera: the game asked for media type {}", fourcc(&subtype));
        }
    }
    S_OK
}

fn fourcc(guid: &GUID) -> String {
    let bytes = guid.data1.to_le_bytes();
    if bytes.iter().all(|b| b.is_ascii_graphic()) {
        let mut s = String::from_utf8_lossy(&bytes).to_string();
        if guid.data2 == 0 && guid.data3 == 0x0010 && guid.data4[0] == 0x80 {
            s = format!("{s} (fourcc)");
        }
        s
    } else {
        format!("{:08x}-{:04x}-{:04x}", guid.data1, guid.data2, guid.data3)
    }
}

unsafe extern "system" fn reader_read_sample(_this: P, index: u32, _flags: u32, stream: *mut u32, stream_flags: *mut u32, timestamp: *mut i64, sample: *mut P) -> HRESULT {
    static FIRST_REQUEST: std::sync::Once = std::sync::Once::new();
    FIRST_REQUEST.call_once(|| log!("camera: the game asked for a frame (stream {index})"));
    let Some(reader) = reader() else { return E_FAIL };
    let callback = reader.callback.load(Ordering::Relaxed);
    if callback != 0 {
        // the callback carries the sample (asynchronous mode)
        if !stream_flags.is_null() {
            unsafe { *stream_flags = 0 };
        }
        *reader.pending.lock().unwrap() = Some(index);
        return S_OK;
    }
    let seq = FRAME_SEQ.load(Ordering::Relaxed);
    let _ = seq;
    let time = reader.next_time.load(Ordering::Relaxed) + 10_000_000 / FPS as i64;
    reader.next_time.store(time, Ordering::Relaxed);
    let built = build_sample(time);
    if !stream.is_null() {
        unsafe { *stream = index };
    }
    if !stream_flags.is_null() {
        unsafe { *stream_flags = if built.is_null() { 2 } else { 0 } }; // MF_SOURCE_READERF_ENDOFSTREAM
    }
    if !timestamp.is_null() {
        unsafe { *timestamp = time };
    }
    if !sample.is_null() {
        unsafe { *sample = built };
    } else if !built.is_null() {
        unsafe { release(built) };
    }
    S_OK
}

unsafe extern "system" fn reader_flush(_this: P, _index: u32, _flags: u32) -> HRESULT {
    let callback = reader().map(|r| r.callback.load(Ordering::Relaxed)).unwrap_or(0);
    if callback != 0 {
        let on_flush: unsafe extern "system" fn(usize, u32) -> HRESULT = unsafe { std::mem::transmute(method(callback as P, 4)) };
        unsafe { on_flush(callback, _index) };
    }
    S_OK
}

unsafe extern "system" fn reader_get_presentation_attribute(_this: P, _index: u32, _guid: *const GUID, _value: *mut c_void) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn reader_set_current_position(_this: P, _position: *const c_void) -> HRESULT {
    E_NOTIMPL
}

// ------------------------------------------------ the game's imports

type EnumDeviceSources = unsafe extern "system" fn(P, *mut *mut P, *mut u32) -> HRESULT;
type CreateReader = unsafe extern "system" fn(P, P, *mut P) -> HRESULT;

static ORIG_ENUM: AtomicUsize = AtomicUsize::new(0);

/// `MFEnumDeviceSources`: the NamCam alone.
unsafe extern "system" fn enum_device_sources(attributes: P, devices: *mut *mut P, count: *mut u32) -> HRESULT {
    if !count.is_null() {
        unsafe { *count = 1 };
    }
    if devices.is_null() {
        return E_INVALIDARG;
    }
    let list = unsafe { CoTaskMemAlloc(size_of::<P>()) } as *mut P;
    if list.is_null() {
        unsafe { *count = 0 };
        return E_FAIL;
    }
    unsafe { *list = activate() as *const Activate as P };
    unsafe { *devices = list };
    let _ = attributes;
    log!("camera: MFEnumDeviceSources -> 1 NamCam device");
    S_OK
}

/// `MFCreateSourceReaderFromMediaSource`: our reader, holding the game's callback.
unsafe extern "system" fn create_reader(source: P, attributes: P, out: *mut P) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let Some(reader) = reader() else { return E_FAIL };
    if !attributes.is_null() {
        // IMFAttributes::GetUnknown, for MF_SOURCE_READER_ASYNC_CALLBACK
        // ({1e3dbeac-bb43-4c35-b507-cd644464c965}: the constant the game itself carries at
        // 0x00a1125c, set with SetUnknown on its reader attributes)
        let get_unknown: unsafe extern "system" fn(P, *const GUID, *const GUID, *mut P) -> HRESULT =
            unsafe { std::mem::transmute(method(attributes, 17)) };
        let mut callback: P = std::ptr::null_mut();
        // IUnknown first: an attribute that exists always answers it, while a store that only
        // compares interface ids for the object's own interfaces can refuse the callback's.
        // COM gives the interface pointers one vtable, so slot 4 is `OnReadSample` either way.
        let iids = [
            GUID::from_u128(0x00000000_0000_0000_c000_000000000046), // IID_IUnknown
            GUID::from_u128(0xdeec8d99_fa1d_4d82_84c2_2c89ecadb4eb), // IID_IMFSourceReaderCallback
        ];
        let mut hr = E_FAIL;
        for iid in iids {
            hr = unsafe { get_unknown(attributes, &MF_SOURCE_READER_ASYNC_CALLBACK, &iid, &mut callback) };
            if hr >= 0 && !callback.is_null() {
                break;
            }
        }
        if hr >= 0 && !callback.is_null() {
            reader.callback.store(callback as usize, Ordering::Relaxed);
            log!("camera: source reader with the game's async callback");
        } else {
            log!("camera: the reader attributes carry no async callback ({hr:#010x})");
        }
    }
    if reader.callback.load(Ordering::Relaxed) == 0 {
        log!("camera: source reader in synchronous mode");
    }
    log!("camera: the game created its source reader");
    let object = reader_object() as *const ReaderObject as P;
    unsafe { *out = object };
    unsafe { add_ref_reader(object) };
    let _ = source;
    S_OK
}

/// Installs the NamCam: the Media Foundation imports and the DirectShow capture.
/// Whether the NamCam is supplied at all: `WAL_NAMCOES3_CAMERA=0` leaves the game on Wine's
/// (empty) Media Foundation, and the boot camera check then needs its forced state.
pub fn enabled() -> bool {
    std::env::var("WAL_NAMCOES3_CAMERA").map_or(true, |v| v.trim() != "0")
}

pub fn install() {
    if !enabled() {
        log!("camera: off (WAL_NAMCOES3_CAMERA=0)");
        return;
    }
    match unsafe { iat::hook("mf.dll", "MFEnumDeviceSources", enum_device_sources as *const () as usize) } {
        Some(original) => ORIG_ENUM.store(original, Ordering::Relaxed),
        None => log!("camera: MFEnumDeviceSources is not imported; NamCam not supplied"),
    }
    match unsafe { iat::hook("mfreadwrite.dll", "MFCreateSourceReaderFromMediaSource", create_reader as *const () as usize) } {
        Some(_) => log!("camera: source reader import hooked"),
        None => log!("camera: MFCreateSourceReaderFromMediaSource is not imported"),
    }
    // The frames come from the launcher's Linux-side capture (V4L2, `Message::Camera`).
    wal_payload_common::set_camera_sink(launcher_frame);
    log!("camera: the NamCam takes the launcher's camera frames");
    // Wine's DirectShow cannot be handed a live capture graph safely yet: the sample grabber
    // crashes on AddFilter and quartz crashes while negotiating. Opt in with
    // WAL_NAMCOES3_CAMERA_CAPTURE=1 to work on the in-Wine path; the launcher's frames are the
    // default.
    if std::env::var("WAL_NAMCOES3_CAMERA_CAPTURE").is_ok_and(|v| v.trim() == "1") {
        std::thread::spawn(start_capture);
    }
}
