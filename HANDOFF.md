# Handoff: rewrite the Fallout 4 decompilation in Rust

A complete Rust rewrite of the C++ in `f4_decomp`, on nightly Rust. This file holds the plan, the rules and the facts you need.
`PROGRESS.md` says how far it is, and `DECISIONS.md` wins where it differs from this file.

Two goals carry equal weight:

1. **All of it becomes Rust.** When the project is done, no C++ is compiled or linked.
2. **The Rust reads as if a person designed it.** The C++ is decompiled and still messy. Carry over its behaviour, never its shape.
   Where the behaviour itself is changed, that is on purpose and listed in `CHANGES.md` (section 3).

| Input | Where | Checked at commit |
|---|---|---|
| C++ source | `https://github.com/Yeet-Masta/f4_decomp`, branch `clang` | `a71abecb` |
| Porting skill, now part of `rust-port` | `https://github.com/Yeet-Masta/cpp-to-rust-skill`, branch `nightly` | `0ee21e15` |
| Rust rules, now part of `rust-port` | `https://github.com/leonardomso/rust-skills` | `0e94a9e` |
| Tools that link and compare against the game | `https://github.com/Yeet-Masta/f4_decomp_exe`, branch `clang` | `950ec3f9` |

### What this project does not do

- **It does not compile the C++ into the program, and does not translate it line by line.** The C++ is not portable: each function is its own stand-in with partial types,
  the data is missing, and calls lack arguments (section 2). It is read to learn what the game does. Then Rust is designed and written for that.
- **Clang 21 builds nothing that ships.** `xtask class` uses it to read class layouts, and `xtask oracle` to build single functions for tests. One file is built that way today.
- **The program never calls into `Fallout4.exe`.** Only tests do (section 5, oracle C). What such a call can and cannot prove was measured for Havok and Scaleform, and M6 and M8 are planned around it.

## Start a session with this prompt

```text
Read HANDOFF.md, then PROGRESS.md. Use the rust-port skill.
Take the slice that your brief names, or without a brief the next open one in PROGRESS.md, and finish it: read the C++, write clean Rust,
prove it against the C++, update the ledger and the records (section 8), and open a pull request.
Stop when the slice meets every point under "Done means". Report what you ran and what you did not test.
```

---

## 1. Rules

**The game's content**
- This repository is public. Never commit, upload or share the game's executable, assets, saves, anything extracted in bulk from them, or a built image that contains game code.
  Keep them in a git-ignored `private/`. Only the owner can allow another private place for them, and never a public one.
- A single named constant or setting that the C++ already spells out is fine to write in Rust. Bulk tables are not: load them at run time from the
  owner's own copy.
- Do not remove or work around copy protection. Never touch the owner's real game folder or saves; work on a copy.

**The source**
- Treat `f4_decomp` as read-only reference. The Rust project is a separate repository with `f4_decomp` as a submodule at `reference/f4_decomp`.
- Commit per slice on a branch, and deliver it as one pull request to `main`. Nobody pushes to `main`: GitHub refuses it.
- Whoever made a pull request does not merge it. The main agent, or the owner, checks it and merges it if CI is green and everything in it is good.
- Turn on the hook once per clone: `git config core.hooksPath .githooks`. It stops a push with binary files, which could be the game's.

**Honesty**
- Report what you measured, and say what was not tested. "Compiles" is not "works".
- If the C++ does not show *why* something is done, document *what* it computes. Do not invent a purpose.

**Where this departs from common porting advice** (the skill `rust-port` already says so)
- Usually only the minimum is ported. The owner wants everything, so scope is full. Still: small vertical slices, never one big rewrite.
- `cxx` is the usual C++ seam. It does not fit: the C++ classes are per-function stand-ins, not real declarations. Use the test-only
  oracle in section 5, and no C++ in the shipped program.

---

## 2. What you are looking at

A function-by-function decompilation of Fallout 4 for PC, 1.10.163: 269,826 functions in 15,000 source files, 39.7 MB of machine code.
It matches the original compiler's output, which is why it looks the way it does.

### Most of it is not code you have to write

Sorted by symbol name, so treat these as estimates:

| Kind | Functions | In Rust |
|---|---:|---|
| Hand-written logic, game and engine | 86,971 | Port |
| Hand-written logic, bundled libraries | 38,758 | Crate, port or drop (section 4) |
| Start-up and shut-down code of globals | 46,207 | Mostly disappears. 12,944 source lines define settings, often the same one more than once: these become tables |
| Members of container and smart-pointer templates | 38,518 | `Vec`, `HashMap`, `Arc`, arenas |
| Destructors | 23,031 | `Drop`, nearly always derived |
| Lambdas | 19,138 | Closures; many are identical copies |
| Constructors | 12,046 | `new`, `Default` |
| Operators and class registration | 5,157 | Derives |

### Traps in this source

These are specific to this project. Each one produces Rust that looks right and is wrong.

1. **Declarations lie about arguments.** Files declare what they call by hand, and many leave out arguments that happened to be in the right register, or say
   `void` where the caller uses a result. **Before porting a function, look its address up in `clang/registers.json`** (`needs`, `calls`, `results`) and
   `clang/tables.json` (calls through vtables). 12,197 calling functions have entries in the first.
2. **One thing has many names.** 90,417 addresses go by more than one name, and `TESObjectREFR` alone has about 4,465 definitions. **The address is the identity.**
   `build/units/*.json` maps every file's names to addresses.
3. **Types are partial.** Each function has its own copy of a class with only the fields it needed; the rest is padding, and copies can disagree. Merge all copies of a
   class before designing the Rust type. Start from `include/`, which is better than the copies in `src/`.
4. **Some inline bodies are guesses.** The build only ever compared the call, not the body. `clang/names.json` lists the names, including bodies known to be wrong.
   Prefer the definition listed under `functions` in `build/units` over any inline copy.
