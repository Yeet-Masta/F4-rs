# Recipes

Where each kind of work goes in this repository, with a finished example to copy the shape from. Read the example before you write.

- [A formula with settings](#a-formula-with-settings)
- [A type of record](#a-type-of-record)
- [A file format](#a-file-format)
- [A function for scripts](#a-function-for-scripts)
- [Something that is in the world](#something-that-is-in-the-world)
- [A crate's first code](#a-crates-first-code)
- [A fix of the original's bug](#a-fix-of-the-originals-bug)

## A formula with settings

Example: `crates/f4-core/src/formulas/combat.rs`, tested in `crates/f4-oracle/tests/combat_formulas.rs`.

1. Group the settings that belong together in `settings!`, each with its source (`Game`, `Ini`, `Preferences`), name, default, and what it does.
2. Make the formula a method of that group. Everything else comes in as plain values, or as a small struct if there are more than about four.
3. If a perk changes a value in the middle, take a function that does it. If it changes an input or the result, that is the caller's work.
4. Write one or two plain tests with values that one can check by hand.
5. Write the test against the game:

```rust
proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn reach(seed: u32, a in number()) {
        let game = game();
        let reach: Reach = game.settings(seed);
        // SAFETY: the signature of `CalcWeaponReach`.
        assert_same!(reach.distance(a), unsafe { game.function::<Float1>(0x14065fff0)(a) });
    }
}
```

`game.settings(seed)` also checks the names and defaults against the executable. Addresses belong into `f4-oracle` and the ledger only.

## A type of record

Example: `Door` in `crates/f4-forms/src/furnishing.rs`, tested in `crates/f4-oracle/tests/record_values/furnishings.rs`. All 133 types exist, so this is mostly for changing one.

1. The struct derives `Clone, Debug, PartialEq`, and `Default` or has one by hand with the original's starting values.
2. `impl FormType` with `TAG` and `read`, a `match` on `&field.tag.0`. Shared parts (`Destructible`, `Keywords`, `SwappedModel`) read their own fields.
3. Use `field.set`, `field.link`, `field.translated` and `field.text`. They already do what the original does with a field that is too short.
4. Fields that only the editor uses are skipped by name. Everything else that nothing reads ends up in `Forms::problems`, and a test fails.
5. Use `again` if something of the earlier record stays, `finish` if the original puts values right at the end.
6. Add a line to `forms!` in `crates/f4-forms/src/store.rs` and to the list in `crates/f4-oracle/tests/forms.rs`.
7. In `record_values/`, a module calls `compare::<T>`, which also tries other versions, other numbers and short fields. A new module needs a `mod` line, a line in `SPECIAL` in `main.rs`, and a `pub const SPECIAL`.

## A file format

Example: `crates/f4-formats/src/strings.rs`; larger: `crates/f4-formats/src/nif.rs`.

1. Read with `Reader`, not with `binrw`. `reader.read::<T>()` takes numbers and arrays, `list` a count, `bytes` a block. Text goes through `reader::text`.
2. Call `finish` at the end: bytes that are left are an error.
3. Never trust a count, an offset or a size. `Reader` checks them; your own arithmetic needs `checked_*`.
4. What the files of the game do not have and the original refuses is `Error::Invalid` with a text that helps somebody who makes mods.
5. Plain tests build small files in bytes. Never put a file of the game, or a part of one, into the repository.
6. The test with the owner's files reads all of them: `data::check_archived` in `crates/f4-oracle/src/data.rs`. Then move the kind from `LATER` to `READ` in `crates/f4-oracle/tests/kinds.rs`.

## A function for scripts

Example: `crates/f4-gameplay/src/scripts/global_variable.rs`, and with a trait for what is not there yet `scripts/keyword.rs`. Tested in `crates/f4-oracle/tests/script_classes/`. How calls work: the text at the start of `crates/f4-script/src/native.rs`, and `crates/f4-oracle/tests/script_natives/example.rs`.

1. `F4_NATIVES=<file>` with the test `script_natives` writes all functions of the game as Rust would declare them. Begin with the line from there.
2. One file for each script class, with its functions and an `add_to(natives)` that registers them. They belong into `f4-gameplay`. Call it from `add_small_classes` or a function like it, so that the test `a_class_fits_the_game` holds each against the game with `Signature::fits`.
3. The Rust signature is what scripts see. Write the line from the `.psc` into the doc comment.
4. A latent function returns `Option<Waiting<T>>`.
5. What scripts do is **locked**: wrong arguments, missing objects and the order of events as in the original, bugs included.
6. Check `call.complain` against the texts that the original writes into the log.
7. What the world does not have yet is a small trait beside the functions, in words of the game.

## Something that is in the world

Example: `crates/f4-world/src/references.rs`; the whole of it: `crates/f4-gameplay/src/engine.rs`.

- The record stays as it was read. What differs is stored beside it, with a bit that says it has to be saved (`Changed` in `crates/f4-save/src/change.rs`).
- Keep what only some have in a `SecondaryMap` of the crate that needs it.
- Hold keys, not references or form numbers. A key of something that is gone finds nothing, and the code has to say what then.
- Take the fields that a function needs, not all of `Engine`. Only functions for scripts and menus get that.
- Which stage of the frame it runs in is decided by the original's list of jobs: `crates/f4-game/src/stage.rs`.

## A crate's first code

Seven crates were made before their first slice, and some are still empty. `lib.rs` begins like this:

```rust
//! What it is for, in one sentence. What it does not know about.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]
```

- `Cargo.toml` takes version, edition and `publish` from the workspace and has `[lints] workspace = true`.
- Whoever first depends on a crate adds its line to `[workspace.dependencies]`.
- `f4-audio` and `f4-platform` may have `unsafe` in one small module, with an entry in `DECISIONS.md`.
- Look at the end of `DECISIONS.md` for which crate is above which. If you need something from above, you need a list, a trait or a parameter.

## A fix of the original's bug

1. Is it locked, feel or free (`HANDOFF.md`, section 3)? Locked keeps the bugs that mods or saves may rely on; one that nobody can rely on may be fixed, such as a form in a save that turns into another one (`CHANGES.md`). Feel needs the owner's word.
2. The port with the bug is committed and proven first. A crash, an endless loop or a read beyond the end skips this step.
3. The fix is a commit of its own. Its test shows the old result and the new one, and the comparison with the game goes on everywhere else.
4. A row in `CHANGES.md`, or in `notes/<slice>.md` if several agents work at once: what the original does, what happens here, who could notice, which test.
