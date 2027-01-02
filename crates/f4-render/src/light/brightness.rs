//! How bright it is at a place. Others see somebody in the dark less well.

use glam::{Vec3, Vec4};

use super::{Ambient, Lamp, LampShape, Sun};

/// The average of the three parts of a color. The original does not weigh them as eyes do.
fn average(color: Vec3) -> f32 {
    (color.x + color.y + color.z) * (1.0 / 3.0)
}

impl Sun {
    /// How bright its light is, whether or not something is in the way. White at full strength is 1.
    pub fn brightness(&self) -> f32 {
        average(self.color * self.strength)
    }
}

impl Ambient {
    /// How bright the light from all sides is. White is 1.
    ///
    /// The original takes the light on a surface that faces north, and not the average of all sides.
    pub fn brightness(&self) -> f32 {
        average((self.matrix() * Vec4::new(0.0, 1.0, 0.0, 1.0)).truncate())
    }
}

impl Lamp {
    /// How bright the light of the lamp is at a place, whether or not something is in the way. White at full strength is 1.
    ///
    /// How visible the lamp is from the camera does not count, nor does the picture in front of it.
    pub fn brightness_at(&self, point: Vec3) -> f32 {
        let distance = (point - self.position).length();
        let [gone, more, power] = self.falloff;
        let loss = (distance / self.radius).clamp(0.0, 1.0).powf(power);
        let left = 1.0 - (gone + more * loss).clamp(0.0, 1.0);
        let share = left * self.share_at(point);
        let Vec3 { x: red, y: green, z: blue } = self.color * self.strength;
        (red + green + blue) * (share / 3.0)
    }

    /// The part of the light that goes to a place, because of the shape of the lamp alone.
    fn share_at(&self, point: Vec3) -> f32 {
        // Narrow cones magnify the last bit, so this divides as the original does.
        let towards = || {
            let way = point - self.position;
            let length = way.length();
            if length > 0.0 { (way / length).dot(self.rotation.x_axis) } else { 0.0 }
        };
        match self.shape {
            LampShape::Ball => 1.0,
            LampShape::HalfBall => f32::from(towards() >= 0.0),
            LampShape::Box { middle, half_size, rotation } => {
                let place = rotation.transpose() * (point - middle);
                f32::from(place.abs().cmple(half_size).all())
            }
            LampShape::Cone { angle, power } => {
                let side = (angle * 0.5).cos();
                let inside = 1.0 - (1.0 - towards().max(0.0)) / (1.0 - side);
                // A cone without an angle has no inside, and then `inside` is not a number.
                if inside > 0.0 { inside.min(1.0).powf(power) } else { 0.0 }
            }
        }
    }
}

/// How bright the light of several lamps is at a place, whether or not something is in the way.
///
/// For the sneaking, leave out lamps that are off, flashes of weapons, and lamps that only change the light from all
/// sides. For the player, also leave out lamps whose shadows they stand in.
pub fn brightness_at<'a>(lamps: impl IntoIterator<Item = &'a Lamp>, point: Vec3) -> f32 {
    lamps.into_iter().fold(0.0, |sum, lamp| sum + lamp.brightness_at(point))
}

