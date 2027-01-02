//! What the original can do with sequences and the game never does. Plugins may ask for it.
//!
//! A sequence can go over into another one by name, from a text in it, from where everything happens to be, or from beat
//! to beat. Sequences can also come from other files, and go.

use std::collections::HashSet;

use f4_core::name::Name;
use f4_formats::nif::{
    Block, Link, Nif,
    animation::{self, SequenceItem},
};
use glam::Quat;

use crate::mesh::extra::find;

use super::{
    Blend, Change, Controller, Effect, Input, Moving, Number, Sequence, Start, State, Value, build,
    changes::LightningNumber,
    sequences::Item,
    sources::{Pose, Source},
};

/// What sequences that only hold a pose are called.
pub const POSE: &str = "__TempBlendSequence__";

/// How to go over from beat to beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morph {
    /// How long it takes.
    pub duration: f32,
    /// How much the two count among others.
    pub weights: [f32; 2],
    /// As in [`Start::priority`].
    pub priority: i8,
}

impl Moving {
    /// Lets a sequence take a step, and stops it if it is over.
    pub(super) fn advance(&mut self, number: usize, now: f32) {
        let Some(sequence) = self.sequences.get_mut(number) else { return };
        if sequence.state() == State::Stopped {
            return;
        }
        let leader = sequence.leader;
        if sequence.state() == State::Joining {
            sequence.ensure_offset(now);
            sequence.give_way();
            self.start_at_beat(number, leader, now);
        }
        let Some(step) = self.sequences[number].step(now) else { return self.stop_at_once(number) };
        // While it goes over from another one, it stands still.
        let led = leader.filter(|_| !self.sequences[number].is_held()).and_then(|leader| {
            if !self.sequences.get(leader)?.is_at(&step) {
                self.keep_up(leader, step.now());
            }
            self.sequences[number].led_by(&self.sequences[leader], &step)
        });
        self.sequences[number].apply(&step, led, &mut self.mixers);
    }

    /// Lets the one that takes over begin at the beat that the other one has come to.
    fn start_at_beat(&mut self, number: usize, other: Option<usize>, now: f32) {
        let Some(other) = other else { return };
        let (Some(from), Some(to)) = (self.sequences.get(number), self.sequences.get(other)) else { return };
        if let Some(time) = to.at_beat_of(from, from.time_at(now)) {
            self.sequences[other].go_on_at(time, now);
        }
    }

    /// Lets a sequence know what time it is before its turn, without any change to what it moves.
    fn keep_up(&mut self, number: usize, now: f32) {
        if self.sequences[number].state() == State::Joining {
            let other = self.sequences[number].leader;
            self.sequences[number].ensure_offset(now);
            self.sequences[number].give_way();
            self.start_at_beat(number, other, now);
        }
        if self.sequences[number].state() != State::Stopped && self.sequences[number].step(now).is_none() {
            self.stop_at_once(number);
        }
    }

    /// Goes over from one sequence into another as [`Self::blend`] does. The second one then keeps to the beats of a
    /// third. Without the same beats, it does not go over.
    pub fn blend_beside(&mut self, from: usize, to: usize, blend: &Blend, leader: Option<usize>) -> bool {
        /// Without any time, nothing would stand still.
        const SHORTEST: f32 = 0.0001;
        self.stop_at_once(from);
        let duration = if blend.duration <= 0.0 { SHORTEST } else { blend.duration };
        if from == to || !self.is_free(from) || !self.is_free(to) {
            return false;
        }
        self.can_play = true;
        let start = |weight, ease_in| Start { from_beginning: false, weight, ease_in, priority: blend.priority };
        self.begin(from, &start(blend.weights[0], 0.0), false);
        if leader.is_some_and(|leader| !self.can_follow(to, leader)) {
            return false;
        }
        self.begin(to, &start(blend.weights[1], duration), true);
        self.sequences[to].leader = leader;
        self.sequences[from].fade_out(duration, true);
        let now = self.sequences[from].now();
        self.sequences[from].hold(now);
        self.sequences[to].hold(blend.time);
        true
    }

    /// Goes over from one sequence into another as [`Self::blend_beside`] does. The second one goes on at a text, or at 0
    /// if it does not have that.
    pub fn blend_to_text(&mut self, from: usize, to: usize, text: &str, blend: &Blend, leader: Option<usize>) -> bool {
        let time = self.sequences.get(to).and_then(|to| to.time_of(text)).unwrap_or(0.0);
        self.blend_beside(from, to, &Blend { time, ..*blend }, leader)
    }

