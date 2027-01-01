# Sources

Last updated: 2026-12-30

## Rust language and ecosystem

- The Rust Programming Language (book): [doc.rust-lang.org/book](https://doc.rust-lang.org/book/)
- Rust API Guidelines: [rust-lang.github.io/api-guidelines](https://rust-lang.github.io/api-guidelines/)
- Rustonomicon (unsafe Rust): [doc.rust-lang.org/nomicon](https://doc.rust-lang.org/nomicon/)
- Rust reference: [doc.rust-lang.org/reference](https://doc.rust-lang.org/reference/)
- Rust Atomics and Locks (Mara Bos, O'Reilly 2023): [marabos.nl/atomics](https://marabos.nl/atomics/)
- Rust Performance Book: [nnethercote.github.io/perf-book](https://nnethercote.github.io/perf-book/)
- Effective Rust: [lurklurk.org/effective-rust](https://lurklurk.org/effective-rust/)

## Nightly toolchain

- The Unstable Book (feature gates and `-Z` flags): [doc.rust-lang.org/nightly/unstable-book](https://doc.rust-lang.org/nightly/unstable-book/)
- rustc sanitizer documentation: [unstable-book/sanitizer](https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/sanitizer.html)
- rustup toolchain files: [rust-lang.github.io/rustup/overrides](https://rust-lang.github.io/rustup/overrides.html)
- Sanitizer stabilization goal: [goals.rust-lang.org](https://goals.rust-lang.org/2026/stabilization-of-sanitizer-support.html)

## Quality, verification, and testing

- cargo-fuzz (coverage-guided fuzzing): [rust-fuzz.github.io/book/cargo-fuzz.html](https://rust-fuzz.github.io/book/cargo-fuzz.html)
- Criterion (statistical benchmarks): [bheisler.github.io/criterion.rs/book](https://bheisler.github.io/criterion.rs/book/)
- proptest (property-based testing): [github.com/proptest-rs/proptest](https://github.com/proptest-rs/proptest)
- Bolero (unified fuzz + property test + verification): [github.com/camshaft/bolero](https://github.com/camshaft/bolero)
- Miri (detect UB in unsafe code via interpretation): [github.com/rust-lang/miri](https://github.com/rust-lang/miri)
- Kani (AWS, formal verification / model checking): [github.com/model-checking/kani](https://github.com/model-checking/kani)
- Rudra (fast static analysis for memory safety bugs): [github.com/sslab-gatech/Rudra](https://github.com/sslab-gatech/Rudra)
- cargo-careful (extra UB checks): [github.com/RalfJung/cargo-careful](https://github.com/RalfJung/cargo-careful)

## Supply chain and dependency management

- cargo-audit (vulnerability scanning): [github.com/rustsec/rustsec](https://github.com/rustsec/rustsec)
- cargo-deny (license + dependency checking): [github.com/EmbarkStudios/cargo-deny](https://github.com/EmbarkStudios/cargo-deny)

## Concurrency crates

- Rayon (data-parallel, work-stealing): [github.com/rayon-rs/rayon](https://github.com/rayon-rs/rayon)
- Crossbeam (scoped threads, channels, epoch GC): [github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam)

## Real-world migration case studies

- Google Android Rust adoption: [security.googleblog.com (Nov 2025)](https://security.googleblog.com/2025/11/rust-in-android-move-fast-fix-things.html)
- Chromium Rust/C++ interop: [chromium.org/memory-safety](https://www.chromium.org/Home/chromium-security/memory-safety/rust-and-c-interoperability/)
- Cloudflare Pingora: [github.com/cloudflare/pingora](https://github.com/cloudflare/pingora), performance figures: [blog.cloudflare.com](https://blog.cloudflare.com/how-we-built-pingora-the-proxy-that-connects-cloudflare-to-the-internet/)
- Meta C to Rust on mobile: [engineering.fb.com (Jul 2025)](https://engineering.fb.com/2025/07/01/developer-tools/an-inside-look-at-metas-transition-from-c-to-rust-on-mobile/)
- ClickHouse Rust integration: [clickhouse.com/blog/rust](https://clickhouse.com/blog/rust)
- Mozilla Stylo (integrating Rust in Firefox): [manishearth.github.io](https://manishearth.github.io/blog/2021/02/22/integrating-rust-and-c-plus-plus-in-firefox/)

## Where this skill comes from

- Porting references: [cpp-to-rust-skill](https://github.com/Yeet-Masta/cpp-to-rust-skill), branch `nightly`, commit `0ee21e15`, cut down to what fits this project
- Rules: [rust-skills](https://github.com/leonardomso/rust-skills) 1.7.0, commit `0e94a9e`, updated for the pinned nightly
- Changes in Rust and Cargo: `RELEASES.md`, Cargo's changelog and the standard library's source at the pinned nightly