/// Where light seems to come from for somebody at a place who looks `forward`, such as what drops on the screen reflect.
///
/// That is the sun if it is bright, or if no lamp ahead is. Otherwise it is the middle of the lamps ahead, in which bright
/// and near ones count more. The original leaves out lamps with shadows, and those that are off.
pub fn middle_of_light<'a>(lamps: impl IntoIterator<Item = &'a Lamp>, sun: &Sun, place: Vec3, forward: Vec3) -> Vec3 {
    const BRIGHT_SUN: f32 = 0.4;
    /// How far away the sun is taken to be.
    const SUN_DISTANCE: f32 = 1000.0;
    /// The original has room for so many lamps.
    const MOST_LAMPS: usize = 100;
    /// A lamp that is at least as bright as this is enough to count them all.
    const VISIBLE: f32 = 0.01;

    let of_sun = place - sun.direction.normalize_or_zero() * SUN_DISTANCE;
    if sun.brightness() > BRIGHT_SUN {
        return of_sun;
    }
    let weigh = |lamp: &Lamp| {
        let way = lamp.position - place;
        let ahead = way.normalize_or_zero().dot(forward).max(0.0);
        let left = (1.0 - way.length() / lamp.radius).clamp(0.0, 1.0);
        (way, left * ahead * average(lamp.color * lamp.strength))
    };
    let ways: Vec<_> = lamps.into_iter().take(MOST_LAMPS).map(weigh).collect();
    if !ways.iter().any(|&(_, weight)| weight > VISIBLE) {
        return of_sun;
    }
    let total: f32 = ways.iter().map(|&(_, weight)| weight).sum();
    place + ways.iter().map(|&(way, weight)| way * (weight / total)).sum::<Vec3>()
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;

    const LAMP: Lamp = Lamp {
        position: Vec3::ZERO,
        rotation: Mat3::IDENTITY,
        scale: 1.0,
        radius: 100.0,
        color: Vec3::new(1.0, 0.5, 0.0),
        strength: 2.0,
        fade: 1.0,
        falloff: [0.0, 1.0, 1.0],
        shape: LampShape::Ball,
        features: super::super::LampFeatures::empty(),
        shines_on_water: true,
        mask: None,
        shadow: None,
    };

    #[test]
    fn lamps_are_darker_far_away() {
        for (distance, expected) in [(0.0, 1.0), (25.0, 0.75), (50.0, 0.5), (100.0, 0.0), (200.0, 0.0)] {
            assert!((LAMP.brightness_at(Vec3::Y * distance) - expected).abs() < 1e-6, "{distance}");
        }
        let weak = Lamp { falloff: [0.25, 1.0, 1.0], ..LAMP };
        assert!((brightness_at([&LAMP, &weak], Vec3::Y * 50.0) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn light_comes_from_the_lamps_ahead() {
        let sun = Sun {
            direction: Vec3::NEG_Z,
            color: Vec3::ONE,
            effect_color: Vec3::ONE,
            strength: 0.1,
            image_strength: 1.0,
            glare: 0.0,
            fog_power: 0.0,
            has_shadows: false,
        };
        let at = |x| Lamp { position: Vec3::X * x, ..LAMP };
        let middle = |lamps: &[Lamp], sun| middle_of_light(lamps, sun, Vec3::ZERO, Vec3::X);
        // At 20 there is four times as much left as at 80.
        assert!(middle(&[at(20.0), at(80.0), at(-10.0)], &sun).abs_diff_eq(Vec3::X * 32.0, 1e-4));
        assert_eq!(middle(&[at(-10.0)], &sun), Vec3::Z * 1000.0);
        assert_eq!(middle(&[at(20.0)], &Sun { strength: 0.5, ..sun }), Vec3::Z * 1000.0);
    }

    #[test]
    fn only_places_in_the_shape_get_light() {
        let at = |shape, place: [f32; 3]| Lamp { shape, falloff: [0.0; 3], ..LAMP }.brightness_at(Vec3::from(place));
        assert_eq!([1.0, 0.0, -1.0].map(|x| at(LampShape::HalfBall, [x, 1.0, 0.0])), [1.0, 1.0, 0.0]);
        // Its longest side is turned from the x to the y axis.
        let rotation = Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let area = LampShape::Box { middle: Vec3::Z, half_size: Vec3::new(9.0, 2.0, 1.0), rotation };
        let places = [[0.0, 8.0, 1.0], [0.0, 10.0, 1.0], [3.0, 0.0, 1.0], [0.0, 0.0, 2.5]];
        assert_eq!(places.map(|place| at(area, place)), [1.0, 0.0, 0.0, 0.0]);
        // A cosine of 0.5 is at its side, and one of 0.75 halfway.
        let cone = LampShape::Cone { angle: 120_f32.to_radians(), power: 2.0 };
        let turned = |cosine: f32| at(cone, [cosine, (1.0 - cosine * cosine).sqrt(), 0.0]);
        for (cosine, expected) in [(1.0, 1.0), (0.75, 0.25), (0.5, 0.0), (-1.0, 0.0)] {
            assert!((turned(cosine) - expected).abs() < 1e-5, "{cosine}");
        }
        assert_eq!(at(LampShape::Cone { angle: 0.0, power: 1.0 }, [1.0, 0.0, 0.0]), 0.0);
    }
}
