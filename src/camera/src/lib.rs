#![allow(non_snake_case)]

mod aim;
mod camera;
mod dcs;
mod log;
mod memory;
mod module;
mod pe;
mod picture;
mod registry;
mod win;

use std::ffi::{c_int, c_void};

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH {
        let _ = std::panic::catch_unwind(|| {
            win::pin(module);
            if let Some(path) = win::module_path(module) {
                log::open(&path);
            }
            log::line(&format!("OspreyFlir {} loaded", env!("CARGO_PKG_VERSION")));
            camera::register();
        });
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn luaopen_OspreyFlir(_lua: *mut c_void) -> c_int {
    0
}
