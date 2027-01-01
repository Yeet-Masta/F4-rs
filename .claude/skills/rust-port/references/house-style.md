# House Style

How the Rust here reads. `rustfmt` and clippy do the rest. When in doubt, read a file of the same kind and do as it does.

- [Names](#names)
- [Comments and documentation](#comments-and-documentation)
- [Types](#types)
- [Functions](#functions)
- [Layout of a file](#layout-of-a-file)
- [Signs of decompilation](#signs-of-decompilation)
- [Commits and notes](#commits-and-notes)

## Names

- Words of the game, as somebody who plays or makes mods knows them: form, cell, reference, keyword, perk. Full words, no abbreviations: `position`, not `pos`.
- Name what it means, not how it is stored: `growth_per_level`, not `float_1a0`.
- Booleans say what is true: `is_latent`, `has_leaves`, `SLIDES`.
- A getter is the noun: `position()`, `left()`. `get` is for looking up by key, `set` for writing.
- `ours` and `theirs`, or `rust` and `original`, in tests against the game.
- The module gives the context: `combat::Target`, not `CombatTarget`. No `Manager`, `Helper`, `Data`, `Info`.

## Comments and documentation

Plain, short sentences without jargon. American spelling, as in `color`.

```rust
/// How far leaves move.
pub leaf_amplitude: f32,
/// Places that it can lead to, of which one is chosen.
pub destinations: Vec<Option<Link<Any>>>,
/// See [`Door::SLIDES`]. The other bits are not known yet.
pub flags: u8,
```

- The first sentence stands alone. Then what may surprise.
- Give units: in game units, in degrees, in seconds.
- Say what is not known. Never invent a reason.
- Comment inside a function only where a reader would stop and ask why: `// Another thread may have added it between the two locks.`
- Link types with [`Name`], and write names of settings, records and fields in code marks: `fCombatDistance`, `GMST`.

## Types

- `#[derive(Clone, Copy, Debug, PartialEq)]` as far as it is true. `Debug` always.
- Plain data has public fields. Fields are private if they have to fit each other (`References`, `Reader`).
- Construct with a struct literal, `new` for private fields, and `Self { x, ..Self::object(id) }` for variants. Builders are rare.
- State is an enum: `Pace::Paused`, not `paused: bool` in a list of arguments.
- A type only for its identity is an empty enum: `pub enum Any {}`.
- Implement traits by hand if a derive would ask for too much of `T`, and say so in a line, as for `Link<T>`.
- Check what has to stay true at compile time: the `const _` that proves `Engine` is `Send + Sync`.

## Functions

- One idea each. `too_many_lines` warns at 100, but ten ideas in 60 lines are too many as well.
- Early return with `let ... else`, `?` on `Option` and `Result`, then the ordinary case without indentation.
- Name the steps of a formula with `let`, in words of the game: `wounds`, `threat`, `nearness`. No line should need the C++ to be understood.
- A constant that only one function uses stands inside it.
- Iterators if they read like the sentence, a `for` loop if there are several effects.
- Take `&[T]`, `&str`, `impl IntoIterator`. Take `&mut` of the field that changes, not of its owner.

## Layout of a file

Module documentation, `use` in three groups (`std`, crates, `crate`), types before what uses them, each `impl` behind its type, `mod tests` last. Modules with parts are `name.rs` beside `name/`, never `mod.rs`.

## Signs of decompilation

`cargo xtask tidy` finds addresses, `ns_`, `unk_`, `field_1a0`, `FUN_`, `lambda_4b84` and `real_3c23d70a`. It does not find these, so look for them yourself:

- numbers without a name, flags as `& 0x40`
- a parameter that every caller passes the same value for, or that nobody reads
- a `bool` result that means "worked"
- the same condition tested twice, or a loop that counts down for no reason
- names that only repeat the C++: `update_internal`, `process_impl`, `do_`
- a comment that explains the C++ and not the game

## Commits and notes

The subject says what the program can do now, in plain words: "Keep leveled lists with more than 255 entries", "Draw shadows of the sun". The body gives reasons and measured numbers. Pull requests say what was run, what was planted as an error, and what was not tested.
