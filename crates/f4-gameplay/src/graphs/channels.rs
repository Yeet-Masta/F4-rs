//! What the graph of somebody is told in each frame: how fast they go and turn, where they look, and what else changes
//! all the time.
//!
//! Each [`Channel`] is for one variable of the graph. Some remember what they said last, to let it change slowly or to
//! notice that somebody starts or stops. These moments are [`Moment`]s, each of which is an action of the game that an idle
//! can belong to.

mod smoothed;
mod steps;

use f4_animation::{
    graph::Graph,
    speeds::{Change, Contour, SpeedLimits},
};
use f4_core::settings::settings;

use self::{
    smoothed::{Circling, Smoothed, Sum},
    steps::{Direction, Speed, Turn},
};

/// A factor that the game has for this, which is the last bit smaller than the nearest one.
const DEGREES_PER_RADIAN: f32 = 57.295_776;

settings! {
    /// How fast what the graph is told follows what somebody does.
    pub struct ChannelSettings {
        /// The most that turns and speeds change in a second.
        fastest: f32 = Ini("fRotationSpeedDeltaSmoothedMaxSpeed:Animation", 150.0),
        /// How much faster that gets in a second.
        acceleration: f32 = Ini("fRotationSpeedDeltaSmoothedMaxAcceleration:Animation", 5.0),
        /// In how many seconds they get to 0 when somebody stops.
        fade_out: f32 = Ini("fRotationSpeedBlendOutTime:Animation", 1.5),
        /// The most that the speed of the player changes in a second, as their own eyes see it.
        own_fastest: f32 = Ini("fPlayerFirstSpeedDeltaSmoothedMaxSpeed:Animation", 1000.0),
        /// How much faster that gets in a second.
        own_acceleration: f32 = Ini("fPlayerFirstSpeedDeltaSmoothedMaxAcceleration:Animation", 10.0),
        /// In how many seconds it gets to 0 when the player stops.
        own_fade_out: f32 = Ini("fPlayerFirstSpeedBlendOutTime:Animation", 0.25),
        /// The most that the direction of the player changes in a second, in whole turns.
        direction_fastest: f32 = Ini("fDirectionSmoothedMaxSpeed:Animation", 0.25),
        /// How much faster that gets in a second.
        direction_acceleration: f32 = Ini("fDirectionSmoothedAcceleration:Animation", 2.0),
        /// How far looking aside moves the Pip-Boy at most.
        aside_most: f32 = Ini("fControllerXMax:Animation", 0.5),
        /// How far looking up or down moves the Pip-Boy at most.
        up_most: f32 = Ini("fControllerYMax:Animation", 0.5),
        /// How fast looking aside moves the Pip-Boy.
        aside_speed: f32 = Ini("fControllerXSpeed:Animation", 0.9),
        /// How fast looking up or down moves the Pip-Boy.
        up_speed: f32 = Ini("fControllerYSpeed:Animation", 1.0),
        /// How much slower that is while the player aims.
        aiming_factor: f32 = Ini("fControllerIronSightMult:Animation", 0.45),
        /// Where the Pip-Boy is from side to side if the player does not look around.
        aside_rest: f32 = Ini("fControllerXOffset:Animation", 0.5),
        /// Where it is up and down.
        up_rest: f32 = Ini("fControllerYOffset:Animation", 0.5),
        /// How much slower looking up and down is than looking aside.
        pitch_factor: f32 = Ini("fPitchSpeedRatio:Controls", 0.5625),
        /// Whether the speed is chosen so that the legs keep up with the ground.
        uses_contours: bool = Ini("bUseContoursToControlSpeeds:Animation", true),
    }
}

/// What holds somebody up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// Whether they stand on something.
    pub is_supported: bool,
    /// Whether that is a stair.
    pub is_on_stairs: bool,
    /// How level the ground is: 1 if it is, and 0 if it is a wall.
    pub level: f32,
}

/// What the player does with the stick or the mouse for looking around, and only the player has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Looking {
    /// How far the stick is off its center, aside and up, from -1 to 1.
    pub input: [f32; 2],
    /// The same after what the settings of the player make of it.
    pub scaled_input: [f32; 2],
    /// Whether they aim along their weapon.
    pub is_aiming: bool,
}

