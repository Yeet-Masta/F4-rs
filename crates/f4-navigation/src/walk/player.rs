//! Steering of the player: what the hands want becomes a step.
//!
//! Unlike in [`steering`](super::steering), nobody plans a way here. The player says in each frame how fast and in which
//! direction they want to go, and the body follows at once or a little smoothed.

use std::f32::consts::PI;

use f4_core::settings::settings;
use glam::Vec3;

use super::{
    Body, Motion, Step,
    angles::wrapped,
    choice::{Animations, ChoiceSettings, play_transition},
    correction::Nudge,
    saved::{Archive, Saved},
    smoothing::{steer, within},
    speed::{self, SLOWEST, SLOWEST_TURN, braked_turn, walking},
    steering::Blend,
    transitions::{Gait, Purpose, Request, Side, Toward, Transition, Wanted},
};

settings! {
    /// How the player steers.
    pub struct PlayerSettings {
        /// Whether animations are played for starting, stopping and turning.
        plays_transitions: bool = Ini("bDoPlayerControlsPickIdle:Controls", true),
        /// From how many degrees on a turn needs an animation.
        turn_threshold: f32 = Ini("fDefaultAngleThreshold:Controls", 60.0),
        /// From which part of the walking speed on starting needs an animation.
        start_threshold: f32 = Ini("fDefaultWalkSpeedPercentageThreshold:Controls", 0.4),
        /// Factor for how fast a turn can get slower, in parts of the fastest turn.
        turn_acceleration: f32 = Ini("fThirdPersonAngularAccelerationMult:Controls", 1.5),
        /// By how many degrees per second the player can go on turning while an animation turns them.
        extra_turn: f32 = Ini("fThirdPersonTransitionExtraAngularSpeed", 90.0),
        /// Factor for getting faster from walking on, for those who have to walk before they run.
        walking_acceleration: f32 = Ini("fAccelerationDampeningMult:Controls", 1.0),
    }
}

/// What the hands want.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// Where to go, seen from the body.
    pub direction: Vec3,
    /// How fast, where 1 is walking and 2 is running.
    pub pace: f32,
    /// How fast to turn, in parts of the fastest turn.
    pub turn: Vec3,
    /// Where to look in the world.
    pub facing: Vec3,
}

/// How the player moves, or wants to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    /// How they go and turn.
    pub step: Step,
    /// Where they look in the world.
    pub facing: Vec3,
}

/// How a player can be steered at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Manner {
    /// Whether one sees their whole body.
    pub is_third_person: bool,
    /// Whether animations move them from standing to walking and into another direction.
    pub has_transitions: bool,
    /// Whether they hold a weapon ready.
    pub is_ready_to_fight: bool,
    /// Whether they get slower before the end of a turn.
    pub smooths_turns: bool,
    /// Factor for how fast a turn can get slower.
    pub turn_acceleration: f32,
    /// How much faster and slower they get in a second, if they do not do so at once.
    pub smoothing: Option<[f32; 2]>,
    /// Whether they have to walk before they can run.
    pub walks_before_running: bool,
}

/// The player, as far as steering has to ask them.
pub trait Player {
    /// What the hands want, if they can want anything now.
    fn wish(&mut self) -> Option<Wish>;

    /// How they can be steered.
    fn manner(&self) -> Manner;

    /// Changes what the player wants to what they can do, such as when they carry too much.
    fn restrict(&mut self, now: &Drive, wanted: &mut Drive, seconds: f32);

    /// Changes the step after it was smoothed.
    fn finish(&mut self, now: &Drive, step: &mut Step);
}

/// What the hands decide. An animation does the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Control {
    /// Everything.
    #[default]
    Whole,
    /// Where the player looks.
    Looking,
    /// How far up and down the player looks.
    Pitch,
}

/// The player who steers. All times are in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerSteering {
    /// What the hands decide.
    pub control: Control,
    /// Factor for how fast the player gets faster and slower, if that is smoothed.
    pub smoothing: f32,
    /// The change for which an animation played last.
    transition: Transition,
    /// Where that one leads the player, as a heading in the world.
    animated_heading: f32,
    /// Where the player wants to look, as a heading in the world.
    heading: f32,
    /// How long it takes until another animation can interrupt one.
    until_next: f32,
    /// How long it takes until any animation can begin.
    pause: f32,
    /// How long a player goes on running who let go.
    until_slower: f32,
    /// How long a player who stood waits before they walk, as they could want to run.
    until_start: f32,
    /// How long they get slower more quickly.
    quick_stop: f32,
    /// How long it takes until the legs can blend into another direction again.
    until_blend: f32,
    /// Whether the next step is smoothed.
    is_smooth: bool,
    /// Whether an animation was chosen that has not begun.
    waits: bool,
    /// Whether the last one did not begin. Then none is looked for in the next frame.
    has_failed: bool,
}

