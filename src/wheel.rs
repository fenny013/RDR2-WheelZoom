use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

type Handle = *mut c_void;
static HOOK: AtomicIsize = AtomicIsize::new(0);
static CAMERA_KEY: AtomicBool = AtomicBool::new(false);
static RAW: AtomicI32 = AtomicI32::new(0);
static LEGACY: AtomicI32 = AtomicI32::new(0);

#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
}

#[repr(C)]
#[derive(Default)]
struct Packet {
    kind: u32,
    size: u32,
    device: usize,
    wparam: usize,
    flags: u32,
    buttons: u16,
    delta: i16,
    rest: [u32; 4],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowsHookExW(
        kind: i32,
        callback: extern "system" fn(i32, usize, isize) -> isize,
        module: Handle,
        thread: u32,
    ) -> isize;
    fn CallNextHookEx(hook: isize, code: i32, w: usize, l: isize) -> isize;
    fn UnhookWindowsHookEx(hook: isize) -> i32;
    fn GetRawInputData(
        input: isize,
        command: u32,
        data: *mut Packet,
        size: *mut u32,
        header: u32,
    ) -> u32;
}

extern "system" fn observe(code: i32, w: usize, l: isize) -> isize {
    if code == 0 && w == 1 && l != 0 {
        let msg = unsafe { &*(l as *const Message) };
        if msg.message == 0x0100 && msg.wparam == usize::from(b'V') {
            CAMERA_KEY.store(true, Ordering::Relaxed);
        } else if msg.message == 0x020A {
            LEGACY.fetch_add((msg.wparam >> 16) as i16 as i32, Ordering::Relaxed);
        } else if msg.message == 0x00FF {
            let mut packet = Packet::default();
            let mut size = size_of::<Packet>() as u32;
            let read =
                unsafe { GetRawInputData(msg.lparam, 0x10000003, &mut packet, &mut size, 24) };
            if read == size_of::<Packet>() as u32 && packet.kind == 0 && packet.buttons & 0x400 != 0
            {
                RAW.fetch_add(i32::from(packet.delta), Ordering::Relaxed);
            }
        }
    }
    unsafe { CallNextHookEx(0, code, w, l) }
}

pub(super) fn attach(thread: u32) {
    if thread != 0 && HOOK.load(Ordering::Relaxed) == 0 {
        HOOK.store(
            unsafe { SetWindowsHookExW(3, observe, std::ptr::null_mut(), thread) },
            Ordering::Relaxed,
        );
    }
}

pub(super) fn detach() {
    let hook = HOOK.swap(0, Ordering::Relaxed);
    if hook != 0 {
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

pub(super) fn take() -> f32 {
    let raw = RAW.swap(0, Ordering::Relaxed);
    let legacy = LEGACY.swap(0, Ordering::Relaxed);
    let units = if raw != 0 { raw } else { legacy };
    -(units as f32) / 120.0
}

pub(super) fn take_camera_key() -> bool {
    CAMERA_KEY.swap(false, Ordering::Relaxed)
}
