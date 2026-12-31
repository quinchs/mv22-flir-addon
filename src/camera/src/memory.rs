use std::ffi::c_void;

#[repr(C)]
struct MemoryBasicInformation {
    base_address: *mut c_void,
    allocation_base: *mut c_void,
    allocation_protect: u32,
    partition_id: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(address: *const c_void, buffer: *mut MemoryBasicInformation, length: usize) -> usize;
}

const MEM_COMMIT: u32 = 0x1000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const READABLE: u32 = 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80;

fn readable_len(address: usize) -> usize {
    if address == 0 {
        return 0;
    }
    let mut info = std::mem::MaybeUninit::<MemoryBasicInformation>::uninit();
    let written = unsafe {
        VirtualQuery(address as *const c_void, info.as_mut_ptr(), size_of::<MemoryBasicInformation>())
    };
    if written == 0 {
        return 0;
    }
    let info = unsafe { info.assume_init() };
    let usable = info.state == MEM_COMMIT
        && info.protect & READABLE != 0
        && info.protect & (PAGE_GUARD | PAGE_NOACCESS) == 0;
    if !usable {
        return 0;
    }
    (info.base_address as usize + info.region_size).saturating_sub(address)
}

pub fn read<T: Copy>(address: usize) -> Option<T> {
    if readable_len(address) < size_of::<T>() {
        return None;
    }
    Some(unsafe { (address as *const T).read_unaligned() })
}
