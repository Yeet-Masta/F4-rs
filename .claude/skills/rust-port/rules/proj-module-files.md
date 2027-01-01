# proj-module-files

> Put a module with submodules into `name.rs` beside the folder `name/`; do not use `mod.rs`

## Why It Matters

Both styles work, and mixing them makes files hard to find. This repository has no `mod.rs`: an editor tab says `particles.rs`, and the module's interface is visible without opening the folder.

## Good

```text
crates/f4-scene/src/
├── lib.rs
├── particles.rs        # what the module is, its types, `mod build; mod emit;`
└── particles/
    ├── build.rs
    └── emit.rs
```

Split a file when it has more than one subject, not at a number of lines. Most files here have fewer than 500.

Tests in `tests/` are the exception: a group is a folder with a `main.rs`, because Cargo builds one program from it.

## See Also

- [proj-mod-by-feature](proj-mod-by-feature.md) - what belongs into one module
- [proj-pub-use-reexport](proj-pub-use-reexport.md) - what `lib.rs` shows of it