/// What somebody does in this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    /// How fast they want to go, in units in a second. This is 0 for somebody who rides.
    pub speed: f32,
    /// Where to, seen from where they look, in radians. A right angle is to the right.
    pub direction: f32,
    /// How far they look down, in radians.
    pub pitch: f32,
    /// How far they lean, in radians.
    pub roll: f32,
    /// How fast they turn to the right, in radians in a second.
    pub turn: f32,
    /// How fast their pitch changes, in radians in a second.
    pub pitch_turn: f32,
    /// How fast the animations of the weapons in the right hand and in the left one play.
    pub weapon_speeds: [f32; 2],
    /// Whether they want to block.
    pub wants_to_block: bool,
    /// How fast time passes for them, which V.A.T.S. changes.
    pub time_factor: f32,
    /// Nothing for somebody without a body in the world of physics.
    pub footing: Option<Footing>,
    /// Whether their graph has to go on with the speed, direction and turn that it has.
    pub keeps_moving: bool,
    /// Whether their graph is not to hear that they stop.
    pub stops_quietly: bool,
    /// How large they are.
    pub scale: f32,
    /// Where the player wants to look. Nobody else needs it.
    pub looking: Looking,
}

/// Something that somebody begins to do, for which their graph can have an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Moment {
    /// They begin to go: `ActionMoveStart`.
    Start,
    /// They stop: `ActionMoveStop`.
    Stop,
    /// `ActionTurnRight`.
    TurnRight,
    /// `ActionTurnLeft`.
    TurnLeft,
    /// `ActionTurnStop`.
    TurnStop,
    /// They went back or aside until now: `ActionMoveForward`.
    Forward,
    /// They went ahead until now: `ActionMoveBackward`.
    Backward,
    /// `ActionMoveLeft`.
    Left,
    /// `ActionMoveRight`.
    Right,
}

/// What comes of telling a graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// What somebody begins to do, in order.
    pub moments: Vec<Moment>,
    /// What else has to be told to the graph so that the legs keep up with the ground.
    pub changes: Vec<Change>,
}

/// A frame, as far as channels are concerned.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// How long it is, in seconds.
    pub seconds: f32,
    /// How fast the legs of what plays now go. Only asked for if the graph moves its legs by itself.
    pub contour: Option<&'a Contour>,
    /// What was last told to the graph because of that.
    pub last_changes: &'a [Change],
    /// How much faster or slower animations can play.
    pub limits: &'a SpeedLimits,
    /// How fast the graph follows.
    pub settings: &'a ChannelSettings,
}

/// Left or right, and up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Aside,
    Up,
}

/// A hand that holds a weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hand {
    Right,
    Left,
}

/// What a variable says.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Direction(Direction),
    DirectionInDegrees(Direction),
    Speed(Speed),
    Pitch,
    Roll,
    Turn(Turn),
    PitchTurn,
    WeaponSpeed(Hand),
    WantsToBlock,
    Seconds,
    IsSupported,
    Level,
    IsOnStairs,
    SmoothTurn(Smoothed),
    SmoothSpeed(Smoothed),
    SmoothPitchTurn(Smoothed),
    OwnSpeed(Smoothed),
    SmoothDirection(Circling),
    Sum(Axis, Sum),
    SmoothLook(Axis, Smoothed),
    Look(Axis),
}

/// A variable of a graph with what it says.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Channel {
    variable: &'static str,
    kind: Kind,
}

/// A value for a variable.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Real(f32),
    Whole(i32),
}

/// Everything that the graph of somebody is told in each frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Channels(Vec<Channel>);