    /// Goes over from where everything is now into a sequence. `now` has the newest value of each thing that moves.
    /// What it does not have stays out of it.
    ///
    /// This needs a sequence of its own, [`POSE`], which stays and is used again. See [`Self::forget_poses`].
    pub fn blend_from_pose(&mut self, now: &[Change], to: usize, blend: &Blend) -> bool {
        if !self.is_free(to) {
            return false;
        }
        let pose = self.pose(now, to);
        let blend = Blend { weights: [1.0; 2], ..*blend };
        self.blend_beside(pose, to, &blend, None)
    }

    /// Does the same, and goes on at a text, or at 0 if the sequence does not have that.
    pub fn blend_from_pose_to_text(&mut self, now: &[Change], to: usize, text: &str, blend: &Blend) -> bool {
        let time = self.sequences.get(to).and_then(|to| to.time_of(text)).unwrap_or(0.0);
        self.blend_from_pose(now, to, &Blend { time, ..*blend })
    }

    /// The sequence that holds everything that another one changes as it is now.
    fn pose(&mut self, now: &[Change], like: usize) -> usize {
        /// Stands for the block of a source that no block of the mesh has.
        const NO_BLOCK: usize = usize::MAX;
        let Self { controllers, sources, source_blocks, sequences, .. } = self;
        let free = sequences.iter().position(|sequence| sequence.is_pose && sequence.state() == State::Stopped);
        if let Some(free) = free {
            sequences[free].items.clear();
        }
        // What earlier poses have left is used again, as there can be any number of them.
        let used: HashSet<_> = sequences.iter().flat_map(|sequence| &sequence.items).map(|item| item.source).collect();
        let is_left = |place: &usize| source_blocks[*place] == NO_BLOCK && !used.contains(place);
        let mut left = (0..sources.len()).filter(is_left).collect::<Vec<_>>().into_iter();
        let items = sequences[like].items.iter().filter_map(|item| {
            let held = held(controllers, item.mixer, now)?;
            let source = match left.next() {
                Some(place) => {
                    sources[place] = held;
                    place
                }
                None => {
                    sources.push(held);
                    source_blocks.push(NO_BLOCK);
                    sources.len() - 1
                }
            };
            Some(Item { source, mixer: item.mixer, priority: item.priority, place: None })
        });
        let items = items.collect();
        let pose = sequences[like].posing(items);
        match free {
            Some(free) => {
                sequences[free] = pose;
                free
            }
            None => {
                sequences.push(pose);
                sequences.len() - 1
            }
        }
    }

    /// Lets all sequences go that only hold a pose.
    pub fn forget_poses(&mut self) {
        while let Some(pose) = self.sequences.iter().position(|sequence| sequence.is_pose) {
            self.remove(pose);
        }
    }

    /// Goes over from one sequence into another that has the same beats. Both go on meanwhile, and in step. Says whether
    /// it did. If only the second one runs already, the first one starts nevertheless.
    pub fn morph(&mut self, from: usize, to: usize, morph: &Morph) -> bool {
        self.stop_at_once(from);
        if from == to || !self.is_free(from) || !self.can_follow(from, to) {
            return false;
        }
        self.can_play = true;
        let Morph { duration, weights: [weight, other_weight], priority } = *morph;
        let start = Start { from_beginning: false, weight, ease_in: duration, priority };
        self.begin(from, &start, true);
        self.sequences[from].leader = Some(to);
        if !self.is_free(to) {
            return false;
        }
        self.begin(to, &Start { from_beginning: true, weight: other_weight, ..start }, true);
        self.sequences[from].join();
        true
    }

    /// Lets both sequences of a [`Self::morph`] count less and less, and then stop.
    pub fn stop_morph(&mut self, from: usize, to: usize, ease_out: f32) {
        for number in [from, to] {
            match self.sequences.get_mut(number) {
                Some(sequence) if ease_out > 0.0 => sequence.fade_out(ease_out, true),
                _ => self.stop_at_once(number),
            }
        }
    }

    /// Lets one sequence count this much, and another one the rest of 1. None counts less than nothing.
    pub fn share(&mut self, one: usize, other: usize, weight: f32) {
        self.set_weight(one, weight.max(0.0));
        self.set_weight(other, (1.0 - weight).max(0.0));
    }

    /// Whether a sequence is there and does nothing.
    fn is_free(&self, number: usize) -> bool {
        self.sequences.get(number).is_some_and(|sequence| sequence.state() == State::Stopped)
    }

