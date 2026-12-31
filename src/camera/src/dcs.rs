use std::ffi::{CStr, c_char, c_void};

use crate::memory;
use crate::module::Module;
use crate::pe::Fingerprint;

pub const BUILDS: &[(&str, u32, u32)] = &[
    ("CockpitBase.dll", 0x6B214E7A, 0x68F000),
    ("Visualizer.dll", 0x6B214E63, 0x340000),
    ("GraphicsVista.dll", 0x6B214C37, 0x62000),
    ("edCore.dll", 0x6B1C53C6, 0xAAD000),
];

const INDICATOR_CTOR: &CStr = c"??0ccIndicator@cockpit@@QEAA@XZ";
const INDICATOR_DTOR: &CStr = c"??1ccIndicator@cockpit@@UEAA@XZ";
const INDICATOR_TABLE: &CStr = c"??_7ccIndicator@cockpit@@6BccContextRelatedObject@1@@";
const INITIALIZE: &CStr =
    c"?initialize@ccIndicator@cockpit@@UEAAXPEAVavDevice@2@EAEBV?$basic_string@D@ed@@@Z";
const MAKE_DEFAULT_ACTIVITY: &CStr = c"?make_default_activity@ccDrawable@cockpit@@QEAAXN@Z";
const CONTROL: &CStr = c"?control@ccIndicator@cockpit@@UEAAXXZ";
const DRAW_TO_TARGET: &CStr = c"?draw_to_render_target@ccDrawable@cockpit@@UEAAXXZ";
const GET_CAMERA: &CStr = c"?get_camera@ccIndicator@cockpit@@UEAAAEBVCamera@Graphics@@XZ";
const GET_RENDER_TARGET: &CStr = c"?get_render_target@ccIndicator@cockpit@@UEBA?BHXZ";
const GET_FLIR_TECHNIQUE: &CStr = c"?GET_FLIR_TECHNIQUE@cockpit@@YA?AW4TVScreenCondition@@XZ";

pub const SIZEOF_INDICATOR: usize = 0x660;
pub const INDICATOR_SLOTS: usize = 41;
pub const INDICATOR_IDENTIFIER: usize = 0x10;
pub const INDICATOR_CAMERA: usize = 0x90;

pub const SLOT_DELETING_DTOR: usize = 0x08;
pub const SLOT_INITIALIZE: usize = 0x10;
pub const SLOT_DRAW_TO_TARGET: usize = 0x48;
pub const SLOT_CONTROL: usize = 0x68;
pub const SLOT_GET_CAMERA: usize = 0xA8;
pub const SLOT_GET_CONDITION: usize = 0xB8;
pub const SLOT_GET_SCREEN_PARAMS: usize = 0xC0;

const PLATFORM_CTOR: &CStr = c"??0avPlatform@cockpit@@QEAA@XZ";
const PLATFORM_DTOR: &CStr = c"??1avPlatform@cockpit@@QEAA@XZ";
const PLATFORM_TABLE: &CStr = c"??_7avPlatform@cockpit@@6B@";
const PLATFORM_FILL_CAMERA: &CStr = c"?fill_camera@avPlatform@cockpit@@UEBAXAEAVCamera@Graphics@@@Z";
const PLATFORM_SET_MOUNT: &CStr =
    c"?setPlatformInitialLocalPosition@avPlatform@cockpit@@UEAAXAEBV?$wPosition3@N@@@Z";
const PLATFORM_SET_CARRIER: &CStr = c"?set_carrier@avPlatform@cockpit@@UEAAXPEAVMovingObject@@@Z";
const PLATFORM_UPDATE: &CStr = c"?update_platform_position@avPlatform@cockpit@@QEAAXXZ";

pub const SIZEOF_PLATFORM: usize = 0x230;
pub const PLATFORM_SLOTS: usize = 12;
pub const PLATFORM_SLOT_FILL_CAMERA: usize = 0x10;
pub const PLATFORM_SLOT_SET_MOUNT: usize = 0x20;
pub const PLATFORM_SLOT_SET_CARRIER: usize = 0x38;

/// 0 is a perspective camera.
pub const CAMERA_TYPE: usize = 0x00;
pub const CAMERA_ROWS: usize = 0x230;
pub const CAMERA_POSITION: usize = 0x260;
pub const CAMERA_FOV_H: usize = 0x2B0;
pub const CAMERA_FOV_V: usize = 0x2B4;
pub const CAMERA_ASPECT: usize = 0x2B8;
pub const CAMERA_DIRTY: usize = 0x308;

const CONTEXTS: &CStr = c"?contexts_ptr@ccCockpitContext@cockpit@@0PAPEAV12@A";
pub const OWN_UNIT_LINK: usize = 0x28;
pub const OWN_UNIT_BASE: usize = 0x100;

const PARAM_HANDLE: &CStr = c"ed_cockpit_get_parameter_handle";
const PARAM_SET: &CStr = c"ed_cockpit_update_parameter_with_number";
const PARAM_GET: &CStr = c"ed_cockpit_parameter_value_to_number";

pub type ThisFn = unsafe extern "C" fn(*mut c_void);
pub type InitializeFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u8, *const c_void);

pub struct Api {
    pub indicator_ctor: ThisFn,
    pub indicator_dtor: ThisFn,
    pub initialize: InitializeFn,
    pub make_default_activity: unsafe extern "C" fn(*mut c_void, f64),
    pub render_target: unsafe extern "C" fn(*mut c_void) -> i32,
    pub flir_technique: unsafe extern "C" fn() -> i32,
    pub indicator_table: Vec<usize>,

