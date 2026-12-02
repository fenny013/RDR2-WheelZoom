#![cfg(all(target_os = "windows", target_arch = "x86_64"))]
#![deny(unsafe_op_in_unsafe_fn)]

mod hook;
mod wheel;

use hook::ScriptHook;
use std::ffi::c_void;
use std::time::{Duration, Instant};

const IS_PAUSE_MENU_ACTIVE: u64 = 0x535384D6067BA42E;
const NETWORK_IS_SESSION_ACTIVE: u64 = 0xD83C2B94E7508980;
const IS_GAMEPLAY_CAM_RENDERING: u64 = 0x8660EA714834E412;
const IS_FIRST_PERSON_CAMERA_ACTIVE: u64 = 0xA24C1D341C6E0D53;
const IS_CINEMATIC_CAM_RENDERING: u64 = 0xBF7C780731AADBF8;
const IS_AIM_CAM_ACTIVE: u64 = 0x698F456FB909E077;
const SET_ORBIT_LIMITS: u64 = 0x2126C740A4AC370B;
const GET_CONTROL_CONTEXT: u64 = 0xDDCEB0F26C89C00F;
const IS_USING_KEYBOARD_AND_MOUSE: u64 = 0xA571D46727E2B718;
const IS_CONTROL_PRESSED: u64 = 0xF3A21BCD95725A4A;
const DISABLE_CONTROL_ACTION: u64 = 0xFE99B66D079CF6BC;
const IS_CONTROL_JUST_PRESSED: u64 = 0x580417101DDB492F;
const SET_INPUT_EXCLUSIVE: u64 = 0xEDE476E5EE29EDB1;
const INPUT_GAME_MENU_SCROLL_FORWARD: u64 = 0x81457A1A;
const INPUT_GAME_MENU_SCROLL_BACKWARD: u64 = 0x9DA42644;
const PLAYER_ID: u64 = 0x217E9DC48139933D;
const PLAYER_PED_ID: u64 = 0x096275889B8E0EE0;
const IS_PLAYER_CONTROL_ON: u64 = 0x7964097FCE4C244B;
const IS_PED_IN_COVER: u64 = 0x60DFD0691A170B88;
const IS_PED_DEAD_OR_DYING: u64 = 0x3317DEDB88C95038;

const INPUT_AIM: u64 = 0xF84FA74F;
const INPUT_INTERACT_LOCKON: u64 = 0xF8982F00;
const INPUT_OPEN_WHEEL_MENU: u64 = 0xAC4BD4F1;
const INPUT_PREV_WEAPON: u64 = 0xCC1075A7;
const INPUT_NEXT_WEAPON: u64 = 0xFD0F0C2C;
const INPUT_SELECT_PREV_WEAPON: u64 = 0xF78D7337;
const INPUT_SELECT_NEXT_WEAPON: u64 = 0xD0842EDF;
const WHEEL_UP: [u64; 2] = [INPUT_PREV_WEAPON, INPUT_SELECT_PREV_WEAPON];
const WHEEL_DOWN: [u64; 2] = [INPUT_NEXT_WEAPON, INPUT_SELECT_NEXT_WEAPON];

const VK_F10: i32 = 0x79;
const DEFAULT_DISTANCE: f32 = 3.2;
const MIN_DISTANCE: f32 = 1.6;
const MAX_DISTANCE: f32 = 6.0;
const ZOOM_RATIO: f32 = 1.10;
const RESPONSE: f32 = 12.0;
const FOCUS_DISTANCE: f32 = 1.35;
const FOCUS_RESPONSE: f32 = 10.0;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}

fn game_has_focus() -> bool {
    let mut process = 0;
    unsafe {
        let window = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(window, &mut process);
        if thread != 0 && process == GetCurrentProcessId() {
            wheel::attach(thread);
            true
        } else {
            false
        }
    }
}

