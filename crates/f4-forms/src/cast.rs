//! Numbers that become whole ones as in the original.

/// A number without its fraction. Like in the original, it is the lowest one there is if it does not fit.
pub fn whole(number: f32) -> i32 {
    const LIMIT: f32 = (1_u32 << 31) as f32;
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}

/// The lowest bytes of a whole number with 64 bits. Like in the original, they are 0 if the number does not fit.
pub fn lowest_bytes(number: f32) -> u32 {
    const LIMIT: f32 = (1_u64 << 63) as f32;
    if number.abs() < LIMIT { number as i64 as u32 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::{lowest_bytes, whole};

    #[test]
    fn numbers_that_do_not_fit_are_0() {
        let numbers = [2.9, -1.0, 300.0, 4_294_967_296.0 * 2.0 + 1024.0, 1e30, -1e30, f32::INFINITY, f32::NAN];
        assert_eq!(numbers.map(lowest_bytes), [2, u32::MAX, 300, 1024, 0, 0, 0, 0]);
    }

    #[test]
    fn whole_numbers_that_do_not_fit_are_the_lowest_one() {
        let numbers = [2.9, -2.9, 2_147_483_500.0, 3e9, -3e9, f32::INFINITY, f32::NAN];
        assert_eq!(numbers.map(whole), [2, -2, 2_147_483_520, i32::MIN, i32::MIN, i32::MIN, i32::MIN]);
    }
}
