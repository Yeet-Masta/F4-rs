//! What the game takes from Windows and from Microsoft's C runtime, as far as tests need it.
//!
//! Mathematical functions are those of Rust's standard library, so that a comparison shows
//! differences in the game's logic and not between two libraries.

use std::{
    arch::naked_asm,
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr, slice,
    sync::Mutex,
};

/// The function that stands in for the import called `name`.
pub fn find(name: &str) -> Option<*const c_void> {
    let function = match name {
        "memcpy" | "memmove" => memmove as *const c_void,
        "memcpy_s" | "memmove_s" => memmove_s as *const c_void,
        "strcpy_s" => strcpy_s as *const c_void,
        "strcat_s" => strcat_s as *const c_void,
        "strncpy_s" => strncpy_s as *const c_void,
        "strtok_s" => strtok_s as *const c_void,
        "_strlwr_s" => strlwr_s as *const c_void,
        "strncpy" => strncpy as *const c_void,
        "_strnicmp" => strnicmp as *const c_void,
        "strtoul" => strtoul as *const c_void,
        "strtol" => strtol as *const c_void,
        "atoi" => atoi as *const c_void,
        "atof" => atof as *const c_void,
        "isalpha" => isalpha as *const c_void,
        "isdigit" => isdigit as *const c_void,
        "isalnum" => isalnum as *const c_void,
        "isspace" => isspace as *const c_void,
        "isupper" => isupper as *const c_void,
        "vsprintf_s" => vsprintf_s as *const c_void,
        "vsprintf" => vsprintf as *const c_void,
        "_vsnprintf" => vsnprintf as *const c_void,
        "sprintf_s" => sprintf_s as *const c_void,
        "sprintf" => sprintf as *const c_void,
        "_snprintf" => snprintf as *const c_void,
        "memset" => memset as *const c_void,
        "memcmp" => memcmp as *const c_void,
        "tolower" => tolower as *const c_void,
        "towlower" => towlower as *const c_void,
        "toupper" => toupper as *const c_void,
        "strcmp" => strcmp as *const c_void,
        "strncmp" => strncmp as *const c_void,
        "_stricmp" => stricmp as *const c_void,
        "strstr" => strstr as *const c_void,
        "strchr" => strchr as *const c_void,
        "strrchr" => strrchr as *const c_void,
        "__RTDynamicCast" => crate::cast::dynamic_cast as *const c_void,
        "malloc" => malloc as *const c_void,
        "free" => free as *const c_void,
        "powf" => powf as *const c_void,
        "sinf" => sinf as *const c_void,
        "cosf" => cosf as *const c_void,
        "tanf" => tanf as *const c_void,
        "acosf" => acosf as *const c_void,
        "asinf" => asinf as *const c_void,
        "atanf" => atanf as *const c_void,
        "atan2f" => atan2f as *const c_void,
        "expf" => expf as *const c_void,
        "logf" => logf as *const c_void,
        "sqrtf" => sqrtf as *const c_void,
        "fmodf" => fmodf as *const c_void,
        "floorf" => floorf as *const c_void,
        "modff" => modff as *const c_void,
        "ceilf" => ceilf as *const c_void,
        "_isnan" => is_nan as *const c_void,
        "_finite" => is_finite as *const c_void,
        // The constructor of `std::locale::id`: gives the object, which is zero already.
        "DecodePointer" | "EncodePointer" | "??0id@locale@std@@QEAA@_K@Z" => same_pointer as *const c_void,
        "ResetEvent"
        | "SetEvent"
        | "ReleaseSemaphore"
        | "ReleaseMutex"
        | "CloseHandle"
        | "SetThreadPriority"
        | "ResumeThread"
        | "TryEnterCriticalSection"
        | "InitializeCriticalSectionAndSpinCount"
        | "VirtualFree"
        | "GetCurrentProcess"
        | "GetCurrentThread"
        | "GetProcessHeap" => succeed as *const c_void,
        "WaitForSingleObject"
        | "WaitForSingleObjectEx"
        | "Sleep"
        | "SwitchToThread"
        | "GetLastError"
        | "GetTickCount64"
        | "_time64"
        | "?_Random_device@std@@YAIXZ"
        | "LoadLibraryA"
        | "GetProcAddress" => zero as *const c_void,
        "VirtualAlloc" => virtual_allocate as *const c_void,
        "HeapAlloc" => heap_allocate as *const c_void,
        "HeapFree" => heap_free as *const c_void,
        "TlsAlloc" => new_thread_local as *const c_void,
        "TlsGetValue" => thread_local as *const c_void,
        "TlsSetValue" => set_thread_local as *const c_void,
        "_create_locale" | "CreateThread" | "CreateEventA" | "CreateEventW" | "CreateSemaphoreA"
        | "CreateSemaphoreW" | "CreateMutexA" => handle as *const c_void,
        "QueryPerformanceCounter" => performance_counter as *const c_void,
        "QueryPerformanceFrequency" => performance_frequency as *const c_void,
        "GetCurrentThreadId" => current_thread_id as *const c_void,
        "InitializeCriticalSection" | "EnterCriticalSection" | "LeaveCriticalSection" | "DeleteCriticalSection" => {
            // Tests run the game on one thread at a time.
            nothing as *const c_void
        }
        _ => return None,
    };
    Some(function)
}

