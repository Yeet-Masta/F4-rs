//! The game's executable, loaded into the test process.
//!
//! It is mapped to the address it was built for, so addresses from the ledger work as they are.
//! Functions of the C runtime and of Windows that it imports come from [`crate::imports`]; one that is
//! missing there ends the process with a message that names it.

use std::{
    arch::asm,
    env,
    ffi::{CStr, c_int, c_void},
    fmt, fs,
    io::{self, Write},
    mem,
    path::{Path, PathBuf},
    process, ptr,
    sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError},
};

use object::{
    LittleEndian as LE,
    pe::{ImageNtHeaders64, ImageTlsDirectory64},
    read::pe::{ImageNtHeaders, ImageOptionalHeader, ImageThunkData, PeFile64},
};

use crate::imports;

const BASE: usize = 0x1_4000_0000;

/// Where the game's code is.
const CODE: std::ops::Range<usize> = 0x1_4000_1000..0x1_42c0_c000;

/// The table of functions that construct the game's global objects, settings among them.
const INITIALIZERS: std::ops::Range<usize> = 0x1_42c1_8680..0x1_42c4_8850;

/// Functions of the game that tests do without: those for memory, which need Windows and a running
/// game, and `_onexit`, because the game never ends properly here.
const REPLACED: [(usize, *const c_void); 10] = [
    (0x1_4293_6b1c, imports::same_pointer as *const c_void),
    (0x1_41b0_efd0, imports::allocate as *const c_void),
    (0x1_41b0_f230, imports::reallocate as *const c_void),
    (0x1_41b0_f2e0, imports::deallocate as *const c_void),
    (0x1_41b0_e7d0, imports::allocated_size as *const c_void),
    (0x1_41b0_e470, imports::scrap_heap as *const c_void),
    (0x1_41b1_3f70, imports::allocate_scrap as *const c_void),
    (0x1_41b1_4580, imports::deallocate as *const c_void),
    (0x1_41b3_d6c0, imports::malloc as *const c_void),
    (0x1_41b3_d920, imports::free as *const c_void),
];

/// The loaded game. There is one per process, and one test at a time has it.
pub struct Game {
    /// What the game finds at `gs`: the start of Windows' thread block.
    thread_block: Box<[usize; 32]>,
}

/// The game, with its global objects constructed as they are when it starts.
///
/// The executable is `private/kit/game/Fallout4.exe`, or the file that `F4_EXE` names.
pub fn game() -> MutexGuard<'static, Game> {
    static GAME: LazyLock<Mutex<Game>> = LazyLock::new(|| Mutex::new(Game::load(&executable())));

    let game = GAME.lock().unwrap_or_else(PoisonError::into_inner);
    game.enter_thread();
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| game.construct_globals());
    game
}

/// Limits the memory of the test program. For a made-up record, the game may want to have much more than there is, and
/// the system would then end other programs as well.
fn limit_memory() {
    const MOST: libc::rlim_t = 6 << 30;

    let limit = libc::rlimit { rlim_cur: MOST, rlim_max: MOST };
    // SAFETY: the pointer is valid.
    let result = unsafe { libc::setrlimit(libc::RLIMIT_DATA, &limit) };
    assert_eq!(result, 0, "the memory cannot be limited");
}

fn executable() -> PathBuf {
    env::var_os("F4_EXE").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/kit/game/Fallout4.exe"),
        PathBuf::from,
    )
}