/// What everybody's graph is told, in order.
const OF_PEOPLE: [(&str, Kind); 16] = [
    ("Direction", Kind::Direction(Direction::NEW)),
    ("Speed", Kind::Speed(Speed::NEW)),
    ("Pitch", Kind::Pitch),
    ("Roll", Kind::Roll),
    ("TurnDelta", Kind::Turn(Turn::NEW)),
    ("PitchDelta", Kind::PitchTurn),
    ("weaponSpeedMult", Kind::WeaponSpeed(Hand::Right)),
    ("leftWeaponSpeedMult", Kind::WeaponSpeed(Hand::Left)),
    ("iWantBlock", Kind::WantsToBlock),
    ("TimeDelta", Kind::Seconds),
    ("bCCSupport", Kind::IsSupported),
    ("fCCNormDotUp", Kind::Level),
    ("bCCOnStairs", Kind::IsOnStairs),
    ("TurnDeltaSmoothed", Kind::SmoothTurn(Smoothed::NEW)),
    ("SpeedSmoothed", Kind::SmoothSpeed(Smoothed::NEW)),
    ("DirectionDegrees", Kind::DirectionInDegrees(Direction::NEW)),
];

/// What the graphs of the player are told after that.
const OF_PLAYER: [(&str, Kind); 9] = [
    ("PitchDeltaSmoothed", Kind::SmoothPitchTurn(Smoothed::NEW)),
    ("DirectionSmoothed", Kind::SmoothDirection(Circling::NEW)),
    ("FirstPersonSpeedSmoothed", Kind::OwnSpeed(Smoothed::NEW)),
    ("fControllerXSum", Kind::Sum(Axis::Aside, Sum::NEW)),
    ("fControllerYSum", Kind::Sum(Axis::Up, Sum::NEW)),
    ("fControllerYSmoothed", Kind::SmoothLook(Axis::Up, Smoothed::NEW)),
    ("fControllerXSmoothed", Kind::SmoothLook(Axis::Aside, Smoothed::NEW)),
    ("fControllerXRaw", Kind::Look(Axis::Aside)),
    ("fControllerYRaw", Kind::Look(Axis::Up)),
];

impl Axis {
    fn of(self, [aside, up]: [f32; 2]) -> f32 {
        match self {
            Self::Aside => aside,
            Self::Up => up,
        }
    }
}

impl Channels {
    /// The channels for somebody with these graphs, of which the first one runs now. They are only told what one of them has
    /// a variable for, and nobody notices that somebody starts or stops if there is none for that.
    #[must_use]
    pub fn new(moving: &Moving, graphs: &[Graph], is_player: bool) -> Self {
        let of_player = if is_player { &OF_PLAYER[..] } else { &[] };
        let is_known = |variable| graphs.iter().any(|graph| graph.integer(variable).is_some());
        let all = OF_PEOPLE.iter().chain(of_player).filter(|(variable, _)| is_known(variable));
        let mut channels = Self(all.map(|&(variable, kind)| Channel { variable, kind }).collect());
        if let Some(graph) = graphs.first() {
            channels.restart(moving, graph);
        }
        channels
    }

    /// The variables that they set, in order.
    pub fn variables(&self) -> impl Iterator<Item = &'static str> {
        self.0.iter().map(|channel| channel.variable)
    }

    /// Lets all channels begin with what the graph and somebody have now, as after a save is loaded.
    pub fn restart(&mut self, moving: &Moving, graph: &Graph) {
        for channel in &mut self.0 {
            channel.kind.restart(moving, graph);
        }
    }

    /// Tells the graph what somebody does in this frame.
    pub fn tell(&mut self, moving: &Moving, graph: &mut Graph, frame: &Frame) -> Told {
        let mut told = Told::default();
        // All are asked before any is set, as the original does.
        let values: Vec<_> =
            self.0.iter_mut().map(|channel| channel.kind.value(moving, graph, frame, &mut told)).collect();
        for (channel, value) in self.0.iter().zip(values) {
            match value {
                Value::Real(value) => graph.set_real(channel.variable, value),
                Value::Whole(value) => graph.set_integer(channel.variable, value),
            };
        }
        told
    }
}

/// Whether a variable of the graph says yes. One that it does not have says no.
fn says(graph: &Graph, variable: &str) -> bool {
    graph.integer(variable).is_some_and(|value| value != 0)
}