unsafe extern "win64" fn nothing(_: *mut c_void) {}

/// Encodes or decodes a pointer, or registers a function to call at the end: the result is the same.
pub extern "win64" fn same_pointer(pointer: *mut c_void) -> *mut c_void {
    pointer
}

/// The answer of functions that only matter with several threads, or that have nothing to do here.
extern "win64" fn succeed() -> usize {
    1
}

/// The same for functions that succeed with 0, or that have nothing to give.
extern "win64" fn zero() -> usize {
    0
}

unsafe extern "win64" fn virtual_allocate(address: *mut c_void, size: usize, _kind: u32, _access: u32) -> *mut c_void {
    if !address.is_null() {
        return address; // makes a part of an earlier block usable, which all of it is
    }
    let access = libc::PROT_READ | libc::PROT_WRITE;
    let kind = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE;
    // SAFETY: a new mapping.
    let block = unsafe { libc::mmap(ptr::null_mut(), size, access, kind, -1, 0) };
    if block == libc::MAP_FAILED { ptr::null_mut() } else { block }
}

unsafe extern "win64" fn heap_allocate(_heap: *mut c_void, _flags: u32, size: usize) -> *mut c_void {
    // SAFETY: any size is allowed.
    unsafe { libc::calloc(1, size.max(1)) }
}

unsafe extern "win64" fn heap_free(_heap: *mut c_void, _flags: u32, block: *mut c_void) -> c_int {
    // SAFETY: the blocks come from `heap_allocate`.
    unsafe { libc::free(block) };
    1
}

/// Values of the thread-local variables that the game asks Windows for. There is one thread.
static THREAD_LOCALS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

extern "win64" fn new_thread_local() -> u32 {
    let mut values = THREAD_LOCALS.lock().expect("no holder panics");
    values.push(0);
    values.len() as u32 - 1
}

extern "win64" fn thread_local(index: u32) -> usize {
    THREAD_LOCALS.lock().expect("no holder panics").get(index as usize).copied().unwrap_or(0)
}

extern "win64" fn set_thread_local(index: u32, value: usize) -> c_int {
    let mut values = THREAD_LOCALS.lock().expect("no holder panics");
    values.get_mut(index as usize).map(|place| *place = value).is_some().into()
}

/// Something for threads to wait on. There is only one thread.
extern "win64" fn handle() -> *mut c_void {
    ptr::dangling_mut()
}

extern "win64" fn current_thread_id() -> u32 {
    1
}

