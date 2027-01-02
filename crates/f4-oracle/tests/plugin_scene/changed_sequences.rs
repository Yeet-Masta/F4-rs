//! `f4_formats::nif::animation::extra`, and what `f4_scene::moving::extra` does with sequences in files, against the
//! game.

use std::{collections::HashMap, ffi::CString, ptr};

use f4_core::{name::Name, random::Random};
use f4_formats::nif::{
    Block, Link, Nif,
    animation::{Sequence, SequenceItem},
};
use f4_oracle::{
    game::{Game, game, text},
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use f4_scene::moving::{
    Moving,
    extra::{add_controller, set_priority},
};

use super::original::{controllers, link, meshes, name, pairs, prepare, rename};

/// A sequence of a mesh in the game, and the number of its block.
struct Theirs<'a> {
    game: &'a Game,
    sequence: SceneObject<'a>,
    block: usize,
    /// The number of the block of each interpolator and of each controller.
    blocks: HashMap<usize, usize>,
}

const SIZE_OF_ITEM: usize = 0x20;
const SIZE_OF_TAG: usize = 0x28;

impl<'a> Theirs<'a> {
    fn count(&self) -> usize {
        // SAFETY: a sequence has the number of its places here.
        unsafe { self.sequence.get::<u32>(0x18) as usize }
    }

    fn item(&self, index: usize) -> usize {
        // SAFETY: a sequence has the list of its places here.
        unsafe { self.sequence.get::<usize>(0x20) + index * SIZE_OF_ITEM }
    }

    fn tag(&self, index: usize) -> usize {
        // SAFETY: a sequence has the names for its places here.
        unsafe { self.sequence.get::<usize>(0x28) + index * SIZE_OF_TAG }
    }

    /// The interpolator, the priority and the names of each place.
    fn items(&self) -> Vec<(Option<usize>, u8, Vec<String>)> {
        let one = |index| {
            // SAFETY: a place has its interpolator at its start and its priority here, and the names are five
            // `BSFixedString`s.
            unsafe {
                let interpolator = *(self.item(index) as *const usize);
                let priority = *((self.item(index) + 0x19) as *const u8);
                let names = *(self.tag(index) as *const [*const u8; 5]);
                let names = names.map(|name| if name.is_null() { String::new() } else { text(name.add(0x18)) });
                // One that is not known is not the same as none.
                let block = (interpolator != 0).then(|| self.blocks.get(&interpolator).copied().unwrap_or(usize::MAX));
                (block, priority, names.map(|name| name.to_lowercase()).to_vec())
            }
        };
        (0..self.count()).map(one).collect()
    }

    /// Remembers an interpolator, which then stays when nothing refers to it any more.
    fn know(&mut self, address: usize, block: usize) {
        self.blocks.entry(address).or_insert_with(|| {
            // SAFETY: each object of the game counts here who refers to it.
            unsafe { *((address + 8) as *mut u32) += 1 };
            block
        });
    }

    fn compare(&self, mesh: &Nif) -> Result<(), String> {
        let ours = ours(mesh, self.block).items.iter().map(|item| {
            let names = [item.object, item.property, item.controller_kind, item.controller_id, item.interpolator_id];
            (item.interpolator.0, item.priority, names.map(|name| name.to_lowercase()).to_vec())
        });
        let (ours, theirs): (Vec<_>, _) = (ours.collect(), self.items());
        match ours.iter().zip(&theirs).find(|(ours, theirs)| ours != theirs) {
            Some((ours, theirs)) => Err(format!("{ours:?} instead of {theirs:?}")),
            None if ours.len() != theirs.len() => Err(format!("{} instead of {}", ours.len(), theirs.len())),
            None => Ok(()),
        }
    }
}

fn ours(mesh: &Nif, block: usize) -> &Sequence {
    let Some(Block::NiControllerSequence(sequence)) = mesh.blocks.get(block) else { panic!("no sequence") };
    sequence
}

/// Controllers that the game loads here, with what is needed for them.
fn is_needed(class: &str) -> bool {
    super::sequences::is_needed(class)
        || ["NiVisController", "NiBoolInterpolator", "NiBoolData", "NiPointLight", "NiFloatInterpolator", "NiFloatData"]
            .contains(&class)
        || ["NiLightDimmerController", "NiLightRadiusController", "NiLightColorController", "NiPoint3Interpolator"]
            .contains(&class)
        || ["NiPosData", "NiPathInterpolator"].contains(&class)
}

