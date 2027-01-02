//! Functions of `Math`. Angles are in degrees.

use f4_script::{Call, Natives, native::Severity};

use super::{classes::Math, whole};

/// What the original multiplies with to get degrees.
const DEGREES_PER_RADIAN: f32 = 57.295_776;
/// What the original multiplies with to get radians.
const RADIANS_PER_DEGREE: f32 = 0.017_453_292;

/// Adds the functions of this class.
pub fn add_to<W: 'static>(natives: &mut Natives<W>) {
    natives
        .class::<Math>()
        .function("Abs", |_: &mut Call<'_>, _: &mut W, number: f32| number.abs())
        .function("ACos", |call: &mut Call<'_>, _: &mut W, cosine: f32| {
            angle_of(call, cosine, f32::acos, "Argument for acos out of range. Must be between -1 and 1")
        })
        .function("ASin", |call: &mut Call<'_>, _: &mut W, sine: f32| {
            angle_of(call, sine, f32::asin, "Argument for asin out of range. Must be between -1 and 1")
        })
        .function("ATan", |_: &mut Call<'_>, _: &mut W, tangent: f32| tangent.atan() * DEGREES_PER_RADIAN)
        .function("Ceiling", |_: &mut Call<'_>, _: &mut W, number: f32| whole(number.ceil()))
        .function("Cos", |call: &mut Call<'_>, _: &mut W, angle: f32| of_angle(call, angle, f32::cos))
        .function("DegreesToRadians", |_: &mut Call<'_>, _: &mut W, angle: f32| angle * RADIANS_PER_DEGREE)
        .function("Floor", |_: &mut Call<'_>, _: &mut W, number: f32| whole(number.floor()))
        .function("Pow", |call: &mut Call<'_>, _: &mut W, base: f32, exponent: f32| power(call, base, exponent))
        .function("RadiansToDegrees", |_: &mut Call<'_>, _: &mut W, angle: f32| angle * DEGREES_PER_RADIAN)
        .function("Sin", |call: &mut Call<'_>, _: &mut W, angle: f32| of_angle(call, angle, f32::sin))
        .function("Sqrt", |_: &mut Call<'_>, _: &mut W, number: f32| number.sqrt())
        .function("Tan", |call: &mut Call<'_>, _: &mut W, angle: f32| of_angle(call, angle, f32::tan))
        .immediate(&[
            "Abs",
            "ACos",
            "ASin",
            "ATan",
            "Ceiling",
            "Cos",
            "DegreesToRadians",
            "Floor",
            "Pow",
            "RadiansToDegrees",
            "Sin",
            "Sqrt",
            "Tan",
        ]);
}

/// The sine, cosine or tangent of an angle, which is 0 if the angle is too large.
fn of_angle(call: &mut Call<'_>, degrees: f32, function: fn(f32) -> f32) -> f32 {
    /// In radians: about 42 turns.
    const TOO_LARGE: f32 = 263.0;
    let angle = degrees * RADIANS_PER_DEGREE;
    if angle.abs() >= TOO_LARGE {
        // The original says "cos" for the other two as well.
        call.complain(Severity::Error, "Argument for cos out of range");
        return 0.0;
    }
    function(angle)
}

/// The angle with this sine or cosine.
fn angle_of(call: &mut Call<'_>, number: f32, function: fn(f32) -> f32, refusal: &str) -> f32 {
    if number.abs() > 1.0 {
        call.complain(Severity::Error, refusal);
        return 0.0;
    }
    function(number) * DEGREES_PER_RADIAN
}

/// A power. What is no number counts as 0 in the base and as negative in the exponent.
fn power(call: &mut Call<'_>, base: f32, exponent: f32) -> f32 {
    const NEARLY_0: f32 = 0.0001;
    let has_base = base.abs() >= NEARLY_0;
    if has_base || exponent >= 0.0 {
        base.powf(exponent)
    } else {
        call.complain(Severity::Error, "Cannot raise 0 to a negative power");
        0.0
    }
}

#[cfg(test)]
mod tests {
    use f4_script::{Call, StackId};

    use super::{angle_of, of_angle, power};

    /// What a function gives, and how often it complains.
    fn run(function: impl FnOnce(&mut Call<'_>) -> f32) -> (f32, usize) {
        let mut complaints = Vec::new();
        let result = function(&mut Call::new(StackId(0), &mut complaints));
        (result, complaints.len())
    }

    #[test]
    fn angles_are_in_degrees() {
        assert!((run(|call| of_angle(call, 30.0, f32::sin)).0 - 0.5).abs() < 1e-6);
        assert!((run(|call| angle_of(call, 1.0, f32::asin, "")).0 - 90.0).abs() < 1e-4);
        assert_eq!(run(|call| of_angle(call, 15_100.0, f32::sin)), (0.0, 1));
        assert_eq!(run(|call| angle_of(call, 1.5, f32::asin, "")), (0.0, 1));
    }

    #[test]
    fn nothing_has_no_negative_power() {
        assert_eq!(run(|call| power(call, 2.0, -1.0)), (0.5, 0));
        assert_eq!(run(|call| power(call, 0.0, 0.0)), (1.0, 0));
        // So little counts as nothing.
        assert_eq!(run(|call| power(call, 0.000_05, -1.0)), (0.0, 1));
        assert_eq!(run(|call| power(call, 0.0, f32::NAN)), (0.0, 1));
    }
}
