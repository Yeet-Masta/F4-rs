# Sources

Last updated: 2027-01-01

## Rust language and ecosystem

- The Rust Programming Language (book): [doc.rust-lang.org/book](https://doc.rust-lang.org/book/)
- Rust API Guidelines: [rust-lang.github.io/api-guidelines](https://rust-lang.github.io/api-guidelines/)
- Rustonomicon (unsafe Rust): [doc.rust-lang.org/nomicon](https://doc.rust-lang.org/nomicon/)
- Rust reference: [doc.rust-lang.org/reference](https://doc.rust-lang.org/reference/)
- Rust Atomics and Locks (Mara Bos, O'Reilly 2023): [marabos.nl/atomics](https://marabos.nl/atomics/)
- Rust Performance Book: [nnethercote.github.io/perf-book](https://nnethercote.github.io/perf-book/)
- Pragmatic Rust Guidelines (Microsoft): [microsoft.github.io/rust-guidelines](https://microsoft.github.io/rust-guidelines/)
- Large Rust Workspaces (matklad): [matklad.github.io](https://matklad.github.io/2021/08/22/large-rust-workspaces.html)
- Precision and NaN of `f32`: [doc.rust-lang.org/nightly/std/primitive.f32.html](https://doc.rust-lang.org/nightly/std/primitive.f32.html)
- `cvttss2si` and `maxss`: [felixcloutier.com/x86](https://www.felixcloutier.com/x86/)
- Effective Rust: [lurklurk.org/effective-rust](https://lurklurk.org/effective-rust/)

## Nightly toolchain

- The Unstable Book (feature gates and `-Z` flags): [doc.rust-lang.org/nightly/unstable-book](https://doc.rust-lang.org/nightly/unstable-book/)
- rustc sanitizer documentation: [unstable-book/sanitizer](https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/sanitizer.html)
- rustup toolchain files: [rust-lang.github.io/rustup/overrides](https://rust-lang.github.io/rustup/overrides.html)
- Sanitizer stabilization goal: [goals.rust-lang.org](https://goals.rust-lang.org/2026/stabilization-of-sanitizer-support.html)

## Quality, verification, and testing

- cargo-fuzz (coverage-guided fuzzing): [rust-fuzz.github.io/book/cargo-fuzz.html](https://rust-fuzz.github.io/book/cargo-fuzz.html)
- proptest (property-based testing): [github.com/proptest-rs/proptest](https://github.com/proptest-rs/proptest)
- Miri (detect UB in unsafe code via interpretation): [github.com/rust-lang/miri](https://github.com/rust-lang/miri)
- cargo-careful (extra UB checks): [github.com/RalfJung/cargo-careful](https://github.com/RalfJung/cargo-careful)

## Supply chain and dependency management

- cargo-deny (license + dependency checking): [github.com/EmbarkStudios/cargo-deny](https://github.com/EmbarkStudios/cargo-deny)

## Where this skill comes from

- Porting references: [cpp-to-rust-skill](https://github.com/Yeet-Masta/cpp-to-rust-skill), branch `nightly`, commit `0ee21e15`, cut down to what fits this project
- Rules: [rust-skills](https://github.com/leonardomso/rust-skills) 1.7.0, commit `0e94a9e`, updated for the pinned nightly
- Style, recipes and the map of C++: read from this repository's code, `HANDOFF.md`, `DECISIONS.md` and `reference/f4_decomp`
- Numbers on casts and floats: measured with the pinned nightly
- Changes in Rust and Cargo: `RELEASES.md`, Cargo's changelog and the standard library's source at the pinned nightly
