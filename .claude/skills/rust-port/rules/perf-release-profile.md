# perf-release-profile

> Leave the release profile as Cargo has it until a measurement says otherwise

## Why It Matters

Link-time optimization, a single codegen unit and `target-cpu=native` are common advice. Here they were measured or do not fit: one picture of Sanctuary took 6.5 to 7.9 seconds with and without LTO, while building went from 20 seconds to 31 (`thin`) and 54 (`fat`). `DECISIONS.md` has the entry.

- **Do not set `target-cpu=native`**: the program has to run on other machines.
- **Dependencies are already optimized in debug builds** (`[profile.dev.package."*"]`), because unpacking archives is slow otherwise. Do not remove it.

## Good

Measure in a profile of your own, and change `Cargo.toml` only with numbers in the commit and an entry in `DECISIONS.md`:

```bash
CARGO_PROFILE_RELEASE_LTO=thin cargo build --release -p f4
```

For a profiler, full debug info without other changes:

```bash
CARGO_PROFILE_RELEASE_DEBUG=true cargo build --release -p f4
```

On the pinned nightly, `cargo build` makes only line tables. `cargo build --debug` makes full debug info.

## See Also

- [perf-profile-first](perf-profile-first.md) - measure before you change anything
- [opt-inline-small](opt-inline-small.md) - inlining across crates without LTO
