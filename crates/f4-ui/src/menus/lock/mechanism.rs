//! A lock and the pick in it: how far each turns, and when the pick breaks.

use f4_core::{formulas::locks::Lockpicking, random::Random, settings::settings};

use super::{Job, Turn};

settings! {
    /// How the player turns lock and pick.
    pub struct Turning {
        /// Degrees in a second that the stick turns the pick by, if it is all the way to the side.
        stick_speed: f32 = Ini("fPickRotationSpeed:Interface", 400.0),
        /// Degrees in a second that the mouse turns the pick by, for each of its units.
        mouse_speed: f32 = Ini("fPickMouseRotationSpeed:Interface", 15.0),
        /// Degrees that the pick can be turned by to each side.
        pick_limit: f32 = Game("fPickMaxAngle", 90.0),
        /// Degrees in a second that the lock turns by.
        lock_speed: f32 = Ini("fLockRotationSpeed:Interface", 80.0),
        /// Degrees at which the lock opens.
        lock_limit: f32 = Ini("fLockMaxAngle:Interface", 90.0),
        /// Seconds between the opening of the lock and that of the door.
        delay: f32 = Ini("fUnlockDoorDelay:Interface", 1.5),
    }
}

/// Where the pick has to be for the lock to open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweetSpot {
    /// The middle, in degrees to the left.
    pub center: f32,
    /// How many degrees wide it is.
    pub length: f32,
    /// On how many degrees beside it the lock turns a part of the way.
    pub partial: f32,
}

/// What in a gamepad moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motor {
    /// The small one, while the lock turns.
    Turning,
    /// The large one, while the pick is strained.
    Strain,
}

/// What one sees, hears and feels of a movement, in this order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// A sound.
    Sound(&'static str),
    /// Whether one hears that the pick is strained.
    Strained(bool),
    /// How much a motor moves now, from 0 to 1.
    Rumble(Motor, f32),
    /// The model of the lock is at this angle.
    LockTurns(f32),
    /// The model of the pick is at this angle.
    PickTurns {
        /// The angle of the pick.
        angle: f32,
        /// The angle of the lock that it is in.
        lock_angle: f32,
    },
    /// The model of the pick is bent. 1 is for a new one, and 0 for one that breaks.
    PickBends(f32),
    /// The movie is told the angle of the pick.
    ShowPickAngle(f32),
    /// The movie is told the angle of the lock.
    ShowLockAngle(f32),
    /// The pick has this much health left.
    Worn(f32),
    /// The pick begins to break.
    Breaks,
    /// The pick is lost.
    Broke,
    /// The lock is open.
    Opened,
}

/// A lock with a pick.
#[derive(Clone, Copy, Debug)]
pub struct Mechanism {
    turning: Turning,
    sweet_spot: SweetSpot,
    pick_angle: f32,
    lock_angle: f32,
    /// How far the lock turns with the pick as it was when the player began to turn the lock.
    farthest: f32,
    /// How long a new pick can be strained.
    seconds_until_break: f32,
    health: f32,
    /// Whether the player turns the lock.
    is_turned: bool,
    is_open: bool,
    /// How far the pick was turned the last time.
    last_step: f32,
}

impl Mechanism {
    /// What a new pick can take.
    pub const NEW_PICK: f32 = 100.0;

    /// Chooses where the sweet spot is.
    pub fn new(job: Job, lockpicking: &Lockpicking, turning: Turning, health: f32, random: &mut Random) -> Self {
        // The bonus for broken picks is never given, as the sweet spot stays the same until the menu is closed.
        const BROKEN_PICKS: u32 = 0;
        const USUAL_TIME: f32 = 1.0;

        let length = lockpicking.sweet_spot(job.skill, job.level, BROKEN_PICKS, job.sweet_spot_factor);
        let partial = lockpicking.partial_range(job.skill, job.level);
        let (lowest, highest) = (length * 0.5 - turning.pick_limit, turning.pick_limit - length * 0.5);
        let center = random.unit() * (highest - lowest) + lowest;
        let mut pick_angle = 0.0;
        if job.first_distance > 0.0 {
            let from = if center - job.first_distance >= lowest { center - job.first_distance } else { lowest };
            let to = if center + job.first_distance <= highest { center + job.first_distance } else { highest };
            pick_angle = random.between(from, to);
        }
        Self {
            turning,
            sweet_spot: SweetSpot { center, length, partial },
            pick_angle,
            lock_angle: 0.0,
            farthest: turning.lock_limit,
            seconds_until_break: lockpicking.seconds_until_break(job.skill, job.level, USUAL_TIME),
            health,
            is_turned: false,
            is_open: false,
            last_step: 0.0,
        }
    }

