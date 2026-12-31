//! Two threads come here: `control` runs with the simulation, and the renderer calls the getters each
//! frame. `Shared` passes between them, and its lock is never held during a call into DCS.

use std::alloc::Layout;
use std::cell::UnsafeCell;
use std::ffi::{CStr, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::aim::{self, Aim, Angles, Goal, PERIOD_S};
use crate::dcs::{self, Api};
use crate::log;
use crate::picture::{self, Tuning};
use crate::registry::{Factory, Registry, new_factory};

const CLASS: &str = "OspreyFlir::ccCamera";
/// DCS counts targets from 0: this is the port's target "6".
const RENDER_TARGET: i32 = 5;

const REQUEST: &CStr = c"OSPREY_FLIR_SENSOR_REQUEST";
const PICTURE: &CStr = c"OSPREY_FLIR_PICTURE";
const AZ_DEG: &CStr = c"OSPREY_FLIR_AZ_DEG";
const EL_DEG: &CStr = c"OSPREY_FLIR_EL_DEG";
const FOV_DEG: &CStr = c"OSPREY_FLIR_FOV_DEG";
const POLARITY: &CStr = c"OSPREY_FLIR_POLARITY";
const POLARITY_BLACK_HOT: f64 = 2.0;
const MODE: &CStr = c"OSPREY_FLIR_MODE";
const MODE_FPV: f64 = 1.0;
const PATH_GAMMA_DEG: &CStr = c"MFD_FPV_FREE_GAMMA_DEG";
const PATH_DRIFT_DEG: &CStr = c"MFD_FPV_FREE_DRIFT_DEG";
const PITCH_DEG: &CStr = c"MFD_PITCH_DEG";
const ROLL_RAD: &CStr = c"MFD_ROLL_RAD";

const FORWARD_M: &CStr = c"OSPREYFLIR_FORWARD_M";
const DOWN_M: &CStr = c"OSPREYFLIR_DOWN_M";
const RIGHT_M: &CStr = c"OSPREYFLIR_RIGHT_M";
const GAIN: &CStr = c"OSPREYFLIR_GAIN";
const LEVEL: &CStr = c"OSPREYFLIR_LEVEL";
const SHARPNESS: &CStr = c"OSPREYFLIR_SHARPNESS";
/// 1 once the others are set: a parameter nobody has set can read as 0.
const CONFIGURED: &CStr = c"OSPREYFLIR_CONFIGURED";

const SPOT_ON: &CStr = c"OSPREYFLIR_SPOT_ON";
const SPOT_X: &CStr = c"OSPREYFLIR_SPOT_X";
const SPOT_Y: &CStr = c"OSPREYFLIR_SPOT_Y";
const SPOT_Z: &CStr = c"OSPREYFLIR_SPOT_Z";
/// While this is on, the port overwrites AZ_DEG and EL_DEG with the view's angles.
const TURRET_ON: &CStr = c"OSPREYFLIR_TURRET_ON";
const TURRET_AZ: &CStr = c"OSPREYFLIR_TURRET_AZ";
const TURRET_EL: &CStr = c"OSPREYFLIR_TURRET_EL";
const AT: [&CStr; 3] = [c"OSPREYFLIR_AT_X", c"OSPREYFLIR_AT_Y", c"OSPREYFLIR_AT_Z"];
const BODY: [[&CStr; 3]; 3] = [
    [c"OSPREYFLIR_AHEAD_X", c"OSPREYFLIR_AHEAD_Y", c"OSPREYFLIR_AHEAD_Z"],
    [c"OSPREYFLIR_ABOVE_X", c"OSPREYFLIR_ABOVE_Y", c"OSPREYFLIR_ABOVE_Z"],
    [c"OSPREYFLIR_RIGHT_X", c"OSPREYFLIR_RIGHT_Y", c"OSPREYFLIR_RIGHT_Z"],
];
const VIEW_ON: &CStr = c"OSPREYFLIR_VIEW_ON";
const FRAME_CURRENT_S: f64 = 0.3;
const VIEW_AZ: &CStr = c"OSPREYFLIR_VIEW_AZ";
const VIEW_EL: &CStr = c"OSPREYFLIR_VIEW_EL";

static REGISTRY: OnceLock<Registry> = OnceLock::new();
static API: OnceLock<Result<Api, String>> = OnceLock::new();

pub fn register() {
    let result = dcs::known("edCore.dll").and_then(|core| Registry::find(&core)).and_then(|registry| {
        let registry = REGISTRY.get_or_init(|| registry);
        registry.register(new_factory(create, destroy), CLASS)
    });
    match result {
        Ok(()) => log::line(&format!("registered {CLASS}")),
        Err(why) => log::line(&format!("ERROR {CLASS} isn't registered: {why}")),
    }
}

fn api() -> Option<&'static Api> {
    API.get_or_init(|| {
        let api = Api::resolve();
        match &api {
            Ok(_) => log::line("this DCS build is known"),
            Err(why) => log::line(&format!("ERROR no FLIR picture on this DCS build: {why}")),
        }
        api
    })
    .as_ref()
    .ok()
}

