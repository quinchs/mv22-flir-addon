use std::ffi::{c_char, c_int, c_void};
use std::path::PathBuf;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(file_name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn load(path: &std::path::Path) -> *mut c_void {
    const LOOK_BESIDE_IT_FIRST: u32 = 0x8;
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOOK_BESIDE_IT_FIRST) };
    assert!(!module.is_null(), "{path:?}: {}", std::io::Error::last_os_error());
    module
}

fn symbol(module: *mut c_void, name: &std::ffi::CStr) -> *mut c_void {
    let address = unsafe { GetProcAddress(module, name.as_ptr()) };
    assert!(!address.is_null(), "{name:?}");
    address
}

#[test]
fn dcs_finds_the_class_and_gets_no_camera_from_an_unknown_build() {
    let Some(bin) = std::env::var_os("DCS_BIN").map(PathBuf::from) else {
        eprintln!("SKIPPED: DCS_BIN isn't set");
        return;
    };
    let dll = std::env::current_exe().unwrap().with_file_name("OspreyFlir.dll");
    let log = || std::fs::read_to_string(dll.with_file_name("OspreyFlir.log")).unwrap();

    let core = load(&bin.join("edCore.dll"));
    let ours = load(&dll);
    assert!(log().contains("registered OspreyFlir::ccCamera"), "{}", log());

    type Open = unsafe extern "C" fn(*mut c_void) -> c_int;
    let open: Open = unsafe { std::mem::transmute(symbol(ours, c"luaopen_OspreyFlir")) };
    assert_eq!(unsafe { open(std::ptr::null_mut()) }, 0);

    let make = |name: &std::ffi::CStr| unsafe {
        type Identify = unsafe extern "C" fn(*mut usize, *const c_char) -> *mut usize;
        type GetRegistry = unsafe extern "C" fn(*mut *mut c_void);
        type Make = unsafe extern "C" fn(*mut c_void, *const usize) -> *mut c_void;
        let identify: Identify = std::mem::transmute(symbol(core, c"??0Identifier@Common@@QEAA@PEBD@Z"));
        let registry: GetRegistry =
            std::mem::transmute(symbol(core, c"?getRegistry@@YAXPEAPEAVFactoryManager@Common@@@Z"));
        let make: Make = std::mem::transmute(symbol(
            core,
            c"?createInstance@FactoryManager@Common@@UEAAPEAVIdentifiable@2@AEBVIdentifier@2@@Z",
        ));
        let (mut identifier, mut manager) = (0, std::ptr::null_mut());
        identify(&mut identifier, name.as_ptr());
        registry(&mut manager);
        make(manager, &identifier)
    };
    assert!(make(c"class cockpit::OspreyFlir::ccNothing").is_null());
    assert!(!log().contains("ERROR"), "{}", log());

    assert!(make(c"class cockpit::OspreyFlir::ccCamera").is_null());
    let log = log();
    assert!(log.contains("ERROR no FLIR picture on this DCS build: CockpitBase.dll isn't loaded"), "{log}");
    assert!(log.contains("made a plain, empty indicator instead"), "{log}");
}