5. **Data is not in the source.** Vtables, many strings, constant tables and starting values live only in the executable. A name such as `real_3c23d70a` is a
   constant's bit pattern: `f32::from_bits(0x3c23_d70a)` is `0.01`. Others (`str_...`, `vec_...`, `*_data`) need the owner's executable.
6. **"Never called" does not mean dead.** 180,467 functions are not among the symbols any file lists as used. They are reached through vtables, or were inlined into callers.
7. **`bool` may hold other values**, and `int` may hold a pointer. See `clang/wide.json` and `clang/NOTES.md`.
8. **Names marked `// src: reasoned`** (about 47,000) were made up by contributors. Names from the PDB are reliable. Check the first kind against the code.
9. **`X.cpp`, `X.f4.cpp`, `X.o2_2.cpp` and `X/` are one original file**, split by compiler options. Port them together. Most `// @f4` comments carry the original file and
   line, which gives you the original order.

Read `README.md` ("Names and files") and all of `clang/NOTES.md` before M1. `clang/WINDOWS_TESTS.md` lists real crashes and their causes: use it as a test list.

---

## 3. What readable means here

### Rules for the code

- **Names say what a thing is in the game.** Drop Hungarian prefixes (`apActor` → `actor`, `fDistance` → `distance`, `uiCount` → `count`) and engine prefixes
  where a module gives the context (`BSTArray` → `Vec`, `NiPoint3` → `Vec3`). Keep well-known terms modders use: form, cell, reference, worldspace, keyword.
- **No trace of decompilation** in shipped crates: no addresses, offsets, `ns_`, `unk_`, `field_1a0`, `_part`, `_helper`, `lambda_4b84`, padding fields or bit-pattern
  constants. Where a function came from is recorded in the ledger (section 6), not in the code.
- **Unknown field?** Find out what reads and writes it. If it stays unknown and has no effect, leave it out. If it is in a file format, keep it, named `unknown_<what you know>`,
  with a comment that says what was tried.
- **Comments explain game behaviour and surprises**, not syntax. Every public item has a doc comment. Name the game setting a value comes from.
- **Small functions.** The compiler inlined heavily, so a 400-line C++ function is usually ten ideas. Give each a name. Remove copies.
- **Say it once.** Hundreds of near-identical functions (script bindings, settings, event handlers, form loading) become a table, a derive or one generic function.
- **Magic numbers get names**; flags become `bitflags` types; integer modes become enums; `goto` and "success" flags become `?`, `let else` and early returns.
- **Port first, change afterwards**, by the rules below. A bug of the original that is kept has a test and a comment.

### Where we may differ from the original

The owner's files, mods and saves have to work, and it has to play like Fallout 4. It does not have to match the original bit for bit (the owner, 31 December 2026).

| Level | What | Rule |
|---|---|---|
| **Locked** | File formats, saves, load order, form IDs, what scripts do | As the original, with the bugs that mods or saves may rely on |
| **Feel** | Damage, choices of the AI, movement, prices, odds of loot | As the original. Changed only for a clear bug, and only after the owner agreed. Balance is left to mods |
| **Free** | Memory, threads, caches, how things are drawn, crashes, hangs, precision | Better is welcome, if what one sees is as good or better |

**Fixing a bug:**

1. Port what the original does and prove it against the game. Otherwise nobody can tell a fix from a mistake in the port.
2. Fix it in a commit of its own, with a test that shows the old result and the new one.
3. Go on comparing with the game everywhere outside the fixed case.
4. Add a row to `CHANGES.md`. A bug that is found but not fixed goes there too.

Crashes, endless loops and reads beyond the end of memory need no step 1: return an error, or what makes sense, and say so in the test.

**Making it faster:** measure first, and write the numbers before and after into the commit. Keep the simple version in the tests as the reference for the fast one. State a tolerance if results can differ;
what is locked gets none. Threads must not make results differ from run to run.

**No switch for the original's behaviour.** Each one doubles what has to be tested. Add one only when a change is shown to break a real mod.

### Design rules

| C++ here | Rust |
|---|---|
| `TESForm*`, form lookups | `FormId` plus typed stores; forms are read-only after loading, and changes live in the reference or the save |
| `BSPointerHandle` (21-bit index, 5-bit age), `NiPointer<Actor>` | Generational keys: `slotmap` with a key type per kind |
| Parent/child pointers in the scene graph | Arena of nodes with indices |
| Class trees with vtables and RTTI | Enum when the set is closed (form types, AI procedures, script values); trait when it is open |
| Extra-data lists on references | Typed optional components, not a linked list of `dyn` |
| Singletons and mutable globals | Fields of `Game` or a subsystem, passed in |
| `BSFixedString` | Interned, case-insensitive `Name` type. Write it once in `f4-core` |
| `BSSpinLock` (recursive), `BSReadWriteLock` | First remove the sharing. Otherwise `parking_lot`; `ReentrantMutex` only where recursion is real |
| Job lists, tasklets | Explicit frame stages with scoped `rayon` tasks |
| `MemoryManager`, scrap heap, small-block allocator | The global allocator; `bumpalo` for per-frame scratch |
| Error codes, null returns | `Result` with a `thiserror` enum per crate; `Option` |

Not allowed as a shortcut: `Rc<RefCell<_>>` or `Arc<Mutex<_>>` graphs, `#[repr(C)]` copies of game classes outside `f4-oracle`, `static mut`, `Any` for class checks.

### Example

This is a real function from `src/shared/formulas/CombatFormulas.o2.cpp`, shown without its `extern` lines:

