---
name: rust-port
description: >
  Port the Fallout 4 C++ decompilation in this repository to Rust, and write,
  review or refactor its Rust. Use for any slice from PROGRESS.md, when editing
  .rs files or Cargo.toml, adding a formula, record type, file format or script
  function, writing oracle tests against the game, designing types and public
  functions, fixing borrow-checker, lifetime or Send errors, chasing a result
  that differs from the original, moving the nightly pin, or tuning performance.
---

# Rust Port

How Rust is written in this repository, and how this project's C++ becomes Rust. Current for nightly-2026-12-30 (Rust 1.103, 2024 edition).

Two things count equally: the program does what the game does, and the code reads as if a person had designed it.

## What wins

1. The owner's words, then the brief of your task, then `DECISIONS.md`, then `HANDOFF.md`, then this skill.
2. In this skill, this file wins over the references, and the references over the rules. In a rule, "In This Repository" wins over the rest of it.
3. Where the code already does something in one way in many places, do it that way.

General porting and Rust advice does not all fit here:

| Usual advice | In this repository |
|---|---|
| Port only the minimum, keep the C++ for the rest | Everything becomes Rust, in small vertical slices. No C++ is compiled into or linked with what ships |
| Bridge with `cxx`, `bindgen` or a mixed CMake/Bazel build | None of them. Only `f4-oracle` calls C++ or the game, and only in tests |
| Match the original exactly | By level: locked, feel or free (`HANDOFF.md`, section 3). Port first, then fix in a commit of its own, with a row in `CHANGES.md` |
| Compare floats with a tolerance | Bit for bit first. A tolerance needs its reason beside it |
| `unsafe` behind safe wrappers in any crate | `#![forbid(unsafe_code)]`, except in `f4-platform`, `f4-render`, `f4-audio`, `f4-oracle` and small modules listed in `DECISIONS.md`. Today only `f4-oracle` has any |
| `#[repr(C)]` copies of the original's types | Only in `f4-oracle` |
| `Rc<RefCell<T>>`, `Arc<Mutex<T>>`, `Any`, `static mut` when they are convenient | Not as a shortcut. Use typed IDs, `slotmap` keys, arenas, enums, or fields of `Game` |
| Match the original's allocator | The global allocator. `bumpalo` for scratch memory of a frame, once something needs it |
| Async with Tokio | No async runtime. Frame stages with scoped `rayon` tasks, and results that do not depend on threads |
| Stable Rust, an MSRV, `#[non_exhaustive]`, sealed traits, metadata to publish | Nightly is the compiler and nothing is published. Each `#![feature]` needs a reason and a tracking issue in `DECISIONS.md`. None is in use |
| LTO, one codegen unit, `target-cpu=native` | The release profile stays as it is until a measurement says otherwise |
| Reach for a small crate (`smallvec`, `tracing`, `indexmap`) | Check `[workspace.dependencies]` first. A new one needs a reason, a licence that `deny.toml` allows, and no C or C++ in what ships |
| Comments that say where code came from | In the ledger, never in shipped code |

## Where code goes

| Crate | Holds | Knows |
|---|---|---|
| `f4-core` | Names, maths, random numbers, settings, formulas on plain numbers | Nothing of the game's state |
| `f4-formats` | Readers for files. They know nothing of the running game | `f4-core` |
| `f4-forms` | Types of records, load order, the store of all forms | The two above |
| `f4-save`, `f4-script`, `f4-physics` | Boundaries, and the engines behind them | Forms at most |
| `f4-world` | What is in the world now, by key | `f4-save`, forms |
| `f4-gameplay` | `Engine`, rules of the game, functions for scripts | World, physics, scripts |
| `f4-animation`, `f4-navigation`, `f4-audio` | Skeletons and behavior graphs; ways on navigation meshes; sound. Each begins with its first slice | What that slice needs, from below |
| `f4-ui` | Menus | World |
| `f4-flash` | Runs Flash movies in our Ruffle, for the menus | `f4-ui`. Beside `f4-render` |
| `f4-game` | The frame and its stages | All of these |
| `f4-render`, `f4-scene` | Drawing; what is drawn. The scene is above the renderer | Formats; forms |
| `f4-platform`, `f4` | Finding files; the program | |
| `f4-oracle` | Tests against the game and the C++ | Everything. Nothing depends on it |

Dependencies point downwards only. If you need something from above, take a parameter, give back a list, or define a trait. Reasons: the end of `DECISIONS.md`.

## Port a slice

`HANDOFF.md` section 8 has the steps and "Done means"; they are not repeated here. Copy this list, and tick it off:

- [ ] **Look up** each function: `cargo xtask where <address or name>`. It shows arguments that the C++ leaves out, and the file. Each class: `cargo xtask class <name>`
- [ ] **Cross out** reference counts, memory contexts, locks and inlined containers ([cpp-patterns.md](references/cpp-patterns.md))
- [ ] **Describe** in two or three sentences what is left, in words of the game. If you cannot, read the callers
- [ ] **Decide the level**: locked, feel or free
- [ ] **Look for what exists**: a module of the same kind, a type in `f4-core`, a recipe ([recipes.md](references/recipes.md))
- [ ] **Design** types and function signatures from the description
- [ ] **Test first** against the strongest oracle, then write the code ([perf-and-parity.md](references/perf-and-parity.md) if results differ)
- [ ] **Plant an error** and see the test fail. Take it out again
- [ ] **Read it without the C++**, against [house-style.md](references/house-style.md)
- [ ] **Check the diff** against the rules, by the table below
- [ ] **Record** it: `cargo xtask mark`, and the notes that `HANDOFF.md` section 8 asks for

