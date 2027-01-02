//! Turning the model of a loading screen, and moving it.

use std::time::Duration;

use f4_core::{maths::rotation, settings::settings};
use glam::{Mat3, Vec2, Vec3};

settings! {
    /// How the player moves the model.
    pub struct Settings {
        /// How far a key moves it in a frame, as a share of its radius.
        ///
        /// The original has two settings with this name. The other one is for the mouse, and nothing can change it.
        key_to_pan: f32 = Ini("fLoadingModel_MouseToRotateSpeed:Interface", 0.005),
        /// How near the mouse brings it, for each pixel and second.
        mouse_to_zoom: f32 = Ini("fLoadingModel_MouseToZoomSpeed:Interface", 0.025),
        /// How fast the stick turns it, in radians in a second.
        stick_to_turn: f32 = Ini("fLoadingModel_ThumbstickToRotateSpeed:Interface", 0.6),
        /// How near a trigger brings it in a frame.
        trigger_to_zoom: f32 = Ini("fLoadingModel_TriggerZoomSpeed:Interface", 0.02),
        /// How fast the stick moves it.
        stick_to_pan: f32 = Ini("fLoadingModel_ThumbstickToPanSpeed:Interface", 0.2),
        /// How fast it turns on its own, in radians in a second.
        spin: f32 = Ini("fLoadingModel_DefaultSpinRate:Interface", 0.08),
        /// How many milliseconds after the player it does so.
        spin_delay: u32 = Ini("uLoadingModel_DelayBeforeAutoSpin:Interface", 1000),
        /// For how many milliseconds a movement is heard.
        sound_delay: u32 = Ini("uLoadingModel_DelayBeforeSoundLoopEnds:Interface", 100),
        /// Whether one hears it while it turns on its own.
        spin_is_heard: bool = Ini("bLoadingModel_PlaySoundLoopDuringAutoSpin:Interface", false),
        /// How far the stick has to be moved.
        stick_least: f32 = Ini("fLoadingModel_ThumbstickAxisMin:Interface", 0.35),
        /// How far to the left it can be moved, as a share of the screen.
        left: f32 = Ini("fLoadingModel_MinScreenThresholdX:Interface", 0.15),
        /// The same to the right.
        right: f32 = Ini("fLoadingModel_MaxScreenThresholdX:Interface", 0.85),
    }
}

impl Settings {
    /// How fast the mouse turns it, in radians for each pixel and second. See [`Settings::key_to_pan`].
    pub const MOUSE_TO_TURN: f32 = 0.1;
    /// How far up and down it can be moved, as shares of the screen. The original has settings for these, but with the
    /// names of [`Settings::left`] and [`Settings::right`], so that nothing changes them.
    pub const HEIGHTS: [f32; 2] = [0.35, 0.65];
}

/// How a model is shown at first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// Its rotation.
    pub rotation: Mat3,
    /// Where it is, in front of the camera.
    pub place: Vec3,
    /// How far it can be turned to both sides, in degrees. 180 is for as far as one wants.
    pub turns: [f32; 2],
    /// How near and how far it can be moved, as multiples of its radius.
    pub zooms: [f32; 2],
    /// Its radius.
    pub radius: f32,
    /// The direction to the point that it is moved away from and to.
    pub toward: Vec3,
    /// Where it can be moved, to the right and up.
    pub limits: [Vec2; 2],
}

/// How large a model is, for the limits of its movements.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    /// To the side.
    ///
    /// The original takes the root of a length here, which looks like a mistake. It makes the limits wider.
    pub side: f32,
    /// Half of its height.
    pub half_height: f32,
    /// How far its middle is above its origin.
    pub middle: f32,
}

impl Extent {
    /// That of a model with these corners, in the world.
    pub fn of(corners: impl IntoIterator<Item = Vec3>) -> Self {
        let (mut most, mut least, mut highest) = (Vec2::ZERO, f32::MAX, -f32::MAX);
        for corner in corners {
            most = most.max(corner.truncate());
            least = least.min(corner.z);
            highest = highest.max(corner.z);
        }
        Self { side: most.min_element().sqrt(), half_height: (highest - least) * 0.5, middle: (highest + least) * 0.5 }
    }
}

