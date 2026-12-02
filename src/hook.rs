use crate::script_main;
use std::ffi::c_void;

type Module = *mut c_void;

const DLL_PROCESS_ATTACH: u32 = 1;
const DLL_PROCESS_DETACH: u32 = 0;

#[link(name = "ScriptHookRDR2", kind = "raw-dylib")]
unsafe extern "C" {
    #[link_name = "?scriptRegister@@YAXPEAUHINSTANCE__@@P6AXXZ@Z"]
    fn script_register(module: Module, entry: extern "C" fn());
    #[link_name = "?scriptUnregister@@YAXPEAUHINSTANCE__@@@Z"]
    fn script_unregister(module: Module);
    #[link_name = "?scriptWait@@YAXK@Z"]
    fn script_wait(milliseconds: u32);
    #[link_name = "?nativeInit@@YAX_K@Z"]
    fn native_init(hash: u64);
    #[link_name = "?nativePush64@@YAX_K@Z"]
    fn native_push(arg: u64);
    #[link_name = "?nativeCall@@YAPEA_KXZ"]
    fn native_call() -> *const u64;
}

pub(super) struct ScriptHook;

impl ScriptHook {
    fn invoke_native(&self, hash: u64, args: &[u64]) -> *const u64 {
        unsafe {
            native_init(hash);
            for &arg in args {
                native_push(arg);
            }
            native_call()
        }
    }

    pub(super) fn call(&self, hash: u64, args: &[u64]) -> u32 {
        unsafe { self.invoke_native(hash, args).cast::<u32>().as_ref() }
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn position(&self, hash: u64, args: &[u64]) -> Option<[f32; 3]> {
        let result = self.invoke_native(hash, args);
        if result.is_null() {
            return None;
        }
        Some(std::array::from_fn(|index| unsafe {
            f32::from_bits(result.add(index).cast::<u32>().read())
        }))
    }

    pub(super) fn command(&self, hash: u64, args: &[u64]) {
        self.invoke_native(hash, args);
    }

    pub(super) fn flag(&self, hash: u64, args: &[u64]) -> bool {
        self.call(hash, args) != 0
    }

    pub(super) fn wait_frame(&self) {
        unsafe { script_wait(0) };
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: Module, reason: u32, reserved: *mut c_void) -> i32 {
    unsafe {
        match reason {
            DLL_PROCESS_ATTACH => script_register(module, script_main),
            DLL_PROCESS_DETACH if reserved.is_null() => {
                crate::wheel::detach();
                script_unregister(module);
            }
            _ => {}
        }
    }
    1
}
