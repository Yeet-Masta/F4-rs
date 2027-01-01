# Threads

The original has job lists, spin locks and global state that many threads change. Here, threads only make things faster: the result is the same with one.

- [The model](#the-model)
- [What becomes what](#what-becomes-what)
- [Patterns](#patterns)
- [If the compiler refuses](#if-the-compiler-refuses)

## The model

- A frame is a fixed order of stages (`crates/f4-game/src/stage.rs`). A stage ends when its jobs are done. Inside one, jobs may run side by side as scoped `rayon` tasks that borrow different fields.
- There is no async runtime. Files that were read in the background arrive in the stage `Begin`.
- Nothing outside a stage needs to know that there are threads.

`rayon` is not yet a dependency of a crate that ships. Write the job as a function of what it reads and what it gives, and run it in a plain loop first. Making it parallel is then one line, and the loop is the reference in the test.

## What becomes what

| C++ here | Rust |
|---|---|
| Job lists, tasklets, "signal" and "sync" in a list | A stage, or two if something waits in the middle |
| `BSSpinLock`, `BSReadWriteLock` around one object | Nothing. `&` for those who read, `&mut` for the one that changes |
| The same around a global table that grows | `RwLock` in one small module, as for `Name` |
| A lock that the same thread takes twice | Mostly a function that calls a public one from inside. Split it. `parking_lot::ReentrantMutex` only if recursion is real |
| A queue of changes for later, such as `DeferPhysicsCommands` | `Vec<Change>` from each job, made in a fixed order by one thread |
| `_InterlockedIncrement` on a reference count | Nothing |
| The same on a counter or flag | Mostly a plain number in the result of the job. Otherwise an atomic |
| `__declspec(thread)` variables | A parameter |
| A thread that reads files | A channel (`std::sync::mpsc`). What arrives is taken at the start of a frame |

## Patterns

**Read, then change.** Jobs get `&World` and give a list of what they want. One thread applies it in the order of the list:

```rust
let changes: Vec<Change> = actors.par_iter().flat_map_iter(|&actor| decide(actor, &world)).collect();
for change in changes {
    world.apply(change);
}
```

`collect` of an indexed or flattened parallel iterator keeps the order of the input. `for_each` with a lock does not.

**Split the struct.** `let Engine { references, physics, .. } = engine;` lends fields to different jobs, where methods with `&mut self` would not.

**Numbers.** Random numbers come from a generator of the job or the actor. Sums of floats are made on one thread, or in parts of a fixed size, whose results are added in order.

**Test** a parallel function with one thread and with many, and compare the results bit by bit.

## If the compiler refuses

`Send` and `Sync` errors are mostly a real race that the original has too. Do not write `unsafe impl Send`. Look for what is shared, and give it an owner. `Rc`, `Cell` and `RefCell` in something that jobs need mean that the design is wrong. `Arc<Mutex<_>>` around objects of the game only moves the race: the result then depends on who comes first.

Assert it where it has to stay true, as `crates/f4-gameplay/src/engine.rs` does for `Engine`.

More: [Rust Atomics and Locks](https://marabos.nl/atomics/) by Mara Bos.
