//! Meshes that move by themselves: doors, machines, lamps, signs and effects.
//!
//! Controllers in a mesh change places, colors, lamps, looks and particles. Some run all the time. Others wait for a
//! [`Sequence`], such as `Open` and `Close`, which scripts start with `PlayGamebryoAnimation`. [`Moving::update`] lets time
//! go on and gives what has changed, and [`Moving::events`] says what happened in the sequences.

mod build;
pub mod changes;
pub mod clock;
pub mod keys;
mod mixing;
mod path;
pub mod sequences;
mod sources;

use std::collections::HashMap;

use f4_formats::nif::Nif;
use glam::{Mat3, Vec3};

pub use self::{
    changes::{Births, Change, Color, Event, Number, Sound, Value},
    sequences::{Sequence, Start, State},
};
use self::{
    changes::{LightningNumber, ParticleNumber},
    clock::Clock,
    mixing::{Mix, Mixer},
    sources::{Pose, Source},
};

/// Everything that moves in a mesh, for one thing in the world that has it.
#[derive(Clone, Debug, Default)]
pub struct Moving {
    /// In the order in which they run.
    controllers: Vec<Controller>,
    sources: Vec<Source>,
    /// The block of each source.
    source_blocks: Vec<usize>,
    mixers: Vec<Mixer>,
    /// How long the particles of emitters live, by the block of the emitter. Controllers can change that.
    life_spans: HashMap<usize, f32>,
    sequences: Vec<Sequence>,
    /// The sequences that run, in the order in which they have started. Some may have stopped since the last look.
    playing: Vec<usize>,
    /// Whether sequences go on.
    can_play: bool,
}

#[derive(Clone, Debug)]
struct Controller {
    /// Its own block.
    block: usize,
    /// The block that it changes.
    target: usize,
    clock: Clock,
    /// Whether sequences say what time it is.
    is_managed: bool,
    effect: Effect,
}

/// Where a controller takes its value from.
#[derive(Clone, Copy, Debug)]
enum Input {
    Nothing,
    Source(usize),
    /// From the sequences that run.
    Mixer(usize),
}

/// What a controller changes.
#[derive(Clone, Debug)]
enum Effect {
    /// The places of several objects, by sequences only.
    Group(Vec<Mover>),
    Place(Input),
    Shown(Input),
    Number(Number, Input),
    Color(Color, Input),
    Lightning([Input; 9]),
    Births {
        modifier: usize,
        rate: Input,
        shown: Input,
    },
    Active {
        modifier: usize,
        input: Input,
    },
    Particles {
        modifier: usize,
        number: ParticleNumber,
        input: Input,
    },
}

/// An object whose place sequences can change.
#[derive(Clone, Debug)]
struct Mover {
    target: usize,
    mixer: usize,
    can_move: bool,
}

/// How to go over from one sequence into another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    /// How long it takes.
    pub duration: f32,
    /// The time of the second sequence at which it goes on afterwards.
    pub time: f32,
    /// How much both count among others that change the same.
    pub weights: [f32; 2],
    /// See [`Start::priority`].
    pub priority: i8,
}

impl Moving {
    /// What moves in a mesh.
    pub fn new(mesh: &Nif) -> Self {
        build::moving(mesh)
    }

    /// Whether nothing in the mesh ever moves.
    pub fn is_empty(&self) -> bool {
        self.controllers.is_empty() && self.sequences.is_empty()
    }

    /// All sequences. Events and functions here refer to them by their numbers in this.
    pub fn sequences(&self) -> &[Sequence] {
        &self.sequences
    }

    /// The number of the sequence with a name.
    pub fn find(&self, name: &str) -> Option<usize> {
        // If two have the same name, the original finds the last one.
        self.sequences.iter().rposition(|sequence| sequence.name.eq_ignore_ascii_case(name))
    }

    /// Lets time go on until `now`, in seconds, and gives what has a new value. All else stays as it is.
    pub fn update(&mut self, now: f32) -> Vec<Change> {
        if self.can_play {
            self.update_sequences(now);
        }
        let mut changes = Vec::new();
        let Self { controllers, sources, source_blocks, mixers, life_spans, .. } = self;
        let mut values = Values { sources, source_blocks, mixers, life_spans };
        for controller in controllers {
            controller.update(now, &mut values, &mut changes);
        }
        changes
    }