impl Game {
    fn load(path: &Path) -> Self {
        let data = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let file = PeFile64::parse(&*data).expect("a 64-bit Windows program");
        let headers: &ImageNtHeaders64 = file.nt_headers();
        assert_eq!(headers.optional_header().image_base() as usize, BASE);
        let size = headers.optional_header().size_of_image() as usize;

        // SAFETY: a new mapping, which fails rather than replace an existing one.
        let image = unsafe {
            libc::mmap(
                BASE as *mut c_void,
                size,
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_FIXED_NOREPLACE,
                -1,
                0,
            )
        };
        assert_eq!(image as usize, BASE, "the game's address range is taken");
        for section in file.section_table().iter() {
            let bytes = section.pe_data(&*data).expect("sections lie within the file");
            let start = BASE + section.virtual_address.get(LE) as usize;
            // SAFETY: sections lie within the image, and nothing else refers to the new mapping.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), start as *mut u8, bytes.len()) };
        }
        link_imports(&file);
        for (address, function) in REPLACED {
            // SAFETY: the replacements have the signatures of the originals.
            unsafe { replace(address, function) };
        }
        limit_memory();
        report_crashes();
        Self { thread_block: thread_block() }
    }

    /// Lets the current thread run the game's code, which finds its thread-local variables through
    /// the `gs` register. Linux programs do not use that register.
    fn enter_thread(&self) {
        const ARCH_SET_GS: i32 = 0x1001;
        // SAFETY: nothing else in this process uses `gs`, and the block lives as long as the game.
        let result = unsafe { libc::syscall(libc::SYS_arch_prctl, ARCH_SET_GS, self.thread_block.as_ptr()) };
        assert_eq!(result, 0, "cannot set the gs register");
    }

    /// Where the current thread has a variable of its own, by its distance from the first one.
    pub(crate) fn thread_variable(&self, offset: usize) -> *mut u8 {
        // SAFETY: `thread_block` puts the list there, whose only item is the address of the variables.
        let variables = unsafe { *(self.thread_block[THREAD_LOCAL_STORAGE] as *const usize) };
        (variables + offset) as *mut u8
    }

    fn construct_globals(&self) {
        /// Says that the memory manager is ready. Its functions are in [`REPLACED`].
        const MEMORY_MANAGER_STATE: usize = 0x1_438c_ce00;
        // SAFETY: a number in the image.
        unsafe { *self.global::<u32>(MEMORY_MANAGER_STATE) = 2 };
        for entry in INITIALIZERS.step_by(8) {
            // SAFETY: the table holds functions without arguments, or nothing.
            if let Some(initialize) = unsafe { *(entry as *const Option<unsafe extern "win64" fn()>) } {
                // SAFETY: this is what the game does with them when it starts, in the same order.
                unsafe { initialize() };
            }
        }
    }

    /// The game's function at `address`, as `F`.
    ///
    /// # Safety
    ///
    /// `F` must be an `unsafe extern "win64" fn` type with the signature that the function has.
    pub unsafe fn function<F: Copy>(&self, address: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<usize>(), "a function pointer") };
        // SAFETY: function pointers are addresses, and the caller vouches for the type.
        unsafe { mem::transmute_copy(&address) }
    }

    /// The game's global variable at `address`.
    pub fn global<T>(&self, address: usize) -> *mut T {
        address as *mut T
    }

    /// This thread's copy of a variable that the game has once for each thread.
    pub fn thread_local<T>(&self, offset: usize) -> *mut T {
        let list: *const usize;
        // SAFETY: `game` has set up the thread's block, and this only reads the list's address from it.
        unsafe { asm!("mov {}, gs:[0x58]", out(reg) list, options(nostack, readonly, preserves_flags)) };
        // SAFETY: the list has one entry, for the program itself.
        unsafe { (*list + offset) as *mut T }
    }

    /// Makes the game call `function` instead of its own at `address`, for as long as the process runs: other tests in it
    /// get it too. [`Self::with_replaced`] is for functions that they may need.
    ///
    /// # Safety
    ///
    /// Both must have the same signature, and `function` the calling convention `extern "win64"`.
    pub unsafe fn replace(&mut self, address: usize, function: *const c_void) {
        // SAFETY: the caller vouches for the signature.
        unsafe { replace(address, function) };
    }

    /// Runs `action` while the game calls `function` instead of its own at `address`.
    ///
    /// # Safety
    ///
    /// As for [`Self::replace`].
    pub unsafe fn with_replaced<R>(
        &mut self,
        address: usize,
        function: *const c_void,
        action: impl FnOnce(&Self) -> R,
    ) -> R {
        /// Puts the start of the game's function back, also if `action` panics.
        struct Original {
            address: usize,
            start: [u8; JUMP_SIZE],
        }
        impl Drop for Original {
            fn drop(&mut self) {
                // SAFETY: the image is writable, and no other thread runs its code.
                unsafe { (self.address as *mut [u8; JUMP_SIZE]).write(self.start) };
            }
        }

        // SAFETY: the caller vouches for the address of a function.
        let _original = Original { address, start: unsafe { (address as *const [u8; JUMP_SIZE]).read() } };
        // SAFETY: the caller vouches for the signature.
        unsafe { replace(address, function) };
        action(self)
    }
}

