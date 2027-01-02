//! What the files say about each part of a graph, which never changes while it runs.

use std::{num::NonZeroU32, sync::Arc};

use super::{
    curve::Curve,
    expression::Expression,
    names::{LocalEvent, LocalVariable},
    variables::{self, Slot},
};

/// A part of a graph by its number in a [`Family`](super::family::Family).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct LocalNode(pub u32);

/// A part of a graph.
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub name: Box<str>,
    /// The graph that it is in, by its number in the family.
    pub graph: usize,
    pub bindings: Bindings,
    pub kind: Kind,
}

/// Which numbers of a node follow variables, or variables follow them.
#[derive(Clone, Debug, Default)]
pub(super) struct Bindings {
    pub all: Box<[Binding]>,
    /// Whether at least one variable follows the node.
    pub has_output: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Binding {
    pub member: Member,
    pub source: Source,
    pub kind: variables::Kind,
    /// Whether the variable follows the node.
    pub is_output: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Source {
    Variable(LocalVariable),
    /// A property of the character, which never changes.
    Property(u32),
}

/// A number in a node that a variable can be bound to. Those of lists have their place in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Member {
    IsEnabled,
    /// How far along the line of a blend it is.
    BlendPlace,
    ChildWeight(usize),
    LayerWeight(usize),
    LayerIsOn(usize),
    Duration,
    StartPart,
    Speed,
    StartTime,
    EnforcedDuration,
    UserPart,
    /// How much of an animation is left out, at its start and at its end.
    Cropped(usize),
    Selected,
    StartState,
    CurrentState,
    IsRunning,
    /// How much of a sequence of a mesh counts, and where in it one is.
    SequencePart,
    SequenceTimePart,
    Seconds,
    LeastSeconds,
    MostSeconds,
    Input,
    Goal,
    Gain,
    Output,
    Proportional,
    Integral,
    Derivative,
    EventsBeforeSend,
    LeastEventsBeforeSend,
    Tested(usize),
    IsSendingOnTrue(usize),
    IsActive(usize),
    IsInverted(usize),
    AssignedReal(usize),
    RealToAssign(usize),
    AssignedInteger(usize),
    IntegerToAssign(usize),
    SpeedState,
    Direction,
    GoalSpeed,
    /// What something that moves bones says about it.
    BoneOutput(usize),
}

/// What a node is.
#[derive(Clone, Debug)]
pub(super) enum Kind {
    /// The graph of a file, with its first node.
    Graph {
        root: LocalNode,
    },
    /// Stands for the graph of another file. There is none if that file could not be found.
    Reference {
        graph: Option<LocalNode>,
    },
    Machine(Machine),
    /// The states that are graphs that were [added](super::Graph::add).
    Added {
        rest: LocalNode,
    },
    Clip(Clip),
    Blend(Blend),
    Layers(Layers),
    Selector(Selector),
    /// Something that plays, and something that changes it.
    Modified {
        generator: Option<LocalNode>,
        modifier: Option<LocalNode>,
    },
    /// Something that plays, and nothing that matters for what is played.
    Wrapper {
        child: Option<LocalNode>,
    },
    /// An offset for bones, from an animation that does not play itself.
    Offset {
        child: Option<LocalNode>,
        clip: Option<LocalNode>,
    },
    /// Several things that play, each for its own bones. The first one is for all others.
    Bones {
        children: Box<[LocalNode]>,
        /// The bones of each child but the first. Without a mask, a child has none.
        masks: Box<[Mask]>,
    },
    /// A blend on a circle that events can freeze.
    Cyclic(Cyclic),
    /// The pose at rest.
    Rest,
    /// An animation in the mesh.
    Sequence(Sequence),
    Transition(Transition),
    Modifiers {
        is_enabled: bool,
        modifiers: Box<[LocalNode]>,
    },
    Driven(Driven),
    Once {
        is_enabled: bool,
        at_start: Option<LocalNode>,
        at_end: Option<LocalNode>,
    },
    Modifier {
        is_enabled: bool,
        modifier: Modifier,
    },
}

/// An event that a node can send.
#[derive(Clone, Debug, Default)]
pub(super) struct Signal {
    pub event: Option<LocalEvent>,
    pub payload: Option<Payload>,
}

/// Text that comes with an event. Two with the same text are not the same.
#[derive(Clone, Debug)]
pub(super) struct Payload(pub Arc<str>);

impl PartialEq for Payload {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A state machine: one of several things plays, and events lead from one to another.
#[derive(Clone, Debug)]
pub(super) struct Machine {
    pub states: Box<[State]>,
    /// Transitions that lead away from any state.
    pub wildcards: Box<[Way]>,
    pub start: Start,
    pub start_state: i32,
    /// What happens if the machine is started again while it runs.
    pub restart: Restart,
    /// Sent whenever the state or a transition changes.
    pub changed: Signal,
    pub return_event: Option<LocalEvent>,
    pub random_event: Option<LocalEvent>,
    pub higher_event: Option<LocalEvent>,
    pub lower_event: Option<LocalEvent>,
    /// A variable that always has the number of the state.
    pub state_variable: Option<LocalVariable>,
    pub wraps_around: bool,
    pub most_transitions: usize,
}

/// How a state machine finds its first state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    Default,
    /// The one whose number is in the variable for the state.
    Variable,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Restart {
    /// Nothing changes.
    Stays,
    /// It goes back to its first state if a transition leads there.
    Transition,
    /// It goes back to its first state, with or without a transition.
    Forced,
}

#[derive(Clone, Debug)]
pub(super) struct State {
    /// The number by which transitions name it.
    pub id: i32,
    pub name: Box<str>,
    pub generator: Option<LocalNode>,
    pub is_enabled: bool,
    /// How often it is taken at random, compared with others.
    pub probability: f32,
    pub enter: Box<[Signal]>,
    pub exit: Box<[Signal]>,
    pub ways: Box<[Way]>,
    /// What others should see as the state of the whole character while this one is active.
    pub tag: Option<Tag>,
}

/// A state of the whole character. That with the highest priority counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tag {
    pub state: i32,
    pub priority: i32,
}

/// A transition to a state.
#[derive(Clone, Debug)]
pub(super) struct Way {
    /// Without one, it is taken as soon as its condition is true.
    pub event: Option<LocalEvent>,
    pub condition: Option<Condition>,
    pub effect: Option<LocalNode>,
    pub to: i32,
    /// The state of the machine within the present state that one has to be in.
    pub from_nested: i32,
    /// The state that the machine within the next state begins in.
    pub to_nested: i32,
    pub priority: i16,
    pub flags: WayFlags,
    /// When its event counts.
    pub trigger: Window,
    /// When it may begin.
    pub begin: Window,
}

bitflags::bitflags! {
    /// What is special about a [`Way`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct WayFlags: u16 {
        const HAS_TRIGGER_WINDOW = 1;
        const HAS_BEGIN_WINDOW = 1 << 1;
        /// No other transition may begin before it ends.
        const LASTS = 1 << 2;
        /// No other transition may take its place while it waits for its beginning.
        const WAITS = 1 << 3;
        /// The state changes when it ends, and not when it begins.
        const CHANGES_LATE = 1 << 4;
        const IS_DISABLED = 1 << 5;
        const IS_NO_RETURN = 1 << 6;
        const IS_NEVER_RANDOM = 1 << 7;
        const IGNORES_CONDITION = 1 << 8;
        /// It may lead from a state to the same state.
        const LEADS_TO_SELF = 1 << 9;
        /// Its event counts even if the machine is not active.
        const IS_GLOBAL = 1 << 10;
        const IS_LOCAL = 1 << 11;
        const HAS_FROM_NESTED = 1 << 12;
        const HAS_TO_NESTED = 1 << 13;
        /// It waits until what plays is so near its end that the transition just fits.
        const BEGINS_AT_END = 1 << 14;
    }
}