    fn update_sequences(&mut self, now: f32) {
        let mut index = 0;
        while let Some(&number) = self.playing.get(index) {
            if self.sequences[number].update(now, &mut self.mixers) {
                self.stop_at_once(number);
            }
            if self.sequences[number].state() == State::Stopped {
                // The last one takes its place, and is next.
                self.playing.swap_remove(index);
            } else {
                index += 1;
            }
        }
    }

    /// What happened since the last [`Self::update`], after which this belongs once in each frame. Sequences that are at
    /// their end stop here.
    pub fn events(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.can_play {
            return events;
        }
        for sequence in 0..self.sequences.len() {
            let passed = self.sequences[sequence].passed_texts();
            events.extend(passed.map(|(index, text)| Event::Text { sequence, index, text: text.text }));
            if self.sequences[sequence].is_over() {
                self.stop_at_once(sequence);
                events.push(Event::Finished { sequence });
            }
        }
        self.can_play = self.sequences.iter().any(|sequence| sequence.state() != State::Stopped);
        events
    }

    /// Starts a sequence and stops all others but `Idle`, as `PlayGamebryoAnimation` does. `ease_in` is how long it takes
    /// until it counts fully. Says whether there is one with this name.
    ///
    /// If it is `Idle` and runs already, it goes on as it was.
    pub fn play(&mut self, name: &str, from_beginning: bool, ease_in: f32) -> bool {
        let Some(number) = self.find(name) else { return false };
        for other in 0..self.sequences.len() {
            if !self.sequences[other].name.eq_ignore_ascii_case(IDLE) {
                self.stop_at_once(other);
            }
        }
        self.start(number, &Start { from_beginning, ease_in, ..Start::default() });
        true
    }

    /// Starts a sequence beside those that run. Says whether it did, as it cannot be started while it runs.
    pub fn start(&mut self, sequence: usize, start: &Start) -> bool {
        self.can_play = true;
        self.begin(sequence, start, false)
    }

    fn begin(&mut self, number: usize, start: &Start, takes_over: bool) -> bool {
        let Some(sequence) = self.sequences.get_mut(number) else { return false };
        let has_started = sequence.begin(start, takes_over, &mut self.mixers);
        if has_started && !self.playing.contains(&number) {
            self.playing.push(number);
        }
        has_started
    }

    /// Lets a sequence count less and less for so many seconds, and then stop. What it has changed stays as it is.
    pub fn stop(&mut self, sequence: usize, ease_out: f32) {
        if ease_out > 0.0 {
            self.sequences.get_mut(sequence).into_iter().for_each(|sequence| sequence.fade_out(ease_out, false));
        } else {
            self.stop_at_once(sequence);
        }
    }

    fn stop_at_once(&mut self, number: usize) {
        let Some(sequence) = self.sequences.get_mut(number) else { return };
        // What gives way to it has nothing left to do.
        if sequence.state() == State::TakingOver {
            for &other in &self.playing {
                if self.sequences[other].state() == State::GivingWay {
                    self.sequences[other].stop(&mut self.mixers);
                }
            }
        }
        self.sequences[number].stop(&mut self.mixers);
    }

    /// Goes over from one sequence into another. Both stand still meanwhile: the first one at its start, and the second
    /// one where it goes on. Says whether it did, as the second one must not run yet.
    pub fn blend(&mut self, from: usize, to: usize, blend: &Blend) -> bool {
        /// Without any time, nothing would stand still.
        const SHORTEST: f32 = 0.0001;
        self.stop_at_once(from);
        let duration = if blend.duration <= 0.0 { SHORTEST } else { blend.duration };
        let is_free =
            |number: usize| self.sequences.get(number).is_some_and(|sequence| sequence.state() == State::Stopped);
        if from == to || !is_free(from) || !is_free(to) {
            return false;
        }
        self.can_play = true;
        let start = |weight, ease_in| Start { from_beginning: false, weight, ease_in, priority: blend.priority };
        self.begin(from, &start(blend.weights[0], 0.0), false);
        self.begin(to, &start(blend.weights[1], duration), true);
        self.sequences[from].fade_out(duration, true);
        let now = self.sequences[from].now();
        self.sequences[from].hold(now);
        self.sequences[to].hold(blend.time);
        true
    }