    pub platform_ctor: ThisFn,
    pub platform_dtor: ThisFn,
    pub platform_fill_camera: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub platform_set_mount: unsafe extern "C" fn(*mut c_void, *const [f64; 16]),
    pub platform_set_carrier: unsafe extern "C" fn(*mut c_void, usize),
    pub platform_update: ThisFn,

    pub contexts: usize,
    pub param_handle: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub param_set: unsafe extern "C" fn(*mut c_void, f64),
    pub param_get: unsafe extern "C" fn(*const c_void, *mut f64, bool) -> bool,
}

pub fn known(name: &str) -> Result<Module, String> {
    let module = Module::loaded(name)?;
    let found = module.build().ok_or_else(|| format!("{name} has no header"))?;
    let known = BUILDS.iter().any(|&(n, timestamp, size_of_image)| {
        n == name && found == Fingerprint { machine: 0x8664, timestamp, size_of_image }
    });
    if known { Ok(module) } else { Err(format!("unknown build of {name}: {found}")) }
}

/// The type information sits just before the first function.
fn read_table(address: usize, slots: usize) -> Result<Vec<usize>, String> {
    (0..=slots)
        .map(|i| memory::read::<usize>(address - 8 + i * 8))
        .collect::<Option<_>>()
        .ok_or_else(|| "a class table can't be read".into())
}

fn check_slots(table: &[usize], expected: &[(usize, usize)]) -> Result<(), String> {
    match expected.iter().find(|&&(slot, address)| table.get(1 + slot / 8) != Some(&address)) {
        Some((slot, _)) => Err(format!("a class table's function +0x{slot:X} isn't the expected one")),
        None => Ok(()),
    }
}

impl Api {
    pub fn resolve() -> Result<Api, String> {
        let cockpit = known("CockpitBase.dll")?;
        known("Visualizer.dll")?;
        known("GraphicsVista.dll")?;
        let f = |name: &CStr| cockpit.symbol(name);

        let indicator_table = read_table(f(INDICATOR_TABLE)?, INDICATOR_SLOTS)?;
        check_slots(
            &indicator_table,
            &[
                (SLOT_INITIALIZE, f(INITIALIZE)?),
                (SLOT_DRAW_TO_TARGET, f(DRAW_TO_TARGET)?),
                (SLOT_CONTROL, f(CONTROL)?),
                (SLOT_GET_CAMERA, f(GET_CAMERA)?),
            ],
        )?;
        check_slots(
            &read_table(f(PLATFORM_TABLE)?, PLATFORM_SLOTS)?,
            &[
                (PLATFORM_SLOT_FILL_CAMERA, f(PLATFORM_FILL_CAMERA)?),
                (PLATFORM_SLOT_SET_MOUNT, f(PLATFORM_SET_MOUNT)?),
                (PLATFORM_SLOT_SET_CARRIER, f(PLATFORM_SET_CARRIER)?),
            ],
        )?;

        unsafe {
            Ok(Api {
                indicator_ctor: std::mem::transmute::<usize, _>(f(INDICATOR_CTOR)?),
                indicator_dtor: std::mem::transmute::<usize, _>(f(INDICATOR_DTOR)?),
                initialize: std::mem::transmute::<usize, _>(f(INITIALIZE)?),
                make_default_activity: std::mem::transmute::<usize, _>(f(MAKE_DEFAULT_ACTIVITY)?),
                render_target: std::mem::transmute::<usize, _>(f(GET_RENDER_TARGET)?),
                flir_technique: std::mem::transmute::<usize, _>(f(GET_FLIR_TECHNIQUE)?),
                indicator_table,
                platform_ctor: std::mem::transmute::<usize, _>(f(PLATFORM_CTOR)?),
                platform_dtor: std::mem::transmute::<usize, _>(f(PLATFORM_DTOR)?),
                platform_fill_camera: std::mem::transmute::<usize, _>(f(PLATFORM_FILL_CAMERA)?),
                platform_set_mount: std::mem::transmute::<usize, _>(f(PLATFORM_SET_MOUNT)?),
                platform_set_carrier: std::mem::transmute::<usize, _>(f(PLATFORM_SET_CARRIER)?),
                platform_update: std::mem::transmute::<usize, _>(f(PLATFORM_UPDATE)?),
                contexts: f(CONTEXTS)?,
                param_handle: std::mem::transmute::<usize, _>(f(PARAM_HANDLE)?),
                param_set: std::mem::transmute::<usize, _>(f(PARAM_SET)?),
                param_get: std::mem::transmute::<usize, _>(f(PARAM_GET)?),
            })
        }
    }

    pub fn own_aircraft(&self) -> Option<usize> {
        let context = memory::read::<usize>(self.contexts).filter(|&c| c != 0)?;
        let link = memory::read::<usize>(context + OWN_UNIT_LINK).filter(|&l| l != 0)?;
        link.checked_sub(OWN_UNIT_BASE)
    }

    pub fn get(&self, name: &CStr) -> Option<f64> {
        let mut value = 0.0;
        let found = unsafe {
            let handle = (self.param_handle)(name.as_ptr());
            !handle.is_null() && (self.param_get)(handle, &mut value, false)
        };
        (found && value.is_finite()).then_some(value)
    }

    pub fn set(&self, name: &CStr, value: f64) {
        unsafe {
            let handle = (self.param_handle)(name.as_ptr());
            if !handle.is_null() {
                (self.param_set)(handle, value);
            }
        }
    }
}
