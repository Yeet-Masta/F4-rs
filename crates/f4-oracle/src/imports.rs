//! What the game takes from Windows and from Microsoft's C runtime, as far as tests need it.
//!
//! Mathematical functions are those of Rust's standard library, so that a comparison shows
//! differences in the game's logic and not between two libraries.

use std::{
    arch::naked_asm,
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr, slice,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

/// The function that stands in for the import called `name`.
pub fn find(name: &str) -> Option<*const c_void> {
    find_for_text(name).or_else(|| find_for_numbers(name)).or_else(|| find_for_system(name))
}

/// Functions of the C runtime for text and blocks of memory.
fn find_for_text(name: &str) -> Option<*const c_void> {
    let function = match name {
        "memcpy" | "memmove" => memmove as *const c_void,
        "memcpy_s" | "memmove_s" => memmove_s as *const c_void,
        "strcpy_s" => strcpy_s as *const c_void,
        "strcat_s" => strcat_s as *const c_void,
        "strncpy_s" => strncpy_s as *const c_void,
        "strtok_s" => strtok_s as *const c_void,
        "_strlwr_s" => strlwr_s as *const c_void,
        "strncpy" => strncpy as *const c_void,
        "strcpy" => strcpy as *const c_void,
        "strcat" => strcat as *const c_void,
        "strncat" => strncat as *const c_void,
        "wcslen" => wcslen as *const c_void,
        "wcscpy_s" => wcscpy_s as *const c_void,
        "wcscat_s" => wcscat_s as *const c_void,
        "wcsncpy_s" => wcsncpy_s as *const c_void,
        "_wcsicmp" => wcsicmp as *const c_void,
        "_strnicmp" => strnicmp as *const c_void,
        "strtoul" => strtoul as *const c_void,
        "strtol" => strtol as *const c_void,
        "_strtoi64" => strtoll as *const c_void,
        "atoi" => atoi as *const c_void,
        "atof" => atof as *const c_void,
        "div" => div as *const c_void,
        "strtod" => strtod as *const c_void,
        "sscanf" => sscanf as *const c_void,
        "_itoa_s" => itoa_s as *const c_void,
        "isalpha" => isalpha as *const c_void,
        "isdigit" => isdigit as *const c_void,
        "isalnum" => isalnum as *const c_void,
        "isspace" => isspace as *const c_void,
        "isupper" => isupper as *const c_void,
        "isxdigit" => isxdigit as *const c_void,
        "iswalpha" => iswalpha as *const c_void,
        "iswdigit" => iswdigit as *const c_void,
        "iswalnum" => iswalnum as *const c_void,
        "iswspace" => iswspace as *const c_void,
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
        "towupper" => towupper as *const c_void,
        "strcmp" => strcmp as *const c_void,
        "strncmp" => strncmp as *const c_void,
        "_stricmp" => stricmp as *const c_void,
        "strstr" => strstr as *const c_void,
        "strchr" => strchr as *const c_void,
        "strpbrk" => strpbrk as *const c_void,
        "strrchr" => strrchr as *const c_void,
        _ => return None,
    };
    Some(function)
}

/// Functions of the C runtime for numbers.
fn find_for_numbers(name: &str) -> Option<*const c_void> {
    let function = match name {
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
        "pow" => pow as *const c_void,
        "sin" => sin as *const c_void,
        "cos" => cos as *const c_void,
        "tan" => tan as *const c_void,
        "acos" => acos as *const c_void,
        "asin" => asin as *const c_void,
        "atan" => atan as *const c_void,
        "atan2" => atan2 as *const c_void,
        "exp" => exp as *const c_void,
        "log" => log as *const c_void,
        "sqrt" => sqrt as *const c_void,
        "fabs" => fabs as *const c_void,
        "fmod" => fmod as *const c_void,
        "floor" => floor as *const c_void,
        "modf" => modf as *const c_void,
        "ceil" => ceil as *const c_void,
        "_isnan" => is_nan as *const c_void,
        "srand" => srand as *const c_void,
        "rand" => rand as *const c_void,
        "_finite" => is_finite as *const c_void,
        _ => return None,
    };
    Some(function)
}

/// Functions of Windows, and those of the C runtime that need a system.
fn find_for_system(name: &str) -> Option<*const c_void> {
    let function = match name {
        "__RTDynamicCast" => crate::cast::dynamic_cast as *const c_void,
        "malloc" => malloc as *const c_void,
        "free" => free as *const c_void,
        // The constructor of `std::locale::id`: gives the object, which is zero already.
        "DecodePointer" | "EncodePointer" | "??0id@locale@std@@QEAA@_K@Z" => same_pointer as *const c_void,
        // What containers of the C++ library note about iterators. Zeros say that there are none.
        "?_Orphan_all@_Container_base12@std@@QEAAXXZ" | "??1_Container_base12@std@@QEAA@XZ" => {
            nothing as *const c_void
        }
        "ResetEvent"
        | "SetEvent"
        | "ReleaseSemaphore"
        | "ReleaseMutex"
        | "CloseHandle"
        | "SetThreadPriority"
        | "SetThreadIdealProcessor"
        | "SetThreadAffinityMask"
        | "ResumeThread"
        | "TryEnterCriticalSection"
        | "InitializeCriticalSectionAndSpinCount"
        | "VirtualFree"
        | "GetCurrentProcess"
        | "GetCurrentThread"
        | "GetProcessHeap"
        // Leaves the version as the caller has set it, which is 0: older than all that the game asks for.
        | "GetVersionExA"
        | "GetVersionExW" => succeed as *const c_void,
        "WaitForSingleObject"
        | "WaitForSingleObjectEx"
        | "Sleep"
        | "SwitchToThread"
        | "GetLastError"
        | "GetTickCount64"
        | "_time64"
        | "clock"
        | "?_Random_device@std@@YAIXZ"
        | "LoadLibraryA"
        | "GetProcAddress" => zero as *const c_void,
        "VirtualAlloc" => virtual_allocate as *const c_void,
        "HeapAlloc" => heap_allocate as *const c_void,
        "HeapFree" => heap_free as *const c_void,
        "TlsAlloc" => new_thread_local as *const c_void,
        "TlsGetValue" => thread_local as *const c_void,
        "TlsSetValue" => set_thread_local as *const c_void,
        "GetSystemInfo" | "GetNativeSystemInfo" => system_info as *const c_void,
        "localeconv" => local_conventions as *const c_void,
        "_create_locale" | "CreateThread" | "_beginthreadex" | "CreateEventA" | "CreateEventW" | "CreateSemaphoreA"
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

/// The quotient in the lower half of the result, and the rest in the upper one.
extern "win64" fn div(number: c_int, by: c_int) -> u64 {
    let [quotient, rest] = [number / by, number % by].map(|part| u64::from(part as u32));
    quotient | rest << 32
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

/// `SYSTEM_INFO`
#[repr(C)]
struct SystemInfo {
    architecture: u32,
    page_size: u32,
    first_address: usize,
    last_address: usize,
    active_processors: usize,
    processor_count: u32,
    processor_type: u32,
    allocation_granularity: u32,
    processor_level: u16,
    processor_revision: u16,
}

const _: () = assert!(size_of::<SystemInfo>() == 48);

/// A computer with one processor, so that the game does not plan for more threads than there are.
unsafe extern "win64" fn system_info(info: *mut SystemInfo) {
    const AMD64: u32 = 9;
    const X86_64: u32 = 8664;

    let computer = SystemInfo {
        architecture: AMD64,
        page_size: 0x1000,
        first_address: 0x1_0000,
        last_address: 0x7ff_fffe_ffff,
        active_processors: 1,
        processor_count: 1,
        processor_type: X86_64,
        allocation_granularity: 0x1_0000,
        processor_level: 0,
        processor_revision: 0,
    };
    // SAFETY: the game gives a place for one of these.
    unsafe { info.write(computer) };
}

/// The start of Microsoft's `lconv`, which goes on with what money and wide text need.
#[repr(C)]
struct Conventions {
    decimal_point: &'static ShortText,
    thousands_separator: &'static ShortText,
    grouping: &'static ShortText,
}

/// A letter and the zero byte at its end.
type ShortText = [u8; 2];

/// How numbers are written in the "C" locale: with a point, and without anything between thousands.
extern "win64" fn local_conventions() -> &'static Conventions {
    static PLAIN: Conventions = Conventions { decimal_point: b".\0", thousands_separator: b"\0\0", grouping: b"\0\0" };
    &PLAIN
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
    strpbrk(text: *const c_char, letters: *const c_char) -> *mut c_char = libc::strpbrk;
    strrchr(text: *const c_char, letter: c_int) -> *mut c_char = libc::strrchr;
    strncpy(to: *mut c_char, from: *const c_char, size: usize) -> *mut c_char = libc::strncpy;
    strcpy(to: *mut c_char, from: *const c_char) -> *mut c_char = libc::strcpy;
    strcat(to: *mut c_char, from: *const c_char) -> *mut c_char = libc::strcat;
    strncat(to: *mut c_char, from: *const c_char, size: usize) -> *mut c_char = libc::strncat;
    strnicmp(a: *const c_char, b: *const c_char, size: usize) -> c_int = libc::strncasecmp;
    atoi(text: *const c_char) -> c_int = libc::atoi;
    atof(text: *const c_char) -> f64 = libc::atof;
    strtod(text: *const c_char, end: *mut *mut c_char) -> f64 = libc::strtod;
    strtoll(text: *const c_char, end: *mut *mut c_char, base: c_int) -> i64 = libc::strtoll;
    isalpha(letter: c_int) -> c_int = libc::isalpha;
    isdigit(letter: c_int) -> c_int = libc::isdigit;
    isalnum(letter: c_int) -> c_int = libc::isalnum;
    isspace(letter: c_int) -> c_int = libc::isspace;
    isupper(letter: c_int) -> c_int = libc::isupper;
    isxdigit(letter: c_int) -> c_int = libc::isxdigit;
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

unsafe extern "win64" fn wcslen(text: *const u16) -> usize {
    // SAFETY: the game vouches for its argument, so there is a zero at the end.
    (0..).take_while(|&at| unsafe { *text.add(at) } != 0).count()
}

unsafe extern "win64" fn wcsncpy_s(to: *mut u16, room: usize, from: *const u16, most: usize) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe {
        let length = (0..most).take_while(|&at| *from.add(at) != 0).count();
        // As in `strncpy_s`.
        let length = if most == usize::MAX { length.min(room - 1) } else { length };
        if length >= room {
            *to = 0;
            return ERANGE;
        }
        ptr::copy_nonoverlapping(from, to, length);
        *to.add(length) = 0;
    }
    0
}

unsafe extern "win64" fn wcscpy_s(to: *mut u16, room: usize, from: *const u16) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe { wcsncpy_s(to, room, from, wcslen(from)) }
}

unsafe extern "win64" fn wcscat_s(to: *mut u16, room: usize, from: *const u16) -> c_int {
    // SAFETY: the game vouches for its arguments.
    unsafe {
        let used = wcslen(to);
        wcscpy_s(to.add(used), room - used, from)
    }
}

/// Compares text without regard to case. The result is the difference of the first letters that are not the same.
unsafe extern "win64" fn wcsicmp(left: *const u16, right: *const u16) -> c_int {
    // SAFETY: the game vouches for its arguments, and the search stops at the end of the shorter text.
    let letters = |at| unsafe { (towlower(*left.add(at)), towlower(*right.add(at))) };
    let decides = |&(left, right): &(u16, u16)| left != right || left == 0;
    (0..).map(letters).find(decides).map_or(0, |(left, right)| c_int::from(left) - c_int::from(right))
}

/// Only numbers to the base 10 have a sign. Others show the bits.
unsafe extern "win64" fn itoa_s(number: c_int, to: *mut u8, room: usize, base: c_int) -> c_int {
    let base = base.cast_unsigned();
    let (mut rest, is_negative) =
        if base == 10 { (number.unsigned_abs(), number < 0) } else { (number.cast_unsigned(), false) };
    let mut text = vec![0];
    loop {
        text.push(char::from_digit(rest % base, base).map_or(b'?', |digit| digit as u8));
        rest /= base;
        if rest == 0 {
            break;
        }
    }
    if is_negative {
        text.push(b'-');
    }
    text.reverse();
    // SAFETY: the game vouches for the room at `to`.
    unsafe {
        if text.len() > room {
            *to = 0;
            return ERANGE;
        }
        ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
    }
    0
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
pub(crate) type Arguments = *const u64;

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

/// The text that `printf` would write.
///
/// # Safety
///
/// The format must end with a zero byte, and the arguments must be those that it asks for.
pub(crate) unsafe fn formatted(format: *const c_char, arguments: Arguments) -> String {
    // SAFETY: the caller vouches for both. Without room, nothing is written, and the length is that of the whole text.
    unsafe {
        let length = usize::try_from(print(ptr::null_mut(), 0, format, arguments)).unwrap_or(0);
        let mut text = vec![0u8; length + 1];
        print(text.as_mut_ptr().cast(), text.len(), format, arguments);
        CStr::from_ptr(text.as_ptr().cast()).to_string_lossy().into_owned()
    }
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

/// Only for a single number, as the game's reader of JSON wants it.
///
/// # Safety
///
/// The two texts must have an end, and `number` must be a place for a number.
unsafe extern "win64" fn sscanf(text: *const c_char, format: *const c_char, number: *mut f64) -> c_int {
    // SAFETY: as the caller promises.
    unsafe {
        assert_eq!(CStr::from_ptr(format), c"%lf", "`sscanf` is only here for this format");
        let mut end = ptr::null_mut();
        let value = libc::strtod(text, &raw mut end);
        if ptr::eq(end, text) {
            return 0;
        }
        number.write(value);
    }
    1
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

extern "win64" fn towupper(letter: u16) -> u16 {
    if (b'a'.into()..=b'z'.into()).contains(&letter) { letter - 32 } else { letter }
}

/// Letters of all languages count, also in the "C" locale. Microsoft's tables can differ from Unicode's for rare ones.
fn is_wide(letter: u16, is_kind: impl Fn(char) -> bool) -> c_int {
    char::from_u32(letter.into()).is_some_and(is_kind).into()
}

extern "win64" fn iswalpha(letter: u16) -> c_int {
    is_wide(letter, char::is_alphabetic)
}

extern "win64" fn iswdigit(letter: u16) -> c_int {
    is_wide(letter, |letter| letter.is_ascii_digit())
}

extern "win64" fn iswalnum(letter: u16) -> c_int {
    is_wide(letter, |letter| letter.is_alphabetic() || letter.is_ascii_digit())
}

extern "win64" fn iswspace(letter: u16) -> c_int {
    is_wide(letter, char::is_whitespace)
}

macro_rules! from_std {
    ($number:ty: $($name:ident($($argument:ident),*) = $value:expr;)*) => {$(
        extern "win64" fn $name($($argument: $number),*) -> $number { $value }
    )*};
}

extern "win64" fn is_nan(number: f64) -> i32 {
    number.is_nan().into()
}

extern "win64" fn is_finite(number: f64) -> i32 {
    number.is_finite().into()
}

/// What `rand` makes its next number from.
static RANDOM_STATE: AtomicU32 = AtomicU32::new(1);

extern "win64" fn srand(seed: u32) {
    RANDOM_STATE.store(seed, Ordering::Relaxed);
}

/// Numbers up to 32767, by the formula of Microsoft's library.
extern "win64" fn rand() -> c_int {
    let state = RANDOM_STATE.load(Ordering::Relaxed).wrapping_mul(214_013).wrapping_add(2_531_011);
    RANDOM_STATE.store(state, Ordering::Relaxed);
    (state >> 16 & 0x7fff).cast_signed()
}

from_std! { f32:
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

from_std! { f64:
    pow(x, y) = x.powf(y);
    sin(x) = x.sin();
    cos(x) = x.cos();
    tan(x) = x.tan();
    acos(x) = x.acos();
    asin(x) = x.asin();
    atan(x) = x.atan();
    atan2(y, x) = y.atan2(x);
    exp(x) = x.exp();
    log(x) = x.ln();
    sqrt(x) = x.sqrt();
    fabs(x) = x.abs();
    fmod(x, y) = x % y;
    floor(x) = x.floor();
    ceil(x) = x.ceil();
}

unsafe extern "win64" fn modff(value: f32, whole: *mut f32) -> f32 {
    // SAFETY: the game says where it wants the whole number.
    unsafe { whole.write(value.trunc()) };
    value.fract()
}

unsafe extern "win64" fn modf(value: f64, whole: *mut f64) -> f64 {
    // SAFETY: the game says where it wants the whole number.
    unsafe { whole.write(value.trunc()) };
    value.fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `_itoa_s` writes into a buffer of this size, and what it returns.
    fn digits(number: c_int, base: c_int, room: usize) -> (c_int, String) {
        let mut buffer = [b'#'; 40];
        // SAFETY: the buffer is larger than `room`.
        let result = unsafe { itoa_s(number, buffer.as_mut_ptr(), room, base) };
        let end = buffer.iter().position(|&byte| byte == 0).expect("the text ends");
        assert!(buffer[room..].iter().all(|&byte| byte == b'#'), "wrote past the end");
        (result, String::from_utf8_lossy(&buffer[..end]).into_owned())
    }

    #[test]
    fn numbers_become_text_as_in_microsofts_library() {
        assert_eq!(digits(0, 10, 2), (0, "0".into()));
        assert_eq!(digits(i32::MIN, 10, 12), (0, "-2147483648".into()));
        assert_eq!(digits(-1, 16, 9), (0, "ffffffff".into()));
        assert_eq!(digits(-1, 2, 33), (0, "1".repeat(32)));
        assert_eq!(digits(1234, 10, 5), (0, "1234".into()));
        assert_eq!(digits(1234, 10, 4), (ERANGE, String::new()));
    }

    /// What `wcsncpy_s` makes of "pipboy" in a buffer of this size.
    fn copied(room: usize, most: usize) -> (c_int, String) {
        let from: Vec<u16> = "pipboy\0".encode_utf16().collect();
        let mut to = [u16::from(b'#'); 10];
        // SAFETY: the text ends with a zero, and the buffer is larger than `room`.
        let result = unsafe { wcsncpy_s(to.as_mut_ptr(), room, from.as_ptr(), most) };
        // SAFETY: the function ends the text, and the buffer has zero or more letters before that.
        let length = unsafe { wcslen(to.as_ptr()) };
        assert!(to[room..].iter().all(|&letter| letter == u16::from(b'#')), "wrote past the end");
        (result, String::from_utf16_lossy(&to[..length]))
    }

    #[test]
    fn wide_text_is_copied_whole_or_not_at_all() {
        assert_eq!(copied(7, 6), (0, "pipboy".into()));
        assert_eq!(copied(7, 99), (0, "pipboy".into()));
        assert_eq!(copied(4, 3), (0, "pip".into()));
        assert_eq!(copied(6, 6), (ERANGE, String::new()));
        // This limit asks for as much as fits.
        assert_eq!(copied(4, usize::MAX), (0, "pip".into()));
    }

    #[test]
    fn numbers_split_towards_zero() {
        let mut whole = 0.0;
        // SAFETY: there is a place for the whole number.
        let rest = unsafe { modf(-2.25, &mut whole) };
        assert_eq!((rest, whole), (-0.25, -2.0));
    }

    #[test]
    fn only_plain_letters_change_their_case() {
        assert_eq!(b"az{A".map(|letter| towupper(letter.into())), [0x41, 0x5a, 0x7b, 0x41]);
        assert_eq!(towupper(0xe9), 0xe9);
    }

    /// A text as the game has it, with a zero at the end.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn wide_text_is_compared_without_case() {
        let compare = |left: &str, right: &str| {
            let (left, right) = (wide(left), wide(right));
            // SAFETY: both end with a zero.
            unsafe { wcsicmp(left.as_ptr(), right.as_ptr()) }.signum()
        };
        assert_eq!(compare("$Accept", "$ACCEPT"), 0);
        assert_eq!(compare("$accept", "$ACCEPTED"), -1);
        assert_eq!(compare("$b", "$A"), 1);
        // `_` lies between the capital and the small letters, which are what is compared.
        assert_eq!(compare("_", "A"), -1);
    }

    #[test]
    fn wide_text_is_added_if_there_is_room() {
        let mut text = wide("pip");
        text.resize(7, 0);
        // SAFETY: the text has room for 7 letters, with the zero.
        let result = unsafe { wcscat_s(text.as_mut_ptr(), 7, wide("boy").as_ptr()) };
        assert_eq!((result, &*text), (0, &*wide("pipboy")));
    }

    /// The first numbers of Microsoft's `rand` are well known.
    #[test]
    fn random_numbers_are_those_of_microsofts_library() {
        srand(1);
        assert_eq!([rand(), rand(), rand()], [41, 18467, 6334]);
    }

    #[test]
    fn formatted_text_is_as_long_as_it_has_to_be() {
        let arguments = [7u64, c"frame".as_ptr() as u64];
        // SAFETY: the format asks for a number and a text, which are there.
        let text = unsafe { formatted(c"%d of '%s'".as_ptr(), arguments.as_ptr()) };
        assert_eq!(text, "7 of 'frame'");
    }
}