    /// Where the pick has to be.
    pub fn sweet_spot(&self) -> SweetSpot {
        self.sweet_spot
    }

    /// Where the pick is, in degrees to the left.
    pub fn pick_angle(&self) -> f32 {
        self.pick_angle
    }

    /// How far the lock is turned, in degrees.
    pub fn lock_angle(&self) -> f32 {
        self.lock_angle
    }

    /// Lets the player turn something for some time. The pick stays where it is while the lock is turned.
    pub fn turn(&mut self, turn: Turn, seconds: f32, is_unbreakable: bool, random: &mut Random) -> Vec<Effect> {
        let mut effects = Vec::new();
        match turn {
            Turn::PickByStick(_) | Turn::PickByMouse(_) if self.is_turned => {}
            Turn::PickByStick(x) => {
                self.turn_pick(x * x * x * self.turning.stick_speed * seconds, random, &mut effects);
            }
            Turn::PickByMouse(x) => {
                self.turn_pick(x as f32 * self.turning.mouse_speed * seconds, random, &mut effects);
            }
            Turn::Lock(strength) if strength != 0.0 => {
                if !self.is_turned {
                    self.farthest = self.farthest_angle();
                    effects.push(Effect::Sound("UILockpickingCylinderTurn"));
                }
                let step = strength.abs() * self.turning.lock_speed * seconds;
                self.turn_lock(step, seconds, is_unbreakable, random, &mut effects);
                self.is_turned = true;
            }
            Turn::Lock(_) => {
                effects.extend([Effect::Strained(false), Effect::Rumble(Motor::Strain, 0.0)]);
                self.is_turned = false;
            }
        }
        effects
    }

    /// Whether the lock goes back now, as nobody turns it.
    pub fn springs_back(&self) -> bool {
        !self.is_turned && self.lock_angle != 0.0 && !self.is_open
    }

    /// Lets the lock go back for some time.
    pub fn spring_back(&mut self, seconds: f32, is_unbreakable: bool, random: &mut Random) -> Vec<Effect> {
        let mut effects = Vec::new();
        let step = -2.0 * self.turning.lock_speed * seconds;
        self.turn_lock(step, seconds, is_unbreakable, random, &mut effects);
        effects
    }

    /// Ends what the player does, as another menu is in front.
    pub fn interrupt(&mut self) -> Vec<Effect> {
        if !std::mem::take(&mut self.is_turned) {
            return Vec::new();
        }
        vec![Effect::Strained(false), Effect::Rumble(Motor::Strain, 0.0), Effect::Rumble(Motor::Turning, 0.0)]
    }

    /// Puts a new pick into the lock, which nobody turns.
    pub fn take_new_pick(&mut self) {
        self.health = Self::NEW_PICK;
        self.is_turned = false;
    }

    /// How far the lock turns with the pick as it is.
    fn farthest_angle(&self) -> f32 {
        let distance = (self.pick_angle - self.sweet_spot.center).abs();
        let half = self.sweet_spot.length * 0.5;
        let limit = self.turning.lock_limit;
        if distance <= half {
            limit
        } else if distance <= half + self.sweet_spot.partial {
            limit + (0.0 - limit) * ((distance - half) / self.sweet_spot.partial)
        } else {
            0.0
        }
    }

    fn turn_pick(&mut self, step: f32, random: &mut Random, effects: &mut Vec<Effect>) {
        /// The pick clicks at so many places between the middle and the limit, but only one in [`CLICKS_ONE_IN`] times.
        const PLACES: f32 = 0.2;
        const CLICKS_ONE_IN: u32 = 10;

        let limit = self.turning.pick_limit;
        let distance = limit * PLACES;
        let before = self.pick_angle % distance;
        self.pick_angle -= step;
        if self.pick_angle > limit {
            self.pick_angle = limit;
        } else if self.pick_angle < -limit {
            self.pick_angle = -limit;
        }
        effects.push(Effect::PickBends(self.health * 0.01));
        effects.push(Effect::PickTurns { angle: self.pick_angle, lock_angle: self.lock_angle });

        let after = self.pick_angle % distance;
        let passes_place = step > 0.0 && before > after || step < 0.0 && after > before;
        if passes_place && random.below(CLICKS_ONE_IN) == 0 || step != 0.0 && self.last_step == 0.0 {
            effects.push(Effect::Sound("UILockpickingPickMovement"));
        }
        effects.push(Effect::ShowPickAngle(self.pick_angle));
        self.last_step = step;
    }