    /// Whether a sequence can keep to the beats of another one: both have the same, and the other one does not keep to
    /// those of the first.
    fn can_follow(&self, number: usize, leader: usize) -> bool {
        let (Some(sequence), Some(other)) = (self.sequences.get(number), self.sequences.get(leader)) else {
            return false;
        };
        let leaders = std::iter::successors(other.leader, |&next| self.sequences.get(next)?.leader);
        // A circle that leaves this one out must not hold up anything.
        let is_circle = leaders.take(self.sequences.len()).any(|next| next == number);
        !is_circle && sequence.can_join(other)
    }

    /// Takes a sequence out. Those behind it move up, so their numbers become less by one.
    pub fn remove(&mut self, number: usize) -> Option<Sequence> {
        self.stop_at_once(number);
        if number >= self.sequences.len() {
            return None;
        }
        let mut sequence = self.sequences.remove(number);
        sequence.items.clear();
        if let Some(place) = self.playing.iter().position(|&playing| playing == number) {
            self.playing.swap_remove(place);
        }
        let moves_up = |other: &mut usize| *other -= usize::from(*other > number);
        self.playing.iter_mut().for_each(moves_up);
        for other in &mut self.sequences {
            other.leader = other.leader.filter(|&leader| leader != number);
            other.leader.iter_mut().for_each(moves_up);
        }
        Some(sequence)
    }

    /// Takes all sequences out. What they have changed stays as it is.
    pub fn remove_all(&mut self) {
        (0..self.sequences.len()).for_each(|number| self.stop_at_once(number));
        self.sequences.clear();
        self.playing.clear();
    }

    /// Stops a sequence and lets it forget what it changes. It can still be started, but then nothing moves.
    pub fn let_go(&mut self, number: usize) {
        self.stop_at_once(number);
        self.sequences.get_mut(number).into_iter().for_each(|sequence| sequence.items.clear());
    }

    /// Adds one of the sequences of a [file](sequences_of) to those of a mesh, which gets its blocks. With a `name`, it
    /// is called so here. Gives its number, or nothing if there is no such sequence or the mesh has none of its own.
    pub fn add_from_file(&mut self, mesh: &mut Nif, file: &Nif, index: usize, name: Option<Name>) -> Option<usize> {
        let sequence = sequence_at(file, index)?;
        let (_, manager) = build::manager(mesh)?;
        let sequence = append(mesh, file, sequence, name);
        if let Some(Block::NiControllerManager(block)) = mesh.blocks.get_mut(manager) {
            block.sequences.push(Link(Some(sequence)));
        }
        build::add_sequence(self, mesh, sequence);
        Some(self.sequences.len() - 1)
    }

    /// Adds all sequences of a file, and says whether the mesh has sequences.
    pub fn add_all_from_file(&mut self, mesh: &mut Nif, file: &Nif) -> bool {
        let is_sequence = |&index: &usize| sequence_at(file, index).is_some();
        let sequences: Vec<_> = (0..file.roots.len()).filter(is_sequence).collect();
        sequences.into_iter().all(|index| self.add_from_file(mesh, file, index, None).is_some())
    }
}

impl Sequence {
    /// The time of the first of its texts that is this one. Upper and lower case do not matter, and nothing is found for
    /// an empty text.
    pub fn time_of(&self, text: &str) -> Option<f32> {
        self.time_where(|key| !text.is_empty() && key.eq_ignore_ascii_case(text))
    }

    /// The time of the first of its texts that is wanted.
    pub fn time_where(&self, is_wanted: impl Fn(&str) -> bool) -> Option<f32> {
        self.texts.iter().find(|key| is_wanted(&key.text)).map(|key| key.time)
    }

    /// A sequence with the times of this one that only holds a pose.
    fn posing(&self, items: Vec<Item>) -> Self {
        let block = animation::Sequence {
            name: Name::new(POSE),
            grow_by: 0,
            items: Vec::new(),
            weight: 1.0,
            text_keys: Link(None),
            cycle: u32::from(!self.repeats) * 2,
            frequency: self.frequency,
            start: self.start,
            end: self.end,
            manager: Link(None),
            root: Name::new(""),
            notes: Vec::new(),
        };
        let mut sequence = Self::new(&block, &[], items);
        sequence.is_pose = true;
        sequence
    }
}

