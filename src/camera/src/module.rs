use std::ffi::{CStr, c_void};

use crate::pe::{self, Fingerprint};
use crate::win;

pub struct Module {
    name: String,
    base: *mut c_void,
}

impl Module {
    pub fn loaded(name: &str) -> Result<Module, String> {
        let base = unsafe { win::GetModuleHandleW(win::wide(name).as_ptr()) };
        if base.is_null() {
            return Err(format!("{name} isn't loaded"));
        }
        Ok(Module { name: name.into(), base })
    }

    pub fn build(&self) -> Option<Fingerprint> {
        unsafe { pe::read(self.base.cast()) }
    }

    pub fn symbol(&self, name: &CStr) -> Result<usize, String> {
        let address = unsafe { win::GetProcAddress(self.base, name.as_ptr()) };
        if address.is_null() {
            return Err(format!("{} has no {}", self.name, name.to_string_lossy()));
        }
        Ok(address as usize)
    }
}
