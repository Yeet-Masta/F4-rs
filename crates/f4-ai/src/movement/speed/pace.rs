//! How fast somebody wants to go.
//!
//! A pace is what [`walk::speed`](f4_navigation::walk::speed) means by it: 1 is walking, and 2 is running.

use f4_core::settings::settings;
use f4_forms::{movement::Speeds, race::RaceNumbers};
use f4_navigation::walk::speed;
use f4_save::actor::Attention;
use glam::Vec3;

use crate::{
    life::{Flight, LifeState, Movement},
    movement::body::is_airborne,
    packages::rules::flags::Speed,
};

const WALKING: f32 = 1.0;
const RUNNING: f32 = 2.0;

settings! {
    /// Where the paces between walking and running are: 0 is as fast as walking, and 1 as running.
    pub struct Paces {
        /// Jogging.
        jogging: f32 = Game("fJogInterpolationBetweenWalkAndRun", 0.5),
        /// Walking fast.
        fast_walking: f32 = Game("fFastWalkInterpolationBetweenWalkAndRun", 0.25),
    }
}

impl Paces {
    /// The pace of somebody who moves like this.
    pub fn usual(&self, movement: Movement) -> f32 {
        if movement.contains(Movement::RUNS) {
            RUNNING
        } else if movement.contains(Movement::JOGS) {
            self.jogging + WALKING
        } else if movement.contains(Movement::WALKS_FAST) {
            self.fast_walking + WALKING
        } else {
            WALKING
        }
    }

    /// The pace out of the speeds at which animations look `best`, if there are some for it. They only have some for
    /// walking fast and jogging, second and third of four.
    pub fn animated(&self, movement: Movement, best: Option<[f32; 4]>, top: Option<&Speeds>) -> f32 {
        let best = best.and_then(|[_, fast_walking, jogging, _]| {
            if movement.contains(Movement::WALKS_FAST) {
                Some(fast_walking)
            } else {
                movement.contains(Movement::JOGS).then_some(jogging)
            }
        });
        let pace = best.zip(top).map(|(best, top)| speed::pace(top, best));
        pace.filter(|pace| *pace != 0.0).unwrap_or_else(|| self.usual(movement))
    }

    /// Whether somebody who goes at a `speed` counts as running: if that is more than half of the way from jogging to
    /// running.
    pub fn is_running(&self, speed: f32, top: &Speeds) -> bool {
        let part = (self.jogging + 1.0) * 0.5;
        speed >= (1.0 - part) * speed::walking(top) + speed::running(top) * part
    }
}

/// What makes somebody go at a pace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Urge {
    /// How they move.
    pub movement: Movement,
    /// How closely the game looks at them. Nothing if they do not think.
    pub attention: Option<Attention>,
    /// Whether they fight.
    pub fights: bool,
    /// Whether they lost sight of whom they fight, and search.
    pub searches: bool,
    /// Whether they block.
    pub blocks: bool,
    /// The speeds at which animations look best, if their race goes by them. See [`Paces::animated`].
    pub best: Option<[f32; 4]>,
}

impl Urge {
    /// The pace. Who fights far away runs, and who blocks close by walks. `top` is how fast they can go now.
    pub fn pace(&self, paces: &Paces, top: Option<&Speeds>) -> f32 {
        let is_close = self.attention == Some(Attention::High);
        if !is_close && self.fights && !self.searches {
            RUNNING
        } else if is_close && self.blocks {
            WALKING
        } else {
            paces.animated(self.movement, self.best, top)
        }
    }

    /// The speed for that pace, in game units per second. `race` has the speeds of the race for the way in which they
    /// move. Only without them does it count what makes this person slower.
    pub fn speed(&self, paces: &Paces, race: Option<&Speeds>, top: Option<&Speeds>) -> f32 {
        race.or(top).map_or(0.0, |speeds| speed::at_pace(speeds, self.pace(paces, top)))
    }
}

/// How quickly somebody gets faster, slower and turned, as parts of their highest speeds per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quickness {
    /// For getting faster.
    pub acceleration: f32,
    /// For getting slower.
    pub deceleration: f32,
    /// For turning.
    pub turning: f32,
}

impl Quickness {
    /// For whoever does not say anything else about it.
    pub const USUAL: Self = Self { acceleration: 2.0, deceleration: 2.0, turning: 2.0 };

    /// The quickness of a race, which has the seconds that each takes. Without a number it is a second.
    pub fn of(race: Option<&RaceNumbers>) -> Self {
        let part = |seconds: f32| if seconds == 0.0 { 1.0 } else { 1.0 / seconds };
        let of = |seconds: fn(&RaceNumbers) -> f32| race.map_or(1.0, |race| part(seconds(race)));
        Self {
            acceleration: of(|race| race.acceleration),
            deceleration: of(|race| race.deceleration),
            turning: of(|race| race.turn_acceleration),
        }
    }
}

/// Somebody who is on the way somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trip {
    /// How they move now.
    pub movement: Movement,
    /// How much they live.
    pub life: LifeState,
    /// Whether they fly.
    pub flight: Flight,
    /// Whether they fight.
    pub fights: bool,
    /// The speed that their package wants, if it says something about it.
    pub wanted: Option<Speed>,
    /// Whether they always run.
    pub is_forced_to_run: bool,
    /// Whether an alarm or a fight is the reason.
    pub is_alarmed: bool,
    /// Whether they only travel.
    pub only_travels: bool,
    /// The square of how far it is.
    pub distance: f32,
    /// The square of the distance at which who runs begins to walk.
    pub near: f32,
    /// The square of the distance at which who walks begins to run.
    pub far: f32,
}

impl Trip {
    /// A bit that goes with each way to go here. What it stands for is not known.
    const GOING: Movement = Movement::from_bits_retain(1);
    /// The bit for going through the air.
    const IN_AIR: Movement = Movement::from_bits_retain(1 << 11);
    const WALK: Movement = Self::GOING.union(Movement::WALKS);
    const RUN: Movement = Self::GOING.union(Movement::RUNS);

    /// How somebody goes to whom the game does not look closely.
    pub const UNSEEN: Movement = Self::WALK;

    /// How they are to go on.
    pub fn movement(&self) -> Movement {
        if matches!(self.life, LifeState::Restrained | LifeState::Unconscious) {
            Movement::empty()
        } else if self.fights {
            Self::RUN
        } else if let Some(speed) = self.wanted {
            self.movement.with_speed(speed)
        } else if self.is_forced_to_run || self.is_alarmed {
            Self::RUN
        } else if self.only_travels {
            match (is_airborne(self.flight), self.movement.is_empty()) {
                (false, _) => Self::WALK,
                (true, true) => Self::WALK | Self::IN_AIR,
                (true, false) => self.movement | Self::IN_AIR,
            }
        } else if self.movement.contains(Movement::RUNS) {
            if self.near > self.distance { Self::WALK } else { Self::RUN }
        } else if self.distance > self.far {
            Self::RUN
        } else {
            Self::WALK
        }
    }
}

/// Whether somebody turns to the side, at a speed in radians per second.
pub fn is_turning(turn: Vec3) -> bool {
    turn.z.abs() >= speed::SLOWEST_TURN
}