/// A time in which something is possible, by events or by seconds since the state was entered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Window {
    pub enter_event: Option<LocalEvent>,
    pub exit_event: Option<LocalEvent>,
    pub enter_time: f32,
    /// 0 or less stands for no end.
    pub exit_time: f32,
}

/// What has to be true for a transition. An expression without sense, for which there is none here, never is.
#[derive(Clone, Debug)]
pub(super) struct Condition(pub Option<Expression>);

/// How one thing that plays turns into another.
#[derive(Clone, Debug)]
pub(super) struct Transition {
    pub way: TransitionKind,
    /// What happens if what it leads to plays already.
    pub to_self: ToSelf,
    /// Whose events count meanwhile. Without one, the project says it.
    pub listens: Option<Listens>,
}

#[derive(Clone, Debug)]
pub(super) enum TransitionKind {
    /// Both play, and one fades into the other.
    Fade {
        duration: f32,
        /// Where what it leads to begins, as a part of its length.
        start_part: f32,
        flags: FadeFlags,
        end: FadeEnd,
        curve: Curve,
    },
    /// Something else plays between the two.
    Through { generator: Option<LocalNode>, fade_in: f32, fade_out: f32, keeps_step: bool },
}

bitflags::bitflags! {
    /// What is special about a fade.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct FadeFlags: u16 {
        /// The movement comes only from what it leads to.
        const IGNORES_OLD_MOTION = 1;
        const KEEPS_STEP = 1 << 1;
        /// The movement comes only from what it leads away from.
        const IGNORES_NEW_MOTION = 1 << 2;
    }
}