/// Who wants to go slower walks. Otherwise they want to run.
const WALKING_PACE: f32 = 1.5;

/// A change that the player wants.
#[derive(Clone, Copy, Debug)]
struct Change {
    now: Drive,
    wanted: Drive,
    /// How far they want to turn.
    turn: f32,
    /// Whether an animation for the last change plays.
    is_playing: bool,
}

impl PlayerSteering {
    /// A player who stands. `smoothing` is usually 1.
    pub fn new(control: Control, smoothing: f32) -> Self {
        Self { control, smoothing, ..Self::default() }
    }

    /// Goes on after something else has moved the player. From now on the hands decide about `control`.
    pub fn resume(&mut self, control: Control, animations: &mut impl Animations) {
        self.control = control;
        self.follow_animation(animations);
    }

    /// What the player does in a frame, and whether the legs have to blend into another direction.
    pub fn next<A: Animations>(
        &mut self,
        body: &Body,
        player: &mut impl Player,
        animations: &mut A,
        seconds: f32,
        (settings, choice): (&PlayerSettings, &ChoiceSettings),
    ) -> (Step, Option<Blend>) {
        let manner = player.manner();
        let now = Drive { step: Step { motion: body.motion, turn: body.turn }, facing: body.angles };
        let is_playing = self.follow_animation(animations);

        let mut wanted = now;
        wanted.step.motion.speed = 0.0;
        if let Some(wish) = player.wish() {
            wanted = self.wanted(wish, body, &now, &manner, is_playing, seconds);
        }
        player.restrict(&now, &mut wanted, seconds);

        self.is_smooth = true;
        self.heading = wanted.facing.z;
        let turn = wrapped(wanted.facing.z - body.angles.z);
        let change = Change { now, wanted, turn, is_playing };
        let (mut plays, mut blend) = (false, None);
        if manner.has_transitions && self.control == Control::Whole && !self.has_failed {
            plays = self.change(&change, body, animations, (settings, choice));
            self.until_next -= seconds;
            self.pause -= seconds;
            if !plays && manner.is_ready_to_fight && !is_playing {
                blend = self.blend(&change);
            }
        } else {
            self.has_failed = false;
        }
        self.until_blend -= seconds;

        let mut step = wanted.step;
        if manner.smooths_turns {
            step.turn.z = self.smooth_turn(&change, body, &manner, seconds, settings);
        }
        let moves_freely = !self.waits && !plays;
        if self.is_smooth
            && moves_freely
            && self.smoothing > 0.0
            && let Some([faster, slower]) = manner.smoothing
            && faster > 0.0
            && slower > 0.0
        {
            step.motion = self.smooth(&change, body, [faster, slower], manner.walks_before_running, seconds, settings);
        }
        player.finish(&now, &mut step);
        (if moves_freely { self.control.part(step) } else { now.step }, blend)
    }

    /// Looks whether the animation for the last change has begun, or whether it ended. Gives whether one plays.
    fn follow_animation(&mut self, animations: &mut impl Animations) -> bool {
        /// How long the next one has to wait after one that did not begin.
        const AFTER_FAILURE: f32 = 0.01;
        if !self.waits || animations.is_waiting() {
            return animations.is_playing();
        }
        self.waits = false;
        animations.forget();
        let is_playing = animations.is_playing();
        if !is_playing {
            self.until_next = AFTER_FAILURE;
            self.has_failed = true;
        }
        is_playing
    }

    /// What the hands want, as speeds that the player can have.
    fn wanted(
        &mut self,
        mut wish: Wish,
        body: &Body,
        now: &Drive,
        manner: &Manner,
        is_playing: bool,
        seconds: f32,
    ) -> Drive {
        self.wait_to_start(&mut wish, body, manner, is_playing, seconds);
        let mut speed = speed::at_pace(&body.speeds, wish.pace);
        if manner.has_transitions && !manner.is_ready_to_fight && self.goes_on(&mut wish, body, seconds) {
            speed = body.motion.speed;
        }
        let speed = if speed > 0.0 && body.is_sprinting {
            speed::sprinting(&body.speeds)
        } else {
            speed::in_direction(&body.speeds, super::angles::direction(wish.direction) * speed)
        };
        let direction = if wish.pace == 0.0 { now.step.motion.direction } else { wish.direction };
        let turn = wish.turn * body.fastest_turn();
        Drive { step: Step { motion: Motion { direction, speed }, turn }, facing: wish.facing }
    }