#[derive(Default)]
struct Update {
    aircraft: Option<usize>,
    tuning: Option<Tuning>,
    failed: bool,
}

#[derive(Clone, Copy)]
struct Frame {
    now_s: f64,
    at: [f32; 3],
    body: aim::Rows,
    view: Angles,
}

#[derive(Default)]
struct Shared {
    on: bool,
    /// Stays true when the picture stops or the aircraft goes, for a frame that's already under way.
    placed: bool,
    fov: f32,
    black_hot: bool,
    tuning: Tuning,
    aim: Aim,
    last: Option<Frame>,
    taken: u32,
}

#[repr(C, align(16))]
struct Platform(UnsafeCell<[u8; dcs::SIZEOF_PLATFORM]>);

#[repr(C)]
struct Extra {
    platform: Platform,
    update: Mutex<Update>,
    shared: Mutex<Shared>,
}

impl Extra {
    fn platform(&self) -> *mut c_void {
        self.platform.0.get().cast()
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

const LAYOUT: Layout = match Layout::from_size_align(dcs::SIZEOF_INDICATOR + size_of::<Extra>(), 16) {
    Ok(layout) => layout,
    Err(_) => panic!(),
};
const _: () = assert!(dcs::SIZEOF_INDICATOR.is_multiple_of(align_of::<Extra>()));

unsafe fn extra<'a>(object: *mut c_void) -> &'a Extra {
    unsafe { &*object.byte_add(dcs::SIZEOF_INDICATOR).cast() }
}

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        log::line("ERROR an internal error, stopped before it reached DCS");
        fallback
    })
}

/// The first entry is type information, so the functions start at 1.
fn table(api: &Api) -> &'static [usize] {
    static TABLE: OnceLock<Vec<usize>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = api.indicator_table.clone();
        for (slot, function) in [
            (dcs::SLOT_DELETING_DTOR, deleting_dtor as *const () as usize),
            (dcs::SLOT_INITIALIZE, initialize as *const () as usize),
            (dcs::SLOT_DRAW_TO_TARGET, draw_to_target as *const () as usize),
            (dcs::SLOT_CONTROL, control as *const () as usize),
            (dcs::SLOT_GET_CAMERA, get_camera as *const () as usize),
            (dcs::SLOT_GET_CONDITION, get_condition as *const () as usize),
            (dcs::SLOT_GET_SCREEN_PARAMS, get_screen_params as *const () as usize),
        ] {
            table[1 + slot / 8] = function;
        }
        table
    })
}

unsafe extern "C" fn create(_: *mut Factory, identifier: *const usize) -> *mut c_void {
    guard(std::ptr::null_mut(), || {
        let Some(api) = api() else {
            log::line("made a plain, empty indicator instead");
            return REGISTRY.get().map_or(std::ptr::null_mut(), Registry::plain_indicator);
        };
        unsafe {
            let object: *mut c_void = std::alloc::alloc_zeroed(LAYOUT).cast();
            if object.is_null() {
                return object;
            }
            (api.indicator_ctor)(object);
            object.cast::<usize>().write(table(api).as_ptr().add(1) as usize);
            object.byte_add(dcs::INDICATOR_IDENTIFIER).cast::<usize>().write(*identifier);
            let ours: *mut Extra = object.byte_add(dcs::SIZEOF_INDICATOR).cast();
            (&raw mut (*ours).update).write(Mutex::default());
            (&raw mut (*ours).shared).write(Mutex::default());
            (api.platform_ctor)((*ours).platform());
            log::line("camera made");
            object
        }
    })
}

unsafe extern "C" fn destroy(_: *mut Factory, object: *mut c_void) {
    if object.is_null() {
        return;
    }
    unsafe {
        let table = *object.cast::<*const usize>();
        let slot = *table.byte_add(dcs::SLOT_DELETING_DTOR);
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut c_void, u32) -> *mut c_void>(slot)(object, 1);
    }
}

