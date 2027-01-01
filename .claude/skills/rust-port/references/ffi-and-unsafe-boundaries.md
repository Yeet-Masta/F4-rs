# Calling the Original, and Unsafe Code

Use this reference for `f4-oracle`, the only crate that calls C++ or the game, and for `unsafe` in the few other crates that may have it. Nothing here belongs in the program that ships.

## Which Seam

| What is called | How |
|---|---|
| The game's executable (oracle C) | `f4_oracle::game`: `Game::function` with the address and an `unsafe extern "win64" fn` type |
| A record, as the game reads it | `Game::load_form` in `crates/f4-oracle/src/records.rs` |
| The game's Havok: shapes, worlds, rays, single steps | `Game::havok` in `crates/f4-oracle/src/havok.rs`. One thread, and lengths in meters |
| One C++ file built with Clang 21 (oracle A) | `cargo xtask oracle`, then `unsafe extern "C"` with `#[link_name]` |

`cxx`, `autocxx` and `bindgen` do not fit: the C++ has no real declarations, only partial stand-ins per function. C2Rust translates C, and line by line, which this project does not want.

## Before a Call

1. Look the address up with `cargo xtask where`. Declarations in the C++ leave out arguments and results; `registers.json` has the real ones.
2. Write the type of the function from that, not from the C++ text. A wrong argument is undefined behavior that often looks like a wrong result.
3. Let the game construct its own objects. Memory filled by hand proves little.
4. Use `#[repr(C)]` for structs that cross the seam, with a test or `const` assertion for their size and offsets.
5. Never pass `Vec`, `String` or `Box`. Pass pointers and lengths.

## Symbols and Blocks

- Rust's default mangling scheme is unstable and changes between compiler versions.
- For hand-written FFI, use `extern "C"` plus `#[unsafe(no_mangle)]` to produce C-compatible symbols.
- The 2024 edition requires the `#[unsafe(no_mangle)]` form; bare `#[no_mangle]` is a compile error. Editions 2015-2021 accept both (Rust 1.82+).
- The 2024 edition also requires import blocks to be written `unsafe extern "C" { ... }`.
- Marking the function itself `unsafe` is a separate decision: do it when callers must uphold preconditions, such as pointer validity.

## Panics and Exceptions

1. Since Rust 1.81 a panic that leaves an `extern "C"` function aborts the process. A Rust function that the game calls back, such as a stand-in for an import, ends the whole test run if it panics. Let it print what went wrong first.
2. Never let a C++ exception unwind into Rust. `catch_unwind` does not turn it into an error.

## Contain `unsafe`

1. Keep raw pointers and calls in small modules with a safe interface.
2. Put a `// SAFETY:` comment with concrete invariants above every `unsafe` block. `undocumented_unsafe_blocks` warns about a missing one, and CI turns that into an error.
3. A module with `unsafe` outside `f4-platform`, `f4-render`, `f4-audio` and `f4-oracle` needs an entry in `DECISIONS.md`.
4. Miri cannot run C++ or the game. Keep `unsafe` logic testable without them, and run Miri on that.

## Review Checklist

1. Is every `unsafe` block justified and small?
2. Are aliasing, lifetime and thread assumptions written down?
3. Were arguments and results checked against `registers.json`?
4. Are shared types `#[repr(C)]`, with their size checked?
5. Was the test seen to fail when the Rust was broken on purpose?
