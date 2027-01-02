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
        let share = if left > 0.0 { left * self.share_at(point) } else { left };
        let Vec3 { x: red, y: green, z: blue } = self.color * self.strength;
        (red + green + blue) * (share / 3.0)
    }

    /// The part of the light that goes to a place, because of the shape of the lamp alone.
    fn share_at(&self, point: Vec3) -> f32 {
        let towards = || (point - self.position).normalize_or_zero().dot(self.rotation.x_axis);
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
                inside.max(0.0).min(1.0).powf(power)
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
