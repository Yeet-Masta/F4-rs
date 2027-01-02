//! Rain and snow around the camera: how far it has fallen, and where to. How dense it is at a time is up to the
//! [weather](f4_world::weather::falling) and to [scripts](super::super::falling).

use f4_core::{random::Random, settings::settings};
use f4_forms::effect::Precipitation;
use f4_render::{
    View,
    falling_pass::{Cards, Falling, Kind, Shape, Shelter},
};
use glam::Vec3;

settings! {
    /// How wind moves rain and snow.
    pub struct DriftSettings {
        /// How far the strongest wind carries them in a second.
        by_wind: f32 = Game("fPrecipWindMult", 500.0),
    }
}

/// Where wind carries rain and snow, as a speed. `speed` is that of the wind, from 0 to 1, and `angle` is where it blows, in
/// radians from the east over the north.
pub fn drift(speed: f32, angle: f32, settings: &DriftSettings) -> Vec3 {
    Vec3::new(angle.cos(), angle.sin(), 0.0) * (settings.by_wind * speed)
}

/// The drops or flakes of a record.
pub fn shape(kind: &Precipitation) -> Shape {
    Shape {
        half_size: kind.size.into(),
        middle: kind.middle,
        start_turn: kind.start_turn,
        pictures: kind.pictures,
        box_size: kind.box_size as f32,
    }
}

/// Rain or snow that falls around the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Fall {
    /// The drops or flakes, which stay the same as long as it falls.
    pub cards: Cards,
    is_snow: bool,
    box_size: f32,
    /// How far it falls in a second.
    down: Vec3,
    /// How far the wind carries it in a second.
    drift: Vec3,
    /// How fast flakes turn, in radians.
    turn_speed: f32,
    /// How far all has moved, without whole boxes.
    moved: Vec3,
    turn: f32,
    /// How fast it moved in the last step.
    velocity: Vec3,
}

impl Fall {
    /// Begins to fall.
    pub fn new(kind: &Precipitation, drift: Vec3, random: &mut Random) -> Self {
        Self {
            cards: Cards::new(&shape(kind), random),
            is_snow: kind.is_snow,
            box_size: kind.box_size as f32,
            down: Vec3::NEG_Z * kind.fall_speed,
            drift,
            turn_speed: kind.turn_speed.to_radians(),
            moved: Vec3::ZERO,
            turn: 0.0,
            velocity: Vec3::ZERO,
        }
    }

    /// Lets it fall for some seconds. `drift` is where the wind carries it from then on. Without any, it stays as it was, as
    /// where no sky is.
    pub fn go_on(&mut self, seconds: f32, drift: Option<Vec3>) {
        self.velocity = self.down + self.drift;
        let moved = self.moved + self.velocity * seconds;
        self.moved = (moved + self.box_size) % self.box_size;
        self.turn = (self.turn + self.turn_speed * seconds) % std::f32::consts::TAU;
        self.drift = drift.unwrap_or(self.drift);
    }

    /// What a camera sees of it.
    pub fn seen_from(&self, view: &View, density: f32) -> Falling {
        /// Drops are as long as their way in this part of a second.
        const EXPOSURE: f32 = 1.0 / 15.0;
        let kind =
            if self.is_snow { Kind::Snow { turn: self.turn } } else { Kind::Rain { streak: self.velocity * EXPOSURE } };
        Falling {
            kind,
            moved: (self.moved - view.position) % self.box_size,
            ahead: view.view.row(2).truncate() * self.box_size * 0.5,
            box_size: self.box_size,
            density,
        }
    }

    /// What shelters from it.
    pub fn shelter(&self, view: &View) -> Shelter {
        Shelter::new((self.drift + self.down).normalize_or_zero(), self.box_size, view)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::{Frustum, Transform};

    use super::*;

    fn rain() -> Precipitation {
        Precipitation {
            fall_speed: 1500.0,
            turn_speed: 90.0,
            box_size: 1000,
            pictures: [1, 1],
            ..Precipitation::default()
        }
    }

    #[test]
    fn rain_falls_through_its_box() {
        let settings = DriftSettings::default();
        let east = drift(0.5, 0.0, &settings);
        assert_eq!(east, Vec3::X * 250.0);
        let mut fall = Fall::new(&rain(), east, &mut Random::new(1));
        // The new wind counts from the next step on.
        fall.go_on(1.0, Some(Vec3::ZERO));
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false };
        let camera = Transform { translation: Vec3::new(100.0, 0.0, 0.0), ..Transform::IDENTITY };
        let view = View::new(&camera, &frustum);
        let seen = fall.seen_from(&view, 2.0);
        // 1500 down is half a box below a whole one, and 250 to the east is 150 from the camera on.
        assert_eq!(seen.moved, Vec3::new(150.0, 0.0, -500.0));
        assert_eq!(seen.ahead, Vec3::X * 500.0);
        let Kind::Rain { streak } = seen.kind else { panic!("it snows") };
        assert!(streak.abs_diff_eq(Vec3::new(16.666_666, 0.0, -100.0), 1e-4), "{streak}");
        fall.go_on(1.0, None);
        assert_eq!(fall.seen_from(&view, 2.0).moved, Vec3::new(150.0, 0.0, 0.0));
    }

    #[test]
    fn wind_takes_rain_below_roofs() {
        // As fast to the east as down.
        let fall = Fall::new(&rain(), Vec3::X * 1500.0, &mut Random::new(1));
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false };
        let shelter = fall.shelter(&View::new(&Transform::IDENTITY, &frustum));
        let looks = shelter.view.view.row(2).truncate();
        assert!(looks.abs_diff_eq(Vec3::new(1.0, 0.0, -1.0).normalize(), 1e-5), "{looks}");
    }

    #[test]
    fn flakes_turn() {
        let mut fall = Fall::new(&Precipitation { is_snow: true, ..rain() }, Vec3::ZERO, &mut Random::new(1));
        fall.go_on(5.0, None);
        let view = View::new(
            &Transform::IDENTITY,
            &Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false },
        );
        let Kind::Snow { turn } = fall.seen_from(&view, 1.0).kind else { panic!("it rains") };
        assert!((turn - std::f32::consts::FRAC_PI_2).abs() < 1e-5, "{turn}");
    }
}