unsafe extern "C" fn deleting_dtor(this: *mut c_void, flags: u32) -> *mut c_void {
    guard(this, || {
        if let Some(api) = api() {
            unsafe {
                (api.platform_dtor)(extra(this).platform());
                std::ptr::drop_in_place(this.byte_add(dcs::SIZEOF_INDICATOR).cast::<Extra>());
                (api.indicator_dtor)(this);
                if flags & 1 != 0 {
                    std::alloc::dealloc(this.cast(), LAYOUT);
                }
            }
            log::line("camera removed");
        }
        this
    })
}

unsafe extern "C" fn initialize(this: *mut c_void, device: *mut c_void, page: u8, script: *const c_void) {
    guard((), || {
        let Some(api) = api() else { return };
        let target = unsafe {
            (api.initialize)(this, device, page, script);
            (api.make_default_activity)(this, PERIOD_S);
            (api.render_target)(this)
        };
        if target == RENDER_TARGET {
            log::line("set up on render target 6");
        } else {
            log::line(&format!("ERROR on render target {}, expected 6: no picture will show", target + 1));
        }
    });
}

/// Our page is empty, and DCS draws the whole picture.
unsafe extern "C" fn draw_to_target(_: *mut c_void) {}

fn read_tuning(api: &Api) -> Tuning {
    if api.get(CONFIGURED) != Some(1.0) {
        return Tuning::default();
    }
    Tuning::checked(
        [api.get(FORWARD_M), api.get(DOWN_M).map(|down| -down), api.get(RIGHT_M)],
        api.get(GAIN),
        api.get(LEVEL),
        api.get(SHARPNESS),
    )
}

fn read_path(api: &Api) -> Option<Angles> {
    if api.get(MODE) != Some(MODE_FPV) {
        return None;
    }
    let (gamma, drift) = (api.get(PATH_GAMMA_DEG)?, api.get(PATH_DRIFT_DEG)?);
    Some(aim::flight_path(gamma, drift, api.get(PITCH_DEG)?, api.get(ROLL_RAD)?))
}

fn read_spot(api: &Api) -> Option<[f64; 3]> {
    if api.get(SPOT_ON) != Some(1.0) {
        return None;
    }
    Some([api.get(SPOT_X)?, api.get(SPOT_Y)?, api.get(SPOT_Z)?])
}

fn read_turret(api: &Api) -> Angles {
    let (az, el) = if api.get(TURRET_ON) == Some(1.0) { (TURRET_AZ, TURRET_EL) } else { (AZ_DEG, EL_DEG) };
    Angles { az: api.get(az).unwrap_or(0.0), el: api.get(el).unwrap_or(0.0) }
}

fn publish(api: &Api, frame: &Frame) {
    let places = AT.iter().zip(frame.at);
    let axes = BODY.iter().zip(frame.body).flat_map(|(names, axis)| names.iter().zip(axis));
    for (name, value) in places.chain(axes) {
        api.set(name, f64::from(value));
    }
    api.set(VIEW_AZ, frame.view.az);
    api.set(VIEW_EL, frame.view.el);
}

fn fail(ours: &Extra) {
    lock(&ours.update).failed = true;
    ours.shared().on = false;
    if let Some(api) = api() {
        api.set(PICTURE, 0.0);
        api.set(VIEW_ON, 0.0);
    }
}

fn mount([forward, up, right]: [f64; 3]) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        forward, up, right, 1.0,
    ]
}

unsafe extern "C" fn control(this: *mut c_void) {
    let finished = guard(false, || {
        run_update(unsafe { extra(this) });
        true
    });
    if !finished {
        guard((), || fail(unsafe { extra(this) }));
    }
}