impl Kind {
    fn value(&mut self, moving: &Moving, graph: &Graph, frame: &Frame, told: &mut Told) -> Value {
        let Frame { seconds, settings, .. } = *frame;
        let yes_or_no = |is_true: bool| Value::Whole(is_true.into());
        Value::Real(match self {
            Self::Direction(direction) => direction.part_of_turn(moving, graph, told),
            Self::DirectionInDegrees(direction) => direction.degrees(moving, graph),
            Self::Speed(speed) => speed.next(moving, graph, frame, told),
            Self::Pitch => moving.pitch * DEGREES_PER_RADIAN,
            Self::Roll => moving.roll * DEGREES_PER_RADIAN,
            Self::Turn(turn) => turn.next(moving, graph, told),
            Self::PitchTurn => moving.pitch_turn * DEGREES_PER_RADIAN,
            Self::WeaponSpeed(Hand::Right) => moving.weapon_speeds[0],
            Self::WeaponSpeed(Hand::Left) => moving.weapon_speeds[1],
            Self::WantsToBlock => return yes_or_no(moving.wants_to_block),
            Self::Seconds => moving.time_factor * seconds,
            Self::IsSupported => return yes_or_no(moving.footing.is_some_and(|footing| footing.is_supported)),
            Self::IsOnStairs => return yes_or_no(moving.footing.is_some_and(|footing| footing.is_on_stairs)),
            Self::Level => moving.footing.map_or(1.0, |footing| footing.level),
            Self::SmoothTurn(smoothed) => smoothed.next(moving.degrees_turned(), smoothed::usual(settings), seconds),
            Self::SmoothSpeed(smoothed) => {
                smoothed.next(moving.speed * smoothed.scale, smoothed::usual(settings), seconds)
            }
            Self::SmoothPitchTurn(smoothed) => {
                smoothed.next(moving.pitch_turn * DEGREES_PER_RADIAN, smoothed::usual(settings), seconds)
            }
            Self::OwnSpeed(smoothed) => smoothed.next(moving.speed * smoothed.scale, smoothed::own(settings), seconds),
            Self::SmoothDirection(circling) => circling.next(moving.direction, settings, seconds),
            Self::Sum(axis, sum) => sum.next(*axis, moving.looking, says(graph, PIP_BOY_IS_UP), settings, seconds),
            Self::SmoothLook(axis, smoothed) => {
                let input = axis.of(moving.looking.input);
                let wanted = smoothed.look(input, says(graph, PIP_BOY_IS_UP));
                smoothed.next(wanted, smoothed::usual(settings), seconds)
            }
            Self::Look(axis) => axis.of(moving.looking.scaled_input) * 100.0,
        })
    }

    fn restart(&mut self, moving: &Moving, graph: &Graph) {
        match self {
            Self::Direction(direction) | Self::DirectionInDegrees(direction) => direction.restart(graph),
            Self::Speed(speed) => speed.restart(moving, graph),
            Self::Turn(turn) => turn.restart(graph),
            Self::SmoothTurn(smoothed) => smoothed.restart(moving.degrees_turned()),
            Self::SmoothPitchTurn(smoothed) => smoothed.restart(moving.pitch_turn * DEGREES_PER_RADIAN),
            Self::SmoothSpeed(smoothed) | Self::OwnSpeed(smoothed) => smoothed.scale = scale_of(moving),
            Self::SmoothDirection(circling) => circling.restart(),
            Self::Sum(_, sum) => *sum = Sum::NEW,
            Self::SmoothLook(axis, smoothed) => {
                let wanted = smoothed.look(axis.of(moving.looking.input), says(graph, PIP_BOY_IS_UP));
                smoothed.restart(wanted);
            }
            Self::Pitch
            | Self::Roll
            | Self::PitchTurn
            | Self::WeaponSpeed(_)
            | Self::WantsToBlock
            | Self::Seconds
            | Self::IsSupported
            | Self::Level
            | Self::IsOnStairs
            | Self::Look(_) => {}
        }
    }
}

/// The variable that says that the player looks at the Pip-Boy.
const PIP_BOY_IS_UP: &str = "pipboyUp";

/// How large somebody is, or 1 if that makes no sense.
fn scale_of(moving: &Moving) -> f32 {
    if moving.scale >= f32::EPSILON { moving.scale } else { 1.0 }
}

impl Moving {
    /// How fast they turn to the left, in degrees in a second.
    pub(super) fn degrees_turned(&self) -> f32 {
        -(DEGREES_PER_RADIAN * self.turn)
    }
}