/// Every place has something in the game that it has here, before anything is changed.
fn theirs<'a>(game: &'a Game, mesh: &mut Nif, root: SceneObject<'a>) -> Option<(SceneObject<'a>, Vec<Theirs<'a>>)> {
    let manager = controllers(root).find(|controller| controller.is("NiControllerManager"))?;
    let links = mesh.blocks.iter().find_map(|block| match block {
        Block::NiControllerManager(manager) => Some(manager.sequences.clone()),
        _ => None,
    })?;
    let numbers = links.into_iter().filter_map(|link| link.0);
    let sequences = numbers.enumerate().map(|(number, block)| {
        // SAFETY: a manager has a list of its sequences here.
        let sequence = unsafe { manager.at(0x50).at(number * 8) };
        let mut theirs = Theirs { game, sequence, block, blocks: HashMap::new() };
        // What the game does without here is not there for us either.
        let kinds: Vec<&str> = mesh.blocks.iter().map(Block::kind).collect();
        let items = ours(mesh, block).items.clone();
        let items = items.into_iter().map(|item| {
            let is_there = |link: Link| Link(link.0.filter(|&block| is_needed(kinds[block])));
            SequenceItem { interpolator: is_there(item.interpolator), ..item }
        });
        let items: Vec<_> = items.collect();
        for (index, item) in items.iter().enumerate() {
            // SAFETY: the interpolator of a place is at its start.
            let address = unsafe { *(theirs.item(index) as *const usize) };
            if let Some(block) = item.interpolator.0 {
                theirs.know(address, block);
            }
        }
        if let Some(Block::NiControllerSequence(sequence)) = mesh.blocks.get_mut(block) {
            sequence.items = items;
        }
        theirs
    });
    Some((manager, sequences.collect()))
}