    /// Lets a player who stands wait a little before they walk. If they want to run until then, they start at once.
    fn wait_to_start(&mut self, wish: &mut Wish, body: &Body, manner: &Manner, is_playing: bool, seconds: f32) {
        const DELAY: f32 = 0.2;
        if !(wish.pace > 0.0 && body.motion.speed == 0.0 && !is_playing && manner.is_third_person) {
            self.until_start = DELAY;
        } else if self.until_start > 0.0 {
            self.until_start -= seconds;
            if wish.pace < WALKING_PACE {
                wish.pace = 0.0;
                wish.facing = body.angles;
            } else {
                self.until_start = 0.0;
            }
        }
    }

    /// Whether a player who runs goes on as fast as now for a little, although they want to go slower. They could only turn
    /// the stick to the other side.
    fn goes_on(&mut self, wish: &mut Wish, body: &Body, seconds: f32) -> bool {
        const DELAY: f32 = 0.15;
        if wish.pace == 0.0 && self.until_slower > 0.0 {
            self.until_slower *= 0.5;
        }
        if wish.pace >= WALKING_PACE || body.motion.speed <= speed::at_pace(&body.speeds, WALKING_PACE) {
            self.until_slower = DELAY;
            return false;
        }
        if self.until_slower <= 0.0 {
            self.until_slower = 0.0;
            return false;
        }
        self.until_slower -= seconds;
        wish.facing = body.angles;
        true
    }

    /// Plays an animation for a change that needs one, or ends the one that plays. Gives whether one was chosen.
    fn change<A: Animations>(
        &mut self,
        change: &Change,
        body: &Body,
        animations: &mut A,
        (settings, choice): (&PlayerSettings, &ChoiceSettings),
    ) -> bool {
        if !settings.plays_transitions || animations.is_waiting() {
            return false;
        }
        let [now, wanted] = [change.now, change.wanted].map(|drive| drive.step.motion.speed);
        let slowest = walking(&body.speeds) * settings.start_threshold;
        let is_change = change.turn.abs() > settings.turn_threshold.to_radians() || wanted > slowest && now < slowest;
        if !is_change {
            if change.is_playing {
                self.end_early(wanted, body, animations);
            }
            return false;
        }
        let plays = self.play(change, body, animations, choice);
        self.waits |= plays;
        plays
    }

    fn play<A: Animations>(
        &mut self,
        change: &Change,
        body: &Body,
        animations: &mut A,
        choice: &ChoiceSettings,
    ) -> bool {
        /// How many seconds a player cannot be animated after they turned around while they went backward.
        const PAUSE: f32 = 1.0;
        /// How many seconds an animation plays at least.
        const LEAST: f32 = 0.35;
        /// The same for turning around while one runs.
        const LEAST_AROUND: f32 = 0.6;
        /// How far the wanted heading has to change for another animation, in radians.
        const OTHER_HEADING: f32 = 0.7;
        let Change { now, wanted, turn, is_playing } = *change;
        let mut request = Request {
            purpose: Purpose::Transition,
            velocity: now.step.motion.velocity(),
            turn: now.step.turn,
            wanted: Wanted {
                turned_by: Vec3::new(0.0, 0.0, turn),
                velocity: wanted.step.motion.velocity(),
                ..Wanted::default()
            },
            speeds: body.speeds,
            is_quick_turn: false,
            is_corrected: true,
        };
        let mut transition = Transition::of(&request);
        let turns_around = transition.to.toward == Toward::TurnAround;
        let turns_while_running = turns_around && transition.from.gait == Gait::Running;
        if turns_while_running {
            transition.to.gait = Gait::Running;
            request.wanted.velocity = Motion { speed: now.step.motion.speed, ..wanted.step.motion }.velocity();
        }
        if turns_around && transition.from.side == Side::Back {
            self.pause = PAUSE;
        }

        let other_heading = wrapped(wanted.facing.z - self.animated_heading).abs() > OTHER_HEADING;
        let is_new = !is_playing || transition.to.gait != self.transition.to.gait || other_heading;
        let can_play = self.pause < 0.0 && (self.until_next < 0.0 || !is_playing);
        if !(can_play && is_new && transition.is_change() && play_transition(animations, &request, body, choice)) {
            return false;
        }
        self.until_next = if turns_while_running { LEAST_AROUND } else { LEAST };
        self.transition = transition;
        self.animated_heading = wanted.facing.z;
        true
    }

