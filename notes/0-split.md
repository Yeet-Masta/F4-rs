# 0-split: a file per type of record, and seven empty crates

No new dependency.

## Done

- `crates/f4-oracle/tests/record_values.rs` (7,985 lines) is now the folder `record_values/`: `main.rs` with what several files share, and 45 modules. The longest is
  `placed.rs` with 542 lines. All 63 tests kept their names.
- The crates f4-script, f4-animation, f4-physics, f4-navigation, f4-ui, f4-audio and f4-save exist, with documentation and without code.
- `CHANGES.md`: the 6 paths that named the old file.

## Decisions

- **Three tables had a row for each type with something special**: `size_in_version`, `least_version` and `least`. Each module now has its own rows in `SPECIAL`, and `main.rs` asks all modules. Every module has a
  `SPECIAL`, also if it is `Special::NONE`, so that whoever needs a row for a type edits only the file of that type. If a module's `SPECIAL` is not in the list of `main.rs`, the compiler warns, and CI fails.
- **A module that wants a size in its test calls `crate::size_in_version`**, not its own table. `races.rs` needs one of `MOVT`, which is in `simple.rs`. The first version of the split had this wrong, and
  `races_mean_the_same` failed for it.
- **Helpers of one type are in its module**, also if others use them: `labels.rs`, `models.rs`, `conditions.rs` and `parts.rs` have the most such ones.
- **Tests for several types were not split**, as all were to keep their names. `simple.rs` has most of these types.

## What still needs `main.rs`

- A new module: a `mod` line and a line in `SPECIAL`. Two branches that add neighboring lines conflict there, and the answer is to keep both.
- `compare` has the lengths of a few short fields (`MODD`, `EAMT`, `UNAM`), and `records_to_change` knows which types are in groups of cells, worlds and quests. They hold for fields and groups, not for types, and stayed.

## Not in `[workspace.dependencies]`

Cargo warns (`unused_workspace_dependencies`) for a crate there that nothing depends on, which was tried with f4-script. Whoever first depends on one of the seven adds its line.

## Not tested

- The new crates have nothing to test.
- The tests that need the game were run in release only, and only those of `record_values`.

## Ledger and CHANGES.md

No `mark` commands: the ledger does not name the old file. No new rows for CHANGES.md.
