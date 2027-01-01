# What Makes Ported Code Slow

Look here when a measurement says that something is slow, not before. Each has a rule with examples.

| Trap | How it looks here | Rule |
|---|---|---|
| Cloning to satisfy the borrow checker | `.clone()` of a form, a mesh or a list to change something else meanwhile | `own-borrow-over-clone`. Forms are read-only: borrow them, and split what changes |
| A new `Vec` in every frame | `collect` inside a loop over actors, particles or shapes | `mem-reuse-collections`, `perf-drain-reuse` |
| Text in the frame | `format!`, `to_lowercase` or `Name::new` for each object | Make the `Name` once while loading |
| Looking up twice | `contains_key`, then `insert` | `perf-entry-api` |
| Finding by a linear search | The original walks a list; the port does so for every actor | A map or a key. Keep the first match if there can be several |
| Bounds checks in a tight loop | `a[i]` in loops over corners or pixels | `perf-iter-over-index`, `opt-bounds-check`: `chunks_exact`, `as_chunks`, `zip` |
| Large enum | One big variant in a `Vec` of millions | `mem-box-large-variant`, with a `const` assertion of the size |
| Everything in memory at once | 218 MB of meshes to walk on, 1.8 million placed things | Read it when a cell needs it, as `f4_scene::cell::things` does |
| Decoding text again | `text(bytes)` at each use | Decode once while reading |
| A large array on the stack | `Box::new([0; 1 << 20])` | `vec![0; size].into_boxed_slice()` |

## Measuring

- Only release builds count. Debug builds of iterator code are many times slower.
- `perf record` with `CARGO_PROFILE_RELEASE_DEBUG=true` shows where the time goes.
- The disk cache makes the first run slower. Run several times, and give the range.
- Work on graphics is measured by the picture, not by the function that records commands.
- Limit memory for runs that read all files. On Linux with systemd: `systemd-run --user --scope -q -p MemoryMax=10G -p MemorySwapMax=0 <command>`.