    /// Ends an animation if the player stops, or if they want to run while it leads to walking.
    fn end_early(&mut self, wanted: f32, body: &Body, animations: &mut impl Animations) {
        /// How many seconds it takes to blend into the usual animations.
        const BLEND: f32 = 0.2;
        /// The same after turning around while one runs.
        const BLEND_AROUND: f32 = 0.4;
        /// How many seconds the player gets slower quickly.
        const QUICK_STOP: f32 = 0.1;
        let Transition { from, to } = self.transition;
        let seconds = if wanted < SLOWEST {
            let turns_around = from.gait == Gait::Running && to.toward == Toward::TurnAround;
            if turns_around && self.until_next > 0.0 {
                return;
            }
            if turns_around { BLEND_AROUND } else { BLEND }
        } else if from.gait == Gait::Standing
            && to.gait == Gait::Walking
            && (speed::running(&body.speeds) + walking(&body.speeds)) * 0.5 < wanted
        {
            BLEND
        } else {
            return;
        };
        animations.stop(seconds);
        self.is_smooth = false;
        self.quick_stop = QUICK_STOP;
        self.until_next = 0.0;
    }

    /// Lets the legs blend into another direction, for a player who looks elsewhere than they go.
    fn blend(&mut self, change: &Change) -> Option<Blend> {
        /// The smallest turn of the legs for it, in radians.
        const LEAST: f32 = 0.707;
        const QUICK_STOP: f32 = 0.05;
        const PAUSE: f32 = 0.3;
        let [from, to] = [change.now, change.wanted].map(|drive| drive.step.motion.direction.z);
        if self.waits || self.until_blend > 0.0 || wrapped(from - to).abs() <= LEAST {
            return None;
        }
        self.is_smooth = false;
        self.quick_stop = QUICK_STOP;
        self.until_blend = PAUSE;
        Some(Blend { from, to })
    }

    fn smooth_turn(
        &self,
        change: &Change,
        body: &Body,
        manner: &Manner,
        seconds: f32,
        settings: &PlayerSettings,
    ) -> f32 {
        let turn = change.wanted.step.turn.z;
        if turn.abs() <= SLOWEST_TURN {
            return 0.0;
        }
        // As in the original, where the sum loses the last digits of the angle.
        let angle = body.angles.z + change.turn - body.angles.z;
        let acceleration = manner.turn_acceleration * body.fastest_turn().z * settings.turn_acceleration;
        braked_turn(turn, angle, acceleration, seconds)
    }

    /// Gets faster and slower bit by bit.
    fn smooth(
        &mut self,
        change: &Change,
        body: &Body,
        [faster, slower]: [f32; 2],
        walks_before_running: bool,
        seconds: f32,
        settings: &PlayerSettings,
    ) -> Motion {
        /// How many times faster a player stops for a short time.
        const QUICKLY: f32 = 5.0;
        let [now, wanted] = [change.now, change.wanted].map(|drive| {
            let Motion { direction, speed } = drive.step.motion;
            Motion { direction: Vec3::new(0.0, 0.0, direction.z), speed }
        });
        let mut acceleration = faster * self.smoothing;
        let mut deceleration = slower * self.smoothing;
        if self.quick_stop > 0.0 {
            self.quick_stop -= seconds;
            deceleration *= QUICKLY;
        }
        let walking = walking(&body.speeds);
        if walks_before_running && wanted.speed >= walking && now.speed >= walking {
            acceleration *= settings.walking_acceleration;
        }
        steer(now, wanted, acceleration, deceleration, seconds)
    }

    /// How far the player goes on turning in a frame while an animation turns them elsewhere.
    pub fn turn_further(&mut self, animations: &mut impl Animations, seconds: f32, settings: &PlayerSettings) -> Nudge {
        if !self.follow_animation(animations) {
            return Nudge::default();
        }
        let most = settings.extra_turn * (PI / 180.0) * seconds;
        let turn = within(wrapped(self.heading - self.animated_heading), most);
        self.animated_heading += turn;
        Nudge { translation: Vec3::ZERO, rotation: Vec3::new(0.0, 0.0, turn) }
    }
}