/// `MemoryManager::Allocate`
pub unsafe extern "win64" fn allocate(_: *mut c_void, size: usize, _alignment: u32, _aligned: bool) -> *mut c_void {
    // SAFETY: any size is allowed. Blocks are aligned to 16, the most the game asks for in tests.
    unsafe { libc::calloc(1, size.max(1)) }
}

/// `MemoryManager::Reallocate`
pub unsafe extern "win64" fn reallocate(
    _: *mut c_void,
    block: *mut c_void,
    size: usize,
    _alignment: u32,
    _aligned: bool,
) -> *mut c_void {
    // SAFETY: the game's blocks come from `allocate`.
    unsafe { libc::realloc(block, size.max(1)) }
}

/// `MemoryManager::Deallocate` and `ScrapHeap::Deallocate`
pub unsafe extern "win64" fn deallocate(_: *mut c_void, block: *mut c_void) {
    // SAFETY: the game's blocks come from the C library here.
    unsafe { libc::free(block) };
}

/// `MemoryManager::GetThreadScrapHeap`: the functions of the heap for scratch memory are replaced too, so
/// there is no object behind it.
pub extern "win64" fn scrap_heap(_: *mut c_void) -> *mut c_void {
    ptr::null_mut()
}

/// `ScrapHeap::Allocate`
pub unsafe extern "win64" fn allocate_scrap(_: *mut c_void, size: usize, _alignment: usize) -> *mut c_void {
    // SAFETY: as in `allocate`.
    unsafe { libc::calloc(1, size.max(1)) }
}

/// `MemoryManager::Size`
pub unsafe extern "win64" fn allocated_size(_: *mut c_void, block: *mut c_void) -> usize {
    // SAFETY: the game's blocks come from `allocate`.
    unsafe { libc::malloc_usable_size(block) }
}

/// Passes calls of the game on to the C library, which differs only in how arguments are passed.
macro_rules! from_libc {
    ($($name:ident($($argument:ident: $type:ty),*) -> $result:ty = $function:path;)*) => {$(
        pub unsafe extern "win64" fn $name($($argument: $type),*) -> $result {
            // SAFETY: the game vouches for its arguments.
            unsafe { $function($($argument),*) }
        }
    )*};
}

from_libc! {
    memmove(to: *mut c_void, from: *const c_void, size: usize) -> *mut c_void = libc::memmove;
    memset(to: *mut c_void, value: c_int, size: usize) -> *mut c_void = libc::memset;
    memcmp(a: *const c_void, b: *const c_void, size: usize) -> c_int = libc::memcmp;
    strcmp(a: *const c_char, b: *const c_char) -> c_int = libc::strcmp;
    strncmp(a: *const c_char, b: *const c_char, size: usize) -> c_int = libc::strncmp;
    stricmp(a: *const c_char, b: *const c_char) -> c_int = libc::strcasecmp;
    strstr(text: *const c_char, part: *const c_char) -> *mut c_char = libc::strstr;
    strchr(text: *const c_char, letter: c_int) -> *mut c_char = libc::strchr;
    strrchr(text: *const c_char, letter: c_int) -> *mut c_char = libc::strrchr;
    strncpy(to: *mut c_char, from: *const c_char, size: usize) -> *mut c_char = libc::strncpy;
    strnicmp(a: *const c_char, b: *const c_char, size: usize) -> c_int = libc::strncasecmp;
    atoi(text: *const c_char) -> c_int = libc::atoi;
    atof(text: *const c_char) -> f64 = libc::atof;
    isalpha(letter: c_int) -> c_int = libc::isalpha;
    isdigit(letter: c_int) -> c_int = libc::isdigit;
    isalnum(letter: c_int) -> c_int = libc::isalnum;
    isspace(letter: c_int) -> c_int = libc::isspace;
    isupper(letter: c_int) -> c_int = libc::isupper;
    malloc(size: usize) -> *mut c_void = libc::malloc;
    free(block: *mut c_void) -> () = libc::free;
}