/// Changes both at random.
#[expect(clippy::too_many_lines, reason = "one arm for each kind of change")]
fn change(
    mesh: &mut Nif,
    theirs: &mut Theirs,
    nodes: &[(usize, SceneObject)],
    random: &mut Random,
) -> Result<&'static str, String> {
    let game = theirs.game;
    let sequence = theirs.sequence.address();
    let index = random.below(theirs.count() as u32) as usize;
    // Those with properties, and what is in them, are rare.
    let has_texts = |number: usize| {
        let links = mesh.blocks[number].placed().into_iter().flat_map(|placed| &placed.object.extra_data);
        links.filter_map(|&link| mesh.get(link)).any(|data| matches!(data, Block::NiStringExtraData(_)))
    };
    let is_near = |&&(number, _): &&(usize, SceneObject)| {
        let is_in = |(parent, _): &(usize, SceneObject)| {
            let children = mesh.blocks[*parent].node().into_iter().flat_map(|node| &node.children);
            has_texts(*parent) && children.copied().any(|child| child.0 == Some(number))
        };
        has_texts(number) || nodes.iter().any(is_in)
    };
    let near: Vec<_> = nodes.iter().filter(is_near).copied().collect();
    let nodes_here = if near.is_empty() || random.below(2) == 0 { nodes } else { &near };
    let (number, node) = nodes_here[random.below(nodes_here.len() as u32) as usize];
    let object = mesh.blocks[number].placed().unwrap().object.name;
    let Some(Block::NiControllerSequence(block)) = mesh.blocks.get_mut(theirs.block) else { panic!("no sequence") };
    // SAFETY: these are the signatures of functions of `NiControllerSequence`.
    unsafe {
        match random.below(6) {
            0 => {
                game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_41c1_38f0)(sequence, index as u32);
                block.take(index);
                Ok("one less")
            }
            1 | 2 => {
                type Function = unsafe extern "win64" fn(usize, usize, *const [usize; 5], u8) -> i32;
                let Some((&address, &interpolator)) = theirs.blocks.iter().min_by_key(|(_, block)| **block) else {
                    return Ok("nothing");
                };
                let priority = [3, 0xff][random.below(2) as usize];
                let names =
                    [&*object, ["", "NiAlphaProperty"][random.below(2) as usize], "NiVisController", "", "Rate"];
                let tag = names.map(|text| if text.is_empty() { 0 } else { name(game, text) });
                let expected = game.function::<Function>(0x1_41c1_4b70)(sequence, address, &raw const tag, priority);
                let [object, property, controller_kind, controller_id, interpolator_id] = names.map(Name::new);
                let item = SequenceItem {
                    interpolator: Link(Some(interpolator)),
                    priority,
                    object,
                    property,
                    controller_kind,
                    controller_id,
                    interpolator_id,
                    ..SequenceItem::empty()
                };
                let place = block.add(item);
                if place.map_or(-1, |place| place as i32) != expected {
                    return Err(format!("put into {place:?} instead of {expected}"));
                }
                Ok(if expected < 0 { "no room" } else { "one more" })
            }
            // The game needs the name of an object.
            3 if *(theirs.tag(index) as *const usize) != 0 || *(theirs.item(index) as *const usize) == 0 => {
                let mut path = [1_u8; 1024];
                game.function::<unsafe extern "win64" fn(usize, u32, *mut u8)>(0x1_41c1_4670)(
                    sequence,
                    index as u32,
                    path.as_mut_ptr(),
                );
                let (ours, expected) = (block.items[index].path(), text(path.as_ptr()));
                // A name in a file can be empty or missing, which the game tells apart.
                let expected = expected.trim_end_matches("\nPROP\n").to_owned();
                if !ours.eq_ignore_ascii_case(&expected) {
                    return Err(format!("{ours:?} instead of {expected:?}"));
                }
                let is_tread = game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_41c1_a200);
                let tread = name(game, "BSTreadTransfController");
                let tag = theirs.tag(index) as *mut usize;
                let kind = tag.add(2).replace(if random.below(2) == 0 { tread } else { *tag.add(2) });
                let item = SequenceItem {
                    controller_kind: Name::new(&if *tag.add(2) == 0 {
                        String::new()
                    } else {
                        text((*tag.add(2) + 0x18) as *const u8)
                    }),
                    ..SequenceItem::empty()
                };
                let expected = is_tread(tag as usize);
                tag.add(2).write(kind);
                if item.is_tread() != expected {
                    return Err(format!("a tread: {} instead of {expected}", item.is_tread()));
                }
                Ok(if expected { "a path and a tread" } else { "a path" })
            }
            4 => {
                let root = nodes[0];
                game.function::<unsafe extern "win64" fn(usize, u32, usize)>(0x1_41c1_6cd0)(
                    sequence,
                    index as u32,
                    root.1.address(),
                );
                let before = block.items[index].priority;
                set_priority(mesh, theirs.block, index, root.0);
                let now = ours(mesh, theirs.block).items[index].priority;
                Ok(if before == now {
                    "a priority stays"
                } else if now == 0 {
                    "no priority"
                } else {
                    "a priority"
                })
            }
            _ => {
                let Some(controller) = controllers(node).next().filter(|_| !object.is_empty()) else {
                    return Ok("nothing");
                };
                let Some(block) = mesh.blocks[number].placed().unwrap().object.controller.0 else {
                    return Ok("nothing");
                };
                // Sequences have put something else into the controllers that they change.
                let has_own = mesh.blocks[block].interpolator().and_then(|link| mesh.get(link));
                if !is_needed(mesh.blocks[block].kind()) || !has_own.is_some_and(|own| is_needed(own.kind())) {
                    return Ok("nothing");
                }
                if let (Some(interpolator), Some(address)) =
                    (mesh.blocks[block].interpolator().unwrap().0, link(controller, 0x48))
                {
                    theirs.know(address.address(), interpolator);
                }
                let path = [object.to_string(), format!("{object}\nPROP\nNiAlphaProperty")];
                let path = &path[random.below(2) as usize];
                let c_path = CString::new(path.as_str()).unwrap();
                controller.set(0x10, controller.get::<u16>(0x10) | 1 << 4);
                type Function = unsafe extern "win64" fn(usize, *const i8, usize) -> bool;
                let expected =
                    game.function::<Function>(0x1_41c1_4780)(sequence, c_path.as_ptr(), controller.address());
                // No file has one that runs backwards.
                if let Some(common) = mesh.blocks[block].controller_mut() {
                    common.flags |= 1 << 4;
                }
                let has_added = add_controller(mesh, theirs.block, path, block);
                let common = mesh.blocks[block].controller().unwrap();
                let (flags, frequency): (u16, f32) = (controller.get(0x10), controller.get(0x14));
                // The flag for sequences was not in the file.
                const MANAGED: u16 = 1 << 5;
                if has_added != expected || common.flags | MANAGED != flags | MANAGED || common.frequency != frequency {
                    return Err(format!("a controller with {has_added}, {common:?}, not {expected}, {flags:#x}"));
                }
                Ok("a controller")
            }
        }
    }
}