fn run_update(ours: &Extra) {
    let Some(api) = api() else { return };
    let mut update = lock(&ours.update);
    if update.failed {
        return;
    }

    let tuning = read_tuning(api);
    if update.tuning != Some(tuning) {
        unsafe { (api.platform_set_mount)(ours.platform(), &mount(tuning.turret)) };
        update.tuning = Some(tuning);
        log::line(&format!("{tuning:?}"));
    }
    let aircraft = api.own_aircraft();
    if update.aircraft != aircraft {
        unsafe { (api.platform_set_carrier)(ours.platform(), aircraft.unwrap_or(0)) };
        update.aircraft = aircraft;
        log::line(if aircraft.is_some() { "attached to our aircraft" } else { "our aircraft is gone" });
    }
    if aircraft.is_some() {
        unsafe { (api.platform_update)(ours.platform()) };
    }

    let requested = api.get(REQUEST).is_some_and(|r| r > 0.5);
    let goal = read_spot(api)
        .map(Goal::Spot)
        .unwrap_or_else(|| Goal::Turret(read_path(api).unwrap_or_else(|| read_turret(api))));

    let fov = api.get(FOV_DEG).and_then(picture::fov_rad);
    let black_hot = api.get(POLARITY) == Some(POLARITY_BLACK_HOT);
    let on = requested && aircraft.is_some() && fov.is_some();
    let (last, changed) = {
        let mut shared = ours.shared();
        let changed = shared.on != on;
        if changed && on {
            shared.taken = 0;
            shared.aim = Aim::default();
            shared.last = None;
        }
        shared.on = on;
        shared.placed |= on;
        shared.fov = fov.unwrap_or(shared.fov);
        shared.black_hot = black_hot;
        shared.tuning = tuning;
        shared.aim.push(log::now_s(), goal);
        (shared.last.filter(|_| on), changed)
    };
    let current = last.filter(|frame| log::now_s() - frame.now_s < FRAME_CURRENT_S);
    if let Some(frame) = &current {
        publish(api, frame);
    }
    api.set(VIEW_ON, if current.is_some() { 1.0 } else { 0.0 });
    api.set(PICTURE, if last.is_some() { 1.0 } else { 0.0 });
    if changed {
        log::line(if on { "picture on" } else { "picture off" });
    }
}

unsafe extern "C" fn get_condition(this: *mut c_void) -> i32 {
    guard(0, || {
        let Some(api) = api() else { return 0 };
        unsafe { if extra(this).shared().on { (api.flir_technique)() } else { 0 } }
    })
}

unsafe extern "C" fn get_camera(this: *mut c_void) -> *const c_void {
    // DCS's own version isn't called: it crashes without our aircraft.
    let camera = unsafe { this.byte_add(dcs::INDICATOR_CAMERA) };
    guard(camera.cast_const(), || {
        let Some(api) = api() else { return camera.cast_const() };
        let ours = unsafe { extra(this) };
        if !ours.shared().placed {
            return camera.cast_const();
        }
        let (body, at) = unsafe {
            (api.platform_fill_camera)(ours.platform(), camera);
            (read_rows(camera), camera.byte_add(dcs::CAMERA_POSITION).cast::<[f32; 3]>().read())
        };
        let (rows, fov, first) = {
            let mut shared = ours.shared();
            let now_s = log::now_s();
            let view = shared.aim.frame(now_s, body, at);
            shared.last = Some(Frame { now_s, at, body, view });
            shared.taken = shared.taken.saturating_add(u32::from(shared.on));
            (aim::rows(body, view), shared.fov, shared.on && shared.taken == 1)
        };
        unsafe {
            write_rows(camera, rows);
            for at in [dcs::CAMERA_FOV_H, dcs::CAMERA_FOV_V] {
                camera.byte_add(at).cast::<f32>().write(fov);
            }
            camera.byte_add(dcs::CAMERA_ASPECT).cast::<f32>().write(1.0);
            camera.byte_add(dcs::CAMERA_TYPE).cast::<u32>().write(0);
            camera.byte_add(dcs::CAMERA_DIRTY).cast::<u8>().write(1);
        }
        if first {
            let look = rows[0];
            log::line(&format!(
                "DCS took the camera: at {at:.1?}, looking {look:.3?}, {:.0} degrees wide",
                fov.to_degrees()
            ));
        }
        camera.cast_const()
    })
}

unsafe fn read_rows(camera: *mut c_void) -> aim::Rows {
    std::array::from_fn(|i| unsafe { camera.byte_add(dcs::CAMERA_ROWS + i * 0x10).cast::<[f32; 3]>().read() })
}

unsafe fn write_rows(camera: *mut c_void, rows: aim::Rows) {
    for (i, row) in rows.into_iter().enumerate() {
        unsafe { camera.byte_add(dcs::CAMERA_ROWS + i * 0x10).cast::<[f32; 3]>().write(row) };
    }
}

#[repr(C)]
struct Settings {
    first: *mut [f32; 2],
    count: i32,
}

unsafe extern "C" fn get_screen_params(this: *mut c_void, settings: *mut Settings) {
    guard((), || {
        let (tuning, black_hot) = {
            let shared = unsafe { extra(this) }.shared();
            (shared.tuning, shared.black_hot)
        };
        let Some(list) = (unsafe { settings.as_ref() }).filter(|list| !list.first.is_null()) else {
            return;
        };
        for (i, value) in picture::params(&tuning, black_hot) {
            if i < usize::try_from(list.count).unwrap_or(0) {
                unsafe { (*list.first.add(i))[0] = value };
            }
        }
    });
}