/// `errno_t` for a buffer that is too small.
const ERANGE: c_int = 34;

unsafe extern "win64" fn memmove_s(to: *mut c_void, room: usize, from: *const c_void, size: usize) -> c_int {
    if size > room {
        return ERANGE;
    }
    // SAFETY: the game vouches for its arguments.
    unsafe { libc::memmove(to, from, size) };
    0
}

unsafe extern "win64" fn strncpy_s(to: *mut c_char, room: usize, from: *const c_char, most: usize) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe {
        let length = libc::strnlen(from, most);
        // A limit of all ones asks to cut the text to what fits.
        let length = if most == usize::MAX { length.min(room - 1) } else { length };
        if length >= room {
            *to = 0;
            return ERANGE;
        }
        libc::memcpy(to.cast(), from.cast(), length);
        *to.add(length) = 0;
    }
    0
}

unsafe extern "win64" fn strcpy_s(to: *mut c_char, room: usize, from: *const c_char) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe { strncpy_s(to, room, from, libc::strlen(from)) }
}

unsafe extern "win64" fn strcat_s(to: *mut c_char, room: usize, from: *const c_char) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe {
        let used = libc::strlen(to);
        strcpy_s(to.add(used), room - used, from)
    }
}

unsafe extern "win64" fn strtok_s(text: *mut c_char, ends: *const c_char, rest: *mut *mut c_char) -> *mut c_char {
    // SAFETY: the game vouches for its arguments.
    unsafe { libc::strtok_r(text, ends, rest) }
}

unsafe extern "win64" fn strlwr_s(text: *mut c_char, _room: usize) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe { slice::from_raw_parts_mut(text.cast::<u8>(), libc::strlen(text)) }.make_ascii_lowercase();
    0
}

/// The rest of the arguments of a function like `printf`: 8 bytes for each.
type Arguments = *const u64;

/// Where Linux programs look for them. With all registers used up, what is left are 8 bytes for each,
/// as on Windows.
#[repr(C)]
struct LinuxArguments {
    used_registers: u32,
    used_float_registers: u32,
    rest: Arguments,
    registers: *const c_void,
}

unsafe extern "C" {
    #[link_name = "vsnprintf"]
    fn linux_vsnprintf(to: *mut c_char, room: usize, format: *const c_char, arguments: *mut LinuxArguments) -> c_int;
}

/// Writes as much of the text as fits, with a zero byte at the end, and gives its full length.
unsafe fn print(to: *mut c_char, room: usize, format: *const c_char, arguments: Arguments) -> c_int {
    // SAFETY: the game vouches for its arguments.
    let format = unsafe { CStr::from_ptr(format) }.to_str().expect("formats are plain text");
    // `long` has 4 bytes on Windows, and `I64` stands for 8.
    let format = format.replace("%ld", "%d").replace("%lu", "%u").replace("%lx", "%x").replace("I64", "ll");
    let format = CString::new(format).expect("no zero byte was added");
    let mut arguments =
        LinuxArguments { used_registers: 48, used_float_registers: 176, rest: arguments, registers: ptr::null() };
    // SAFETY: as above.
    unsafe { linux_vsnprintf(to, room, format.as_ptr(), &mut arguments) }
}

unsafe extern "win64" fn vsprintf_s(to: *mut c_char, room: usize, format: *const c_char, rest: Arguments) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe { print(to, room, format, rest) }
}

unsafe extern "win64" fn vsprintf(to: *mut c_char, format: *const c_char, rest: Arguments) -> c_int {
    // SAFETY: the game vouches for its arguments, and for enough room.
    unsafe { print(to, i32::MAX as usize, format, rest) }
}