/// Where a model can be moved so that a part of it stays on the screen: the least and the most, to the right and up.
///
/// `nearest` is its place when it is as near as it can be, and `project` says where on the screen a point is, from 0 to 1.
pub fn limits(
    nearest: Vec3,
    place: Vec3,
    extent: Extent,
    settings: &Settings,
    mut project: impl FnMut(Vec3) -> Vec2,
) -> [Vec2; 2] {
    const FARTHEST: f32 = 2048.0;

    let Extent { side, half_height, middle } = extent;
    let mut to_side = |offset: f32| project(Vec3::new(offset, 0.0, 0.0) + nearest).x;
    let right = search(0.0, FARTHEST, settings.right, |offset| to_side(offset - side));
    let left = search(-FARTHEST, 0.0, settings.left, |offset| to_side(offset + side));
    let mut upwards = |offset: f32| project(Vec3::new(0.0, 0.0, offset) + nearest).y;
    let [low, high] = Settings::HEIGHTS;
    let top = search(0.0, FARTHEST, high, |offset| upwards(offset - half_height + middle));
    let bottom = search(-FARTHEST, 0.0, low, |offset| upwards(offset + half_height + middle));
    [
        Vec2::new((nearest.x + left).min(place.x), nearest.z + bottom),
        Vec2::new((nearest.x + right).max(place.x), nearest.z + top),
    ]
}

/// The offset for which a value that grows with it reaches `wanted`, to a unit.
fn search(mut least: f32, mut most: f32, wanted: f32, mut value: impl FnMut(f32) -> f32) -> f32 {
    const PRECISION: f32 = 1.0;

    while most - least > PRECISION {
        let middle = (least + most) * 0.5;
        let found = value(middle);
        if found < wanted {
            least = middle;
        } else if found > wanted {
            most = middle;
        } else {
            (least, most) = (middle, middle);
        }
    }
    (least + most) * 0.5
}

/// The model on a loading screen, as the player moves it.
#[derive(Clone, Debug)]
pub struct Model {
    setup: Setup,
    can_spin: bool,
    /// How far it is turned, in radians.
    angle: f32,
    zoom: f32,
    place: Vec3,
    /// Whether it turns on its own.
    spins: bool,
    /// Whether it does so to the other side, as it came to an end.
    spins_back: bool,
    now: Duration,
    /// When it was last turned, brought nearer, and moved.
    turned: Option<Duration>,
    zoomed: Option<Duration>,
    panned: Option<Duration>,
    /// When the player last did something.
    touched: Option<Duration>,
}

/// What one hears while the model moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    /// It turns, `UILoadScreenRotateHorizontalLP`.
    pub turning: bool,
    /// It comes nearer, goes away, or moves, `UILoadScreenZoomLP`.
    pub moving: bool,
}

impl Model {
    /// A model that nobody has touched yet. One that cannot turn stays as it is until the player turns it.
    pub fn new(setup: Setup, can_spin: bool) -> Self {
        Self {
            can_spin,
            angle: 0.0,
            zoom: 0.0,
            place: setup.place,
            spins: true,
            spins_back: false,
            now: Duration::ZERO,
            turned: None,
            zoomed: None,
            panned: None,
            touched: None,
            setup,
        }
    }

    /// How it is turned.
    pub fn rotation(&self) -> Mat3 {
        rotation::from_axis(Vec3::Z, -self.angle) * self.setup.rotation
    }

    /// Where it is.
    pub fn place(&self) -> Vec3 {
        self.place
    }

    /// Lets time go by. When nobody touches it, it turns on its own.
    pub fn go_on(&mut self, seconds: f32, settings: &Settings) -> Heard {
        let passed = Duration::try_from_secs_f32(seconds).unwrap_or_default();
        let spins_on = self.can_spin && self.spins;
        if spins_on {
            let direction = if self.spins_back { -1.0 } else { 1.0 };
            self.turn(-(settings.spin * seconds * direction));
        }
        self.now = self.now.saturating_add(passed);
        if !spins_on && !self.is_recent(self.touched, settings.spin_delay, true) {
            self.spins = true;
        }
        let is_recent = |time| self.is_recent(time, settings.sound_delay, false);
        Heard {
            turning: (!self.spins || settings.spin_is_heard) && is_recent(self.turned),
            moving: is_recent(self.zoomed) || is_recent(self.panned),
        }
    }

    /// Whether something was so many milliseconds ago, or less.
    fn is_recent(&self, time: Option<Duration>, milliseconds: u32, counts_end: bool) -> bool {
        let limit = Duration::from_millis(milliseconds.into());
        time.is_some_and(|time| {
            let ago = self.now.saturating_sub(time);
            ago < limit || counts_end && ago == limit
        })
    }

    /// The player does something, so it does not turn on its own for a while.
    pub fn touch(&mut self) {
        self.touched = Some(self.now);
        self.spins = false;
    }

