/// A directly writable Verilator input port.
pub struct Input<T: Copy> {
    ptr: *mut T,
}

impl<T: Copy> Input<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must remain valid and uniquely writable for the lifetime of this object.
    pub unsafe fn from_raw(ptr: *mut T) -> Self {
        Self { ptr }
    }

    #[inline]
    pub fn drive(&mut self, value: T) {
        unsafe { self.ptr.write(value) };
    }
}

/// A directly readable Verilator output port.
pub struct Output<T: Copy> {
    ptr: *const T,
}

impl<T: Copy> Output<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must remain valid for the lifetime of this object.
    pub unsafe fn from_raw(ptr: *const T) -> Self {
        Self { ptr }
    }

    #[inline]
    pub fn sample(&self) -> T {
        unsafe { self.ptr.read() }
    }
}

/// A directly readable and writable Verilator inout port.
pub struct Inout<T: Copy> {
    ptr: *mut T,
}

impl<T: Copy> Inout<T> {
    /// Wrap a pointer to storage owned by a live Verilator model.
    ///
    /// # Safety
    ///
    /// `ptr` must remain valid and uniquely writable for the lifetime of this object.
    pub unsafe fn from_raw(ptr: *mut T) -> Self {
        Self { ptr }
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