/// Stands for `NiTextKeyMatch::IsKeyMatch`, for texts with an `n`.
unsafe extern "win64" fn has_n(_: usize, key: *const *const u8) -> bool {
    // SAFETY: the game gives it a `BSFixedString`.
    unsafe { !(*key).is_null() && text((*key).add(0x18)).contains('n') }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sequences_in_files_change_as_in_the_game() {
    const ONE_OF: u32 = 8;
    const STEPS: u32 = 60;
    let game = game();
    let mut done: HashMap<&str, u32> = HashMap::new();
    let mut count = 0;
    for (path, contents) in meshes(ONE_OF) {
        let mut random = Random::new(contents.len() as u32);
        let Ok(mesh) = Nif::read(&contents) else { continue };
        if !mesh.blocks.iter().any(|block| matches!(block, Block::NiControllerSequence(_))) {
            continue;
        }
        // The game's own files have no priorities, but these have the same place.
        let (names, texts): (Vec<_>, Vec<_>) = mesh
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::NiStringExtraData(data) => Some((data.name, data.text)),
                _ => None,
            })
            .unzip();
        let priority =
            ["Size = 1\r\nBSPriority# 12x", "BSPriority#-3", "BSPriority#", "Nothing"][random.below(4) as usize];
        let contents = rename(&contents, |text| match text {
            "" => None,
            _ if names.iter().any(|old| **old == *text) => Some("UPB".to_owned()),
            _ if texts.iter().any(|old| **old == *text) => Some(priority.to_owned()),
            _ => None,
        });
        let mut mesh = Nif::read(&contents).unwrap();
        if !is_needed(mesh.blocks[mesh.roots[0].0.unwrap()].kind()) {
            continue;
        }
        prepare(&game, &contents);
        let root = game.load_scene(contents, is_needed);
        let Some(nodes) = pairs(&mesh, root, is_needed) else { continue };
        let Some((manager, mut sequences)) = theirs(&game, &mut mesh, root) else { continue };
        bind_again(&game, root, &sequences);
        for theirs in &mut sequences {
            if theirs.count() == 0 {
                continue;
            }
            for step in 0..STEPS {
                let what = change(&mut mesh, theirs, &nodes, &mut random).and_then(|what| {
                    theirs.compare(&mesh).map_err(|error| format!("after {what}: {error}")).map(|()| what)
                });
                let what = what.unwrap_or_else(|error| panic!("{path}, step {step}: {error}"));
                *done.entry(what).or_default() += 1;
            }
        }
        compare_times(&game, &mesh, &sequences);
        // SAFETY: the signature of `NiControllerManager::RemoveAllSequences`, and the number of its sequences.
        let left = unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_41c0_d9a0)(manager.address());
            manager.get::<u16>(0x5a)
        };
        let mut ours = Moving::new(&mesh);
        ours.remove_all();
        assert_eq!(ours.sequences().len(), usize::from(left));
        count += 1;
    }
    println!("{count} meshes: {done:?}");
    assert!(count > 50 && done.len() == 9 && done.values().all(|&times| times > 5), "{done:?}");
}

/// Compares when texts come.
fn compare_times(game: &Game, mesh: &Nif, sequences: &[Theirs]) {
    let ours = Moving::new(mesh);
    let functions = [nothing as *const std::ffi::c_void, nothing as *const _, has_n as *const _];
    let mut matcher = Memory::new();
    matcher.set(0, functions.as_ptr());
    for (ours, theirs) in ours.sequences().iter().zip(sequences) {
        for text in ["start", "END", "no such text", ""] {
            let key = if text.is_empty() { 0 } else { name(game, text) };
            // SAFETY: the signatures of both forms of `NiControllerSequence::GetKeyTimeAt`. The matcher has the only
            // function that the second one calls.
            let expected = unsafe {
                [
                    game.function::<unsafe extern "win64" fn(usize, &usize) -> f32>(0x1_41c1_4430)(
                        theirs.sequence.address(),
                        &key,
                    ),
                    game.function::<unsafe extern "win64" fn(usize, *const Memory) -> f32>(0x1_41c1_4590)(
                        theirs.sequence.address(),
                        ptr::from_ref(&*matcher),
                    ),
                ]
            };
            let has_n = |text: &str| text.contains('n');
            assert_eq!([ours.time_of(text), ours.time_where(has_n)].map(|time| time.unwrap_or(f32::MIN)), expected);
        }
    }
}

/// Lets each sequence forget what its changes of places go to, and the game look for that again. It finds the same by
/// the names of objects, which is how [`Moving`] connects them in the first place.
fn bind_again(game: &Game, root: SceneObject, sequences: &[Theirs]) {
    const GOES_TO: usize = 0x10;
    let is_group = |controller: &SceneObject| controller.is("NiMultiTargetTransformController");
    let Some(group) = controllers(root).find(is_group) else { return };
    for theirs in sequences {
        for (index, names) in theirs.items().into_iter().map(|(_, _, names)| names).enumerate() {
            let place = (theirs.item(index) + GOES_TO) as *mut usize;
            // SAFETY: each place has what it goes to here, and the signature is that of `ChangeBlendInterpolator`. The
            // group has a list of what its nodes get, of this size.
            unsafe {
                let before = place.read();
                let of_group = group.get::<usize>(0x48)..group.get::<usize>(0x48) + 0x10_000;
                if names[2] != "nitransformcontroller" || !of_group.contains(&before) {
                    continue;
                }
                place.write(0);
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_41c1_69a0)(
                    theirs.sequence.address(),
                    root.address(),
                );
                assert_eq!(place.read(), before, "{names:?}");
            }
        }
    }
}
