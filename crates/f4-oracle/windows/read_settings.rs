//! Asks Windows about files with settings: reads `questions` in the current folder, writes `answers`.
//!
//! The test `settings_files` builds it for Windows and runs it with `wine`. A question is four texts, each with a zero
//! byte at its end: file, section, name, value. Without a value, the answer is the text that the file has, a zero byte,
//! and the whole number in 4 bytes. With one, the value is written into the file, and there is no answer.
#![no_std]
#![no_main]
use core::{
    ffi::c_void,
    ptr::{null, null_mut},
    slice,
};

type Handle = *mut c_void;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateFileA(
        name: *const u8,
        access: u32,
        share: u32,
        security: *const c_void,
        how: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn ReadFile(file: Handle, data: *mut u8, size: u32, done: *mut u32, overlapped: *mut c_void) -> i32;
    fn WriteFile(file: Handle, data: *const u8, size: u32, done: *mut u32, overlapped: *mut c_void) -> i32;
    fn GetFileSize(file: Handle, high: *mut u32) -> u32;
    fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protection: u32) -> *mut c_void;
    fn ExitProcess(code: u32) -> !;
    fn GetPrivateProfileStringA(
        section: *const u8,
        name: *const u8,
        default: *const u8,
        text: *mut u8,
        room: u32,
        file: *const u8,
    ) -> u32;
    fn GetPrivateProfileIntA(section: *const u8, name: *const u8, default: i32, file: *const u8) -> u32;
    fn WritePrivateProfileStringA(section: *const u8, name: *const u8, value: *const u8, file: *const u8) -> i32;
}

/// What the answers say if the file does not have the name.
const MISSING: (&[u8], i32) = (b"missing\0", 77);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: it only ends the program.
    unsafe { ExitProcess(1) }
}

// The compiler makes calls of these, and there is no library of C.
#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(to: *mut c_void, from: *const c_void, size: usize) -> *mut c_void {
    for at in 0..size {
        // SAFETY: the caller vouches for both. Volatile, so that this does not become a call of itself.
        unsafe { to.cast::<u8>().add(at).write_volatile(*from.cast::<u8>().add(at)) };
    }
    to
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memset(to: *mut c_void, value: i32, size: usize) -> *mut c_void {
    for at in 0..size {
        // SAFETY: as in `memcpy`.
        unsafe { to.cast::<u8>().add(at).write_volatile(value as u8) };
    }
    to
}

#[unsafe(no_mangle)]
static _fltused: i32 = 0;

#[unsafe(no_mangle)]
extern "C" fn start() -> ! {
    const READ: u32 = 0x8000_0000;
    const WRITE: u32 = 0x4000_0000;
    const NEW: u32 = 2;
    const OLD: u32 = 3;
    const ROOM: u32 = 1024;

    // SAFETY: the signatures are Microsoft's, all texts end with a zero byte, and the buffers are as large as said.
    unsafe {
        let input = CreateFileA(c"questions".as_ptr().cast(), READ, 0, null(), OLD, 0, null_mut());
        let size = GetFileSize(input, null_mut());
        let data = VirtualAlloc(null_mut(), size as usize + 1, 0x3000, 4).cast::<u8>();
        let mut done = 0;
        ReadFile(input, data, size, &mut done, null_mut());
        let output = CreateFileA(c"answers".as_ptr().cast(), WRITE, 0, null(), NEW, 0, null_mut());
        let mut texts = slice::from_raw_parts(data, size as usize).split_inclusive(|&letter| letter == 0);
        while let (Some(file), Some(section), Some(name), Some(value)) =
            (texts.next(), texts.next(), texts.next(), texts.next())
        {
            let [file, section, name] = [file.as_ptr(), section.as_ptr(), name.as_ptr()];
            if value.len() > 1 {
                WritePrivateProfileStringA(section, name, value.as_ptr(), file);
                continue;
            }
            let mut text = [0; ROOM as usize];
            let length = GetPrivateProfileStringA(section, name, MISSING.0.as_ptr(), text.as_mut_ptr(), ROOM, file);
            WriteFile(output, text.as_ptr(), length + 1, &mut done, null_mut());
            let number = GetPrivateProfileIntA(section, name, MISSING.1, file).to_le_bytes();
            WriteFile(output, number.as_ptr(), 4, &mut done, null_mut());
        }
        ExitProcess(0)
    }
}