    /// How much a sequence counts among others that change the same, from the next update on.
    pub fn set_weight(&mut self, sequence: usize, weight: f32) {
        self.sequences.get_mut(sequence).into_iter().for_each(|sequence| sequence.weight = weight);
    }

    /// Lets a sequence be this many seconds ahead when it starts without [`Start::from_beginning`].
    pub fn set_phase(&mut self, sequence: usize, phase: f32) {
        self.sequences.get_mut(sequence).into_iter().for_each(|sequence| sequence.set_phase(phase));
    }

    /// Puts everything where a sequence begins, without playing it. All sequences stop.
    pub fn rest_at(&mut self, sequence: usize) -> Vec<Change> {
        let Some(start) = self.sequences.get(sequence).map(|sequence| sequence.start) else { return Vec::new() };
        (0..self.sequences.len()).for_each(|other| self.stop_at_once(other));
        self.start(sequence, &Start::default());
        let changes = self.update(start);
        self.stop_at_once(sequence);
        self.can_play = false;
        changes
    }

    /// What a thing does when it gets into the world: it plays `SpecialIdle`, and `Idle` if that repeats. If it has
    /// neither, it rests where its first sequence begins.
    pub fn begin_idle(&mut self, now: f32) -> Vec<Change> {
        let (idle, special) = (self.find(IDLE), self.find(SPECIAL_IDLE));
        if idle.is_none() && special.is_none() {
            return if self.sequences.is_empty() { self.update(now) } else { self.rest_at(0) };
        }
        let idle = idle.filter(|&idle| self.sequences[idle].repeats);
        for sequence in idle.into_iter().chain(special) {
            self.begin(sequence, &Start::default(), false);
            self.sequences[sequence].rewind();
        }
        self.update(now)
    }

    /// Lets all clocks run from their start, also those that were waiting. Effects do that when they appear.
    pub fn restart(&mut self) {
        self.can_play = true;
        self.controllers.iter_mut().for_each(|controller| controller.clock.restart());
    }
}

/// A mesh as it looks when a thing gets into the world and nobody has used it yet. Doors and containers are closed.
pub fn at_rest(mut mesh: Nif) -> Nif {
    /// The sequence that opens something. At its start, the thing is closed.
    const OPEN: &str = "Open";
    let mut moving = Moving::new(&mesh);
    let changes = match moving.find(OPEN) {
        Some(open) => moving.rest_at(open),
        None => moving.begin_idle(0.0),
    };
    changes.iter().for_each(|change| change.place(&mut mesh));
    mesh
}

/// The sequence of a thing that nobody uses. Scripts do not stop it.
const IDLE: &str = "Idle";
const SPECIAL_IDLE: &str = "SpecialIdle";

/// What controllers take their values from.
struct Values<'a> {
    sources: &'a mut [Source],
    source_blocks: &'a [usize],
    mixers: &'a [Mixer],
    life_spans: &'a mut HashMap<usize, f32>,
}

impl Values<'_> {
    /// The value of an input at a time of its controller. Sequences have times of their own.
    fn get<T: Mix>(&mut self, input: Input, time: Option<f32>) -> Option<T> {
        match input {
            Input::Nothing => None,
            Input::Source(source) => T::read(self.sources.get_mut(source)?, time),
            Input::Mixer(mixer) => self.mixers.get(mixer)?.value(self.sources),
        }
    }

    /// The place that sequences give an object, or nothing if none of them runs. `before` is that of the last object.
    ///
    /// The original has a mistake here: what a way does not say, which is the size and often the rotation, is that of the
    /// object before. The large doors of vaults roll along such ways, and are not turned as their mesh says.
    fn pose_after(&mut self, mixer: usize, before: Pose) -> Option<Pose> {
        let only = self.mixers.get(mixer)?.only_source();
        if only.is_none() && !self.mixers[mixer].has_inputs() {
            return None;
        }
        let pose: Pose = self.get(Input::Mixer(mixer), None).unwrap_or_default();
        let is_way = only.is_some_and(|source| matches!(self.sources[source], Source::Path { .. }));
        if !is_way || pose.translation.is_none() {
            return Some(pose);
        }
        Some(Pose { rotation: pose.rotation.or(before.rotation), scale: pose.scale.or(before.scale), ..pose })
    }

    /// The block of the source that counts most, and what time it is for it.
    fn strongest(&self, input: Input, time: Option<f32>) -> Option<(usize, Option<f32>)> {
        let (source, time) = match input {
            Input::Nothing => return None,
            Input::Source(source) => (source, time),
            Input::Mixer(mixer) => self.mixers.get(mixer)?.strongest()?,
        };
        Some((*self.source_blocks.get(source)?, time))
    }
}

