//! Turns shaders into SPIR-V with `vkd3d-shader`: reads `shaders.in` in the current folder, writes `shaders.out`.
//!
//! The test `shader_results` builds it for Windows and runs it with `wine`. It has no standard library, as that needs
//! Microsoft's tools to link.
#![no_std]
#![no_main]
use core::{
    ffi::{CStr, c_void},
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
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Code {
    data: *const u8,
    size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Section {
    tag: u32,
    data: Code,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Binding {
    kind: u32,
    space: u32,
    register: u32,
    visibility: u32,
    flags: u32,
    set: u32,
    binding: u32,
    count: u32,
}
#[repr(C)]
struct Interface {
    kind: u32,
    next: *const c_void,
    bindings: *const Binding,
    count: u32,
    push: *const c_void,
    push_count: u32,
    combined: *const c_void,
    combined_count: u32,
    counters: *const c_void,
    counter_count: u32,
}
#[repr(C)]
struct Choice {
    name: u32,
    value: u32,
}
#[repr(C)]
struct Compile {
    kind: u32,
    next: *const Interface,
    source: Code,
    source_type: u32,
    target_type: u32,
    options: *const Choice,
    option_count: u32,
    log: u32,
    name: *const u8,
}
#[link(name = "libvkd3d-shader-1", kind = "raw-dylib")]
unsafe extern "C" {
    fn vkd3d_shader_compile(info: *const Compile, out: *mut Code, messages: *mut *const u8) -> i32;
    fn vkd3d_shader_serialize_dxbc(
        count: usize,
        sections: *const Section,
        out: *mut Code,
        messages: *mut *const u8,
    ) -> i32;
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: It can be called at any time.
    unsafe { ExitProcess(3) }
}

/// What the compiler expects of a library of C.
mod library {
    use core::ffi::{c_char, c_void};

    #[unsafe(no_mangle)]
    static _fltused: i32 = 0;

    /// Never called, as a panic ends the program.
    #[unsafe(no_mangle)]
    extern "C" fn __CxxFrameHandler3() -> i32 {
        1
    }

    /// # Safety
    ///
    /// As in C.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn memcpy(to: *mut c_void, from: *const c_void, size: usize) -> *mut c_void {
        // SAFETY: The caller promises that both places have this size.
        unsafe { core::arch::asm!("rep movsb", inout("rcx") size => _, inout("rdi") to => _, inout("rsi") from => _) }
        to
    }

    /// # Safety
    ///
    /// As in C.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn memset(to: *mut c_void, value: i32, size: usize) -> *mut c_void {
        // SAFETY: The caller promises that the place has this size.
        unsafe { core::arch::asm!("rep stosb", inout("rcx") size => _, inout("rdi") to => _, in("al") value as u8) }
        to
    }

    /// # Safety
    ///
    /// As in C.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, size: usize) -> i32 {
        for place in 0..size {
            // SAFETY: The caller promises that both places have this size.
            let [a, b] = [a, b].map(|bytes| unsafe { bytes.cast::<u8>().add(place).read_volatile() });
            if a != b {
                return i32::from(a) - i32::from(b);
            }
        }
        0
    }

    /// # Safety
    ///
    /// As in C.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn strlen(text: *const c_char) -> usize {
        let mut size = 0;
        // SAFETY: The caller promises that a zero ends the text.
        while unsafe { text.add(size).read_volatile() } != 0 {
            size += 1;
        }
        size
    }
}

/// Reads the whole input.
fn read_input() -> &'static [u32] {
    // SAFETY: The name ends with a zero, and the new memory has room for the file.
    unsafe {
        let file = CreateFileA(c"shaders.in".as_ptr().cast(), 0x8000_0000, 1, null(), 3, 0, null_mut());
        let size = GetFileSize(file, null_mut());
        let data = VirtualAlloc(null_mut(), size as usize + 16, 0x3000, 4).cast::<u8>();
        let mut done = 0;
        if ReadFile(file, data, size, &mut done, null_mut()) == 0 || done != size {
            ExitProcess(1);
        }
        slice::from_raw_parts(data.cast(), size as usize / 4)
    }
}

/// Splits off the first numbers.
fn take(words: &mut &'static [u32], count: usize) -> &'static [u32] {
    let (first, rest) = words.split_at(count);
    *words = rest;
    first
}

/// Translates one shader. Gives the result of the library, and SPIR-V or what is wrong.
fn convert(bindings: &[Binding], shader: &'static [u32]) -> (i32, Code) {
    const NOTHING: Code = Code { data: null(), size: 0 };
    let mut sections = [Section { tag: 0, data: NOTHING }; 16];
    let count = shader[7] as usize;
    for (section, &offset) in sections.iter_mut().zip(&shader[8..8 + count]) {
        let [tag, size, content @ ..] = &shader[offset as usize / 4..] else { panic!() };
        *section = Section { tag: *tag, data: Code { data: content.as_ptr().cast(), size: *size as usize } };
    }
    let interface = Interface {
        kind: 1,
        next: null(),
        bindings: bindings.as_ptr(),
        count: bindings.len() as u32,
        push: null(),
        push_count: 0,
        combined: null(),
        combined_count: 0,
        counters: null(),
        counter_count: 0,
    };
    // Buffers that are written are storage buffers, and the interface of the library has version 1.14.
    let choices = [Choice { name: 2, value: 1 }, Choice { name: 3, value: 14 }];
    let (mut source, mut result) = (NOTHING, NOTHING);
    let mut messages = null();
    // SAFETY: The structures are as the library describes them, and live until the end of this function.
    unsafe {
        // The library wants a checksum, which this adds.
        let mut code = vkd3d_shader_serialize_dxbc(count, sections.as_ptr(), &mut source, &mut messages);
        if code >= 0 {
            let info = Compile {
                kind: 0,
                next: &interface,
                source,
                source_type: 1,
                target_type: 1,
                options: choices.as_ptr(),
                option_count: choices.len() as u32,
                log: 1,
                name: null(),
            };
            code = vkd3d_shader_compile(&info, &mut result, &mut messages);
        }
        if code < 0 && !messages.is_null() {
            result = Code { data: messages, size: CStr::from_ptr(messages.cast()).count_bytes() & !3 };
        }
        (code, result)
    }
}

#[unsafe(no_mangle)]
extern "C" fn start() -> ! {
    let mut words = read_input();
    // SAFETY: The name ends with a zero.
    let output = unsafe { CreateFileA(c"shaders.out".as_ptr().cast(), 0x4000_0000, 0, null(), 2, 0, null_mut()) };
    while !words.is_empty() {
        let mut bindings = [Binding::default(); 64];
        let count = take(&mut words, 1)[0] as usize;
        for binding in &mut bindings[..count] {
            let &[kind, register, flags, set, number] = take(&mut words, 5) else { panic!() };
            *binding = Binding { kind, register, flags, set, binding: number, count: 1, ..Binding::default() };
        }
        let size = take(&mut words, 1)[0] as usize;
        let (code, result) = convert(&bindings[..count], take(&mut words, size));
        let head = [code as u32, result.size as u32 / 4];
        let mut done = 0;
        // SAFETY: Both places have the size that is given.
        unsafe {
            WriteFile(output, head.as_ptr().cast(), 8, &mut done, null_mut());
            WriteFile(output, result.data, result.size as u32, &mut done, null_mut());
        }
    }
    // SAFETY: Nothing is left to do.
    unsafe { ExitProcess(0) }
}
