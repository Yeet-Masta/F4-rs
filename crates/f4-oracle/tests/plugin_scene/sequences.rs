//! `f4_scene::moving::extra` against the game, which loads the same meshes and does the same with their sequences.

use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    mem,
    sync::Mutex,
};

use f4_core::{name::Name, random::Random};
use f4_formats::nif::{Block, Nif, object::TextKey};
use f4_oracle::{
    game::{Game, game, text},
    scenes::{SceneObject, leave_out},
    shading::Memory,
};
use f4_scene::mesh::extra::remove_root;
use f4_scene::moving::{
    Blend, Change, Moving, Start, State, Value,
    extra::{Morph, POSE, sequence_at, sequences_of},
};

use super::original::{controllers, link, meshes, name, pairs, prepare};

/// Nodes, and all that moves them.
pub fn is_needed(class: &str) -> bool {
    const ALL: [&str; 20] = [
        "NiNode",
        "BSLeafAnimNode",
        "BSTreeNode",
        "BSValueNode",
        "BSOrderedNode",
        "BSMultiBoundNode",
        "BSBlastNode",
        "BSDamageStage",
        "BSMasterParticleSystem",
        "NiBillboardNode",
        "NiSwitchNode",
        "NiControllerManager",
        "NiControllerSequence",
        "NiDefaultAVObjectPalette",
        "NiMultiTargetTransformController",
        "NiTransformController",
        "NiTransformInterpolator",
        "NiTransformData",
        "NiTextKeyExtraData",
        "NiStringExtraData",
    ];
    ALL.contains(&class)
}

/// A mesh with sequences that move its nodes, here and in the game.
struct Both<'a> {
    game: &'a Game,
    mesh: Nif,
    ours: Moving,
    nodes: Vec<(usize, SceneObject<'a>)>,
    manager: SceneObject<'a>,
    /// Where the game has each of our sequences.
    sequences: Vec<usize>,
    /// Which of them have run already, and which lead others.
    have_run: HashSet<usize>,
    leaders: HashSet<usize>,
    /// A file with the same sequences and nothing else.
    file: Vec<u8>,
}

/// The sequences of a mesh as a file of their own: the roots come last in a file, so they can be others.
fn as_file(mesh: &Nif, contents: &[u8]) -> Vec<u8> {
    let sequences: Vec<u32> = (0..mesh.blocks.len())
        .filter(|&block| matches!(mesh.blocks[block], Block::NiControllerSequence(_)))
        .map(|block| block as u32)
        .collect();
    let end = contents.len() - 4 - 4 * mesh.roots.len();
    let roots = [sequences.len() as u32].into_iter().chain(sequences).flat_map(u32::to_le_bytes);
    contents[..end].iter().copied().chain(roots).collect()
}

/// What a file of sequences needs.
fn is_in_file(class: &str) -> bool {
    ["NiControllerSequence", "NiTransformInterpolator", "NiTransformData", "NiTextKeyExtraData"].contains(&class)
}

const STATE: usize = 0x68;
const TEXTS: usize = 0x38;

impl<'a> Both<'a> {
    /// Nothing if the mesh has too few sequences, or the game would have to load more.
    fn new(game: &'a Game, contents: &[u8], random: &mut Random) -> Option<Self> {
        let mut mesh = Nif::read(contents).ok()?;
        let moves_places = |block: &Block| match block {
            Block::NiControllerSequence(sequence) => sequence.items.iter().any(|item| {
                &*item.controller_kind == "NiTransformController"
                    && matches!(mesh.get(item.interpolator), Some(Block::NiTransformInterpolator(_)))
            }),
            _ => false,
        };
        let root_kind = mesh.get(mesh.roots[0])?.kind();
        if mesh.blocks.iter().filter(|block| moves_places(block)).count() < 2 || !is_needed(root_kind) {
            return None;
        }
        prepare(game, contents);
        let root = game.load_scene(contents.to_vec(), is_needed);
        let nodes = pairs(&mesh, root, is_needed)?;
        let manager = controllers(root).find(|controller| controller.is("NiControllerManager"))?;
        // SAFETY: a manager has a list of its sequences here, and how many there are.
        let sequences: Vec<usize> = unsafe {
            (0..usize::from(manager.get::<u16>(0x5a))).map(|number| manager.at(0x50).get(number * 8)).collect()
        };
        let file = as_file(&mesh, contents);
        let both = Self {
            game,
            have_run: HashSet::new(),
            leaders: HashSet::new(),
            file,
            ours: Moving::default(),
            nodes,
            manager,
            sequences,
            mesh: mesh.clone(),
        };
        both.mark_beats(&mut mesh, random);
        both.set_priorities(&mut mesh, random);
        let ours = Moving::new(&mesh);
        (ours.sequences().len() == both.sequences.len()).then(|| Self { ours, mesh, ..both })
    }