    fn turn_lock(
        &mut self,
        step: f32,
        seconds: f32,
        is_unbreakable: bool,
        random: &mut Random,
        effects: &mut Vec<Effect>,
    ) {
        /// The angles at which the lock squeaks.
        const SQUEAKS: [(f32, &str); 2] =
            [(30.0, "UILockpickingCylinderSqueakA"), (60.0, "UILockpickingCylinderSqueakB")];
        const TURNING_RUMBLE: f32 = 0.1;

        if self.is_open {
            return;
        }
        let (before, limit) = (self.lock_angle, self.turning.lock_limit);
        self.lock_angle += step;
        if self.lock_angle > self.farthest {
            self.lock_angle = self.farthest;
        } else if self.lock_angle < 0.0 {
            self.lock_angle = 0.0;
        }

        let angle = self.lock_angle;
        if angle == limit {
            self.is_open = true;
            effects.extend([
                Effect::Opened,
                Effect::Sound("UILockpickingUnlock"),
                Effect::Rumble(Motor::Strain, 0.0),
                Effect::Rumble(Motor::Turning, 0.0),
            ]);
        } else if angle == self.farthest {
            if before != angle {
                effects.push(Effect::Sound("UILockpickingCylinderStop"));
            }
            effects.push(Effect::Strained(true));
            self.strain(seconds, is_unbreakable, random, effects);
        } else {
            effects.push(Effect::LockTurns(angle));
            effects.push(Effect::PickTurns { angle: self.pick_angle, lock_angle: angle });
        }

        let passes = |place| angle < place && before >= place || angle > place && before <= place;
        if let Some((_, sound)) = SQUEAKS.into_iter().find(|&(place, _)| passes(place)) {
            effects.push(Effect::Sound(sound));
        }
        if angle == 0.0 && before > 0.0 {
            effects.push(Effect::Rumble(Motor::Turning, 0.0));
        } else if angle > 0.0 && (before == 0.0 || before == limit) {
            effects.push(Effect::Rumble(Motor::Turning, TURNING_RUMBLE));
        }
        effects.push(Effect::ShowLockAngle(angle));
    }

    /// Forces the pick, as the lock does not turn any further.
    fn strain(&mut self, seconds: f32, is_unbreakable: bool, random: &mut Random, effects: &mut Vec<Effect>) {
        if !is_unbreakable {
            if self.seconds_until_break == 0.0 {
                self.health = 0.0;
            } else {
                self.health -= Self::NEW_PICK / self.seconds_until_break * seconds;
            }
        }
        if self.health > Self::NEW_PICK {
            self.health = Self::NEW_PICK;
        } else if self.health < 0.0 || self.health.is_nan() {
            self.health = 0.0;
        }
        effects.push(Effect::Worn(self.health));
        if self.health == 0.0 {
            effects.extend([
                Effect::Strained(false),
                Effect::Sound("UILockpickingPickBreak"),
                Effect::Breaks,
                Effect::Rumble(Motor::Turning, 0.0),
                Effect::Rumble(Motor::Strain, 0.0),
                Effect::Broke,
            ]);
            self.pick_angle = 0.0;
            self.health = Self::NEW_PICK;
        } else {
            self.tremble(random, effects);
        }
    }

    /// Shows that the pick is strained: both move a little around where they are, and the gamepad the more, the sooner the
    /// pick breaks.
    fn tremble(&self, random: &mut Random, effects: &mut Vec<Effect>) {
        const STRONGEST: f32 = 0.8;
        const WEAKER_IF_NEW: f32 = 0.7;

        let angle = random.unit() * 4.0 - 2.0 + self.pick_angle;
        effects.push(Effect::PickTurns { angle, lock_angle: self.lock_angle });
        let lock_angle = if self.lock_angle == 0.0 {
            random.unit() * 8.0 + self.lock_angle
        } else {
            random.unit() + (self.lock_angle - 0.5)
        };
        effects.push(Effect::LockTurns(lock_angle));
        effects.push(Effect::Rumble(Motor::Strain, STRONGEST - self.health * 0.01 * WEAKER_IF_NEW));
    }
}