impl Controller {
    /// A controller that no file has, for sequences that need it.
    fn for_sequences(target: usize, effect: Effect) -> Self {
        Self { block: target, target, clock: Clock::always(), is_managed: true, effect }
    }

    /// Adds what it changes.
    fn update(&mut self, now: f32, values: &mut Values, changes: &mut Vec<Change>) {
        // In sequences, only some look at whether they are running at all.
        let must_run = matches!(
            self.effect,
            Effect::Group(_) | Effect::Births { .. } | Effect::Lightning(_) | Effect::Number(Number::Reach, _)
        );
        if !self.clock.is_running() && (must_run || !self.is_managed) {
            return;
        }
        if let Effect::Births { modifier, .. } = self.effect
            && self.clock.repeats()
            && self.clock.skip_gap(now, values.life_spans.get(&modifier).copied())
        {
            // It is as if no time had passed.
            return;
        }
        let own_time = self.clock.at(now);
        let time = (!self.is_managed).then_some(own_time);
        let mut change = |block, value: Option<Value>| changes.extend(value.map(|value| Change { block, value }));
        match &self.effect {
            Effect::Group(movers) => {
                let mut before = Pose::default();
                for mover in movers.iter().filter(|mover| mover.can_move) {
                    let Some(pose) = values.pose_after(mover.mixer, before) else { continue };
                    pose_values(pose).for_each(|value| change(mover.target, Some(value)));
                    before = pose;
                }
            }
            &Effect::Place(input) => {
                let pose = values.get(input, time).unwrap_or_default();
                pose_values(pose).for_each(|value| change(self.target, Some(value)));
            }
            &Effect::Shown(input) => change(self.target, values.get(input, time).map(Value::Shown)),
            &Effect::Number(number, input) => {
                let value = values.get(input, time).map(|value| Value::Number(number, number.in_range(value)));
                change(self.target, value);
            }
            &Effect::Color(color, input) => {
                change(self.target, values.get(input, time).map(|value| Value::Color(color, color.in_range(value))));
            }
            Effect::Lightning(inputs) => {
                for (number, &input) in LightningNumber::ALL.into_iter().zip(inputs) {
                    let value = values.get(input, time);
                    let value =
                        value.or_else(|| values.get::<bool>(input, time).map(|is_on| f32::from(u8::from(is_on))));
                    change(self.target, value.map(|value| Value::Number(Number::Lightning(number), value)));
                }
            }
            &Effect::Births { modifier, rate, shown } => {
                let births = values.strongest(rate, time).zip(values.strongest(shown, time));
                let births = births.map(|((rate, time), (shown, _))| Births { shown, rate, time });
                change(modifier, Some(Value::Births(births)));
            }
            &Effect::Active { modifier, input } => change(modifier, values.get(input, time).map(Value::Active)),
            &Effect::Particles { modifier, number, input } => {
                let value = values.get(input, time);
                if let (ParticleNumber::LifeSpan, Some(life_span)) = (number, value) {
                    values.life_spans.insert(modifier, life_span);
                }
                change(modifier, value.map(|value| Value::Number(Number::Particles(number), value)));
            }
        }
    }
}

/// The parts of a place that are known.
fn pose_values(pose: Pose) -> impl Iterator<Item = Value> {
    [
        pose.translation.map(Value::Translation),
        pose.rotation.map(|rotation| Value::Rotation(Mat3::from_quat(rotation))),
        pose.scale.map(|scale| Value::Scale(scale.abs())),
    ]
    .into_iter()
    .flatten()
}

impl Effect {
    /// The input that a sequence means by a name. Most have only one, without a name.
    fn input(&mut self, name: &str) -> Option<&mut Input> {
        match self {
            Self::Group(_) => None,
            Self::Place(input)
            | Self::Shown(input)
            | Self::Number(_, input)
            | Self::Color(_, input)
            | Self::Active { input, .. }
            | Self::Particles { input, .. } => Some(input),
            Self::Lightning(inputs) => {
                let number = LightningNumber::ALL.iter().position(|number| number.name() == name)?;
                inputs.get_mut(number)
            }
            Self::Births { rate, shown, .. } => match name {
                _ if name.eq_ignore_ascii_case("BirthRate") => Some(rate),
                _ if name.eq_ignore_ascii_case("EmitterActive") => Some(shown),
                _ => None,
            },
        }
    }
}