    /// Gives some of the texts of all sequences the names of beats, most of them the same ones. The first text never gets
    /// one, nor does any at the very start: with beats there and at the end, the original divides 0 by 0.
    fn mark_beats(&self, mesh: &mut Nif, random: &mut Random) {
        const BEATS: [&str; 4] = ["m:left", "M:right", "m:both", "start"];
        let beats = 1 + random.below(3) as usize;
        let mut number = 0;
        let manager = mesh.blocks.iter().find_map(|block| match block {
            Block::NiControllerManager(manager) => Some(manager.clone()),
            _ => None,
        });
        for link_to in manager.unwrap().sequences {
            let Some(Block::NiControllerSequence(sequence)) = mesh.get(link_to) else { continue };
            let (texts, start) = (sequence.text_keys.0, sequence.start);
            let theirs = self.object(self.sequences[number]);
            number += 1;
            let Some(theirs) = link(theirs, TEXTS) else { continue };
            let Some(Block::NiTextKeyExtraData(keys)) = texts.and_then(|texts| mesh.blocks.get_mut(texts)) else {
                continue;
            };
            let has_other = random.below(6) == 0;
            // Some begin their round with another beat.
            let first = if random.below(3) == 0 { 1 } else { 0 };
            for (index, TextKey { text, time }) in keys.keys.iter_mut().enumerate() {
                let beat = match index {
                    1 if has_other && *time > start => "m:other",
                    1.. if index <= beats && *time > start => BEATS[(index - 1 + first) % beats],
                    _ => BEATS[3],
                };
                *text = Name::new(beat);
                // SAFETY: the list of its keys, each a time and a `BSFixedString`.
                unsafe { theirs.at(0x20).set(index * 16 + 8, name(self.game, beat)) };
            }
        }
    }

    /// Gives some changes a priority of their own, which those in the game's files do not have.
    fn set_priorities(&self, mesh: &mut Nif, random: &mut Random) {
        let sequences = mesh.blocks.iter().find_map(|block| match block {
            Block::NiControllerManager(manager) => Some(manager.sequences.clone()),
            _ => None,
        });
        let there = sequences.unwrap().into_iter().filter(|link| link.0.is_some());
        for (link, &theirs) in there.zip(&self.sequences) {
            let Some(Block::NiControllerSequence(sequence)) = mesh.blocks.get_mut(link.0.unwrap()) else { continue };
            for (number, item) in sequence.items.iter_mut().enumerate() {
                item.priority = [0, 1, 2, u8::MAX, u8::MAX, u8::MAX][random.below(6) as usize];
                // SAFETY: the list of its changes, each with its priority here.
                unsafe { self.object(theirs).at(0x20).set(number * 0x20 + 0x19, item.priority) };
            }
        }
    }

    /// Takes a sequence out. Says whether ours was there, or what the game did instead.
    fn remove(&mut self, number: usize) -> Result<bool, String> {
        type Function = unsafe extern "win64" fn(usize, usize, &mut usize);
        let (address, mut removed) = (self.sequences.remove(number), 0);
        // SAFETY: the signature of `NiControllerManager::RemoveSequence`.
        unsafe { self.game.function::<Function>(0x1_41c0_d690)(self.manager.address(), address, &mut removed) };
        let is_gone = self.ours.remove(number).is_some();
        if is_gone == (removed == address) { Ok(is_gone) } else { Err(format!("{number} is gone: {is_gone}")) }
    }

