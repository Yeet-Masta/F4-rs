# From This C++ to Rust

How to read the decompiled C++ and what its constructs become. `HANDOFF.md` section 2 has the traps of the source, section 3 the design rules.

- [Read past the noise](#read-past-the-noise)
- [A worked example](#a-worked-example)
- [Types of the engine](#types-of-the-engine)
- [Constructs of the language](#constructs-of-the-language)
- [Shapes that the compiler made](#shapes-that-the-compiler-made)
- [Mistakes that ports make](#mistakes-that-ports-make)

## Read past the noise

Most lines of a function are not behavior. Cross these out first, then port what is left:

| In the C++ | What it is | In Rust |
|---|---|---|
| `_InterlockedIncrement(p + 8)`, later `_InterlockedDecrement` and a call through the first entry of a vtable | A smart pointer comes and goes | Nothing. A borrow |
| `ScopedMemoryContext context(94)`, `etMemContextS = ...` | Says which heap an allocation is for | Nothing |
| `MemoryManager::GetSingleton().Allocate`, `uiinitFence != 2` | `new`, with the start of the singleton inlined | `Box`, `Vec`, or no allocation at all |
| `if (flag != 2) Init(...)`, `atexit` | A static variable inside a function, or a global | A constant, or a field of `Game` |
| `BSAutoReadLock`, `BSSpinLock` around a body | Protects data that several jobs share | `&self` or `&mut self` |
| `uint8_t *self`, `*(uint32_t *)(self + 0x30)` | A field whose class nobody filled in | `cargo xtask class <name>` tells which |
| `(*(vfunc_t *)**(uint64_t **)self)(self, 1)` | The destructor in the vtable | `Drop`, derived |
| `goto LAB`, `v1`, `v2`, `bVar3` | Left by the decompiler | `?`, `let else`, early return |
| The same 20 lines three times | One inlined function | One function with a name |
| `_mm_shuffle_ps`, `_mm_mul_ps` and so on | A vector or matrix operation | The `glam` call. Check its order with the oracle |
| `real_3c23d70a`, `fSomething_uValue_str` | A constant, a setting | A named `const` (`f32::from_bits(0x3c23_d70a)` is 0.01), a field in `settings!` |

## A worked example

A lambda of `PlayerCharacter`, without its declarations:

```cpp
movementControllerNPC = Actor_QMovementControllerNPC(arActor);
self = *(uint8_t **)movementControllerNPC;
if (self != (uint8_t *)0x0) {
    _InterlockedIncrement((long *)&*(int *)(self + 8));
    if (self > 0) {
        v2 = ((::MovementControllerNPC *)(self))->GetControlsDriven();
        if (v2) goto LAB;
    }
}
((::Actor *)(arActor))->MoveToSafePoint(false);
LAB:
if (self != (uint8_t *)0x0) { /* release, and destroy at 0 */ }
return BSContainer::Continue;
```

What is left: for each actor, unless their movement is driven by controls, move them to a safe point. The container's `ForEach`, its `Continue`, the reference count and the jump are gone. As a sketch, since the types for movement do not exist yet:

```rust
for &actor in actors {
    if !movement.is_controls_driven(actor) {
        movement.move_to_safe_point(world, actor);
    }
}
```

Note what had to be decided and is not in the C++: an actor without a controller counts as not driven, and `movement` and `world` are borrowed, not looked up.

## Types of the engine

| C++ | Rust |
|---|---|
| `TESForm*`, `GetFormByNumericID`, a form's number in a record | `Link<T>`, looked up with `Forms::get`. `Link<Any>` if several types fit |
| `RTDynamicCast` of a form | `Forms::get::<T>` gives nothing for another type |
| `BSPointerHandle`, `ObjectRefHandle`, `NiPointer<Actor>` that is kept | `ReferenceKey`, `ActorKey` |
| `NiPointer` or `BSTSmartPointer` inside one function | `&T` |
| `BSTArray`, `NiTArray`, `BSTSmallArray`, `BSSimpleList` | `Vec`. Iterate; do not copy the walk over nodes |
| `BSTHashMap`, `NiTMap`, `BSTScatterTable` | `HashMap`; see `coll-map-choice` if anything sees the order |
| `BSFixedString` | `Name`. `BSFixedStringCS`, and text that is shown or built: `String`, `Box<str>`, `Arc<str>` |
| `BSTEventSource` and `BSTEventSink` | A list that the next stage reads, such as `Engine::requests` or `physics_events` |
| `ExtraDataList::GetByType` | An optional field, or a `SecondaryMap` with the reference's key |
| `BaseFormComponent` and multiple inheritance | Fields: `model: SwappedModel`, `keywords: Keywords` |
| `Setting` | A field in a group of `settings!` |
| `NiPoint3`, `NiMatrix3`, `NiQuaternion`, `hkVector4` | `glam`, with the game's conventions from `f4_core::maths` |
| Flags in a `uint32_t` | `bitflags`, or constants while most bits are unknown, as `Door::SLIDES` |
| A singleton, `GetSingleton()` | A field of `Engine` or `Game`, passed in |

## Constructs of the language

| C++ | Rust |
|---|---|
| Class tree with virtual functions, closed | An enum, with a `match` in each former virtual function |
| The same, open to mods | A trait |
| `T::Base::Function()` in an override | A function that both call |
| Template over a type | A generic function. Over a number: a const generic. CRTP: a trait with default methods |
| Template specialization | One `impl` for each type. Not `#![feature(specialization)]` |
| `bool` result with an output parameter | `Option<T>` or `Result<T, E>` |
| Parameter that may be null | `Option<&T>`, or nothing if no caller passes null. Look at the callers |
| `bool` parameters that choose a way | Two functions, or an enum |
| Callback with `void*` of user data | `impl FnMut` |
| Member destructor order that matters | Rust drops fields in the order of declaration, C++ in reverse |
| `union` with a type beside it | An enum with data |

## Shapes that the compiler made

- **Division as multiplication**: `x * 0x55555556 >> 32` is `x / 3`. Write the division.
- **`min` and `max` from comparisons**: `a > b ? a : b` with NaN is not `f32::max`. See [perf-and-parity.md](perf-and-parity.md).
- **Loops unrolled by four** with a rest loop behind: one loop.
- **A `switch` as a table of offsets**: an enum and a `match`.
- **Order of arithmetic**: keep it where bits are compared. `/fp:fast` lets Microsoft's compiler move terms, so the C++ text can differ from the machine code in the last bit. The game decides.

## Mistakes that ports make

1. **The C++ shape in Rust syntax.** A struct with 40 public fields and one function of 200 lines passes the test and fails the goal. Design from the description, not from the signature.
2. **`RefCell` or `Mutex` to satisfy the borrow checker.** The owner is wrong. Use keys, split the struct, or collect changes first.
3. **`dyn` for every virtual function.** Most sets are closed.
4. **A bug fixed on the way.** Then nobody can tell it from a mistake. Port it, prove it, and fix it in a commit of its own.
5. **Purpose made up.** If the reason is not known, the comment says what is computed and no more.
