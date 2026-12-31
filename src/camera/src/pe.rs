#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub machine: u16,
    pub timestamp: u32,
    pub size_of_image: u32,
}

impl std::fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "machine 0x{:04X} timestamp 0x{:08X} size 0x{:X}",
            self.machine, self.timestamp, self.size_of_image
        )
    }
}

pub unsafe fn read(base: *const u8) -> Option<Fingerprint> {
    unsafe {
        if read_u16(base, 0) != 0x5A4D {
            return None; // "MZ"
        }
        let nt = base.add(read_u32(base, 0x3C) as usize);
        if read_u32(nt, 0) != 0x0000_4550 {
            return None; // "PE\0\0"
        }
        let optional = nt.add(24);
        if read_u16(optional, 0) != 0x20B {
            return None; // PE32+
        }
        Some(Fingerprint {
            machine: read_u16(nt, 4),
            timestamp: read_u32(nt, 8),
            size_of_image: read_u32(optional, 56),
        })
    }
}

unsafe fn read_u16(base: *const u8, offset: usize) -> u16 {
    unsafe { base.add(offset).cast::<u16>().read_unaligned() }
}

unsafe fn read_u32(base: *const u8, offset: usize) -> u32 {
    unsafe { base.add(offset).cast::<u32>().read_unaligned() }
}