    fn object(&self, address: usize) -> SceneObject<'a> {
        // SAFETY: the callers have it from the game.
        unsafe { self.game.scene_object(address) }
    }

    /// Where everything is now, as the newest changes.
    fn pose(&self) -> Vec<Change> {
        let places = self.nodes.iter().filter_map(|&(block, _)| Some((block, self.mesh.blocks[block].placed()?)));
        let changes = places.flat_map(|(block, placed)| {
            let place = placed.transform;
            [Value::Translation(place.translation), Value::Rotation(place.rotation), Value::Scale(place.scale)]
                .map(|value| Change { block, value })
        });
        changes.collect()
    }

    fn update(&mut self, now: f32) {
        let sequences = self.ours.sequences().iter().zip(&self.sequences);
        self.have_run.extend(sequences.filter(|(ours, _)| ours.state() != State::Stopped).map(|(_, &theirs)| theirs));
        self.let_time_go_on(now);
        for change in self.ours.update(now) {
            change.place(&mut self.mesh);
        }
    }

    /// Updates the scene of the game as a whole, or only the controllers of one object after the other.
    fn let_time_go_on(&self, now: f32) {
        #[repr(C, align(16))]
        struct Update {
            time: f32,
            camera: usize,
            flags: u32,
            rest: [u32; 3],
        }
        if now.to_bits() & 1 == 0 {
            return self.nodes[0].1.update(Some(now));
        }
        for (_, object) in &self.nodes {
            let mut update = Update { time: now, camera: 0, flags: 1, rest: [0; 3] };
            // SAFETY: the signature of `NiAVObject::UpdateObjectControllers`.
            unsafe {
                let update_controllers: unsafe extern "win64" fn(usize, *mut Update) =
                    self.game.function(0x1_41b9_a580);
                update_controllers(object.address(), &raw mut update);
            }
        }
    }

    /// Whether everything is where the game has it, and every sequence does the same.
    fn compare(&self) -> Result<(), String> {
        let mut is_at_edge = false;
        for (number, (ours, &theirs)) in self.ours.sequences().iter().zip(&self.sequences).enumerate() {
            let theirs = self.object(theirs);
            // SAFETY: a sequence has its state, its share and its time here.
            let (state, weight, time): (u32, f32, f32) =
                unsafe { (theirs.get(STATE), theirs.get(0x30), theirs.get(0x58)) };
            let states = [
                State::Stopped,
                State::Playing,
                State::EasingIn,
                State::EasingOut,
                State::GivingWay,
                State::TakingOver,
            ];
            let expected = states.get(state as usize).copied().unwrap_or(State::Joining);
            let is_near = |a: f32, b: f32| (a - b).abs() <= 1e-4 * b.abs().max(1.0);
            // A pose is the same at all times. When the game uses one again, it goes on with the time of the last use.
            let has_time = ours.state() != State::Stopped && &*ours.name != POSE;
            // The last digit of a sum decides whether a round has just begun or is about to.
            let is_edge = ours.repeats && is_near((ours.now() - time).abs(), ours.end - ours.start);
            is_at_edge |= has_time && is_edge;
            if ours.state() != expected || has_time && !is_edge && !is_near(ours.now(), time) {
                return Err(format!(
                    "sequence {number} is {:?} at {} and not {expected:?} at {time}, with {weight}",
                    ours.state(),
                    ours.now()
                ));
            }
        }
        if is_at_edge {
            return Ok(());
        }
        for &(block, theirs) in &self.nodes {
            let ours = self.mesh.blocks[block].placed().unwrap().transform;
            // SAFETY: everything that has a place has it here.
            let [x, y, z, [a, b, c, scale]] = unsafe { theirs.get::<[[f32; 4]; 4]>(0x30) };
            let theirs = [x, y, z].map(|[x, y, z, _]| [x, y, z]).concat().into_iter().chain([a, b, c, scale]);
            let ours = ours.rotation.to_cols_array().into_iter().chain(ours.translation.to_array()).chain([ours.scale]);
            // Sums of shares in another order.
            let is_near = |(ours, theirs): (f32, f32)| (ours - theirs).abs() <= 1e-4 * theirs.abs().max(1.0);
            if !ours.clone().zip(theirs.clone()).all(is_near) {
                let [ours, theirs] = [ours.collect::<Vec<_>>(), theirs.collect()];
                return Err(format!("block {block} is at {ours:?} and not at {theirs:?}"));
            }
        }
        Ok(())
    }

    /// Lets the sequences go on, as functions of the manager do not care about that.
    fn set_playing(&self) {
        // SAFETY: a controller has its flags here.
        unsafe { self.manager.set(0x10, self.manager.get::<u16>(0x10) | 8) };
    }

    fn name_of(&self, number: usize) -> usize {
        // SAFETY: a sequence has its name here.
        unsafe { self.object(self.sequences[number]).get(0x10) }
    }

    /// Whether the game finds a sequence by its name, and not another one.
    fn is_found(&self, number: usize) -> bool {
        let name = self.ours.sequences()[number].name;
        !name.is_empty() && self.ours.sequences().iter().filter(|other| other.name == name).count() == 1
    }

    /// Takes over the sequences for poses that the game has added.
    fn find_poses(&mut self) {
        // SAFETY: the list of all sequences. What has gone is 0.
        let all: Vec<usize> = unsafe {
            let count = self.manager.get::<u16>(0x5a).into();
            (0..count).map(|number| self.manager.at(0x50).get(number * 8)).collect()
        };
        for address in all.into_iter().filter(|&address| address != 0) {
            if !self.sequences.contains(&address) {
                self.sequences.push(address);
            }
        }
    }
}