/// What holds the thing that a mixer is for as it is now. Nothing if that is not known.
fn held(controllers: &[Controller], mixer: usize, now: &[Change]) -> Option<Source> {
    let is_mixer = |input: &Input| matches!(input, Input::Mixer(number) if *number == mixer);
    controllers.iter().find_map(|controller| {
        let of =
            |block: usize| now.iter().rev().filter(move |change| change.block == block).map(|change| &change.value);
        let mut values = of(controller.target);
        match &controller.effect {
            Effect::Group(movers) => {
                let mover = movers.iter().find(|mover| mover.mixer == mixer)?;
                Some(Source::still(pose_of(of(mover.target))))
            }
            Effect::Place(input) if is_mixer(input) => Some(Source::still(pose_of(values))),
            Effect::Shown(input) if is_mixer(input) => values
                .find_map(|value| if let Value::Shown(shown) = value { Some(Source::always(*shown)) } else { None }),
            Effect::Number(number, input) if is_mixer(input) => number_of(values, *number),
            Effect::Color(color, input) if is_mixer(input) => values.find_map(|value| match value {
                Value::Color(of, value) if of == color => Some(Source::tinted(*value)),
                _ => None,
            }),
            // Emitters make nothing meanwhile.
            Effect::Births { rate, .. } if is_mixer(rate) => Some(Source::constant(0.0)),
            Effect::Births { shown, .. } if is_mixer(shown) => Some(Source::always(false)),
            Effect::Active { modifier, input } if is_mixer(input) => of(*modifier)
                .find_map(|value| if let Value::Active(is_on) = value { Some(Source::always(*is_on)) } else { None }),
            Effect::Particles { modifier, number, input } if is_mixer(input) => {
                number_of(of(*modifier), Number::Particles(*number))
            }
            _ => None,
        }
    })
}

fn number_of<'a>(mut values: impl Iterator<Item = &'a Value>, number: Number) -> Option<Source> {
    values.find_map(|value| match value {
        Value::Number(of, value) if *of == number => Some(Source::constant(*value)),
        _ => None,
    })
}

/// The place that changes give something. The newest come first.
fn pose_of<'a>(values: impl Iterator<Item = &'a Value>) -> Pose {
    values.fold(Pose::default(), |pose, value| match value {
        Value::Translation(place) => Pose { translation: pose.translation.or(Some(*place)), ..pose },
        Value::Rotation(turn) => Pose { rotation: pose.rotation.or_else(|| Some(Quat::from_mat3(turn))), ..pose },
        Value::Scale(scale) => Pose { scale: pose.scale.or(Some(*scale)), ..pose },
        _ => pose,
    })
}

/// The sequences that a file has beside each other instead of a mesh.
pub fn sequences_of(file: &Nif) -> Vec<&animation::Sequence> {
    (0..file.roots.len()).filter_map(|index| sequence_at(file, index)).collect()
}

/// The root of a file with this number, if it is a sequence.
pub fn sequence_at(file: &Nif, index: usize) -> Option<&animation::Sequence> {
    match file.get(*file.roots.get(index)?)? {
        Block::NiControllerSequence(sequence) => Some(sequence),
        _ => None,
    }
}

/// Puts a sequence of a file with everything that it needs behind the blocks of a mesh, and gives its number.
fn append(mesh: &mut Nif, file: &Nif, sequence: &animation::Sequence, name: Option<Name>) -> usize {
    let mut sequence = sequence.clone();
    sequence.name = name.unwrap_or(sequence.name);
    sequence.manager = Link(None);
    sequence.notes.clear();
    for item in &mut sequence.items {
        item.interpolator = append_interpolator(mesh, file, item.interpolator);
        item.controller = Link(None);
    }
    let texts = file.get(sequence.text_keys).filter(|texts| matches!(texts, Block::NiTextKeyExtraData(_)));
    sequence.text_keys = push(mesh, texts.cloned());
    mesh.blocks.push(Block::NiControllerSequence(Box::new(sequence)));
    mesh.blocks.len() - 1
}

fn push(mesh: &mut Nif, block: Option<Block>) -> Link {
    Link(block.map(|block| {
        mesh.blocks.push(block);
        mesh.blocks.len() - 1
    }))
}

/// Puts an interpolator with its keys behind the blocks of a mesh.
fn append_interpolator(mesh: &mut Nif, file: &Nif, interpolator: Link) -> Link {
    let mut block = file.get(interpolator).cloned();
    let keys: &mut [&mut Link] = match &mut block {
        Some(Block::NiTransformInterpolator(block)) => &mut [&mut block.keys],
        Some(Block::NiPathInterpolator(block)) => &mut [&mut block.path, &mut block.progress],
        Some(Block::NiFloatInterpolator(block)) => &mut [&mut block.keys],
        Some(Block::NiPoint3Interpolator(block)) => &mut [&mut block.keys],
        Some(Block::NiBoolInterpolator(block) | Block::NiBoolTimelineInterpolator(block)) => &mut [&mut block.keys],
        // No other has values of its own.
        _ => return Link(None),
    };
    for link in keys {
        **link = push(mesh, file.get(**link).cloned());
    }
    push(mesh, block)
}

