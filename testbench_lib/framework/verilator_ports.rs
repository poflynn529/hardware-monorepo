use std::{ffi::c_void, rc::Rc};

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
pub struct Input<T: Copy> {
    ptr: *mut T,
    _owner: Rc<ModelOwner>,
}

impl<T: Copy> Input<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to uniquely writable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *mut T, owner: Rc<ModelOwner>) -> Self {
        Self { ptr, _owner: owner }
    }

    #[inline]
    pub fn drive(&mut self, value: T) {
        unsafe { self.ptr.write(value) };
    }
}

/// A directly readable Verilator output port.
pub struct Output<T: Copy> {
    ptr: *const T,
    _owner: Rc<ModelOwner>,
}

impl<T: Copy> Output<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to readable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *const T, owner: Rc<ModelOwner>) -> Self {
        Self { ptr, _owner: owner }
    }

    #[inline]
    pub fn sample(&self) -> T {
        unsafe { self.ptr.read() }
    }
}

/// A directly readable and writable Verilator inout port.
pub struct Inout<T: Copy> {
    ptr: *mut T,
    _owner: Rc<ModelOwner>,
}

impl<T: Copy> Inout<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must refer to uniquely writable storage in `owner`'s model.
    pub unsafe fn from_raw(ptr: *mut T, owner: Rc<ModelOwner>) -> Self {
        Self { ptr, _owner: owner }
    }

    #[inline]
    pub fn drive(&mut self, value: T) {
        unsafe { self.ptr.write(value) };
    }

    #[inline]
    pub fn sample(&self) -> T {
        unsafe { self.ptr.read() }
    }
}