impl Saved for PlayerSteering {
    fn visit(&mut self, archive: &mut impl Archive) {
        /// Before this version, the original read a factor and did not use it.
        const WITH_SMOOTHING: u32 = 9;
        /// Older versions have a byte here that nobody uses now.
        const WITHOUT_FLAG: u32 = 33;
        /// The oldest ones have two.
        const WITHOUT_SECOND_FLAG: u32 = 2;
        self.control.visit(archive);
        archive.number(&mut self.smoothing);
        let version = archive.version();
        if version < WITH_SMOOTHING {
            self.smoothing = 1.0;
        }
        for since in [WITHOUT_FLAG, WITHOUT_SECOND_FLAG] {
            if version < since {
                archive.flag(&mut false);
            }
        }
    }
}

impl Control {
    /// The part of a step that the hands decide.
    fn part(self, step: Step) -> Step {
        let Step { motion: Motion { direction, speed }, turn } = step;
        let [pitch, pitching] = [direction, turn].map(|angles| Vec3::new(angles.x, 0.0, 0.0));
        let [looking, turning] = [direction, turn].map(|angles| Vec3::new(angles.x, 0.0, angles.z));
        match self {
            Self::Whole => {
                let speed = if speed >= SLOWEST { speed } else { 0.0 };
                Step { motion: Motion { direction: looking, speed }, turn: turning }
            }
            Self::Looking => Step { motion: Motion { direction: looking, speed: 0.0 }, turn: turning },
            Self::Pitch => Step { motion: Motion { direction: pitch, speed: 0.0 }, turn: pitching },
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::walk::fixtures::{OneAnimation, body};

    const FRAME: f32 = 1.0 / 60.0;

    /// Hands that want something, and a body that lets them.
    #[derive(Clone, Copy, Debug, Default)]
    struct Hands(Option<Wish>, Manner);

    impl Player for Hands {
        fn wish(&mut self) -> Option<Wish> {
            self.0
        }

        fn manner(&self) -> Manner {
            self.1
        }

        fn restrict(&mut self, _: &Drive, _: &mut Drive, _: f32) {}

        fn finish(&mut self, _: &Drive, _: &mut Step) {}
    }

    fn step(steering: &mut PlayerSteering, body: &Body, mut hands: Hands, animations: &mut OneAnimation) -> Step {
        let settings = (&PlayerSettings::default(), &ChoiceSettings::default());
        steering.next(body, &mut hands, animations, FRAME, settings).0
    }

    #[test]
    fn the_body_follows_the_hands() {
        let (mut steering, mut animations) = (PlayerSteering::new(Control::Whole, 1.0), OneAnimation::default());
        let wish = Wish { pace: 2.0, turn: Vec3::Z * 0.5, ..Wish::default() };
        let hands = Hands(Some(wish), Manner::default());
        let now = step(&mut steering, &body(), hands, &mut animations);
        assert_eq!(now.motion.speed, 300.0);
        assert_eq!(step(&mut steering, &body(), Hands::default(), &mut animations).motion.speed, 0.0);

        // Smoothed, they only get a little faster in each frame.
        let smoothing = Some([600.0, 1200.0]);
        let hands = Hands(Some(wish), Manner { smoothing, ..Manner::default() });
        let now = step(&mut steering, &body(), hands, &mut animations);
        assert!((now.motion.speed - 10.0).abs() < 1e-3, "{now:?}");
    }

    #[test]
    fn who_walks_waits_whether_they_want_to_run() {
        let (mut steering, mut animations) = (PlayerSteering::new(Control::Whole, 1.0), OneAnimation::default());
        let manner = Manner { is_third_person: true, ..Manner::default() };
        let hands = |pace| Hands(Some(Wish { pace, ..Wish::default() }), manner);
        step(&mut steering, &body(), hands(0.0), &mut animations);
        // 12 frames are a fifth of a second.
        let frames = (0..60).position(|_| step(&mut steering, &body(), hands(1.0), &mut animations).motion.speed > 0.0);
        assert!(frames.is_some_and(|frames| (12..=13).contains(&frames)), "{frames:?}");
        step(&mut steering, &body(), hands(0.0), &mut animations);
        assert_eq!(step(&mut steering, &body(), hands(2.0), &mut animations).motion.speed, 300.0);
    }

    #[test]
    fn an_animation_that_does_not_begin_is_forgotten() {
        let (mut steering, mut animations) = (PlayerSteering::default(), OneAnimation::default());
        (steering.waits, animations.waits) = (true, true);
        steering.resume(Control::Looking, &mut animations);
        assert!(steering.waits && steering.control == Control::Looking);
        animations.waits = false;
        steering.resume(Control::Whole, &mut animations);
        assert!(!steering.waits && steering.has_failed);
    }
}