/// When a fade ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FadeEnd {
    AfterDuration,
    /// When what it leads away from ends.
    WithOld,
    /// Whichever of the two comes first.
    AtLatestWithOld,
}

/// What a transition does with something that plays already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToSelf {
    /// What repeats goes on, and everything else begins again.
    IfCyclic,
    Continue,
    Reset,
    Blend,
}

/// Whose events count during a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Listens {
    Both,
    IgnoresOld,
    IgnoresNew,
}

#[derive(Clone, Debug)]
pub(super) struct Clip {
    /// The path of the animation as the file has it.
    pub animation: Box<str>,
    /// Whether the character gets the animation for a task, such as a gesture. This is not done yet, and the pose at rest
    /// stands for it, as in the original until there is one.
    pub is_chosen_outside: bool,
    pub settings: ClipSettings,
    pub play: Play,
    pub flags: ClipFlags,
    pub triggers: Box<[Trigger]>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ClipSettings {
    pub start_time: f32,
    pub speed: f32,
    /// 0 or less stands for the length of the animation.
    pub enforced_duration: f32,
    /// Where it is, if variables say so.
    pub user_part: f32,
    /// How much of the animation is left out at its start and at its end, in seconds.
    pub cropped: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Play {
    Once,
    Repeat,
    /// A variable says where it is.
    ByUser,
    /// Forwards and backwards in turns.
    ThereAndBack,
}

bitflags::bitflags! {
    /// What is special about a clip.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct ClipFlags: u8 {
        /// The movement goes on when the animation has ended.
        const MOVES_ON = 1;
        /// Its length is one way, and not there and back.
        const HALF_IS_WHOLE = 1 << 1;
        const IS_MIRRORED = 1 << 2;
        /// The events in the animation do not count.
        const IGNORES_ANNOTATIONS = 1 << 4;
    }
}

/// An event at a time of an animation.
#[derive(Clone, Debug)]
pub(super) struct Trigger {
    pub time: f32,
    pub signal: Signal,
    /// Whether the time counts back from the end.
    pub is_from_end: bool,
    /// Whether the time counts from the start of the clip, and not of each round.
    pub is_once: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Blend {
    pub children: Box<[BlendChild]>,
    /// Where on the line between the children it is.
    pub place: f32,
    /// Where the line becomes a circle.
    pub ends: [f32; 2],
    /// The child that all others follow.
    pub leader: Option<usize>,
    pub flags: BlendFlags,
    /// Whether the child that is most like the pose of the ragdoll is the only one that counts.
    pub finds_pose: Option<FindsPose>,
}

/// The events after which a blend plays what it found, or looks for something else.
#[derive(Clone, Copy, Debug)]
pub(super) struct FindsPose {
    pub play: Option<LocalEvent>,
    pub find: Option<LocalEvent>,
}

#[derive(Clone, Debug)]
pub(super) struct BlendChild {
    pub generator: Option<LocalNode>,
    /// How much of it there is, or where on the line it is.
    pub weight: f32,
    pub motion_weight: f32,
    pub mask: Mask,
}

/// How much of each bone counts, in the order of the skeleton. Bones beyond its end, or all without one, do in full.
#[derive(Clone, Debug, Default)]
pub(super) struct Mask {
    /// That of the file.
    pub own: Option<Arc<[f32]>>,
    /// The property of the character that has one in its place.
    pub property: Option<u32>,
}

bitflags::bitflags! {
    /// What is special about a blend.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct BlendFlags: u16 {
        const KEEPS_STEP = 1;
        const IS_SMOOTH = 1 << 2;
        /// Children without weight play too.
        const KEEPS_ALL = 1 << 3;
        /// The children are on a line, and the two around a place are blended.
        const IS_LINE = 1 << 4;
        const IS_CIRCLE = 1 << 5;
        /// Bones that no child moves count as if they were at rest.
        const HAS_ALL_BONES = 1 << 6;
    }
}

#[derive(Clone, Debug)]
pub(super) struct Layers {
    pub layers: Box<[Layer]>,
    pub leader: Option<usize>,
    pub keeps_step: bool,
}

/// Something that plays over others, and that events fade in and out.
#[derive(Clone, Debug)]
pub(super) struct Layer {
    pub generator: Option<LocalNode>,
    pub weight: f32,
    pub mask: Mask,
    pub fade_in: f32,
    pub fade_out: f32,
    pub on: Option<LocalEvent>,
    pub off: Option<LocalEvent>,
    pub is_on_at_first: bool,
    pub moves: bool,
    /// Whether a fade that turns round takes its whole time.
    pub fades_fully: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Selector {
    pub generators: Box<[Option<LocalNode>]>,
    pub selected: i16,
    /// Whether the choice can change while it plays.
    pub can_change: bool,
    pub effect: Option<LocalNode>,
}

/// See [`Kind::Cyclic`].
#[derive(Clone, Debug)]
pub(super) struct Cyclic {
    pub blend: Option<LocalNode>,
    pub place: f32,
    pub freeze: Option<LocalEvent>,
    pub cross: Option<LocalEvent>,
    pub out: Option<LocalEvent>,
    pub back: Option<LocalEvent>,
}

#[derive(Clone, Debug)]
pub(super) struct Sequence {
    pub name: Box<str>,
    pub part: f32,
    /// Whether [`time_part`](Self::time_part) says where it is.
    pub is_by_part: bool,
    pub time_part: f32,
}

/// Modifiers that an event turns on and another one off.
#[derive(Clone, Copy, Debug)]
pub(super) struct Driven {
    pub is_enabled: bool,
    pub modifier: Option<LocalNode>,
    pub on: Option<LocalEvent>,
    pub off: Option<LocalEvent>,
    pub is_on_at_first: bool,
}

/// What a modifier does.
#[derive(Clone, Debug)]
pub(super) enum Modifier {
    /// Gives variables their values when it begins.
    Assign {
        reals: [Assigned<f32>; 20],
        integers: [Assigned<i32>; 4],
    },
    EveryNth {
        wanted: Option<LocalEvent>,
        sent: Signal,
        /// The most and the fewest events that dice ask for.
        count: i8,
        least: i8,
        /// How many events it always takes, unless dice say so. Variables do not change it.
        period: Option<NonZeroU32>,
    },
    AtEnd {
        sent: Signal,
    },
    /// Sends events when what it tests becomes true.
    OnTrue([OnTrue; 3]),
    TimeStep {
        seconds: f32,
    },
    /// Goes a part of the way from one number to another.
    Approach {
        from: f32,
        to: f32,
        gain: f32,
        result: f32,
    },
    /// Says whether it is active.
    IsActive {
        values: [bool; 5],
        are_inverted: [bool; 5],
    },
    Alarm {
        after: f32,
        sent: Signal,
        repeats: bool,
        /// Whether it begins anew whenever it was off. Others go on, unless an event came while they were off.
        ends_when_off: bool,
    },
    RandomAlarm {
        least: f32,
        most: f32,
        sent: Signal,
        repeats: bool,
    },
    /// Would ask for the speed that animations really have.
    SpeedSampler {
        state: i32,
        direction: f32,
        goal: f32,
        result: f32,
    },
    /// Lets a number follow another one smoothly.
    Damping {
        gains: [f32; 3],
        is_on: bool,
        input: f32,
        output: f32,
    },
    Expressions(Arc<[Assignment]>),
    Ranges {
        input: f32,
        lowest: f32,
        ranges: Arc<[Range]>,
    },
    /// Moves bones, which is not done yet. What it tells variables stays as the file has it.
    MovesBones {
        outputs: [BoneOutput; 5],
        /// The events that change something in it.
        notices: Box<[LocalEvent]>,
    },
}

/// A variable with the value that it gets.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Assigned<T> {
    pub variable: T,
    pub value: T,
}

#[derive(Clone, Debug)]
pub(super) struct OnTrue {
    pub is_on: bool,
    pub tested: bool,
    pub sent: Signal,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum BoneOutput {
    Bool(bool),
    Real(f32),
}

/// An expression whose value a variable gets, or that sends an event.
#[derive(Clone, Debug)]
pub(super) struct Assignment {
    /// Without one, the text made no sense.
    pub expression: Option<Expression>,
    pub variable: Option<(LocalVariable, variables::Kind)>,
    pub event: Option<LocalEvent>,
    pub mode: SendMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SendMode {
    /// The first time that it is true.
    Once,
    /// Whenever it is true.
    WhileTrue,
    /// Whenever it becomes true.
    OnTrue,
    /// Always, once it was true.
    Forever,
}

/// Sends an event while a number is in it. Each begins where the one before ends.
#[derive(Clone, Debug)]
pub(super) struct Range {
    pub highest: f32,
    pub sent: Signal,
    /// Whether it sends again and again, and not only when the number comes in.
    pub repeats: bool,
}

impl BoneOutput {
    pub fn slot(&mut self) -> Slot<'_> {
        match self {
            Self::Bool(value) => Slot::Bool(value),
            Self::Real(value) => Slot::Real(value),
        }
    }
}
