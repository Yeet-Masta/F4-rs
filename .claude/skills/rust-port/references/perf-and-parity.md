# The Same Results, and Speed

What compiles, passes a simple test and is still not what the original does. Which oracle proves what is in `HANDOFF.md` section 5, which wins over this file.

- [Whole numbers](#whole-numbers)
- [Floats](#floats)
- [Order and lifetime](#order-and-lifetime)
- [When a comparison with the game fails](#when-a-comparison-with-the-game-fails)
- [Speed](#speed)

## Whole numbers

| Area | C++ | Rust | What to do |
|---|---|---|---|
| Unsigned overflow | Wraps | Panics in debug, wraps in release | `wrapping_*` where the original relies on it |
| Signed overflow | Undefined, in practice wraps | The same as above | `wrapping_*` if the game shows that it wraps |
| Shift by the width or more | Undefined; x86 takes the lowest 5 or 6 bits | Panics in debug, masks in release | `wrapping_shl` |
| Narrowing | Silent | `as`, also silent | `as` with the original's width in between: `x as u16 as u32` |
| `char` | Signed with Microsoft's compiler | `u8` | Comparisons, case and hashes with letters outside ASCII: `i8` where the original has it |
| Mixed signed and unsigned | Converts to unsigned | Does not compile | Work out which one the original compares as |
| `bool` | May hold other values than 0 and 1 | Only 0 and 1 | Read a `u8` and compare with 0 |
| Index out of range | Reads what is there | Panics | An error, or what makes sense. Needs no proof first |

CI runs tests in debug and release, because overflow differs between them.

## Floats

Measured with the pinned nightly on x86-64, in debug and release. The original's compiler uses the SSE instructions on the right.

**Float to whole number.** Rust gives the nearest limit, and 0 for NaN. `cvttss2si` gives `0x80000000` for all that does not fit.

| Value | `as i32` | `cvttss2si` |
|---|---:|---:|
| 1.9, -1.9 | 1, -1 | 1, -1 |
| 3e9, infinity | 2147483647 | -2147483648 |
| -3e9 | -2147483648 | -2147483648 |
| NaN | 0 | -2147483648 |

For a narrower type the original mostly converts to `i32` and keeps the low bytes: 300.0 becomes 44 in a byte, while `as u8` says 255. For `u32`, it often converts to 64 bits first, so -1.0 becomes 4294967295.

`x as i32 as u8` is right only while the number fits into an `i32`: 3e9 gives 255, but 0 in the original. Where data can be out of range, write out what the instruction does. This agrees with it for every `f32`, also NaN:

```rust
let whole = if x.abs() < 2_147_483_648.0 { x as i32 } else { i32::MIN }; // then `as u8` or `as u16`
let whole = if x.abs() < 9_223_372_036_854_775_808.0 { x as i64 } else { i64::MIN }; // then `as u32`
```

`body_tint` in `crates/f4-forms/src/person.rs` is an example.

**Minimum and maximum.** `maxss(a, b)` is exactly `if a > b { a } else { b }`, so the second one wins if either is NaN. `f32::max` gives the one that is a number.

| `a`, `b` | `a.max(b)` | `maxss(a, b)` |
|---|---|---|
| NaN, 1.0 | 1.0 | 1.0 |
| 1.0, NaN | 1.0 | NaN |

Use `max` and `min` where NaN cannot come in. Otherwise write the comparison out in the original's order. Rust does not promise which zero `max(0.0, -0.0)` gives. `clamp` keeps NaN, and panics if the limits are the wrong way around or NaN.

**What is exact, and what is not:**

- `+ - * /`, `sqrt`, `floor`, `ceil`, `trunc`, `round`, `round_ties_even` and `mul_add` always give the same bits.
- `powf`, `powi`, `exp`, `ln`, `sin`, `cos`, `tan`, `atan2` and the like are not specified to the last bit. They can differ with the platform, the Rust version, and between a constant and a value at run time. The test process uses Rust's versions for the game as well, so it cannot show a difference from Microsoft's.
- `mul_add` is not `a * b + c`: for `i * 0.1 + 0.3` with `i` from 1 to 99,999, the result differed 30,905 times. Use it only if the machine code has `vfmadd`.
- `powf(0.5)` is not `sqrt`: 58 of 99,999 differed.
- `round` goes away from zero at a half, `round_ties_even` to the even one, as `cvtss2si` does.
- Do not use `algebraic_*`: it lets the compiler change the result from build to build.
- `x / 100.0` is not `x * 0.01`. The decompiled text has the one where the game has the other. The machine code decides.
- Comparisons with NaN are false in both languages, but `/fp:fast` lets the original take either branch. Keep what the game does if data can have NaN, and say so, as `Comparison::holds` does.

**Do not reorder arithmetic to make it prettier.** `(a + b) + c` and `a + (b + c)` have other last bits. If a clearer form changes bits, keep the original's order and name the parts.

## Order and lifetime

| Area | C++ | Rust | What to do |
|---|---|---|---|
| Fields are destroyed | In reverse | In the order of declaration | Only matters if `Drop` does something. Reorder the fields |
| Hash tables | Order depends on the table, often the same in each run | Another order in each run | Never let it reach behavior or output |
| Sorting | `qsort` and `std::sort` may swap equal ones | `sort` keeps their order | `sort_by_key` is fine, unless the original's order of equal ones is visible |
| Random numbers | Each call moves the generator on | The same | The number and order of calls are part of the behavior |
| Settings | Read when used | Copied into a group | Read them again where the original does |

## When a comparison with the game fails

Look in this order. Most failures are one of the first three.

1. Is the signature right? `cargo xtask where <address>` shows the arguments that the C++ leaves out. A wrong one looks like a wrong result.
2. Are constants and settings those of the game? `cargo peek <address> f32` prints them. `game.settings(seed)` checks names and defaults.
3. Is it a case from the tables above? Make the input smaller until one value is left, and print its bits.
4. Does the C++ say something else than the machine code? The machine code is right.
5. Did the game read memory that is not initialized, or behind a field? Then there is nothing to match. Leave the case out, and say why.

Only then think about a tolerance.

## Speed

1. Measure first, with a release build and the owner's files: a busy place in `f4 view`, or reading all plugins.
2. Change one thing, and write the numbers before and after into the commit.
3. Keep the simple version in the tests as the reference for the fast one.
4. Results must not change, or within a stated tolerance if the thing is free. What is locked gets none.

What costs most in ported code is in [performance-traps.md](performance-traps.md).