In a fresh clone, first run `git submodule update --init --depth 1` for the C++ (800 MB). If `xtask class` stops with "Clang does not find", run it again: it makes the missing headers on the way.

## Read when you need it

| For | Read |
|---|---|
| A formula, record, file format, script function, or a fix of an original's bug | [recipes.md](references/recipes.md) |
| Names, comments, types and layout of a file | [house-style.md](references/house-style.md) |
| What a C++ construct or engine type becomes | [cpp-patterns.md](references/cpp-patterns.md) |
| A result that differs, casts, NaN, overflow, order | [perf-and-parity.md](references/perf-and-parity.md) |
| Calls into the game or C++, and any `unsafe` | [ffi-and-unsafe-boundaries.md](references/ffi-and-unsafe-boundaries.md) |
| Threads, locks, job lists | [concurrency-porting.md](references/concurrency-porting.md) |
| Something that is measured to be slow | [performance-traps.md](references/performance-traps.md) |
| A feature gate, Miri, a sanitizer, or a new pin | [nightly-toolchain.md](references/nightly-toolchain.md) |
| Where this comes from | [sources.md](references/sources.md) |

## The ten that matter most

These are what reviews of ported code find. Each has a rule or reference with more.

1. **Nothing of the C++ shape is left**: no flags that mean success, no output parameters, no function with ten ideas.
2. **Names say what it is in the game.** Somebody who never saw the decompilation can follow it.
3. **The expected value comes from elsewhere** than the code: the game, a file, or arithmetic by hand (`test-no-tautological`).
4. **Floats become whole numbers as on x86**, not as `as` does, wherever data can be out of range (`num-cast-try-from`).
5. **Counts, sizes and offsets from files are not trusted** (`mem-with-capacity`, `num-overflow-explicit`).
6. **The order of a `HashMap` reaches nothing** that one can see (`coll-map-choice`).
7. **Links are `Link<T>`, `ReferenceKey` or an index**, never `Rc` or a bare `u32` (`type-newtype-ids`).
8. **Enums of ours are matched without `_`** if a new variant needs a decision (`pat-exhaustive-enum`).
9. **No `unwrap`, `expect` or `panic!` in crates that ship** (`err-no-unwrap-prod`), and no `#[allow]` (`lint-expect-over-allow`).
10. **What is not known is said**, in the code, the ledger and the pull request. No purpose is made up.

## Use the rules

There are 213 rules across 25 categories in `rules/`, each with examples. [rule-index.md](references/rule-index.md) has a line for each.

1. Find the task below. It names the categories to scan. A task that spans several rows uses all of them.
2. Read the lines of those categories, for example with `grep -E '`(own|err)-' references/rule-index.md`.
3. Open the file of every rule that bears on the code in front of you. Apply it, or skip it for a stated reason.
4. In a review, report each finding with its rule id and the fix. CRITICAL goes before HIGH, MEDIUM and LOW.

| Task | Categories |
|------|-----------|
| New function | `own-`, `err-`, `name-`, `pat-` |
| New struct or public API | `api-`, `type-`, `trait-`, `conv-`, `doc-` |
| Formula, or anything with numbers | `num-`, `type-`, `test-` |
| Reader of files or records | `err-`, `num-`, `mem-`, `conv-`, `api-` |
| Oracle test | `test-`, `unsafe-`, `num-` |
| Borrow-checker or lifetime errors | `own-`, `closure-` |
| Threads, locks, atomics | `conc-`, `own-` |
| Unsafe code or FFI | `unsafe-`, `type-`, `test-` |
| JSON (serde) | `serde-`, `type-` |
| Macros, constants at compile time | `macro-`, `const-` |
| Closures, callbacks, functions for scripts and menus | `closure-`, `trait-` |
| Collections | `coll-`, `mem-`, `perf-` |
| Logging | `obs-`, `err-` |
| Memory use or speed, after measuring | `perf-`, `opt-`, `mem-` |
| `Cargo.toml`, workspace, CI | `proj-`, `lint-`, `perf-release-profile` |
| Code review | every category the code touches, then `anti-` |

## Before the pull request

What CI runs, in its order:

```bash
cargo fmt --all --check
cargo xtask tidy
cargo xtask ledger
cargo xtask oracle
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
```

CI cannot run tests that need the game. Run those that your change touches, if `private/` has the files:

```bash
cargo test --workspace --test <name> -- --include-ignored
```

With `-p f4-oracle` in its place, Cargo builds the shared crates a second time.

If it has not, say in the pull request which tests did not run. Never commit anything from `private/`, and no binary file.

## Keep it current

- If a review finds the same thing twice, or a decision changes how code is written, change the recipe, the style or the rule's "In This Repository" in the same pull request.
- The rules come from [rust-skills](https://github.com/leonardomso/rust-skills) 1.7.0 (commit `0e94a9e`, MIT, see `LICENSE-rust-skills`), updated for the pinned nightly and cut down to what fits. `DECISIONS.md` says what was left out.
- `references/rule-index.md` is generated: edit the `>` line of a rule, never the index. After any change here, run `bash checks/check.sh`; `checks/README.md` explains it.