type Manager = usize;
type Text<'a> = &'a usize;

/// Does the same to both, if it can be done. Says what it was.
#[expect(clippy::too_many_lines, reason = "one arm for each kind of change")]
fn disturb(both: &mut Both, random: &mut Random) -> Result<&'static str, String> {
    let count = both.sequences.len() as u32;
    let [from, other, third] = [(); 3].map(|()| random.below(count) as usize);
    let to = if other == from { (from + 1) % count as usize } else { other };
    // Often one that can lead, and the last one of those, as then others before it can go.
    let leads = |number: &usize| {
        let all = both.ours.sequences();
        *number != to && both.have_run.contains(&both.sequences[*number]) && all[to].can_join(&all[*number])
    };
    let third = (0..count as usize).rev().find(leads).filter(|_| random.below(2) == 0).unwrap_or(third);
    // The game starts a sequence that goes over into itself, and then finds that it runs.
    if from == to || ![from, to, third].iter().all(|&number| both.is_found(number)) {
        return Ok("nothing");
    }
    let game = both.game;
    let manager = both.manager.address();
    let (from_name, to_name) = (both.name_of(from), both.name_of(to));
    let (from_address, to_address) = (both.sequences[from], both.sequences[to]);
    let duration = if random.below(4) == 0 { 0.0 } else { random.unit() };
    let priority = random.below(3) as i8;
    let end = both.ours.sequences()[to].end;
    let blend = Blend { duration, time: random.unit() * end, weights: [0.5 + random.unit(), 1.0], priority };
    let [weight, other_weight] = blend.weights;
    // The game asks for the beat before everything if the one that leads has no time yet.
    let can_lead = third != to && both.have_run.contains(&both.sequences[third]);
    let leader = (random.below(2) == 0 && can_lead).then_some(third);
    both.leaders.extend(leader.map(|leader| both.sequences[leader]));
    let leader_name = leader.map_or(0, |leader| both.name_of(leader));
    let text = ["m:right", "M:LEFT", "no such text", ""][random.below(4) as usize];
    let text_name = name(game, text);
    let same = |what: &'static str, ours: bool, theirs: bool| {
        if ours == theirs {
            Ok(if ours { what } else { "a refusal" })
        } else {
            Err(format!("{what} says {ours} and not {theirs}"))
        }
    };
    // The game would empty a pose to hold itself.
    let is_pose = &*both.ours.sequences()[to].name == POSE;
    both.set_playing();
    // SAFETY: these are the signatures of the functions of `NiControllerManager` and of `NiControllerSequence`.
    unsafe {
        match random.below(24) {
            0 | 18.. => {
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32, f32, i32, f32, f32, Text) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_dfc0)(
                    manager,
                    &from_name,
                    &to_name,
                    duration,
                    blend.time,
                    priority.into(),
                    weight,
                    other_weight,
                    &leader_name,
                );
                let ours = both.ours.blend_beside(from, to, &blend, leader);
                // Those behind one that goes get other numbers, also the one that leads.
                let can_go = |&number: &usize| {
                    ![from, to].contains(&number)
                        && !both.leaders.contains(&both.sequences[number])
                        && &*both.ours.sequences()[number].name != POSE
                };
                if let Some(other) = leader.filter(|_| ours && theirs).and_then(|leader| (0..leader).find(can_go)) {
                    both.remove(other)?;
                    return Ok("a blend with a leader, and one less");
                }
                same(if leader.is_some() { "a blend with a leader" } else { "a blend" }, ours, theirs)
            }
            1 => {
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32, Text, i32, f32, f32, Text) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_dda0)(
                    manager,
                    &from_name,
                    &to_name,
                    duration,
                    &text_name,
                    priority.into(),
                    weight,
                    other_weight,
                    &leader_name,
                );
                same("a blend to a text", both.ours.blend_to_text(from, to, text, &blend, leader), theirs)
            }
            2 => {
                type Function = unsafe extern "win64" fn(usize, usize, usize, f32, Text, i32, f32, f32, usize) -> bool;
                let theirs = game.function::<Function>(0x1_41c1_0c50)(
                    0,
                    from_address,
                    to_address,
                    duration,
                    &text_name,
                    priority.into(),
                    weight,
                    other_weight,
                    0,
                );
                same("a blend of two", both.ours.blend_to_text(from, to, text, &blend, None), theirs)
            }
            3..=5 if !both.leaders.contains(&to_address) => {
                // Without any time, the original takes the end of whatever the first one did before.
                let duration = if duration == 0.0 { 0.25 } else { duration };
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32, i32, f32, f32) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_e390)(
                    manager,
                    &from_name,
                    &to_name,
                    duration,
                    priority.into(),
                    weight,
                    other_weight,
                );
                both.leaders.insert(to_address);
                let morph = Morph { duration, weights: blend.weights, priority };
                same("a morph", both.ours.morph(from, to, &morph), theirs)
            }
            6 => {
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32) -> bool;
                game.function::<Function>(0x1_41c0_e530)(manager, &from_name, &to_name, duration);
                both.ours.stop_morph(from, to, duration);
                Ok("the end of a morph")
            }
            7 => {
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32) -> bool;
                let weight = random.signed_unit() * 1.5;
                game.function::<Function>(0x1_41c0_f030)(manager, &from_name, &to_name, weight);
                both.ours.share(from, to, weight);
                Ok("shares")
            }
            8 if !is_pose => {
                type Function = unsafe extern "win64" fn(Manager, Text, f32, f32, i32, Text) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_eb00)(
                    manager,
                    &to_name,
                    blend.time,
                    duration,
                    priority.into(),
                    &leader_name,
                );
                let pose = both.pose();
                let ours = both.ours.blend_from_pose(&pose, to, &blend);
                both.find_poses();
                same("a blend from a pose", ours, theirs)
            }
            9 if !is_pose => {
                type Function = unsafe extern "win64" fn(Manager, usize, f32, f32, i32, usize) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_ed00)(
                    manager,
                    to_address,
                    blend.time,
                    duration,
                    priority.into(),
                    0,
                );
                let pose = both.pose();
                let ours = both.ours.blend_from_pose(&pose, to, &blend);
                both.find_poses();
                same("a blend from a pose into one", ours, theirs)
            }
            10 if !is_pose && both.ours.sequences()[to].state() == State::Stopped => {
                type Function = unsafe extern "win64" fn(Manager, Text, Text, f32, i32, Text) -> bool;
                let theirs = game.function::<Function>(0x1_41c0_e9a0)(
                    manager,
                    &to_name,
                    &text_name,
                    duration,
                    priority.into(),
                    &leader_name,
                );
                let pose = both.pose();
                let ours = both.ours.blend_from_pose_to_text(&pose, to, text, &blend);
                both.find_poses();
                same("a blend from a pose to a text", ours, theirs)
            }
            11 => {
                type Function = unsafe extern "win64" fn(Manager);
                game.function::<Function>(0x1_41c0_f790)(manager);
                let is_pose = |number: &usize| &*both.ours.sequences()[*number].name == POSE;
                let kept: Vec<_> = (0..both.sequences.len()).filter(|number| !is_pose(number)).collect();
                both.sequences = kept.into_iter().map(|number| both.sequences[number]).collect();
                both.ours.forget_poses();
                same("no more poses", both.ours.sequences().len() == both.sequences.len(), true)
            }
            12 | 13 if count < 9 => {
                type Function = unsafe extern "win64" fn(Manager, usize, u32, Text) -> usize;
                // The game adds those of the file itself, so they can be added only once.
                let (file, stream) = (Nif::read(&both.file).unwrap(), game.load_stream(both.file.clone(), is_in_file));
                let index = random.below(file.roots.len() as u32 + 1);
                let new = format!("Added{}", random.number());
                let new_name = name(game, &new);
                let theirs = game.function::<Function>(0x1_41c0_cf00)(manager, stream.address(), index, &new_name);
                let ours = both.ours.add_from_file(&mut both.mesh, &file, index as usize, Some(Name::new(&new)));
                both.sequences.extend((theirs != 0).then_some(theirs));
                same("one from a file", ours == (theirs != 0).then(|| both.sequences.len() - 1), true)
            }
            // The game would use a pose again that is not in its list any more, and follow one that is gone.
            14 if both.leaders.contains(&from_address) => Ok("nothing"),
            14 if count > 2 && &*both.ours.sequences()[from].name != POSE => {
                both.remove(from)?;
                Ok("one less")
            }
            15 => {
                type Function = unsafe extern "win64" fn(Manager, usize, Text, f32, i32, usize) -> bool;
                if is_pose || both.ours.sequences()[to].state() != State::Stopped {
                    return Ok("nothing");
                }
                let theirs = game.function::<Function>(0x1_41c0_ec70)(
                    manager,
                    to_address,
                    &text_name,
                    duration,
                    priority.into(),
                    0,
                );
                let pose = both.pose();
                let ours = both.ours.blend_from_pose_to_text(&pose, to, text, &blend);
                both.find_poses();
                same("a blend from a pose to a text in one", ours, theirs)
            }
            _ if both.leaders.contains(&from_address) => Ok("nothing"),
            _ => {
                type Activate = unsafe extern "win64" fn(usize, i8, bool, f32, f32, usize, bool) -> bool;
                let theirs =
                    game.function::<Activate>(0x1_41c1_5670)(from_address, 0, true, weight, duration, 0, false);
                let start = Start { from_beginning: true, weight, ease_in: duration, priority: 0 };
                same("a start", both.ours.start(from, &start), theirs)
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sequences_go_over_into_others_as_in_the_game() {
    const ONE_OF: u32 = 8;
    const STEPS: u32 = 400;
    let game = game();
    let mut done: HashMap<&str, u32> = HashMap::new();
    let mut count = 0;
    for (path, contents) in meshes(ONE_OF) {
        let mut random = Random::new(contents.len() as u32);
        let Some(mut both) = Both::new(&game, &contents, &mut random) else { continue };
        let mut now = 1.0;
        let mut last = Vec::new();
        for step in 0..STEPS {
            if random.below(4) == 0 {
                let what = disturb(&mut both, &mut random).unwrap_or_else(|error| panic!("{path}, {step}: {error}"));
                *done.entry(what).or_default() += 1;
                last.push((step, what));
                last.drain(..last.len().saturating_sub(5));
            }
            now += 0.01 + random.unit() * 0.4;
            both.update(now);
            both.compare().unwrap_or_else(|error| panic!("{path}, {step} after {last:?}: {error}"));
        }
        count += 1;
    }
    println!("{count} meshes: {done:?}");
    assert!(count > 50 && done.len() == 18 && done.values().all(|&times| times > 5), "{done:?}");
}

/// The file that [`load_named`] gives for any name.
static FILE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Stands for `NiStream::Load` with the name of a file. Loads [`FILE`] into a stream that has its classes already.
unsafe extern "win64" fn load_named(stream: *const Memory, _: *const u8) -> bool {
    let file: &'static [u8] = Box::leak(FILE.lock().unwrap().clone().into());
    let source: &Memory = Box::leak(Memory::new());
    // SAFETY: the signatures of the constructor of `NiMemStream` and of `NiStream::Load` at these addresses.
    unsafe {
        let open: unsafe extern "win64" fn(*const Memory, *const u8, usize) = mem::transmute(0x1_41b4_0260_usize);
        open(source, file.as_ptr(), file.len());
        let load: unsafe extern "win64" fn(*const Memory, *const Memory) -> bool = mem::transmute(0x1_41bb_97e0_usize);
        load(stream, source)
    }
}

/// The names of sequences in the game.
fn names(sequences: &[usize]) -> Vec<String> {
    // SAFETY: the callers have them from the game, and a sequence has its name here.
    let name = |&address: &usize| unsafe {
        let name = *((address + 0x10) as *const *const u8);
        if name.is_null() { String::new() } else { text(name.add(0x18)) }
    };
    sequences.iter().map(name).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sequences_come_from_files_and_go() {
    const LOAD: usize = 0x1_41bb_9540;
    // SAFETY: both have the signature of `NiStream::Load` with the name of a file.
    unsafe { game().with_replaced(LOAD, load_named as *const c_void, add_from_files) };
}

fn add_from_files(game: &Game) {
    let mut count = 0;
    for (path, contents) in meshes(32) {
        let Some(mut both) = Both::new(game, &contents, &mut Random::new(1)) else { continue };
        let file = Nif::read(&both.file).unwrap();
        let mut without_others = both.file.clone();
        leave_out(&mut without_others, |class| !is_in_file(class));
        *FILE.lock().unwrap() = without_others;
        let (manager, before) = (both.manager.address(), both.sequences.len());
        let (own, no_name) = (c"any file".as_ptr(), name(game, ""));
        let mut ours = (Moving::new(&both.mesh), both.mesh.clone());
        let list = Box::leak(Memory::new());
        // SAFETY: the signatures of `NiControllerManager::AddSequenceFromFile` and `AddAllSequencesFromFile`, and of
        // `CreateSequenceFromFile` and `CreateAllSequencesFromFile` of `NiControllerSequence`. The list is an empty
        // `NiTObjectArray` with its functions.
        unsafe {
            for index in 0..=file.roots.len() {
                type Create = unsafe extern "win64" fn(*const i8, u32, &mut usize);
                let mut theirs = 0;
                game.function::<Create>(0x1_41c1_31c0)(own, index as u32, &mut theirs);
                let expected = names(&[theirs].into_iter().filter(|&one| one != 0).collect::<Vec<_>>());
                let found: Vec<_> = sequence_at(&file, index).iter().map(|one| one.name.to_string()).collect();
                assert_eq!(found, expected, "{path}");
            }
            game.function::<unsafe extern "win64" fn(*mut Memory, u32, u32)>(0x1_41c1_00b0)(list, 0, 1);
            type CreateAll = unsafe extern "win64" fn(*const i8, *mut Memory) -> bool;
            assert!(game.function::<CreateAll>(0x1_41c1_33b0)(own, list));
            let all: Vec<usize> =
                (0..usize::from(list.get::<u16>(0x12))).map(|index| *list.get::<*const usize>(8).add(index)).collect();
            let found: Vec<_> = sequences_of(&file).iter().map(|one| one.name.to_string()).collect();
            assert_eq!(found, names(&all), "{path}");

            type Add = unsafe extern "win64" fn(usize, *const i8, u32, &usize) -> usize;
            let added = game.function::<Add>(0x1_41c0_cce0)(manager, own, 0, &no_name);
            assert_eq!(ours.0.add_from_file(&mut ours.1, &file, 0, None), (added != 0).then_some(before));
            type AddAll = unsafe extern "win64" fn(usize, *const i8) -> bool;
            let has_added = game.function::<AddAll>(0x1_41c0_d120)(manager, own);
            assert_eq!(ours.0.add_all_from_file(&mut ours.1, &file), has_added, "{path}");
        }
        both.sequences.clear();
        both.find_poses();
        remove_roots(game, &both.file);
        let found: Vec<_> = ours.0.sequences().iter().map(|one| one.name.to_string()).collect();
        assert_eq!(found, names(&both.sequences), "{path}");

        // One of the new ones runs, and then lets go of everything.
        (both.ours, both.mesh) = ours;
        both.set_playing();
        both.ours.start(before, &Start::default());
        type Activate = unsafe extern "win64" fn(usize, i8, bool, f32, f32, usize, bool) -> bool;
        // SAFETY: the signatures of `Activate` and `ClearTargets` of `NiControllerSequence`.
        unsafe {
            game.function::<Activate>(0x1_41c1_5670)(both.sequences[before], 0, true, 1.0, 0.0, 0, false);
            [1.0, 1.1].into_iter().for_each(|now| both.update(now));
            both.compare().unwrap_or_else(|error| panic!("{path}: {error}"));
            game.function::<unsafe extern "win64" fn(usize)>(0x1_41c1_55e0)(both.sequences[before]);
            both.ours.let_go(before);
            game.function::<Activate>(0x1_41c1_5670)(both.sequences[before], 0, true, 1.0, 0.0, 0, false);
        }
        both.ours.start(before, &Start::default());
        both.set_playing();
        [1.2, 1.5].into_iter().for_each(|now| both.update(now));
        both.compare().unwrap_or_else(|error| panic!("{path} without anything to move: {error}"));
        count += 1;
    }
    assert!(count > 15, "{count} meshes");
}

/// Takes the roots out of a file one by one, from the middle on.
fn remove_roots(game: &Game, contents: &[u8]) {
    let mut file = Nif::read(contents).unwrap();
    let stream = game.load_stream(contents.to_vec(), is_in_file);
    let blocks: Vec<_> = file.roots.iter().filter_map(|root| root.0).collect();
    // SAFETY: a stream has a list of its roots here, in which there can be gaps.
    let roots = || unsafe {
        let (list, count) = (stream.get::<*const usize>(0x360), blocks.len());
        (0..count).map(|root| *list.add(root)).filter(|&root| root != 0).collect::<Vec<_>>()
    };
    let all = roots();
    for number in (blocks.len() / 2..blocks.len()).chain(0..blocks.len() / 2) {
        // SAFETY: the signature of `NiStream::RemoveObject`.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory, usize)>(0x1_41bb_93c0)(stream, all[number]);
        }
        remove_root(&mut file, blocks[number]);
        let left = blocks.iter().zip(&all).filter(|(block, _)| file.roots.iter().any(|root| root.0 == Some(**block)));
        let left: Vec<_> = left.map(|(_, &address)| address).collect();
        assert_eq!(left, roots());
    }
}
