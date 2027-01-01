# Concurrency Porting Guide

Use this reference when migrating C++ concurrent and parallel code to Rust.

## The Core Shift

C++ concurrency relies on programmer discipline (data races are undefined behavior but not caught at compile time). Rust enforces thread safety at compile time through the `Send` and `Sync` trait bounds. Every shared reference must be either immutable or exclusively owned.

This means most C++ concurrency patterns cannot be translated line-by-line. They must be redesigned around Rust's ownership model.

## Send and Sync (No C++ Equivalent)

| Trait | Meaning | Implication |
|---|---|---|
| `Send` | Type can be transferred to another thread | Most types are `Send`; `Rc<T>` is not |
| `Sync` | Type can be shared between threads via `&T` | `Mutex<T>` is `Sync`; `Cell<T>` is not |

These are auto-derived by the compiler. When the compiler rejects a concurrent pattern, it is usually detecting a real data race that C++ would silently allow.

Do NOT work around `Send`/`Sync` errors with `unsafe impl Send` unless you can formally justify the invariant.

## Pattern Map: C++ Concurrency to Rust

### Mutexes and Locks

| C++ | Rust | Notes |
|---|---|---|
| `std::mutex` + separate data | `Mutex<T>` wraps the data | Rust ties the lock to the data it protects. No lock-without-data bugs. |
| `std::shared_mutex` | `RwLock<T>` | Use when reads vastly outnumber writes. |
| `std::lock_guard` | `MutexGuard` (returned by `.lock()`) | RAII in both languages. Rust guard auto-releases on drop. |
| `std::scoped_lock` (multi-lock) | Lock ordering by convention or `parking_lot` | Rust stdlib does not have built-in multi-lock. |
| `std::condition_variable` | `Condvar` paired with `Mutex` | Same pattern: wait in a loop checking the predicate. |

### Atomics

| C++ | Rust | Notes |
|---|---|---|
| `std::atomic<T>` | `std::sync::atomic::AtomicT` | Close mapping. Same memory orderings (Relaxed, Acquire, Release, AcqRel, SeqCst). |
| `std::atomic<T>::compare_exchange` | `AtomicT::compare_exchange` | Rust version takes separate success/failure orderings. |
| `std::memory_order` | `std::sync::atomic::Ordering` | Identical semantics. |

**Key difference**: Building lock-free data structures in Rust is harder because you cannot have multiple mutable references. Use `crossbeam-epoch` for epoch-based reclamation instead of hazard pointers.

**Canonical reference**: Mara Bos, *Rust Atomics and Locks* (O'Reilly, 2023).

### Thread Pools

| C++ Pattern | Rust Equivalent | When to Use |
|---|---|---|
| Manual thread pool / `std::async` | **Rayon** (`rayon::ThreadPool`) | Data-parallel workloads, parallel iterators |
| OpenMP `#pragma omp parallel for` | **Rayon** `par_iter()` | Drop-in parallel iteration with work-stealing |
| Custom task queue | `std::thread::scope` + channels (std or Crossbeam) | Fine-grained task control with scoped lifetimes |
| `std::thread::hardware_concurrency` | `std::thread::available_parallelism` | Same purpose |

Rayon's work-stealing suits irregular workloads. Benchmark it against the existing pool before switching.

### Shared Ownership

| C++ | Rust | Notes |
|---|---|---|
| `shared_ptr<T>` (no mutation) | `Arc<T>` | Immutable shared ownership across threads. |
| `shared_ptr<T>` + `mutex` | `Arc<Mutex<T>>` | Shared mutable state. Use sparingly (see anti-patterns below). |
| `shared_ptr<T>` (single-threaded) | `Rc<T>` | Not `Send`. Use only within one thread. |
| `weak_ptr<T>` | `Weak<T>` (from `Arc::downgrade`) | Break reference cycles. |

### Message Passing

| C++ | Rust | Notes |
|---|---|---|
| Custom queue + mutex + condvar | `std::sync::mpsc::channel` | Multi-producer, single-consumer. Stdlib. |
| Lock-free MPMC queue | `crossbeam::channel` | High-performance bounded/unbounded MPMC. |
| `std::promise` / `std::future` | `mpsc::sync_channel(1)` | Single-value delivery. |

**Prefer channels over shared state.** Channels make ownership transfer explicit and eliminate lock contention.

## In This Project

| C++ here | Rust |
|---|---|
| Job lists, tasklets | Explicit frame stages with scoped `rayon` tasks |
| `BSSpinLock`, `BSReadWriteLock` | Remove the sharing first. Otherwise `parking_lot`; `ReentrantMutex` only where recursion is real |
| Mutable globals | Fields of `Game` or a subsystem, passed in |

Results must not depend on the number of threads or their order. Collect in a fixed order, and do not add up floats in the order in which threads finish. There is no async runtime.

## Anti-Patterns to Avoid

### `Arc<Mutex<T>>` Everywhere

The single most common mistake when porting C++ shared-state concurrency. Teams wrap everything in `Arc<Mutex<T>>` to silence the borrow checker.

**Problems:**
- Defeats compile-time safety (lock poisoning panics at runtime instead)
- Unnecessary lock contention
- Hides design flaws

**Fix:** Redesign data ownership. Use channels for communication, split data into per-thread owned segments, or restructure around message-passing.

### `Rc<RefCell<T>>` in Concurrent Code

`Rc` is NOT `Send`. Using `Rc<RefCell<T>>` across threads is a compile error. If you find yourself reaching for `Arc<RefCell<T>>`, stop — `RefCell` is also not `Sync`. Use `Arc<Mutex<T>>` or redesign.