    /// Turns it, in radians. At the end of where it can be turned, it stops, and will turn back on its own.
    pub fn turn(&mut self, by: f32) {
        const FREE: f32 = 180.0;
        const TOO_SMALL: f64 = 0.0001;

        let degrees = (self.angle + by).to_degrees();
        let [least, most] = self.setup.turns;
        let by = if by < 0.0 && least > -FREE && degrees < least {
            least.to_radians() - self.angle
        } else if by > 0.0 && most < FREE && degrees > most {
            most.to_radians() - self.angle
        } else {
            by
        };
        if f64::from(by.abs()) > TOO_SMALL {
            self.angle += by;
            self.turned = Some(self.now);
        } else {
            self.spins_back = !self.spins_back;
        }
    }

    /// Brings it nearer, as a share of its radius.
    pub fn zoom(&mut self, by: f32) {
        let [least, most] = self.setup.zooms;
        let zoom = (self.zoom + by).min(most).max(least);
        let change = zoom - self.zoom;
        if change != 0.0 {
            self.zoom = zoom;
            let place = self.place - self.setup.toward * (change * self.setup.radius);
            let Vec2 { x, y: z } = self.within_limits(Vec2::new(place.x, place.z));
            self.place = Vec3::new(x, place.y, z);
            self.zoomed = Some(self.now);
        }
    }

    /// Moves it to the right and up, as shares of its radius.
    pub fn pan(&mut self, by: Vec2) {
        let before = Vec2::new(self.place.x, self.place.z);
        let change = self.within_limits(before + by * self.setup.radius) - before;
        if change != Vec2::ZERO {
            self.place.x += change.x;
            self.place.z += change.y;
            self.panned = Some(self.now);
        }
    }

    fn within_limits(&self, place: Vec2) -> Vec2 {
        let [least, most] = self.setup.limits;
        place.max(least).min(most)
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec2, Vec3};

    use super::{Extent, Model, Settings, Setup, limits};

    fn model(turns: [f32; 2]) -> Model {
        let setup = Setup {
            rotation: Mat3::IDENTITY,
            place: Vec3::new(0.0, 100.0, 0.0),
            turns,
            zooms: [-1.0, 0.5],
            radius: 10.0,
            toward: Vec3::Y,
            limits: [Vec2::splat(-4.0), Vec2::splat(4.0)],
        };
        Model::new(setup, true)
    }

    #[test]
    fn it_turns_to_its_end_and_back() {
        let mut model = model([-45.0, 30.0]);
        model.turn(2.0);
        assert!((model.angle.to_degrees() - 30.0).abs() < 1e-3);
        assert!(!model.spins_back);
        model.turn(2.0);
        assert!(model.spins_back);
        model.turn(-2.0);
        assert!((model.angle.to_degrees() + 45.0).abs() < 1e-3);
    }

    #[test]
    fn it_waits_before_it_turns_on_its_own() {
        let (mut model, settings) = (model([-180.0, 180.0]), Settings::default());
        model.touch();
        model.go_on(1.0, &settings);
        assert!(!model.spins);
        model.go_on(0.25, &settings);
        assert!(model.spins);
        model.go_on(0.5, &settings);
        assert_eq!(model.angle, -0.08 * 0.5);
    }

    #[test]
    fn it_stays_in_its_limits() {
        let mut model = model([-180.0, 180.0]);
        model.zoom(2.0);
        assert_eq!(model.place, Vec3::new(0.0, 95.0, 0.0));
        model.pan(Vec2::new(0.1, -2.0));
        assert_eq!(model.place, Vec3::new(1.0, 95.0, -4.0));
        assert!(model.go_on(0.05, &Settings::default()).moving);
        assert!(!model.go_on(0.1, &Settings::default()).moving);
    }

    #[test]
    fn a_part_of_it_stays_on_the_screen() {
        // A camera in front of which 1000 units are the whole screen, in both directions.
        let project = |point: Vec3| Vec2::new(0.5 + point.x / 1000.0, 0.5 + point.z / 1000.0);
        let extent = Extent { side: 50.0, half_height: 20.0, middle: 10.0 };
        let [least, most] = limits(Vec3::ZERO, Vec3::ZERO, extent, &Settings::default(), project);
        let wanted = [Vec2::new(-400.0, -180.0), Vec2::new(400.0, 160.0)];
        assert!((least - wanted[0]).abs().max_element() <= 1.0 && (most - wanted[1]).abs().max_element() <= 1.0);
    }

    #[test]
    fn corners_say_how_large_it_is() {
        let corners = [Vec3::new(-9.0, 16.0, -2.0), Vec3::new(25.0, 3.0, 6.0)];
        assert_eq!(Extent::of(corners), Extent { side: 4.0, half_height: 4.0, middle: 2.0 });
    }
}
