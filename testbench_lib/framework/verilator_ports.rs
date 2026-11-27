use std::{ffi::c_void, rc::Rc};

pub trait PortValue: Copy {
    fn from_u64(value: u64) -> Self;
    fn into_u64(self) -> u64;
}

macro_rules! impl_port_value {
    ($($ty:ty),+) => {$(
        impl PortValue for $ty {
            fn from_u64(value: u64) -> Self {
                value as Self
            }

            fn into_u64(self) -> u64 {
                self as u64
            }
        }
    )+};
}

impl_port_value!(u8, u16, u32, u64);

pub struct ModelOwner {
    ptr: *mut c_void,
    destroy: unsafe extern "C" fn(*mut c_void),
}

impl ModelOwner {
    /// Take ownership of a foreign model allocation.
    ///
    /// # Safety
    ///
    /// `ptr` must identify a live model allocated for `destroy`, and this must be
    /// the only owner responsible for destroying it.
    pub unsafe fn new(ptr: *mut c_void, destroy: unsafe extern "C" fn(*mut c_void)) -> Self {
        Self { ptr, destroy }
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut c_void {
        self.ptr
    }
}

impl Drop for ModelOwner {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.ptr) };
    }
}

/// A directly writable Verilator input port.
enum InputBackend<T> {
    Direct(*mut T),
    Vpi {
        handle: *mut c_void,
        put: unsafe extern "C" fn(*mut c_void, u64),
    },
}

pub struct Input<T: PortValue> {
    backend: InputBackend<T>,
    _owner: Rc<ModelOwner>,
}

impl<T: PortValue> Input<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to uniquely writable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *mut T, owner: Rc<ModelOwner>) -> Self {
        Self {
            backend: InputBackend::Direct(ptr),
            _owner: owner,
        }
    }

    pub unsafe fn from_vpi(
        handle: *mut c_void,
        put: unsafe extern "C" fn(*mut c_void, u64),
        owner: Rc<ModelOwner>,
    ) -> Self {
        assert!(!handle.is_null());
        Self {
            backend: InputBackend::Vpi { handle, put },
            _owner: owner,
        }
    }

    #[inline]
    pub fn drive(&mut self, value: T) {
        unsafe {
            match self.backend {
                InputBackend::Direct(ptr) => ptr.write(value),
                InputBackend::Vpi { handle, put } => put(handle, value.into_u64()),
            }
        }
    }
}

/// A directly readable Verilator output port.
enum OutputBackend<T> {
    Direct(*const T),
    Vpi {
        handle: *mut c_void,
        get: unsafe extern "C" fn(*mut c_void) -> u64,
    },
}

pub struct Output<T: PortValue> {
    backend: OutputBackend<T>,
    _owner: Rc<ModelOwner>,
}

impl<T: PortValue> Output<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to readable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *const T, owner: Rc<ModelOwner>) -> Self {
        Self {
            backend: OutputBackend::Direct(ptr),
            _owner: owner,
        }
    }

    pub unsafe fn from_vpi(
        handle: *mut c_void,
        get: unsafe extern "C" fn(*mut c_void) -> u64,
        owner: Rc<ModelOwner>,
    ) -> Self {
        assert!(!handle.is_null());
        Self {
            backend: OutputBackend::Vpi { handle, get },
            _owner: owner,
        }
    }

    #[inline]
    pub fn sample(&self) -> T {
        unsafe {
            match self.backend {
                OutputBackend::Direct(ptr) => ptr.read(),
                OutputBackend::Vpi { handle, get } => T::from_u64(get(handle)),
            }
        }
    }
}

/// A directly readable and writable Verilator inout port.
enum InoutBackend<T> {
    Direct(*mut T),
    Vpi {
        handle: *mut c_void,
        get: unsafe extern "C" fn(*mut c_void) -> u64,
        put: unsafe extern "C" fn(*mut c_void, u64),
    },
}

pub struct Inout<T: PortValue> {
    backend: InoutBackend<T>,
    _owner: Rc<ModelOwner>,
}

impl<T: PortValue> Inout<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to uniquely writable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *mut T, owner: Rc<ModelOwner>) -> Self {
        Self {
            backend: InoutBackend::Direct(ptr),
            _owner: owner,
        }
    }

    pub unsafe fn from_vpi(
        handle: *mut c_void,
        get: unsafe extern "C" fn(*mut c_void) -> u64,
        put: unsafe extern "C" fn(*mut c_void, u64),
        owner: Rc<ModelOwner>,
    ) -> Self {
        assert!(!handle.is_null());
        Self {
            backend: InoutBackend::Vpi { handle, get, put },
            _owner: owner,
        }
    }

    #[inline]
    pub fn drive(&mut self, value: T) {
        unsafe {
            match self.backend {
                InoutBackend::Direct(ptr) => ptr.write(value),
                InoutBackend::Vpi { handle, put, .. } => put(handle, value.into_u64()),
            }
        }
    }

    #[inline]
    pub fn sample(&self) -> T {
        unsafe {
            match self.backend {
                InoutBackend::Direct(ptr) => ptr.read(),
                InoutBackend::Vpi { handle, get, .. } => T::from_u64(get(handle)),
            }
        }
    }
}