/// Lets a sequence of a mesh change what a controller changes, which belongs to the object that a
/// [path](SequenceItem::path) names. The controller gets the pace of the sequence, and its interpolators become changes
/// of the sequence without a priority. Says whether there was room for all.
///
/// A controller that moves several nodes has no interpolators, and adds nothing.
pub fn add_controller(mesh: &mut Nif, sequence: usize, path: &str, controller: usize) -> bool {
    let Some(Block::NiControllerSequence(block)) = mesh.blocks.get(sequence) else { return false };
    let (cycle, frequency) = (block.cycle, block.frequency);
    let Some(block) = mesh.blocks.get_mut(controller) else { return false };
    let Some(common) = block.controller_mut() else { return false };
    common.set_pace(cycle, frequency);
    let mut item = SequenceItem {
        controller: Link(Some(controller)),
        controller_kind: Name::new(block.kind()),
        controller_id: Name::new(&build::controller_id(block)),
        ..SequenceItem::empty()
    };
    item.set_path(path);
    let interpolators = interpolators(block);
    let Some(Block::NiControllerSequence(sequence)) = mesh.blocks.get_mut(sequence) else { return false };
    let mut items = interpolators.into_iter().map(|(id, interpolator)| SequenceItem {
        interpolator,
        interpolator_id: Name::new(id),
        ..item.clone()
    });
    items.all(|item| sequence.add(item).is_some())
}

/// The interpolators of a controller, each with what it is called there.
fn interpolators(controller: &Block) -> Vec<(&'static str, Link)> {
    match controller {
        Block::NiPSysEmitterCtlr(emitter) => {
            vec![("BirthRate", emitter.controller.controller.interpolator), ("EmitterActive", emitter.visibility)]
        }
        Block::BSProceduralLightningController(lightning) => {
            LightningNumber::ALL.into_iter().map(LightningNumber::name).zip(lightning.interpolators).collect()
        }
        _ => controller.interpolator().map(|interpolator| ("", interpolator)).into_iter().collect(),
    }
}

/// Gives a change of a sequence its priority if it has none: the one that the object says in its properties `UPB`, as
/// `BSPriority#` and a number, or else 0. Shapes and nodes such as `Bip01 NonAccum` have those of what they are in.
pub fn set_priority(mesh: &mut Nif, sequence: usize, item: usize, root: usize) {
    let Some(Block::NiControllerSequence(block)) = mesh.blocks.get(sequence) else { return };
    let Some(change) = block.items.get(item) else { return };
    let priority = priority_of(mesh, change.object, root).unwrap_or(0);
    if let Some(Block::NiControllerSequence(block)) = mesh.blocks.get_mut(sequence)
        && block.items[item].priority == u8::MAX
    {
        // The original only has room for a byte.
        block.items[item].priority = priority as u8;
    }
}

fn priority_of(mesh: &Nif, object: Name, root: usize) -> Option<i32> {
    /// Where the rest of a name begins that says that it has no properties of its own.
    const AFTER_BIPED: usize = "Bip01 ".len();
    const TAG: &str = "BSPriority#";
    let number = find(mesh, root, object)?;
    let is_in =
        |block: &Block| block.node().is_some_and(|node| node.children.iter().any(|child| child.0 == Some(number)));
    let parent = || mesh.blocks.iter().position(is_in);
    let is_part = mesh.blocks[number].shape().is_some()
        || object.get(AFTER_BIPED..).is_some_and(|rest| rest.eq_ignore_ascii_case("NonAccum"));
    let properties = properties(mesh, number).or_else(|| properties(mesh, parent().filter(|_| is_part)?))?;
    let (_, number) = properties.split_once(TAG)?;
    Some(leading_number(number))
}

/// The number at the start of a text, or 0. The original reads it with `strtol`.
fn leading_number(text: &str) -> i32 {
    let text = text.trim_ascii_start();
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits = digits.bytes().map_while(|byte| char::from(byte).to_digit(10));
    let add = |number: i32, digit: u32| {
        let digit = if is_negative { -digit.cast_signed() } else { digit.cast_signed() };
        number.saturating_mul(10).saturating_add(digit)
    };
    digits.fold(0, add)
}

/// The text that a tool for making models has left with an object.
fn properties(mesh: &Nif, object: usize) -> Option<Name> {
    let extra_data = &mesh.blocks.get(object)?.placed()?.object.extra_data;
    extra_data.iter().find_map(|&link| match mesh.get(link)? {
        Block::NiStringExtraData(data) if &*data.name == "UPB" => Some(data.text),
        _ => None,
    })
}
