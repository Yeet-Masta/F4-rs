//! `dynamic_cast` of the original's compiler, which looks at the descriptions of classes in the executable.

use std::ffi::{c_int, c_void};

/// What a class's table of virtual functions has a pointer to, before its first function.
///
/// The numbers that name other descriptions are distances from the start of the executable.
#[repr(C)]
struct Locator {
    signature: u32,
    /// Where the part of the object with this table is.
    offset: u32,
    constructor_offset: u32,
    class: u32,
    hierarchy: u32,
    /// The distance of this object itself.
    this: u32,
}

#[repr(C)]
struct Hierarchy {
    signature: u32,
    attributes: u32,
    count: u32,
    /// An array of distances of [`Base`].
    bases: u32,
}

/// A class that the object's class is, or is built on.
#[repr(C)]
struct Base {
    class: u32,
    contained: u32,
    /// Where it is in the object.
    offset: i32,
    /// -1 if it is not a virtual base.
    virtual_table: i32,
}

/// Finds the part of an object that is a `target`, or gives a null pointer if there is none.
///
/// # Safety
///
/// `object` must be null or an object of the game that has virtual functions.
pub(crate) unsafe extern "win64" fn dynamic_cast(
    object: *mut c_void,
    _: c_int,
    _source: *const c_void,
    target: *const c_void,
    _is_reference: c_int,
) -> *mut c_void {
    if object.is_null() {
        return object;
    }
    // SAFETY: the compiler put these descriptions there for each class with virtual functions.
    unsafe {
        let locator = *(*object.cast::<*const *const Locator>()).sub(1);
        let start = locator.byte_sub((*locator).this as usize).cast::<u8>();
        let hierarchy = &*start.add((*locator).hierarchy as usize).cast::<Hierarchy>();
        let bases = start.add(hierarchy.bases as usize).cast::<u32>();
        for index in 0..hierarchy.count as usize {
            let base = &*start.add(*bases.add(index) as usize).cast::<Base>();
            if start.add(base.class as usize).cast::<c_void>() == target {
                assert_eq!(base.virtual_table, -1, "virtual bases are not supported");
                return object.byte_sub((*locator).offset as usize).byte_offset(base.offset as isize);
            }
        }
        std::ptr::null_mut()
    }
}
