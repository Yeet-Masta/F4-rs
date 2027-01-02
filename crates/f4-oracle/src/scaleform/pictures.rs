//! Pictures that the game lends to a movie.

use std::{
    ffi::{CStr, c_char, c_void},
    mem, ptr,
};

use super::stage;

/// `ImageCreator::LoadProtocolImage`
pub(super) type Load = unsafe extern "win64" fn(*const c_void, *const Wanted, *const Address) -> *mut c_void;

/// `GFx::ImageCreateInfo`, as far as it matters here.
#[repr(C)]
pub(super) struct Wanted {
    unused: [u64; 2],
    /// What the picture is for, as bits.
    purpose: u32,
}

/// A `Scaleform::String`: the address of its contents, whose two lowest bits say who owns it.
#[repr(transparent)]
pub(super) struct Address(usize);

impl Address {
    /// # Safety
    ///
    /// It must come from Scaleform.
    unsafe fn text(&self) -> String {
        /// Its length and how many use it come first.
        const LETTERS: usize = 0xc;
        let contents = (self.0 & !0b11) as *const c_char;
        // SAFETY: the caller vouches for it. The text ends with a zero byte.
        unsafe { CStr::from_ptr(contents.add(LETTERS)) }.to_string_lossy().into_owned()
    }
}

/// Gives Scaleform a blank picture, if the game has one of this name.
///
/// # Safety
///
/// Only for the game, which says what it wants, and where from.
pub(super) unsafe extern "win64" fn load(
    _: *const c_void,
    wanted: *const Wanted,
    address: *const Address,
) -> *mut c_void {
    /// `RawImage::Create`
    const CREATE: usize = 0x1_4213_93c0;
    /// Red, green, blue and transparency with 8 bits each.
    const FORMAT: u32 = 1;
    type Create =
        unsafe extern "win64" fn(u32, levels: u32, *const [u32; 2], u32, *const c_void, *const c_void) -> *mut c_void;

    // SAFETY: the caller vouches for both.
    let (address, purpose) = unsafe { ((*address).text(), (*wanted).purpose) };
    let name = address.trim_start_matches("img://");
    let size = stage().pictures.iter().find(|picture| picture.name == name).map(|picture| picture.size);
    let Some(size) = size else { return ptr::null_mut() };
    // SAFETY: the signature of a function of the game, which is loaded. The heap and the renderer may be missing.
    unsafe { mem::transmute::<usize, Create>(CREATE)(FORMAT, 1, &size, purpose, ptr::null(), ptr::null()) }
}