/// Ends the process. A panic could not pass through the game's code, and the test runner would keep
/// what `eprintln!` says to itself.
pub(crate) fn stop(reason: fmt::Arguments) -> ! {
    // Nothing is left to do if even this fails.
    let _ = writeln!(io::stderr(), "{reason}");
    process::abort();
}

/// Says where the game's code was when it used a bad address.
fn report_crashes() {
    extern "C" fn report(_: c_int, info: *const libc::siginfo_t, context: *const libc::ucontext_t) {
        // SAFETY: the system passes both to a handler that asks for them.
        let (address, registers) = unsafe { ((*info).si_addr(), (*context).uc_mcontext.gregs) };
        let place = registers[libc::REG_RIP as usize];
        // SAFETY: where the stack pointer is, there is a stack.
        let stack = unsafe { std::slice::from_raw_parts(registers[libc::REG_RSP as usize] as *const usize, 512) };
        let callers: Vec<_> =
            stack.iter().filter(|value| CODE.contains(value)).map(|value| format!("{value:#x}")).collect();
        stop(format_args!("bad address {address:p} used at {place:#x}; on the stack: {}", callers.join(" ")));
    }

    // SAFETY: a zeroed `sigaction` is valid, and the handler has the signature that SA_SIGINFO asks for.
    unsafe {
        let mut action: libc::sigaction = mem::zeroed();
        action.sa_sigaction = report as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO;
        libc::sigaction(libc::SIGSEGV, &action, ptr::null_mut());
    }
}

/// How many bytes [`replace`] writes.
const JUMP_SIZE: usize = 12;

/// Writes a jump to `function` over the start of the game's function at `address`.
///
/// # Safety
///
/// Both must have the same signature, and `function` the calling convention `extern "win64"`.
unsafe fn replace(address: usize, function: *const c_void) {
    let mut jump: [u8; JUMP_SIZE] = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0]; // mov rax, function; jmp rax
    jump[2..10].copy_from_slice(&(function as usize).to_le_bytes());
    // SAFETY: the image is writable, and no other thread runs its code.
    unsafe { ptr::copy_nonoverlapping(jump.as_ptr(), address as *mut u8, jump.len()) };
}

