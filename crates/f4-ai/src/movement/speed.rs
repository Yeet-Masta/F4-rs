//! How fast somebody can go, and what slows them.
//!
//! A race has the highest speeds for each [way to move](Way) and for what animations ask for. [`Hindrances`] change
//! them: the weight of a drawn weapon, magic, and legs that are hurt. [`Known`] keeps the result, and [`Freedom`] says
//! whether somebody gets anywhere at all.
//!
//! How fast they want to go out of all that is in [`pace`], and how long they can sprint in [`sprint`].

pub mod feedback;
pub mod pace;
pub mod sprint;
#[cfg(test)]
mod tests;

use f4_core::{formulas, settings::settings};
use f4_forms::{
    Forms, Link,
    movement::{MovementType, Speeds},
    race::{Race, movement::Way},
};
use f4_save::actor::Attention;

use super::body::is_airborne;
use crate::life::{Flight, KnockedDown, LifeState, Movement, Stance};

/// How many of the speeds are for walking in a direction. The others are for turning.
const DIRECTIONS: usize = 4;

settings! {
    /// Limits of speeds.
    pub struct SpeedSettings {
        /// The smallest part of their turning speed that somebody keeps.
        least_turning: f32 = Ini("fRotSpeedCondScaleMin:Pathfinding", 0.5),
        /// How fast somebody turns whose speeds are not known, in radians per second.
        usual_turn: f32 = Game("fActorDefaultTurningSpeed", 6.283_185_5),
        /// The same for somebody in the air.
        usual_turn_in_air: f32 = Game("fFlyingActorDefaultTurningSpeed", 1.570_796_4),
        /// The player cannot run while they hold something in front of them that weighs more than this.
        heavy_thing: f32 = Game("fZKeyHeavyWeight", 75.0),
    }
}

impl SpeedSettings {
    /// How fast somebody turns to the side while they walk, in radians per second.
    pub fn turning(&self, top: Option<&Speeds>, flight: Flight) -> f32 {
        match top {
            Some([.., [_, walking, running, _]]) => {
                if walking > running {
                    *walking
                } else {
                    *running
                }
            }
            None if is_airborne(flight) => self.usual_turn_in_air,
            None => self.usual_turn,
        }
    }
}

/// The factor for a value in percent, such as `SpeedMult`. A value of 0 changes nothing, and the sign does not count.
pub fn factor(percent: f32) -> f32 {
    let factor = percent.abs() * 0.01;
    if factor == 0.0 { 1.0 } else { factor }
}

/// The way in which somebody moves now.
pub fn way(flight: Flight, movement: Movement, stance: Stance) -> Way {
    if is_airborne(flight) {
        Way::Fly
    } else if movement.contains(Movement::SWIMS) {
        Way::Swim
    } else if stance == Stance::Sneaking {
        Way::Sneak
    } else {
        Way::Walk
    }
}

/// The movement type that counts now: the one that an animation `asked` for, or that of the race for a way. `shown` is
/// the race that they look like.
pub fn movement_type(
    asked: Option<Link<MovementType>>,
    shown: Option<&Race>,
    way: Way,
    forms: &Forms,
) -> Option<Link<MovementType>> {
    asked.or_else(|| shown?.movement(way, forms))
}

/// What decides whether somebody can run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runner {
    /// Whether this is the player.
    pub is_player: bool,
    /// How many of their legs are crippled.
    pub crippled_legs: u8,
    /// Whether their race moves even if it lies or if its legs are crippled. See [`Nature`](super::body::Nature).
    pub moves_regardless: bool,
    /// Whether they swim in power armor.
    pub swims_in_power_armor: bool,
    /// Whether they carry too much. Only the player can.
    pub is_overloaded: bool,
    /// Whether perks let them run with too much. The original asks them only while there are action points.
    pub runs_overloaded: bool,
    /// What the thing weighs that the player holds in front of them, if there is one.
    pub held_weight: Option<f32>,
    /// Whether the player's controls for running are on.
    pub has_controls: bool,
}

impl Runner {
    /// With this many crippled legs nobody walks any more.
    pub const TOO_MANY_CRIPPLED_LEGS: u8 = 2;

    /// Whether they can run.
    pub fn can_run(&self, settings: &SpeedSettings) -> bool {
        let holds_heavy_thing = self.held_weight.is_some_and(|weight| weight > settings.heavy_thing);
        !self.swims_in_power_armor
            && (!self.is_overloaded || self.runs_overloaded)
            && !(self.is_player && holds_heavy_thing)
            && self.crippled_legs == 0
            && (!self.is_player || self.has_controls)
    }

    /// What their legs still do.
    pub fn legs(&self, settings: &SpeedSettings) -> Legs {
        if !self.is_player && self.crippled_legs == Self::TOO_MANY_CRIPPLED_LEGS && !self.moves_regardless {
            Legs::Useless
        } else if self.can_run(settings) {
            Legs::Run
        } else {
            Legs::Walk
        }
    }
}

/// What the legs of somebody can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Legs {
    /// Everything.
    #[default]
    Run,
    /// Walk: running is no faster.
    Walk,
    /// Nothing but turn.
    Useless,
}

/// What makes somebody faster or slower than others of their race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hindrances {
    /// What their drawn weapons weigh.
    pub weapon_weight: f32,
    /// How much of the effect of that weight perks leave, in percent.
    pub weapon_effect: f32,
    /// How large they are, where 1 is usual.
    pub scale: f32,
    /// Their `SpeedMult`, in percent. See [`factor`].
    pub speed_percent: f32,
    /// The condition of what they turn with, in percent.
    pub turning_percent: f32,
    /// What their legs do.
    pub legs: Legs,
}