impl Number {
    fn in_range(self, value: f32) -> f32 {
        const MOST: f32 = 255.0;
        match self {
            // A byte of the alpha.
            Self::AlphaThreshold => value.clamp(0.0, MOST).trunc(),
            _ => value,
        }
    }
}

impl Color {
    fn in_range(self, value: Vec3) -> Vec3 {
        match self {
            Self::Diffuse | Self::Ambient => value.clamp(Vec3::ZERO, Vec3::ONE),
            Self::Effect => value.max(Vec3::ZERO),
            Self::Specular | Self::Emissive => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Transform, name::Name};
    use f4_formats::nif::{
        Block, Link,
        animation::{
            Controller, ControllerManager, Curve, InterpolatedController, Key, Keys, NamedObject, ObjectNames,
            RotationKeys, Sequence as SequenceBlock, SequenceItem, TransformInterpolator, TransformKeys,
            ValueInterpolator,
        },
        object::{Node, Object, Placed, Text, TextKey, TextKeys},
    };
    use glam::Quat;

    use super::*;

    const ACTIVE: u16 = 1 << 3;
    const CAN_MOVE: u32 = 1 << 1;
    const LEAF: usize = 1;

    fn link(block: usize) -> Link {
        Link(Some(block))
    }

    fn controller(next: Link, flags: u16, target: usize) -> Controller {
        Controller { next, flags, frequency: 1.0, phase: 0.0, start: 0.0, end: 2.0, target: link(target) }
    }

    fn node(name: &str, controller: Link, children: &[usize]) -> Block {
        let object = Object { name: Name::new(name), extra_data: Vec::new(), controller };
        let placed = Placed { object, flags: CAN_MOVE, transform: Transform::IDENTITY, collision: Link(None) };
        Block::NiNode(Box::new(Node { placed, children: children.iter().copied().map(link).collect() }))
    }

    /// A door with a leaf that moves to the right in two seconds. Each sequence has a name, whether it starts again,
    /// and where the leaf is at its start and end.
    fn door(sequences: &[(&str, bool, [f32; 2])]) -> Nif {
        const MANAGER: usize = 2;
        const NAMES: usize = 3;
        const FIRST: usize = 4;
        let first_of = |index: usize| FIRST + 4 * index;
        let named = NamedObject { name: Text("Leaf".into()), object: link(LEAF) };
        let mut blocks = vec![
            node("Door", link(MANAGER), &[LEAF]),
            node("Leaf", Link(None), &[]),
            Block::NiControllerManager(Box::new(ControllerManager {
                controller: controller(Link(None), ACTIVE, 0),
                cumulative: false,
                sequences: (0..sequences.len()).map(|index| link(first_of(index))).collect(),
                names: link(NAMES),
            })),
            Block::NiDefaultAVObjectPalette(Box::new(ObjectNames { scene: link(0), objects: vec![named] })),
        ];
        for (index, &(name, repeats, places)) in sequences.iter().enumerate() {
            let first = first_of(index);
            let none = Name::new("");
            let item = SequenceItem {
                interpolator: link(first + 2),
                controller: Link(None),
                // None, so that it is up to who starts it.
                priority: u8::MAX,
                object: Name::new("Leaf"),
                property: none,
                controller_kind: Name::new("NiTransformController"),
                controller_id: none,
                interpolator_id: none,
            };
            let text = |(time, text)| TextKey { time, text: Name::new(text) };
            let key = |(time, x)| Key { time, value: Vec3::X * x, tangents: None, tcb: None };
            blocks.extend([
                Block::NiControllerSequence(Box::new(SequenceBlock {
                    name: Name::new(name),
                    grow_by: 1,
                    items: vec![item],
                    weight: 1.0,
                    text_keys: link(first + 1),
                    cycle: if repeats { 0 } else { 2 },
                    frequency: 1.0,
                    start: 0.0,
                    end: 2.0,
                    manager: link(MANAGER),
                    root: none,
                    notes: Vec::new(),
                })),
                Block::NiTextKeyExtraData(Box::new(TextKeys {
                    name: none,
                    keys: [(0.0, "start"), (1.0, "Sound: Creak"), (2.0, "end")].map(text).to_vec(),
                })),
                Block::NiTransformInterpolator(Box::new(TransformInterpolator {
                    translation: Vec3::MIN,
                    rotation: Quat::from_xyzw(f32::MIN, f32::MIN, f32::MIN, f32::MIN),
                    scale: f32::MIN,
                    keys: link(first + 3),
                })),
                Block::NiTransformData(Box::new(TransformKeys {
                    rotations: RotationKeys::Whole(Keys::default()),
                    translations: Keys {
                        curve: Curve::Linear,
                        keys: [(0.0, places[0]), (2.0, places[1])].map(key).to_vec(),
                    },
                    scales: Keys::default(),
                })),
            ]);
        }
        Nif { blocks, roots: vec![link(0)] }
    }

    /// How far the leaf is to the right, if that has changed. Nothing else may have.
    fn leaf(changes: &[Change]) -> Option<f32> {
        match changes {
            [] => None,
            [Change { block: LEAF, value: Value::Translation(place) }] => Some(place.x),
            _ => panic!("{changes:?}"),
        }
    }

    fn texts(moving: &mut Moving) -> Vec<String> {
        let text = |event| match event {
            Event::Text { text, .. } => text.to_string(),
            Event::Finished { sequence } => format!("{sequence} is over"),
        };
        moving.events().into_iter().map(text).collect()
    }

    #[test]
    fn a_door_opens_and_stays_open() {
        let mesh = door(&[("Open", false, [0.0, 10.0]), ("Close", false, [10.0, 0.0])]);
        let mut door = Moving::new(&mesh);
        assert_eq!(leaf(&door.update(5.0)), None);
        assert!(!door.play("Explode", true, 0.0));
        assert!(door.play("open", true, 0.0));
        // It begins at the next look, whatever the time is.
        assert_eq!([100.0, 100.5, 101.5].map(|now| leaf(&door.update(now))), [0.0, 2.5, 7.5].map(Some));
        assert_eq!(texts(&mut door), ["Sound: Creak"]);
        assert_eq!(leaf(&door.update(103.0)), Some(10.0));
        // The last text is exactly at the end, and the original never comes past that.
        assert_eq!(texts(&mut door), ["0 is over"]);
        assert_eq!(leaf(&door.update(104.0)), None);
        // What has changed can be put into a mesh.
        let mut mesh = mesh;
        door.play("Close", true, 0.0);
        let changes = [105.0, 105.5].map(|now| door.update(now));
        changes.iter().flatten().for_each(|change| change.place(&mut mesh));
        assert_eq!(mesh.blocks[LEAF].placed().unwrap().transform.translation, Vec3::X * 7.5);
    }

    #[test]
    fn texts_come_again_when_a_sequence_does() {
        let mut lamp = Moving::new(&door(&[("Swing", true, [0.0, 2.0])]));
        lamp.play("Swing", true, 0.0);
        let mut at = |now| {
            lamp.update(now);
            texts(&mut lamp)
        };
        assert_eq!([at(0.0), at(1.5)], [vec![], vec!["start", "Sound: Creak"]]);
        // Over the end, and exactly to the one in the middle, which comes again with the next step.
        assert_eq!(at(3.0), ["start", "Sound: Creak", "end"]);
        assert_eq!(at(3.5), ["Sound: Creak"]);
    }

    #[test]
    fn a_sequence_starts_again_after_its_end_and_not_at_it() {
        let mut lamp = Moving::new(&door(&[("Swing", true, [0.0, 10.0])]));
        lamp.play("Swing", true, 0.0);
        assert_eq!([0.0, 2.0, 2.5].map(|now| leaf(&lamp.update(now))), [0.0, 10.0, 2.5].map(Some));
    }

    #[test]
    fn thresholds_are_cut_off() {
        let threshold = |value| Number::AlphaThreshold.in_range(value);
        assert_eq!([-1.0, 76.9, 300.0].map(threshold), [0.0, 76.0, 255.0]);
    }

    #[test]
    fn two_sequences_mix() {
        let mut door = Moving::new(&door(&[("Low", true, [0.0, 0.0]), ("High", true, [8.0, 8.0])]));
        let start = |weight, ease_in, priority| Start { weight, ease_in, priority, ..Start::default() };
        assert!(door.start(0, &start(3.0, 0.0, 0)) && door.start(1, &start(1.0, 0.0, 0)));
        assert!(!door.start(1, &Start::default()));
        assert_eq!(leaf(&door.update(0.0)), Some(2.0));
        door.set_weight(1, 3.0);
        assert_eq!(leaf(&door.update(0.1)), Some(4.0));
        // The one that comes in with a higher priority takes over little by little: when it is half there, it counts for
        // half of a half, and the other one for the other half.
        door.stop(1, 0.0);
        assert!(door.start(1, &start(3.0, 2.0, 1)));
        assert_eq!([1.0, 2.0, 3.5].map(|now| leaf(&door.update(now))), [0.0, 8.0 / 3.0, 8.0].map(Some));
        // And it goes in the same way.
        door.stop(1, 2.0);
        assert_eq!([4.0, 5.0, 6.5].map(|now| leaf(&door.update(now))), [8.0, 8.0 / 3.0, 0.0].map(Some));
        assert_eq!(door.sequences()[1].state(), State::Stopped);
    }

    #[test]
    fn one_sequence_gives_way_to_another() {
        let mut door = Moving::new(&door(&[("Open", false, [0.0, 10.0]), ("Wave", true, [20.0, 40.0])]));
        let blend = Blend { duration: 1.0, time: 1.0, weights: [1.0; 2], priority: 0 };
        assert!(door.blend(0, 1, &blend));
        // From the start of the one to the middle of the other, which then goes on from there.
        let places = [0.0, 0.5, 1.0, 1.5].map(|now| leaf(&door.update(now)));
        assert_eq!(places, [0.0, 15.0, 30.0, 35.0].map(Some));
        assert_eq!([0, 1].map(|index| door.sequences()[index].state()), [State::Stopped, State::Playing]);
        assert!(!door.blend(0, 1, &blend), "it runs already");
    }

    #[test]
    fn idle_things_move_or_rest() {
        let mut lamp = Moving::new(&door(&[("Hit", false, [5.0, 6.0]), ("Idle", true, [0.0, 2.0])]));
        assert_eq!(leaf(&lamp.begin_idle(7.0)), Some(0.0));
        assert_eq!(leaf(&lamp.update(10.0)), Some(1.0), "it starts again after two seconds");
        // Scripts do not stop that.
        lamp.play("Hit", true, 0.0);
        assert_eq!([0, 1].map(|index| lamp.sequences()[index].state()), [State::Playing; 2]);
        let mut hatch = Moving::new(&door(&[("Fall", false, [3.0, 10.0])]));
        assert_eq!(leaf(&hatch.begin_idle(7.0)), Some(3.0));
        assert_eq!(leaf(&hatch.update(8.0)), None);
        // What can be opened is closed, whichever sequence comes first.
        let mesh = at_rest(door(&[("Close", false, [10.0, 1.0]), ("Open", false, [1.0, 10.0])]));
        assert_eq!(mesh.blocks[LEAF].placed().unwrap().transform.translation, Vec3::X);
    }

    #[test]
    fn some_things_move_without_sequences() {
        // The leaf is shown after its clock has started, which something else has to do.
        let constant = ValueInterpolator { value: 1, keys: Link(None) };
        let visible = |flags| {
            let controller =
                InterpolatedController { controller: controller(Link(None), flags, 1), interpolator: link(3) };
            let blocks = vec![
                node("Root", Link(None), &[1]),
                node("Leaf", link(2), &[]),
                Block::NiVisController(Box::new(controller)),
                Block::NiBoolInterpolator(Box::new(constant.clone())),
            ];
            Moving::new(&Nif { blocks, roots: vec![link(0)] })
        };
        let shown = [Change { block: LEAF, value: Value::Shown(true) }];
        assert_eq!(visible(ACTIVE).update(0.0), shown);
        let mut waiting = visible(0);
        assert_eq!(waiting.update(0.0), []);
        waiting.restart();
        assert_eq!(waiting.update(0.0), shown);
        assert!(Moving::new(&Nif { blocks: Vec::new(), roots: Vec::new() }).is_empty());
    }
}