```cpp
float CombatFormulas_GetInitialTargetValue(float afTargetBaseHealth, float afTargetCurrentHealth, float afActorBaseHealth, float afTargetModfiedDamage, float afDistance) {
    float fHealthLost = (afTargetBaseHealth - afTargetCurrentHealth) * fCombatVulnerabilityMod_uValue_str;
    float fDamageRatio = (afTargetModfiedDamage / afActorBaseHealth) * fCombatRelativeDamageMod_uValue_str;
    float fDist = afDistance - fCombatDistanceMin_uValue_str;
    float fScaled = (fDist > 0.0f ? fDist : 0.0f) * real_3c23d70a;
    return powf(real_3f800000 / (fScaled + real_3f800000), fCombatDamageScale_uValue_str) * (fDamageRatio + fHealthLost);
}
```

The target style:

```rust
/// Tuning values for how combat AI scores a target, from the game settings of the same names.
#[derive(Clone, Copy, Debug)]
pub struct TargetScoring {
    /// `fCombatVulnerabilityMod`: score for each point of health the target has lost.
    pub vulnerability: f32,
    /// `fCombatRelativeDamageMod`: score for the target's damage relative to our own health.
    pub relative_damage: f32,
    /// `fCombatDistanceMin`: targets closer than this get no distance penalty.
    pub min_distance: f32,
    /// `fCombatDamageScale`: how sharply the score falls off with distance.
    pub distance_falloff: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub base_health: f32,
    pub current_health: f32,
    pub damage: f32,
    pub distance: f32,
}

impl TargetScoring {
    /// Scores `target` for an actor with `own_base_health`. Lost health and relative damage raise
    /// the score; distance beyond the minimum lowers it.
    pub fn initial_score(&self, target: Target, own_base_health: f32) -> f32 {
        const PENALTY_PER_UNIT: f32 = 0.01;

        let wounds = (target.base_health - target.current_health) * self.vulnerability;
        let threat = target.damage / own_base_health * self.relative_damage;
        let excess_distance = (target.distance - self.min_distance).max(0.0);
        let nearness = 1.0 / (excess_distance * PENALTY_PER_UNIT + 1.0);

        nearness.powf(self.distance_falloff) * (threat + wounds)
    }
}
```

This Rust passes the test in section 5 against the C++ above.

---

## 4. Crates

Versions are the newest on crates.io on 30 December 2026. "Builds" means `cargo check` for `x86_64-pc-windows-msvc` passed with the pinned nightly, all of them together.
Behaviour was not tested. Confirm that a crate matches the C++ before relying on it.

### Library code that a crate can replace

| C++ | Functions | Replace with | Watch out for |
|---|---:|---|---|
| zlib 1.2.7 (`third_party/`) | n/a | `flate2` 1.2, `zlib-rs` backend. Builds | Decompression must match exactly. Compressed bytes may differ, which is fine unless something hashes them |
| `src/jsoncpp` | 718 | `serde_json` 1. Builds | Check leniency (comments, trailing commas) and key order |
| `src/lib/expat-2.1.0` | in 1,449 for all of `src/lib` | `quick-xml` 0.43. Builds | Only used by Scaleform's ActionScript XML |
| `src/lib/pcre-8.21` | same | `regress` 0.12 (ECMAScript syntax, as in ActionScript). Builds | Only used by Scaleform. Syntax is not identical to PCRE |
| `src/lib/libpng-1.5.13` | same | `png` 0.18. Builds | Only used by Scaleform |
| `BSCRC32` | few | `crc` 3.4 with a custom algorithm. Builds | Reflected `0xEDB88320`, caller gives the start value, **no final inversion**. `crc32fast` inverts. Case folding works on *signed* chars |
| `BSSHA1`, `src/CryptLibrary` | 46+ | `sha1`, `sha2`, `aes`. All three build | Find the cipher mode and padding first |
| `hkMT19937RandomGenerator` | few | `rand_mt` 6.1. Builds | Compare the first 1,000 outputs. `BSRandom` is separate |
| `src/crt`, `src/lib/MSVCRT` | 38+ | `std` | |
| `src/directx` | 64 | Our own mixer (M8.4) | Parts of XAudio2 that are linked into the game: mixing between channels, and the base of its sound effects. Read them for how the original mixes |
| `src/nvapi` | 625 | **Drop** | Optional vendor extras; keep the path without them |

### Engine code that a crate can replace

| C++ | Replace with |
|---|---|
| `BSTArray`, `hkArray`, `NiTArray`, small arrays | `Vec`, `smallvec` 2 |
| `BSTHashMap`, `NiTMap`, scatter tables | `std` or `hashbrown` 0.17; `indexmap` 2.15 **where iteration order reaches game behaviour or files** |
| `NiPoint3`, `NiMatrix3`, `NiTransform`, `hkVector4`, DirectXMath | `glam` 0.34. Check row/column order, handedness and Euler order with the oracle |
| Hand-written SSE (about 54,000 intrinsics) | Plain code first. If a benchmark needs it: `glam`, then `std::simd` |
| Half floats | `half` 2.7 |
| INI files | `rust-ini` 0.21, or a small parser if Windows' `GetPrivateProfile` quirks matter |
| Binary file formats | `binrw` 0.15, with `zerocopy` 0.8 or `bytemuck` 1.25 for vertex data |
| DDS headers | `ddsfile` 0.6 |
| Text encodings | `encoding_rs` 0.8 |
| Flags, errors, logging | `bitflags` 2, `thiserror` 2, `tracing` 0.1 |
| Steam (`src/bssteam`, 57 functions) | **Drop** (the owner, 1 January 2027): it would link Valve's C++ library. See `DECISIONS.md` |
| Direct3D 11 and DXGI | `wgpu` 31 |
| Win32 windows and XInput | Not chosen yet; must work on Linux. `winit` and `gilrs` are the likely ones |
| WinHTTP (Bethesda.net) | **Drop** (the owner, 1 January 2027), see "Big choices" |
| Bink, NvFlex, God Rays DLLs | Run without them; debris gets a solver of our own (the owner, DECISIONS.md). They are Windows libraries; for videos see "Big choices" |

