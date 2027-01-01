# Nightly Toolchain Guide

- [Pin a dated nightly](#pin-a-dated-nightly)
- [New since Rust 1.100](#new-since-rust-1100)
- [Feature gate policy](#feature-gate-policy)
- [Sanitizers across C++ and Rust](#sanitizers-across-c-and-rust)
- [Miri](#miri)
- [Catch layout assumptions](#catch-layout-assumptions)
- [Fuzzing](#fuzzing)
- [Checklist](#checklist)

Use this reference for feature gates, sanitizers, Miri and moving the pin. Nightly is the project's compiler.

Commands were last checked on `x86_64-unknown-linux-gnu` with `nightly-2026-12-30` (rustc 1.103.0-nightly) and clang 18. Unstable flags and features change without notice, so recheck them when the pin moves.

## Pin a Dated Nightly

Never depend on the floating `nightly` channel. Commit this `rust-toolchain.toml`:

```toml
[toolchain]
channel = "nightly-2026-12-30"
profile = "minimal"
components = ["clippy", "rustfmt", "miri", "rust-src"]
```

1. `rust-src` is required by `-Zbuild-std`; `miri` is missing from some nightlies, so confirm the date you choose has it.
2. Move the pin in its own PR, on a schedule, with all tests, also those that need the game.
3. Run the ignored tests against the game after each move: results of `powf`, `sin` and the like may change between versions.
4. Move the pin of the skill's checks too. `checks/README.md` has the steps.

## New Since Rust 1.100

Checked on the pinned nightly. Versions are those in which a feature is stable, so none of these needs a gate.

| Since | New | Use it for |
|---|---|---|
| 1.101 | `Result::into_ok`, `into_err` | Results that cannot fail |
| 1.101 | `Vec::try_remove`, `<[T]>::split_once`, `rsplit_once` | Parsers, and removal without a panic |
| 1.101 | `NonZero` conversions for references, slices and arrays | Checking a whole slice once |
| 1.101 | `try_cast_aligned`, `cast_slice` on pointers | Oracle code |
| 1.101 | `funnel_shl`, `funnel_shr` on unsigned integers | Bit readers, double-width shifts |
| 1.101 | `DebugStruct::field_with` and its relatives | `Debug` without a helper type |
| 1.101 | `#[optimize(size)]`, `speed`, `none` | One function's optimization goal |
| 1.101 | `#[inline(always)]` with `#[target_feature]` | SIMD kernels |
| 1.102 | `u32::from_ascii_bytes`, `from_ascii_bytes_radix` and the same for other integers | Numbers in byte strings |
| 1.102 | `std::mem::Alignment` | Alignments that are always valid |
| 1.103 | `OnceCell::get_mut_or_init`, also on `OnceLock` | Lazy values behind `&mut` |

What changed under existing code:

- `let _ = DropGuard::new(..)` is an error (`let_underscore_drop_guard`, 1.101), and so is a `repr(C)` enum with values larger than an `int` (`repr_c_enums_larger_than_int`).
- `#[cfg]` on an expression is rejected if removing the expression would leave invalid syntax (1.101).
- `cargo build` makes only line tables. `cargo build --debug` makes full debug info.
- Cargo no longer puts `.rlib` files in `target/<profile>/` (1.102), and `cargo run` no longer leaks `OUT_DIR` (1.101).

## Feature Gate Policy

1. Prefer the stable equivalent whenever it is good enough.
2. Allow a `#![feature(...)]` only with a reason, its tracking issue and what would replace it, written in `DECISIONS.md`. None is in use.
3. Keep gates in as few crates as possible, and out of public API signatures.
4. Do not use features marked incomplete in production code.
5. Do not set `RUSTC_BOOTSTRAP=1` to unlock features on a stable compiler.

| Feature | C++ construct it helps port | Stable fallback |
|---|---|---|
| `min_specialization` | Template specialization with a generic default | Separate trait impls, newtypes, or enum dispatch |
| `portable_simd` | Vector intrinsics and SIMD wrapper libraries | `std::arch` intrinsics, or the `wide` crate |
| `default_field_values` | Default member initializers | A hand-written `Default` |
| `likely_unlikely` | `__builtin_expect`, `[[likely]]` | `std::hint::cold_path()` |
| `iter_collect_into` | Filling a container that is reused | `clear()` and `extend()` |

All of these are still unstable on the pinned nightly. Custom allocators (`Allocator`, `Vec::new_in`, `Box::new_in`) are stable since Rust 1.100 and need no gate.

`portable_simd` is the likeliest to be needed, after plain code and `glam`. Avoid full `specialization`: it is known to be unsound. `min_specialization` is the restricted subset, and it is still unstable.

```rust
#![feature(min_specialization)]

trait Serialize {
    fn kind(&self) -> &'static str;
}
impl<T> Serialize for T {
    default fn kind(&self) -> &'static str { "generic" }
}
impl Serialize for String {
    fn kind(&self) -> &'static str { "string" }
}
```

## Sanitizers Across C++ and Rust

Not set up in this repository, where only tests link C++. Use these recipes if an oracle test crashes without a reason.

Instrument both languages, and always pass `--target` so the flags do not apply to build scripts and proc macros. The C++ flags below are for a `build.rs` that uses the `cc` crate. Here `cargo xtask oracle` compiles the C++, so its command needs the same `-fsanitize` flag.

`RUSTDOCFLAGS` must repeat the flags: `cargo test` also builds doctests, which ignore `RUSTFLAGS` and otherwise fail to link or load.

AddressSanitizer (memory errors):

```bash
CC=clang CXX=clang++ CFLAGS="-fsanitize=address" CXXFLAGS="-fsanitize=address" \
RUSTFLAGS="-Zsanitizer=address" RUSTDOCFLAGS="-Zsanitizer=address" \
cargo test --target x86_64-unknown-linux-gnu
```

ThreadSanitizer (data races), which needs an instrumented standard library:

```bash
CC=clang CXX=clang++ CFLAGS="-fsanitize=thread" CXXFLAGS="-fsanitize=thread" \
RUSTFLAGS="-Zsanitizer=thread" RUSTDOCFLAGS="-Zsanitizer=thread" \
cargo test -Zbuild-std --target x86_64-unknown-linux-gnu
```

MemorySanitizer (uninitialized reads), which also needs one:

```bash
CC=clang CXX=clang++ \
CFLAGS="-fsanitize=memory -fsanitize-memory-track-origins" \
CXXFLAGS="-fsanitize=memory -fsanitize-memory-track-origins" \
RUSTFLAGS="-Zsanitizer=memory -Zsanitizer-memory-track-origins" RUSTDOCFLAGS="-Zsanitizer=memory -Zsanitizer-memory-track-origins" \
cargo test -Zbuild-std --target x86_64-unknown-linux-gnu
```

1. Run each sanitizer in its own CI job. They cannot be combined in one binary.
2. MemorySanitizer reports false positives for memory written by uninstrumented code. That includes prebuilt C/C++ libraries and the C++ standard library, so a C++ side that uses `libstdc++` needs an instrumented `libc++`.
3. Use clang rather than GCC: MemorySanitizer is clang-only, and clang's runtimes match the ones Rust uses.
4. Give each sanitizer its own `CARGO_TARGET_DIR` to avoid full rebuilds when switching.

## Miri

```bash
cargo miri test
```

1. By default, Miri stops at the first call into C or C++. Mark those tests `#[cfg_attr(miri, ignore)]`.
2. `-Zmiri-native-lib` can call simple functions in a shared library with a C ABI:

```bash
MIRIFLAGS="-Zmiri-native-lib=$PWD/libshim.so" cargo miri test
```

This is experimental, supports limited argument and return types, and does not check the native code for undefined behavior. Never count it as a substitute for sanitizers.

## Catch Layout Assumptions

`-Zrandomize-layout` shuffles field order in types without a fixed layout. Tests that then fail usually point to a missing `#[repr(C)]`:

```bash
RUSTFLAGS="-Zrandomize-layout -Zlayout-seed=7" RUSTDOCFLAGS="-Zrandomize-layout -Zlayout-seed=7" \
cargo test --target x86_64-unknown-linux-gnu
```

Run it with several seeds.

## Fuzzing

`cargo-fuzz` needs nightly, so the pinned toolchain runs it directly:

```bash
cargo fuzz run parser_diff
```

It enables AddressSanitizer for Rust by default. Build the C++ side with `-fsanitize=address` too, or errors inside C++ will be missed.

## Checklist

1. Is the nightly pinned to a date in `rust-toolchain.toml`, and do the skill's checks use the same date?
2. Is every feature gate in `DECISIONS.md` with its reason and tracking issue?
3. If sanitizers were used, did they instrument both languages?
4. Do tests pass under `-Zrandomize-layout`?
5. Were the tests against the game run after the last pin move?
