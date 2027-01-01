# num-cast-try-from

> Convert with `From` and `TryFrom`; where the original casts a float to a whole number, reproduce what x86 does outside the range

## In This Repository

`as` is fine and common here for `u32` to `usize` (all targets have 64 bits) and for whole numbers to `f32`. Floats to whole numbers need care, because Rust saturates and the original does not. Measured on the pinned nightly:

| Value | `as i32` | The original (`cvttss2si`) | `as u8` | The original (`i32`, then its low byte) |
|---|---:|---:|---:|---:|
| NaN | 0 | -2147483648 | 0 | 0 |
| 3e9 | 2147483647 | -2147483648 | 255 | 0 |
| 300.0 | 300 | 300 | 255 | 44 |
| -1.0 | -1 | -1 | 0 | 255 |

For a byte, `x as i32 as u8` is enough if the number is known to fit into an `i32`. Otherwise it says 255 for 3e9, where the original has 0: write `if x.abs() < 2_147_483_648.0 { x as i32 as u8 } else { 0 }`, as for `body_tint` in `crates/f4-forms/src/person.rs`. That covers NaN too. For an `i32`, see how `water_height` is read in `crates/f4-forms/src/cell.rs`. Which instruction the original uses can differ, so let the oracle test try NaN, infinities, negative numbers and ones beyond the range. Where the original's result is a clear mistake, `HANDOFF.md` section 3 says when it may be fixed.

## Why It Matters

The `as` cast silently truncates or wraps on narrowing (`300u32 as u8 == 44`) and produces surprising results on float-to-integer conversion (values outside range saturate to the type's min/max since Rust 1.45, but `NaN` becomes `0`). These behaviors are easy to miss during code review and impossible to catch at runtime without tests. `From`/`Into` are lossless by design and will not compile for lossy conversions; `TryFrom`/`TryInto` return `Result` and make the fallibility explicit.

## Bad

```rust
fn narrow(x: u32) -> u8 {
    x as u8  // silently truncates: 300 becomes 44
}

fn to_index(f: f64) -> usize {
    f as usize  // NaN becomes 0, negatives become 0, may truncate
}

fn widen(x: u8) -> u32 {
    x as u32  // works, but hides that this is always safe
}
```

## Good

```rust
use std::convert::TryFrom;

// widening: From<u8> for u32 is always lossless — won't compile if lossy
fn widen(x: u8) -> u32 {
    u32::from(x)
    // or: x.into()
}

// narrowing: TryFrom makes the failure case explicit
fn narrow(x: u32) -> Result<u8, <u8 as TryFrom<u32>>::Error> {
    u8::try_from(x)
    // or: x.try_into()
}

// float → integer: validate the range manually before casting
fn float_to_index(f: f64, len: usize) -> Option<usize> {
    if f.is_nan() || f < 0.0 || f >= len as f64 {
        return None;
    }
    Some(f as usize)  // `as` is acceptable here: range is verified above
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::TryFrom;

    #[test]
    fn widen_is_lossless() {
        assert_eq!(widen(255), 255u32);
    }

    #[test]
    fn narrow_errors_on_overflow() {
        assert!(narrow(300).is_err());
        assert_eq!(narrow(200), Ok(200u8));
    }

    #[test]
    fn float_to_index_rejects_nan_and_negative() {
        assert_eq!(float_to_index(f64::NAN, 10), None);
        assert_eq!(float_to_index(-1.0, 10), None);
        assert_eq!(float_to_index(3.9, 10), Some(3));
    }

    #[test]
    fn as_cast_truncation_footgun() {
        // demonstrating why `as` is dangerous for narrowing:
        let x: u32 = 300;
        assert_eq!(x as u8, 44);  // 300 % 256 == 44 — silently wrong
    }
}
```

## Key Points

- `From<A> for B` compiles only when the conversion is always lossless. Attempting `u8::from(300u32)` is a compile error.
- `TryFrom` returns `Result<T, TryFromIntError>` from the standard library — no external crates needed.
- Reserve `as` for:
  - Pointer casts (e.g., `*const u8 as *mut u8`) that are intentional.
  - Float-to-integer when you have verified the range and documented the intent.
  - `usize` ↔ pointer-sized integer when exact semantics are required.
- When using `.try_into()`, the turbofish or type annotation is often needed to help inference: `let n: u8 = x.try_into()?;`

## See Also

- [conv-tryfrom-fallible](conv-tryfrom-fallible.md) - implement `TryFrom` for your own fallible conversions
- [num-overflow-explicit](num-overflow-explicit.md) - handle integer overflow explicitly with `checked_`/`saturating_`/`wrapping_`