/// Unlike in C, a text that does not fit gives -1, and one that fills the buffer has no zero byte.
unsafe extern "win64" fn vsnprintf(to: *mut c_char, room: usize, format: *const c_char, rest: Arguments) -> c_int {
    let mut text = vec![0; room + 1];
    // SAFETY: the game vouches for its arguments.
    unsafe {
        let length = print(text.as_mut_ptr(), text.len(), format, rest);
        ptr::copy_nonoverlapping(text.as_ptr(), to, room.min(length as usize + 1));
        if length as usize > room { -1 } else { length }
    }
}

// Functions with any number of arguments: put those of the registers next to the others on the stack,
// where the caller left room for them, and pass on where they start.
#[unsafe(naked)]
unsafe extern "win64" fn sprintf_s() {
    naked_asm!("mov [rsp + 32], r9", "lea r9, [rsp + 32]", "jmp {}", sym vsprintf_s)
}

#[unsafe(naked)]
unsafe extern "win64" fn snprintf() {
    naked_asm!("mov [rsp + 32], r9", "lea r9, [rsp + 32]", "jmp {}", sym vsnprintf)
}

#[unsafe(naked)]
unsafe extern "win64" fn sprintf() {
    naked_asm!("mov [rsp + 24], r8", "mov [rsp + 32], r9", "lea r8, [rsp + 24]", "jmp {}", sym vsprintf)
}

/// `long` has 4 bytes on Windows, and values out of its range become the nearest one.
unsafe extern "win64" fn strtoul(text: *const c_char, end: *mut *mut c_char, base: c_int) -> u32 {
    // SAFETY: the game vouches for its arguments.
    unsafe { libc::strtoul(text, end, base) }.try_into().unwrap_or(u32::MAX)
}

unsafe extern "win64" fn strtol(text: *const c_char, end: *mut *mut c_char, base: c_int) -> i32 {
    // SAFETY: the game vouches for its arguments.
    unsafe { libc::strtol(text, end, base) }.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

/// Time stands still, so that tests give the same result each time.
unsafe extern "win64" fn performance_counter(value: *mut i64) -> c_int {
    // SAFETY: the game vouches for its argument.
    unsafe { *value = 0 };
    1
}

unsafe extern "win64" fn performance_frequency(value: *mut i64) -> c_int {
    // SAFETY: the game vouches for its argument.
    unsafe { *value = 10_000_000 };
    1
}

/// Letters outside ASCII stay as they are in the "C" locale. The game passes signed characters.
extern "win64" fn tolower(letter: c_int) -> c_int {
    if (b'A'.into()..=b'Z'.into()).contains(&letter) { letter + 32 } else { letter }
}

extern "win64" fn towlower(letter: u16) -> u16 {
    if (b'A'.into()..=b'Z'.into()).contains(&letter) { letter + 32 } else { letter }
}

extern "win64" fn toupper(letter: c_int) -> c_int {
    if (b'a'.into()..=b'z'.into()).contains(&letter) { letter - 32 } else { letter }
}

macro_rules! from_std {
    ($($name:ident($($argument:ident),*) = $value:expr;)*) => {$(
        extern "win64" fn $name($($argument: f32),*) -> f32 { $value }
    )*};
}

extern "win64" fn is_nan(number: f64) -> i32 {
    number.is_nan().into()
}

extern "win64" fn is_finite(number: f64) -> i32 {
    number.is_finite().into()
}

from_std! {
    powf(x, y) = x.powf(y);
    sinf(x) = x.sin();
    cosf(x) = x.cos();
    tanf(x) = x.tan();
    acosf(x) = x.acos();
    asinf(x) = x.asin();
    atanf(x) = x.atan();
    atan2f(y, x) = y.atan2(x);
    expf(x) = x.exp();
    logf(x) = x.ln();
    sqrtf(x) = x.sqrt();
    fmodf(x, y) = x % y;
    floorf(x) = x.floor();
    ceilf(x) = x.ceil();
}

unsafe extern "win64" fn modff(value: f32, whole: *mut f32) -> f32 {
    // SAFETY: the game says where it wants the whole number.
    unsafe { whole.write(value.trunc()) };
    value.fract()
}