/// Points each import to our own function, or to a few instructions that report which one is missing.
fn link_imports(file: &PeFile64) {
    static MISSING: OnceLock<Vec<String>> = OnceLock::new();

    unsafe extern "win64" fn report(index: usize, caller: usize) -> ! {
        let name = MISSING.get().and_then(|names| names.get(index)).map_or("?", String::as_str);
        stop(format_args!("the game called {name} at {caller:#x}, which crates/f4-oracle/src/imports.rs does not have"))
    }

    let table = file.import_table().expect("a valid import table").expect("the game imports functions");
    let mut missing = Vec::new();
    let mut reports: Vec<u8> = Vec::new();
    let mut slots = Vec::new();
    let mut descriptors = table.descriptors().expect("a valid import table");
    while let Some(descriptor) = descriptors.next().expect("a valid import table") {
        let library =
            String::from_utf8_lossy(table.name(descriptor.name.get(LE)).expect("a library name")).into_owned();
        let mut thunks = table.thunks(descriptor.original_first_thunk.get(LE)).expect("a list of functions");
        let mut slot = BASE + descriptor.first_thunk.get(LE) as usize;
        while let Some(thunk) = thunks.next::<ImageNtHeaders64>().expect("a list of functions") {
            let name = if thunk.is_ordinal() {
                format!("#{}", thunk.ordinal())
            } else {
                let (_, name) = table.hint_name(thunk.address()).expect("a function name");
                String::from_utf8_lossy(name).into_owned()
            };
            if let Some(function) = imports::find(&name) {
                // SAFETY: the slot lies within the image.
                unsafe { *(slot as *mut *const c_void) = function };
            } else {
                slots.push((slot, reports.len()));
                // mov ecx, index; mov rdx, [rsp]; mov rax, report; jmp rax
                reports.push(0xb9);
                reports.extend((missing.len() as u32).to_le_bytes());
                reports.extend([0x48, 0x8b, 0x14, 0x24, 0x48, 0xb8]);
                reports.extend((report as *const () as usize).to_le_bytes());
                reports.extend([0xff, 0xe0]);
                missing.push(format!("{name} of {library}"));
            }
            slot += size_of::<usize>();
        }
    }

    // SAFETY: a new mapping that stays for as long as the process runs.
    let code = unsafe {
        libc::mmap(
            ptr::null_mut(),
            reports.len(),
            libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    assert_ne!(code, libc::MAP_FAILED);
    // SAFETY: the mapping has room for all of it.
    unsafe { ptr::copy_nonoverlapping(reports.as_ptr(), code.cast(), reports.len()) };
    for (slot, offset) in slots {
        // SAFETY: the slot lies within the image, and the offset within the new code.
        unsafe { *(slot as *mut *mut c_void) = code.byte_add(offset) };
    }
    MISSING.set(missing).expect("the game is loaded once");
}

/// The place of the list of thread-local variables in the thread block.
const THREAD_LOCAL_STORAGE: usize = 0x58 / 8;

/// Makes what Windows would: a block with a pointer to the thread's copy of thread-local variables.
fn thread_block() -> Box<[usize; 32]> {
    const TLS_DIRECTORY: usize = BASE + 0x30a_3720;
    const POINTER_TO_ITSELF: usize = 0x30 / 8;

    // SAFETY: the address is from the executable's header.
    let directory = unsafe { &*(TLS_DIRECTORY as *const ImageTlsDirectory64) };
    let start = directory.start_address_of_raw_data.get(LE) as usize;
    let length = directory.end_address_of_raw_data.get(LE) as usize - start;
    // SAFETY: the directory describes initialized data of the image.
    let initial = unsafe { std::slice::from_raw_parts(start as *const u8, length) };
    // Aligned as the game's variables may need, which a vector of bytes would not be.
    let mut variables = vec![0u128; (length + directory.size_of_zero_fill.get(LE) as usize).div_ceil(16)];
    // SAFETY: the vector has room for the initial values.
    unsafe { ptr::copy_nonoverlapping(initial.as_ptr(), variables.as_mut_ptr().cast(), length) };
    // SAFETY: Windows writes the number of the program's entry in the list here. It has the first one.
    unsafe { *(directory.address_of_index.get(LE) as usize as *mut u32) = 0 };

    let list: &'static mut [usize; 1] =
        Box::leak(Box::new([Box::leak(variables.into_boxed_slice()).as_ptr() as usize]));
    let mut block = Box::new([0; 32]);
    block[THREAD_LOCAL_STORAGE] = list.as_ptr() as usize;
    block[POINTER_TO_ITSELF] = block.as_ptr() as usize;
    block
}

/// Text of the game that ends with a zero byte.
///
/// # Safety
///
/// `text` must point to such text.
pub unsafe fn text(text: *const u8) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { CStr::from_ptr(text.cast()) }.to_string_lossy().into_owned()
}