All of the crates marked "builds" plus the engine ones above came to 144 packages for Windows, counting indirect ones. The only one that wraps C or C++ code was `steamworks-sys`, which is not used any more.

### Tested and rejected

- **`ba2` 3.0 (Bethesda archives) as a runtime dependency.** Every major version always builds `directxtex` (C++) and `lzzzz` (C). Write a small reader with `binrw` and
  `flate2` instead, and use `ba2` in tests to compare results.
- **`retour` 0.3.1 (function hooks).** Does not compile on the pinned nightly on Linux. `=0.4.0-alpha.4` compiles there, and a hook worked.

### Big choices

Each has a default so that work never waits. **Tell the owner which default you are using when you reach it.**

| Question | Default | Alternative and why it is not the default |
|---|---|---|
| **Havok** (29,973 functions, 18,178 of them reachable; source mentions `hk_2014.1.0-r1`) | Decided (the owner, 1 January 2027): write in Rust what the owner's files and the game use, in the steps of section 7: file loading, animation, behaviour graphs, collision, solver, and cloth last. Put it behind a `Physics` trait | `rapier3d` 0.36 may stand in behind that trait until the solver is there. It cannot read the game's baked collision |
| **Scaleform** (27,087 functions, 18,532 of them reachable; runs the `.swf` menus) | Decided (the owner, 1 January 2027): **a Flash player runs the menus**, because mods that replace menus or add some have to work. Which one is open: [Ruffle](https://github.com/ruffle-rs/ruffle), extended by what Scaleform has beyond Flash, if an experiment shows that it can run the game's menus and those of mods; otherwise a port. The experiment takes three sessions at most, needs nothing from M5 to M7, and compares with the game's own player (oracle C) | Ruffle is not on crates.io; pin a git commit. Scaleform's own ActionScript extensions are the risk. **If Ruffle wins, the expat, PCRE and libpng rows above are not needed**. Menus written in Rust instead were considered and refused: mods with Flash menus of their own would stop working |
| **Renderer** | Decided: `wgpu`, with the game's shaders translated when the program runs (`DECISIONS.md`) | Direct3D 11 would tie the program to Windows |
| **Umbra** (954 functions, occlusion culling) | Port the reader and query. Until then, draw without culling | No crate found that reads its baked data |
| **Audio** | `cpal` for output and a mixer of our own, as the program has to run on Linux without Proton. The mixer is not tried yet. `oxideav-wma` decodes the game's sounds, see `notes/1-sound.md` | XAudio2 exists only on Windows |
| **Compressed sound (`.xwm`) and videos (Bink)** | Open. Find out at the start of M8 whether a Rust decoder reads the owner's `.xwm` files. Without one for Bink, skip videos | The owner's Bink DLL is a Windows library: a Linux program cannot simply load it. The same goes for the NvFlex and God Rays DLLs, which are optional |
| **Bethesda.net** (`src/bnet`, 6,496 functions) | Decided (the owner, 1 January 2027): dropped, as it cannot be tested without the live service | |

Before adding any other crate: check licence, maintenance and `cargo tree`. Run `cargo deny check` in CI.

---

## 5. Proving that the Rust is right

Every slice needs evidence from the strongest oracle it can use.

| Oracle | Use it for | Do not use it for |
|---|---|---|
| **C**, the game's executable in the test process | The main one, from single formulas to a whole physics step or menu | Threads, graphics, sound output, the running game |
| **B**, the owner's files | Everything that reads files | What the values mean |
| **A**, the C++ built with Clang | Small functions of numbers, where C is not possible | **Havok, Scaleform, or anything with objects, vtables or data** |
| **D**, side-by-side play | What only shows in the running game | Proof of single functions |

### Oracle A: the C++ itself, natively on Linux. No game and no Microsoft tools needed

`clang/build.py` compiles the C++ to Linux objects, and a Rust test links them. In a trial over 77 files (`bscore`, `formulas`, parts of `nimain`), 7,654 of 8,085 functions
compiled with Clang 18. The rest include `windows.h` or DirectX headers and need `F4_MSVC_ROOT`; see `tools/get_vs2012.py`.

```bash
cd reference/f4_decomp
echo src/shared/formulas/CombatFormulas.o2.cpp > /tmp/units.txt
python3 clang/build.py --target linux --list /tmp/units.txt --out /tmp/objs --report /tmp/report.json
nm /tmp/objs/src__shared__formulas__CombatFormulas.o2.cpp.obj | grep ' T '
```

Link the object from `build.rs`. Unused functions are discarded along with their unresolved names, so you only supply what the function under test reads:

```rust
fn main() {
    println!("cargo:rustc-link-arg-tests=/path/to/objs/src__shared__formulas__CombatFormulas.o2.cpp.obj");
    println!("cargo:rustc-link-arg-tests=-lstdc++");
}
```

The test for the example in section 3:

```rust
/// The globals the C++ reads. In the game they are settings and constants in the executable.
mod game_globals {
    use super::SCORING; // the defaults: 0.1, 100.0, 400.0, 0.5
    #[unsafe(no_mangle)]
    static fCombatVulnerabilityMod_uValue_str: f32 = SCORING.vulnerability;
    // ... the other three settings ...
    #[unsafe(no_mangle)]
    static real_3c23d70a: f32 = f32::from_bits(0x3c23_d70a);
    #[unsafe(no_mangle)]
    static real_3f800000: f32 = f32::from_bits(0x3f80_0000);
}

unsafe extern "C" {
    #[link_name = "_ZN39ns_CombatFormulas_GetInitialTargetValue36CombatFormulas_GetInitialTargetValueEfffff"]
    fn cpp_initial_score(base: f32, current: f32, own: f32, damage: f32, distance: f32) -> f32;
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]
    #[test]
    fn initial_score_matches(
        base in 1.0f32..5_000.0,
        hurt in 0.0f32..=1.0,
        own in 1.0f32..5_000.0,
        damage in 0.0f32..1_000.0,
        distance in 0.0f32..20_000.0,
    ) {
        let current = base * hurt;
        // SAFETY: the function only reads its arguments and the statics above.
        let cpp = unsafe { cpp_initial_score(base, current, own, damage, distance) };
        let target = Target { base_health: base, current_health: current, damage, distance };
        let rust = SCORING.initial_score(target, own);
        prop_assert!((rust - cpp).abs() <= cpp.abs() * 1e-6, "rust {rust}, C++ {cpp}");
    }
}
```

This was run in debug and release and passes. Swapping `.max(0.0)` for `.abs()` makes it fail, so the test does catch mistakes. **Break each new test once on purpose** to know the same.

Limits: on Linux the missing arguments of trap 1 are not repaired and class layouts differ from Windows. Use this oracle for functions without an entry in `registers.json`
that take numbers, strings or simple structs. For the rest, use B or C.

That 99 % of the C++ compiles does not make it usable. In the reachable code for M6, 2,963 of 22,121 functions have calls that lack arguments or go through tables that need repair; in Scaleform,
2,188 of 18,532. Vtables, type tables and constants are not in the source at all, and two files can name one function differently, so whole subsystems do not link.

### Oracle B: the owner's game files

Parse **every** archive, plugin record, mesh, script, animation and string table in the owner's `Data` folder. Require: no errors, no unread bytes, and byte-identical output where
a writer exists. This is the main proof for M2 to M4. Reports may contain names and counts, not content.

### Oracle C: the original executable

**C1, in the test process. This exists and is the main oracle** (`f4_oracle::game`). It maps the executable to its own address, gives it stand-ins for what it imports, constructs its globals and
calls its functions. `WinMain` does not run. So these limits hold for every use:

- **One thread.** `CreateThread` starts nothing. Code that waits for another thread hangs or goes on without its result.
- **No window, graphics device, sound device or mounted archives.** What needs them must be cut off at a boundary, with `Game::replace`.
- **Subsystems are not started.** Whoever wants one has to call its start-up function first.
- **Functions marked `dropped` cannot stand for the behaviour.** The game has their code inlined in the callers, so test the caller.
- **Maths functions are Rust's**, not those of `msvcr110.dll`: the last bit can differ.
- **An invented object proves little.** Let the game construct its own objects and give them the owner's files. Do not fill memory by hand to call one method of a large class.

**The game's own Havok** runs in the test process (`f4_oracle::havok`, `Game::havok`), on one thread:

| Needed | Works? | With |
|---|---|---|
| Start Havok | Yes, also in a process that loads scenes, before or after them | `Game::havok` |
| A world with the game's gravity (9.81 m/s², down along z), stepped on one thread | Yes | `Havok::world`, `World::step` |
| Balls, blocks, fixed and moving bodies | Yes, made by Havok's own constructors | `Havok::ball`, `Havok::block`, `World::add_fixed`, `World::add_moving` |
| **Shapes from the owner's files** | Yes: the game's own `bhkPhysicsSystem::LoadBinary` reads the block. All that were tried load, also those of combined meshes | `Havok::load_collision`, `Collision::shapes`, `World::add_collision` |
| **Rays**, against a single shape and in a world | Yes | `Shape::cast_ray`, `World::cast_ray` |
| The triangles of a shape, as the game itself makes them | Yes, with the limits below | `Shape::triangles` |
| **Single steps from a given state** | Yes, bit for bit the same each time | a new world, `World::add_moving` with a `Motion`, one `World::step`, `World::motion` |

So rays (M6.3) and single steps (M6.4) can be proven with C1. DECISIONS.md says what to watch out for when comparing, and what does not work yet: the game's own `bhkWorld`, several threads, constraints, ragdolls, characters and cloth.

**The game's own Scaleform** runs in tests (`f4_oracle::scaleform`, M8.0): it opens 345 of the 349 movies of the owner, and answers what they show, which functions of the game they call, and what they do with mouse and keyboard. `notes/1-scaleform-start.md` says more.

**Also works** since wave 2: animations and behaviour graphs (`notes/2-animations.md`, `notes/2-behavior-start.md`), and menus with a made-up game behind them (`notes/2-scaleform-answers.md`).

**Not tried:** what menus draw, and the mix of sounds. Nor was any result compared with the running game.

`f4_decomp_exe/tools/compare_run.py` runs functions from two images with the same made-up memory. It can test about half of all functions, and its own notes call it a help and no proof.

**C2, recording from the running game.** A DLL that hooks the game under Proton could record real inputs and outputs into `private/`, to replay as tests. **This does not exist and was not tried.**
Build it only if a step of M6 to M8 needs what C1 cannot give, such as threads or a real character in a real cell.

### Oracle D: side-by-side play

For M7 onwards: the same save, place and actions in the original and in the Rust build. Write each check down as steps and an expected result.

### Floating point

1,812 files were built with `/fp:fast`, and `sin`, `pow` and so on come from Microsoft's library. Demand bit-exact results for integers, parsing, and plain float code that matches anyway.
Otherwise state a tolerance and a reason in the test. Anything that feeds a save, a random roll or a script comparison needs the tighter check.

**Physics:** small differences grow with each step. Compare one step from the same state, for many states, and not the end of a long fall. For long runs compare what matters: where things come to
rest, that nothing sinks in, that energy does not grow.

---

## 6. Project setup

```text
f4_rust/
├── HANDOFF.md  PROGRESS.md  DECISIONS.md  CHANGES.md
├── rust-toolchain.toml  Cargo.toml  Cargo.lock  deny.toml
├── .claude/skills/rust-port/            the skill: SKILL.md, references/, rules/ and checks/
├── reference/f4_decomp/                 submodule, read-only
├── private/                             git-ignored: game files, captures, objects
├── ledger/<subsystem>.csv               what became of each C++ function
├── crates/                              see below
└── xtask/                               project tools
```

Start the repository like this, with this file saved as `HANDOFF.md`. The skill `rust-port` is made for this repository and lives only here:

```bash
git init f4_rust && cd f4_rust
git submodule add -b clang https://github.com/Yeet-Masta/f4_decomp reference/f4_decomp
mkdir -p private
printf '/private/\n/target/\n' > .gitignore
```

```toml
# rust-toolchain.toml
[toolchain]
channel = "nightly-2026-12-30"
profile = "minimal"
components = ["clippy", "rustfmt", "miri", "rust-src"]
targets = ["x86_64-pc-windows-msvc"]
```

This toolchain installs with all of these components. Follow the skill's `references/nightly-toolchain.md` for moving the pin and for sanitizers. Edition 2024.
Nightly is the project's compiler, but each `#![feature]` still needs a reason and a tracking issue in `DECISIONS.md`. `portable_simd` is the likeliest; avoid `specialization`.

### Crates

| Crate | Holds | Main C++ source |
|---|---|---|
| `f4-core` | Names, maths, CRC, time, random numbers, settings | `bscore`, `shared/formulas`, `gamebryo/corelibs/nimain` |
| `f4-formats` | Pure parsers: archives, plugins, meshes, scripts, Havok files, strings, saves | `bsresource`, `shared/fileio`, loaders everywhere |
| `f4-forms` | Form types and stores | `shared/tesforms`, `shared/formcomponents` |
| `f4-scene` | Scene graph, controllers, particles | `gamebryo`, `bsmain` |
| `f4-render` | `wgpu`, materials, passes, visibility | `bsgraphics`, `bsshader`, `Umbra` |
| `f4-script` | Papyrus virtual machine | `bsscript` |
| `f4-animation` | Skeletons, behaviour graphs, face animation | `bsanimation`, `Havok/animation`, `Havok/behavior`, `facegen` |
| `f4-physics` | Collision, solver, characters, cloth | `bshavok`, `Havok/physics`, `Havok/geometry`, `Havok/cloth` |
| `f4-navigation` | Navmesh and path search | `bspathfinding`, `shared/pathfinding` |
| `f4-world` | Cells, references, streaming, sky, water, weather | `shared/misc`, `shared/sky`, `shared/water`, `shared/extradata` |
| `f4-ai` | Processes, packages, combat, movement | `game/ai`, `shared/ai` |
| `f4-gameplay` | Magic, quests, dialogue, inventory, script bindings | `game/magic`, `game/dialogue`, `game/script` |
| `f4-ui` | Menus, HUD, Pip-Boy, Flash player | `game/interface`, `bsmenu`, `Scaleform` |
| `f4-audio`, `f4-platform` | Sound; window, input, files | `bsaudio`, `bsmusic`; `bssystem`, `bsdevices`, `bsplatform` |
| `f4-save` | Save and load of the running game | `game/savegame` |
| `f4-game` | The executable and main loop | `game/misc` |
| `f4-oracle` | Tests against the C++. Never a dependency of a shipped crate | |

Dependencies point downwards only. `f4-formats` knows nothing about the running game. `unsafe` is forbidden (`#![forbid(unsafe_code)]`) everywhere except `f4-platform`, `f4-render`,
`f4-audio`, `f4-oracle`, and small modules listed in `DECISIONS.md`.

### The ledger

One row per C++ function: `address,status,rust_path,note`. It answers "is all of it done?" and keeps addresses out of the code.

| Status | Meaning |
|---|---|
| `todo` | Not looked at |
| `ported` | Behaviour is in `rust_path`; the note names the test that proves it, or says `untested:` and why |
| `merged` | A copy of another function; note gives that address |
| `generated` | Destructor, start-up code or template member that Rust makes by itself |
| `crate` | Replaced by the crate in the note |
| `dropped` | Not needed; note says why |

Mark rows in bulk by rule only after sampling at least 50 rows of that rule, and record the rule in `DECISIONS.md`. Destructors that do real work (saving, unregistering, releasing in an
order) are `ported`, not `generated`.

### Tools to write in M0

- `cargo xtask where <address or name>`: the defining file, every name used for that address and by which files, and its entries in `registers.json`, `tables.json`, `names.json` and
  `wide.json`. **You will use this for every function.** Build an index once; the JSON is 270 MB.
- `cargo xtask class <name>`: all definitions of a class, merged by offset, with conflicts shown.
- `cargo xtask oracle <file>...`: builds C++ objects as in section 5 into `private/`, one per file, cached.
- `cargo xtask ledger`: checks that each of the 269,826 addresses has exactly one row and each `rust_path` exists; prints progress per subsystem.
- `cargo xtask tidy`: fails on files that are not text or larger than 1 MB (but for the ledger), and on leftovers of decompilation in shipped crates (addresses such as `0x14…`, `ns_`, `unk_`, `field_<hex>`, `FUN_`, `lambda_<hex>`, `real_<hex>`).

CI runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, tests in debug and release, `xtask tidy`, `xtask ledger` and `cargo deny check`.
Turn on `missing_docs` and `clippy::too_many_lines`. Run Miri on crates with `unsafe`. CI must pass without game files; tests that need them are `#[ignore]`d with a reason.

---

## 7. Milestones

Each ends with something that runs. Sizes are functions with hand-written logic, estimated as in section 2.

| | Build | Finished when | Main sources (functions) |
|---|---|---|---|
| **M0** | Repository, CI, `xtask`, full ledger, the section 3 example as first slice | All `xtask` commands work; CI is green | |
| **M1** | `f4-core` | Strings, CRC, maths, random numbers and all settings match the C++ | `bscore` 359, `formulas` 212, `nimain` (part of `gamebryo` 4,917) |
| **M2** | `f4-formats`: archives, plugins, strings, meshes, scripts, textures. Tool `f4 inspect` | Every file of the owner's game parses with no unread bytes | `bsresource` 572, `fileio` 990, `bssystem` 650 |
| **M3** | `f4-forms` | All records load; load order and overrides checked against the game | `tesforms` 11,052, `formcomponents` 961 |
| **M4** | Window, `f4-scene`, `f4-render`. Tool `f4 view <cell>` | An interior and an exterior cell look right next to the original | `bsshader` 2,831, `bsgraphics` 982, `bsmain` 2,016, `Umbra` 737, rest of `gamebryo` |
| **M5** | `f4-script` | Compiled scripts of the game run in a test host with stubbed bindings | `bsscript` 1,857 |
| **M6** | `f4-animation`, `f4-physics`, in the steps below | A character stands, walks, falls and ragdolls in a cell | `Havok` 15,578, `bshavok` 1,248, `bsanimation` 1,118 |
| **M7** | `f4-world`, `f4-navigation`, `f4-ai` | Walk across the map; people follow their daily packages and fight | `game/ai` 23,206, `bspathfinding` 2,514, `shared/ai` 2,956 |
| **M8** | `f4-ui`, `f4-audio`, in the steps below | Main menu, HUD, Pip-Boy and sound; videos if a decoder is found | `Scaleform` 16,543, `interface` 6,636, `bsmenu` 603, `bsaudio` 652 |
| **M9** | `f4-gameplay`, `f4-save` | Start a new game, finish the first quests, load a save made by the original | `script` 5,079, `magic` 931, `savegame` 507 |
| **M10** | Everything still `todo`, performance | No `todo` left in the ledger but the rows of M11 and M12; long play sessions without a crash; frame time better than the original in the same places, with the numbers written down | |
| **M11** | F4SE and its plugins, in the steps below | Mods that need F4SE work, and each well-known plugin works, has a replacement, or is listed with the reason | |
| **M12** | The rest of Havok (4,804 rows), in a repository of its own that this one takes in as a submodule | Every class of Havok that the executable has is ported, and a mod that uses one works | |

M2 can be split between people or agents by format, and M5 does not need M4. Do not port Havok (M6.2 on) before the owner has confirmed the default; M6.0 and M6.1 port nothing and give the facts for that choice.

### M11: F4SE and its plugins

The owner wants mods that need F4SE to work once the port is done, also those with plugins (1 January 2027). A plugin is a Windows DLL made for the original program: it calls functions at fixed addresses, reads objects where
the original keeps their fields, and writes jumps into the original's code. So it needs something that looks like the original program. Three things that exist make that possible:

- `f4_oracle::game` already loads Windows code into a process on Linux and calls it.
- The types in the PDB give the place of every field of every class.
- The ledger says which Rust function took over from which address. **With that, it is the table that plugins need**, one more reason to keep it right.

None of this has been tried with a plugin yet. The plan, in this order:

| Step | Build | Go on when |
|---|---|---|
| **M11.0** | A survey, without running anything: a tool that reads plugins and lists which functions, data and hooks of the original they use, by way of the Address Library too. Run it over the plugins that mods need most | The list shows how many functions carry how many plugins, and what cannot work |
| **M11.1** | F4SE itself in Rust: its script functions, what it adds to menus, the file beside each save, and its interfaces for plugins (messages, tasks, script functions, saves) | Mods that need F4SE, but no plugin of their own, work |
| **M11.2** | The host for plugins, in a crate of its own, as below | A plugin that only adds script functions works unchanged |
| **M11.3** | Functions, objects and hooks in the order of the survey | Each well-known plugin works, has a replacement, or is listed with the reason |
| **M11.4** | An interface for new plugins in Rust, which names things and not addresses | |

**How the host works**

- **The original as data.** The owner's `Fallout4.exe` is mapped to its usual address, but its code cannot run. Plugins find the strings, constants and type tables that they look for, and the program still never runs the original.
- **Calls.** A call into the original's code faults, and the host looks the address up: a small adapter calls the Rust function. If there is none, the message names the plugin and the function, and that plugin is turned off.
- **Objects.** A plugin sees a copy of an object in the original's layout, at an address that belongs to the object's key for good. The copy is filled when it is first touched, and what the plugin changed is taken over when its call ends.
  Only the classes and fields on the survey's list need this.
- **Hooks.** What a plugin writes into the original's code is compared after it has loaded. A jump at the start of a function replaces that function. A changed call inside a function is a hook on that call, and a changed entry of a vtable one on that
  method: where the survey finds such hooks, the Rust code gets a named point that the host can attach to.
- **Windows functions** that plugins import come from the system on Windows. On Linux, stand-ins take their place, as in the oracle, or Wine's libraries if there are too many.

**What will not work this way:** instructions changed in the middle of a function, which have to be looked at one by one; whatever reaches into Direct3D 11, as the program draws with `wgpu`; and plugins for other versions of the game than 1.10.163.
Many plugins only repair or speed up the original engine. These are recognized and reported as not needed, and what they repair is a list of things to get right here.

**What this asks of the code until then**, and no more than this:

- `ported` rows name the function that really took over, and not just its module.
- The table of native script functions, the events that scripts can receive and the functions that menus can call take entries from outside the crate that defines them.

### M6 in steps

Reachable code: 22,121 functions, 6.7 MB of machine code. That is too much to port by folder, so each step starts from what the owner's files use.

| Step | Build | Proof | Go on when |
|---|---|---|---|
| **M6.0** | Havok in `f4-oracle` (worlds, shapes and rays are done, section 5), then an `.hkx` file, one sampled animation and one behaviour graph | C1 | Each of the three works, or `DECISIONS.md` says which needs C2 |
| **M6.1** | Reader for `.hkx` and for Havok data in meshes. A list of every Havok class in the owner's files, with counts | B: no unread bytes | The list is there. Classes that are not on it and that the game does not make itself are out of scope |
| **M6.2** | Skeletons and compressed animations | C1: the same pose for each bone, for every animation | A character plays an animation in `f4 view` |
| **M6.3** | Shapes and queries: rays, sweeps, closest points | C1: the same hits for random queries against the owner's shapes | |
| **M6.4** | Bodies, constraints and solver: a port or `rapier3d`, as decided after M6.1 | A port: C1, single steps from the same state. `rapier3d`: things come to rest where they do in the game, within a stated distance, and nothing sinks in | Objects fall and rest in a cell |
| **M6.5** | Behaviour graphs, only the nodes on the list | C1 if M6.0 got one to run, otherwise C2: the same states and events for the same input | A character walks |
| **M6.6** | Character controller and ragdolls | Movement is "feel": C1 or C2, then D. Ragdolls: D, believable is enough | M6 is finished |
| **M6.7** | Cloth. Nothing waits for it, so it may move to M10 | C1 or D | |

Until M6.4, `rapier3d` behind the `Physics` trait may stand in, so that M7 can begin. If it stays, the functions that it replaces are `crate` in the ledger and `CHANGES.md` gets a row; they are never `ported`.

### M8 in steps

| Step | Build | Proof | Go on when |
|---|---|---|---|
| **M8.0** | Scaleform in `f4-oracle`: the trial of section 5 as ignored tests, then read variables and the tree of shown objects, call functions, send input | C1, for every `.swf` that the game opens | Both players can be asked the same questions |
| **M8.1** | The Ruffle experiment, three sessions at most: the same movies, frames and input in both. Besides the game's own menus also menus of mods: some that replace one, and some that add their own to the HUD | C1: the same calls to the game, and the same variables where the game reads them. Order and timing within a frame may differ | The owner has chosen Ruffle or a port, from a list of menus that work and that do not |
| **M8.2** | Ruffle with Scaleform's extensions, or a player of our own with only the ActionScript classes that the menus use | As M8.1. Pictures: D, as the game's own drawing needs a device | Main menu |
| **M8.3** | The game's side of the menus (`game/interface`), one menu at a time. Menus that show actors, items or quests come after what they show (M7, M9) | Calls and values as in the game, then D | HUD and Pip-Boy |
| **M8.4** | Sound: decoders, then mixer, then the rules for what plays when | Decoders: B, and a second decoder. Rules and volumes: C1. The mix itself: D, by ear | Sound in a cell |

M8.0 and M8.1 need nothing from M5 to M7. Do them early: the answer decides whether 18,532 functions have to be ported.
The owner's game files are needed from M2 on. Ask for the path once, early.

---

## 8. Working on a slice

A slice is one original file or one tight group of classes, small enough to finish and prove in one session. If it is not, split it and write the parts into `PROGRESS.md`.

1. **Collect.** All variants of the file (trap 9), sorted by original line. Run `xtask where` on each function and `xtask class` on each class.
2. **Sort out.** Set aside copies, templates, destructors and start-up code. Across the project, about half remains.
3. **Understand.** Write, for yourself, what the group does in game terms. Check callers for the meaning of arguments. This comes before any Rust.
4. **Look for a crate** or something already in `f4-core`.
5. **Design the types and public functions first**, from that description and not from the C++ signatures.
6. **Write the oracle test**, then the code, until it passes. Break it once on purpose.
7. **Read it again without the C++ open.** Could someone who has never seen the decompilation follow it? If not, fix names and structure now.
8. **Record.** Ledger rows with their proof, `PROGRESS.md`, and `DECISIONS.md` for anything a later session needs to know. Commit.

**If several agents work at once**, the brief names the slice and the paths that it owns, and the agent edits nothing else. It does not touch `PROGRESS.md`, `DECISIONS.md`, `CHANGES.md` or this file, but writes what
belongs there into `notes/<slice>.md`, with the `mark` commands it ran. The main agent moves that into the four files and deletes the note.

### Done means

- [ ] Every function of the slice has a ledger row that is not `todo`, and each `ported` one names its test.
- [ ] A test compares it with an oracle, and was seen to fail when the code was broken. If no oracle was possible, `PROGRESS.md` and the ledger say so.
- [ ] `cargo fmt --check`, clippy, tests in debug and release, `xtask tidy` and `xtask ledger` pass.
- [ ] Public items are documented; there is no unexplained number, flag or `unsafe`.
- [ ] What behaves differently from the original on purpose has a row in `CHANGES.md`.
- [ ] `PROGRESS.md` names the next slice and lists what was not tested.
- [ ] The pull request says what was run and what was not tested, and CI is green.

With several agents at once, `notes/<slice>.md` takes the place of `PROGRESS.md` and `CHANGES.md` in this list.

### When stuck

- **Meaning unclear:** port exactly what it computes, name it plainly, add it to "Open questions" in `PROGRESS.md`, move on.
- **C++ seems wrong:** check traps 1, 3 and 4 first. The compiled original is the authority, not the decompiled text.
- **Rust fights the design:** the ownership is wrong. Redesign with IDs or a split struct instead of adding `RefCell` or `unsafe`.
- **Needs data from the executable:** ask the owner to run the extraction into `private/`; do not guess values.

---

## 9. What was checked for this handoff, and what was not

**Checked, on Linux:** the source, the skill and the linking tools read at the commits above (the tools were not run); all counts taken from the source and `build/units`; the pinned nightly installs; the crates marked "builds" pass
`cargo check` for Windows; the section 5 test passes in debug and release and catches a planted error.

**Not checked then:** anything that needs the game, its files or its executable; linking or running a Windows program; hooking the real game; Ruffle with the game's menus; whether crates
behave like the code they replace; speed. Since then the executable and the files are in use as oracles; section 5 says what was tried for M6 and M8. Hooking and Ruffle are still untried.

**The owner has answered** what was to be asked early: the files are there, Havok is ported, Bethesda.net is dropped, and the repository is public. The decompilation's CC0 licence
covers its contributors' work only, not the game or the bundled commercial libraries.
