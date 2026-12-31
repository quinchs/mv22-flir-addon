use std::ffi::{OsString, c_char, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    pub fn GetProcAddress(module: *mut c_void, proc_name: *const c_char) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, module_name: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, file_name: *mut u16, size: u32) -> u32;
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pin(module: *mut c_void) {
    const PIN_BY_ADDRESS: u32 = 0x1 | 0x4;
    let mut out = std::ptr::null_mut();
    unsafe { GetModuleHandleExW(PIN_BY_ADDRESS, module.cast(), &mut out) };
}

pub fn module_path(module: *mut c_void) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    let len = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (len > 0 && len < buffer.len()).then(|| OsString::from_wide(&buffer[..len]).into())
}