const fn joaat(name: &[u8]) -> u32 {
    let mut hash = 0u32;
    let mut index = 0;
    while index < name.len() {
        hash = hash.wrapping_add(name[index] as u32);
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
        index += 1;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

fn camera_available(hook: &ScriptHook) -> bool {
    if !game_has_focus()
        || hook.flag(NETWORK_IS_SESSION_ACTIVE, &[])
        || hook.flag(IS_PAUSE_MENU_ACTIVE, &[])
        || !hook.flag(IS_GAMEPLAY_CAM_RENDERING, &[])
        || hook.flag(IS_CINEMATIC_CAM_RENDERING, &[])
        || !hook.flag(IS_PLAYER_CONTROL_ON, &[hook.call(PLAYER_ID, &[]) as u64])
        || hook.flag(IS_CONTROL_PRESSED, &[0, INPUT_OPEN_WHEEL_MENU])
    {
        return false;
    }

    let ped = hook.call(PLAYER_PED_ID, &[]) as u64;
    ped != 0
        && !hook.flag(IS_PED_DEAD_OR_DYING, &[ped, 1])
        && !hook.flag(IS_PED_IN_COVER, &[ped, 0, 0])
}

fn gameplay_distance(hook: &ScriptHook) -> Option<f32> {
    const GET_GAMEPLAY_CAM_COORD: u64 = 0x595320200B98596E;
    const GET_ENTITY_COORDS: u64 = 0xA86D5F069399F44D;
    let ped = u64::from(hook.call(PLAYER_PED_ID, &[]));
    let [x, y, _] = hook.position(GET_ENTITY_COORDS, &[ped, 1, 0])?;
    let [cx, cy, _] = hook.position(GET_GAMEPLAY_CAM_COORD, &[])?;
    let distance = (cx - x).hypot(cy - y);
    distance
        .is_finite()
        .then(|| distance.clamp(MIN_DISTANCE, MAX_DISTANCE))
}

fn wheel_step(hook: &ScriptHook, physical: f32) -> f32 {
    let up = hook.flag(
        IS_CONTROL_JUST_PRESSED,
        &[0, INPUT_GAME_MENU_SCROLL_FORWARD],
    );
    let down = hook.flag(
        IS_CONTROL_JUST_PRESSED,
        &[0, INPUT_GAME_MENU_SCROLL_BACKWARD],
    );
    if physical != 0.0 || up || down {
        for control in WHEEL_UP
            .into_iter()
            .chain(WHEEL_DOWN)
            .chain([INPUT_OPEN_WHEEL_MENU])
        {
            hook.command(SET_INPUT_EXCLUSIVE, &[0, control]);
            hook.command(DISABLE_CONTROL_ACTION, &[0, control, 0]);
        }
    }
    if physical != 0.0 {
        physical
    } else {
        (i32::from(down) - i32::from(up)) as f32
    }
}

fn wheel_only() -> bool {
    !std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::read_to_string(path.with_file_name("WheelZoom.ini")).ok())
        .is_some_and(|settings| {
            settings
                .lines()
                .any(|line| line.trim() == "wheel_only=false")
        })
}

struct ViewChange {
    first_person: bool,
    attempts: u8,
    next_press: Instant,
}

impl ViewChange {
    fn new(first_person: bool, now: Instant) -> Self {
        Self {
            first_person,
            attempts: 0,
            next_press: now,
        }
    }

    fn advance(&mut self, hook: &ScriptHook, first_person: bool, now: Instant) -> bool {
        if self.first_person == first_person {
            return false;
        }
        if now < self.next_press {
            return true;
        }
        if self.attempts == 4 {
            return false;
        }
        const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0xE8A25867FBA3B05E;
        const INPUT_NEXT_CAMERA: u64 = 0x7F8D09B8;
        hook.command(
            SET_CONTROL_VALUE_NEXT_FRAME,
            &[0, INPUT_NEXT_CAMERA, u64::from(1.0f32.to_bits())],
        );
        self.attempts += 1;
        self.next_press = now + Duration::from_millis(450);
        true
    }
}

extern "C" fn script_main() {
    let hook = ScriptHook;
    let wheel_only = wheel_only();
    let mut target = DEFAULT_DISTANCE;
    let mut current = DEFAULT_DISTANCE;
    let mut engaged = false;
    let mut velocity = 0.0;
    let mut resume_from_camera = false;
    let mut view_change: Option<ViewChange> = None;
    let mut extra_zoom = 0.0;
    let mut previous_frame = Instant::now();

    loop {
        let now = Instant::now();
        let elapsed = now.duration_since(previous_frame).as_secs_f32().min(0.05);
        previous_frame = now;

        let physical = wheel::take();
        let camera_key = wheel::take_camera_key();
        let context = hook.call(GET_CONTROL_CONTEXT, &[0]);
        let movement = [joaat(b"onfoot"), joaat(b"onmount")].contains(&context);
        let lock_on = context == joaat(b"interactionlockon");
        if (movement || lock_on) && camera_available(&hook) {
            if camera_key || unsafe { GetAsyncKeyState(i32::from(b'V')) < 0 } {
                view_change = None;
                engaged = false;
                velocity = 0.0;
                extra_zoom = 0.0;
                resume_from_camera = true;
                hook.wait_frame();
                continue;
            }
            let focusing = lock_on
                || hook.flag(IS_AIM_CAM_ACTIVE, &[])
                || [INPUT_AIM, INPUT_INTERACT_LOCKON]
                    .into_iter()
                    .any(|control| hook.flag(IS_CONTROL_PRESSED, &[0, control]));
            let modifier = wheel_only || unsafe { GetAsyncKeyState(VK_F10) < 0 };
            let first_person = hook.flag(IS_FIRST_PERSON_CAMERA_ACTIVE, &[0, 0, 0]);
            if !focusing && modifier && hook.flag(IS_USING_KEYBOARD_AND_MOUSE, &[0]) {
                let step = wheel_step(&hook, physical);
                if step != 0.0 {
                    if !engaged && !first_person {
                        current = gameplay_distance(&hook).unwrap_or(DEFAULT_DISTANCE);
                        target = current;
                        velocity = 0.0;
                    }
                    engaged = true;
                    if view_change
                        .as_ref()
                        .is_some_and(|change| change.first_person == (step > 0.0))
                    {
                        view_change = None;
                    }
                    if first_person {
                        extra_zoom = 0.0;
                        if step > 0.0 && view_change.is_none() {
                            current = MIN_DISTANCE;
                            target = (MIN_DISTANCE
                                * ZOOM_RATIO.powf((step - 1.0).clamp(0.0, 32.0)))
                            .min(MAX_DISTANCE);
                            velocity = 0.0;
                            view_change = Some(ViewChange::new(false, now));
                        } else if step > 0.0 {
                            target = (target * ZOOM_RATIO.powf(step.min(32.0))).min(MAX_DISTANCE);
                        }
                    } else {
                        let steps_to_limit = (target / MIN_DISTANCE).log(ZOOM_RATIO);
                        extra_zoom = if step < 0.0 {
                            extra_zoom + (-step - steps_to_limit).max(0.0)
                        } else {
                            0.0
                        };
                        target = (target * ZOOM_RATIO.powf(step.clamp(-32.0, 32.0)))
                            .clamp(MIN_DISTANCE, MAX_DISTANCE);
                        if extra_zoom >= 0.999 && view_change.is_none() {
                            view_change = Some(ViewChange::new(true, now));
                            extra_zoom = 0.0;
                        }
                    }
                }
                if view_change
                    .as_mut()
                    .is_some_and(|change| !change.advance(&hook, first_person, now))
                {
                    view_change = None;
                    extra_zoom = 0.0;
                }
            } else {
                view_change = None;
                extra_zoom = 0.0;
            }

            if engaged && !first_person {
                if focusing {
                    resume_from_camera = true;
                    velocity = 0.0;
                    let approach = -(-FOCUS_RESPONSE * elapsed).exp_m1();
                    current += (FOCUS_DISTANCE.min(current) - current) * approach;
                    let distance = u64::from(current.to_bits());
                    hook.command(SET_ORBIT_LIMITS, &[distance, distance]);
                } else {
                    if resume_from_camera {
                        current = gameplay_distance(&hook).unwrap_or(current);
                        velocity = 0.0;
                        resume_from_camera = false;
                    }
                    let offset = current - target;
                    let decay = (-RESPONSE * elapsed).exp();
                    let change = (velocity + RESPONSE * offset) * elapsed;
                    current = target + (offset + change) * decay;
                    velocity = (velocity - RESPONSE * change) * decay;
                    let distance = u64::from(current.to_bits());
                    hook.command(SET_ORBIT_LIMITS, &[distance, distance]);
                }
            }
        } else if engaged {
            view_change = None;
            extra_zoom = 0.0;
            resume_from_camera = true;
        }

        hook.wait_frame();
    }
}
