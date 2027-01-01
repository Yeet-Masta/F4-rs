# Checks for the rules

Compile-checks the `rust` blocks in `../rules/*.md` with the pinned nightly, so that the examples we tell agents to write compile.

```bash
bash checks/check.sh
```

It runs `validate.py` (structure, links, and whether paths of the repository that the text names still exist), `gen_index.py --check` (`references/rule-index.md`, and the counts in `SKILL.md`), `gen.py` (extracts the blocks into `examples/`), `cargo check --examples`, and `analyze.py` against `baseline.txt`. The project's CI does not run it.

- Blocks under `## Bad`, macro crates and blocks with placeholder crates are skipped. Blocks with `#![feature]` are checked.
- A block that only names undefined helpers counts as a fragment and passes. Any other error fails. So does a missing feature gate: the original counted that as a fragment, which hid blocks that did not compile.
- Blocks fenced `rust,compile_fail` must fail with a real error.
- `baseline.txt` lists accepted failures. It is empty; keep it so.

## Move the pin

1. Set the same date in the repository's `rust-toolchain.toml` and in `checks/rust-toolchain.toml`. `gen_index.py` fails if they differ.
2. Read the release notes and Cargo's changelog between the two dates. Search the rules for the old date, `#![feature` and "unstable".
3. Run `python3 checks/gen_index.py`, then `bash checks/check.sh`, and fix what fails.
4. Update the Rust version by hand in `SKILL.md`, and the date in `references/nightly-toolchain.md`.
