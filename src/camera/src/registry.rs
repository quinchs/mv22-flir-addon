use std::ffi::{CStr, c_char, c_void};

use crate::module::Module;

const IDENTIFIER: &CStr = c"??0Identifier@Common@@QEAA@PEBD@Z";
const ADD_IDENTIFIER: &CStr = c"?addIdentifier@Factory@Common@@QEAAXAEBVIdentifier@2@@Z";
const ADD_FACTORY: &CStr = c"?addFactory@FactoryManager@Common@@IEAAXPEAVFactory@2@@Z";
const GET_REGISTRY: &CStr = c"?getRegistry@@YAXPEAPEAVFactoryManager@Common@@@Z";

const MANAGER_CREATE_INSTANCE: usize = 0x10;
const MANAGER_REFS: usize = 0x8;

/// A node of MSVC's `std::list`.
#[repr(C)]
struct ListNode {
    next: *mut ListNode,
    prev: *mut ListNode,
    value: usize,
}

#[repr(C)]
pub struct Factory {
    table: *const usize,
    /// Starts at 1, so nobody ever releases it.
    refs: i32,
    _pad: i32,
    list_head: *mut ListNode,
    list_size: usize,
}

pub type CreateFn = unsafe extern "C" fn(*mut Factory, *const usize) -> *mut c_void;
pub type DestroyFn = unsafe extern "C" fn(*mut Factory, *mut c_void);

unsafe extern "C" fn nothing(_: *mut Factory) {}

pub fn new_factory(create: CreateFn, destroy: DestroyFn) -> *mut Factory {
    let table: &'static [usize; 4] = Box::leak(Box::new([
        nothing as *const () as usize,
        nothing as *const () as usize,
        create as *const () as usize,
        destroy as *const () as usize,
    ]));
    let head = Box::into_raw(Box::new(ListNode {
        next: std::ptr::null_mut(),
        prev: std::ptr::null_mut(),
        value: 0,
    }));
    unsafe {
        (*head).next = head;
        (*head).prev = head;
    }
    Box::into_raw(Box::new(Factory {
        table: table.as_ptr(),
        refs: 1,
        _pad: 0,
        list_head: head,
        list_size: 0,
    }))
}

#[derive(Clone, Copy)]
pub struct Registry {
    identifier: unsafe extern "C" fn(*mut usize, *const c_char) -> *mut usize,
    add_identifier: unsafe extern "C" fn(*mut Factory, *const usize),
    get_registry: unsafe extern "C" fn(*mut *mut c_void),
    add_factory: unsafe extern "C" fn(*mut c_void, *mut Factory),
}

impl Registry {
    pub fn find(core: &Module) -> Result<Registry, String> {
        unsafe {
            Ok(Registry {
                identifier: std::mem::transmute::<usize, _>(core.symbol(IDENTIFIER)?),
                add_identifier: std::mem::transmute::<usize, _>(core.symbol(ADD_IDENTIFIER)?),
                get_registry: std::mem::transmute::<usize, _>(core.symbol(GET_REGISTRY)?),
                add_factory: std::mem::transmute::<usize, _>(core.symbol(ADD_FACTORY)?),
            })
        }
    }

    fn identifier_of(&self, name: &str) -> usize {
        let text = format!("class cockpit::{name}\0");
        let mut identifier = 0;
        unsafe { (self.identifier)(&mut identifier, text.as_ptr().cast()) };
        identifier
    }

    fn with_manager<T>(&self, f: impl FnOnce(*mut c_void) -> T) -> Result<T, String> {
        let mut manager = std::ptr::null_mut();
        unsafe { (self.get_registry)(&mut manager) };
        if manager.is_null() {
            return Err("DCS has no factory manager yet".into());
        }
        let result = f(manager);
        // `getRegistry` took a reference for us.
        unsafe {
            let refs = (manager as usize + MANAGER_REFS) as *mut i32;
            *refs -= 1;
            if *refs == 0 {
                let release = **(manager as *const *const usize);
                std::mem::transmute::<usize, unsafe extern "C" fn(*mut c_void)>(release)(manager);
            }
        }
        Ok(result)
    }

    pub fn register(&self, factory: *mut Factory, name: &str) -> Result<(), String> {
        let identifier = self.identifier_of(name);
        unsafe { (self.add_identifier)(factory, &identifier) };
        self.with_manager(|manager| unsafe { (self.add_factory)(manager, factory) })
    }

    pub fn plain_indicator(&self) -> *mut c_void {
        let identifier = self.identifier_of("ccIndicator");
        self.with_manager(|manager| {
            unsafe {
                let table = *(manager as *const usize);
                let create = *((table + MANAGER_CREATE_INSTANCE) as *const usize);
                std::mem::transmute::<usize, unsafe extern "C" fn(*mut c_void, *const usize) -> *mut c_void>(
                    create,
                )(manager, &identifier)
            }
        })
        .unwrap_or(std::ptr::null_mut())
    }
}