impl Hindrances {
    /// Changes the movement type of a race to that of this person. What the speeds of animations allow has to be taken
    /// off before.
    pub fn change(
        &self,
        movement: &mut MovementType,
        settings: &SpeedSettings,
        weights: &formulas::movement::Movement,
    ) {
        let speeds = &mut movement.speeds;
        let with_weapon = weights.drawn_weapon_factor(self.weapon_weight);
        change_running(speeds, (1.0 - with_weapon) * (1.0 - self.weapon_effect * 0.01) + with_weapon);
        change_walking(speeds, self.scale);
        change_walking(speeds, factor(self.speed_percent));
        match self.legs {
            Legs::Run => {}
            Legs::Walk => speeds.iter_mut().for_each(|[_, walking, running, _]| *running = *walking),
            Legs::Useless => change_walking(speeds, 0.0),
        }

        let turning = self.turning_percent * 0.01;
        let turning = if settings.least_turning > turning { settings.least_turning } else { turning };
        change_turning(speeds, turning);
        movement.flight_angle_gain *= turning;
    }
}

/// Changes how fast somebody runs, but never to less than walking. Like the others, it ignores factors below 0.
pub fn change_running(speeds: &mut Speeds, factor: f32) {
    if factor < 0.0 {
        return;
    }
    for [_, walking, running, _] in &mut speeds[..DIRECTIONS] {
        let changed = factor * *running;
        *running = if changed > *walking { changed } else { *walking };
    }
}

/// Changes how fast somebody gets anywhere.
pub fn change_walking(speeds: &mut Speeds, factor: f32) {
    if factor >= 0.0 {
        speeds[..DIRECTIONS].as_flattened_mut().iter_mut().for_each(|speed| *speed *= factor);
    }
}

/// Changes how fast somebody turns.
pub fn change_turning(speeds: &mut Speeds, factor: f32) {
    if factor >= 0.0 {
        speeds[DIRECTIONS..].as_flattened_mut().iter_mut().for_each(|speed| *speed *= factor);
    }
}

/// The movement type of somebody, remembered until something changes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known(Option<MovementType>);

impl Known {
    /// Remembers what was worked out now. Only somebody who gets all attention remembers it, and a type without a name
    /// counts as unknown.
    pub fn set(&mut self, movement: Option<MovementType>, attention: Attention) {
        if attention == Attention::High {
            self.0 = movement.filter(|movement| !movement.name.is_empty());
        }
    }

    /// What was remembered.
    pub fn get(&self) -> Option<&MovementType> {
        self.0.as_ref()
    }

    /// How high above the ground somebody floats, in game units. `work_out` gives the movement type if it is not known.
    pub fn float_height(&self, attention: Option<Attention>, work_out: impl FnOnce() -> Option<MovementType>) -> f32 {
        /// For those who are far away.
        const USUAL: f32 = 96.0;

        match (self.get(), attention) {
            (Some(known), _) => known.float_height,
            (None, Some(Attention::High)) => work_out().map_or(0.0, |movement| movement.float_height),
            (None, _) => USUAL,
        }
    }
}

/// What keeps somebody in their place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// Whether this is the player.
    pub is_player: bool,
    /// Whether the game holds them where they are.
    pub is_held: bool,
    /// How much they live.
    pub life: LifeState,
    /// Whether something knocked them down.
    pub knocked: KnockedDown,
    /// Whether their race never moves. See [`Nature`](super::body::Nature).
    pub is_fixed: bool,
    /// Whether their race moves even if it lies or if its legs are crippled.
    pub moves_regardless: bool,
    /// What they sit, lie or ride on.
    pub seat: Seat,
    /// Whether they stand on something that moves.
    pub is_on_moving_thing: bool,
}

/// What somebody sits, lies or rides on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seat {
    /// They are on their feet.
    #[default]
    None,
    /// Furniture, also while they sit down or get up.
    Furniture,
    /// Somebody who walks.
    Mount,
    /// Somebody who flies.
    FlyingMount,
}

/// What somebody can do with their body as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freedom {
    /// Turn and go.
    Free,
    /// Only turn.
    Turn,
    /// Nothing.
    None,
}

impl Hold {
    /// How free they are.
    pub fn freedom(&self) -> Freedom {
        let stands = match self.knocked {
            KnockedDown::No => true,
            KnockedDown::Down => self.moves_regardless,
            _ => false,
        };
        let is_awake = !self.life.is_dead() && !matches!(self.life, LifeState::Unconscious | LifeState::Restrained);
        let moves_itself = matches!(self.seat, Seat::None | Seat::Mount);
        if self.is_held || self.is_fixed || !stands || !is_awake || !moves_itself {
            Freedom::None
        } else if self.is_on_moving_thing && !self.is_player {
            Freedom::Turn
        } else {
            Freedom::Free
        }
    }
}

impl Freedom {
    /// Takes the speeds off that somebody cannot use.
    pub fn limit(self, speeds: &mut Speeds) {
        match self {
            Self::Free => {}
            Self::Turn => change_walking(speeds, 0.0),
            // Not simply zeros: the sign stays.
            Self::None => speeds.as_flattened_mut().iter_mut().for_each(|speed| *speed *= 0.0),
        }
    }

    /// Whether they can turn by themselves. Who is in the air only does so in one place, and who follows a path may
    /// look somewhere else meanwhile.
    pub fn can_turn(self, flight: Flight, looks_beside_path: bool) -> bool {
        self != Self::None && matches!(flight, Flight::None | Flight::Hovering) && !looks_beside_path
    }
}
