//! Changes of forms, and questions about them.

use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::{CStr, CString, c_char, c_void},
    iter, ptr,
};

use f4_core::random::Random;
use f4_forms::{
    FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    camera::Zoom,
    destructible::{Destructible, DestructionStage},
    dialogue::{Topic, extra::TopicOrder},
    equipment::{Armor, ArmorModel, Weapon, extra::Sex},
    faction::{Faction, Reaction},
    form::extra::remove_form,
    furnishing::{Placement, StaticCollection},
    item::{Book, Teaches},
    scene::{Scene, SceneActor},
    store::extra::NewName,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::Memory,
};
use glam::Vec3;

use crate::{field, list, load, numbers, read, record, records, with_head};

/// Writes a value into a form of the game.
fn set<T>(form: &GameForm, offset: usize, value: T) {
    // SAFETY: the callers name places of the original's classes that hold one.
    unsafe { ((form.address + offset) as *mut T).write_unaligned(value) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_answer_the_same() {
    let game = game();
    let usual = read::<Weapon>(131, &[]);
    let records = records(Weapon::TAG);
    let empty = iter::once((Vec::new(), usual));
    let all = records.iter().map(|(_, version, data)| (data.clone(), read::<Weapon>(*version, data))).chain(empty);
    let mut counts = [0; 2];
    for ((data, ours), version) in all.zip(records.iter().map(|(_, version, _)| *version).chain([131])) {
        let theirs = game.load_form(Weapon::TAG, version, &data);
        let (address, ours) = (theirs.address, &ours.data);
        // SAFETY: the signatures of the originals. Without an instance, they look at the form.
        unsafe {
            let reach = game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x1_40de_b730)(address, 0);
            assert_eq!(ours.stats.reach.to_bits(), reach.to_bits());
            let link: unsafe extern "win64" fn(usize, usize) -> u64 = game.function(0x1_40e0_d6f0);
            assert_eq!(ours.critical_effect.map_or(0, |link| link.id.0.into()), link(address, 0));
            let link: unsafe extern "win64" fn(usize, usize) -> u64 = game.function(0x1_40f8_bdd0);
            assert_eq!(ours.noises.fast_equip.map_or(0, |link| link.id.0.into()), link(address, 0));
            let is_minor: unsafe extern "win64" fn(usize, usize) -> bool = game.function(0x1_40e0_d730);
            // The second argument is the instance, whose flags are at the same place as those of the form.
            let is_minor = is_minor(address, 0);
            assert_eq!(ours.stats.is_minor_crime(), is_minor);
            counts[usize::from(is_minor)] += 1;
            let seconds = game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_4035_9800)(address);
            assert_eq!(ours.rumble_seconds().to_bits(), seconds.to_bits());
        }
    }
    println!("{counts:?} weapons");
    assert!(counts.iter().all(|count| *count > 0));
}

#[test]
#[ignore = "needs the game's executable"]
fn weapons_zoom_the_same() {
    /// Where weapons have their zoom, and where that has its factor.
    const ZOOM: usize = 0x228;
    const FACTOR: usize = 0x20;
    /// Whether this thread gives new forms no number. The game would look for a free one.
    const HAS_NO_NUMBER: usize = 0x6fa;
    let game = game();
    for factors in [[1.0, 1.0], [1.0, 2.5], [2.5, 1.0], [0.0, 3.0]] {
        let weapon = game.create_form(Weapon::TAG).unwrap();
        let mut ours = None;
        for factor in factors {
            // SAFETY: the signature of `SetIronSightFOV`, and the place of a pointer to a `BGSZoomData`.
            let theirs: Option<u32> = game.with_actor_values(|| unsafe {
                game.thread_local::<bool>(HAS_NO_NUMBER).write(true);
                game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_4034_c910)(weapon.address, factor);
                game.thread_local::<bool>(HAS_NO_NUMBER).write(false);
                let zoom = GameForm { address: weapon.get(ZOOM) };
                (zoom.address != 0).then(|| zoom.get(FACTOR))
            });
            Zoom::set_factor(&mut ours, factor);
            assert_eq!(ours.map(|zoom| zoom.factor.to_bits()), theirs);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn stages_of_damage_change_the_same() {
    let game = game();
    let mut random = Random::new(1);
    for _ in 0..500 {
        let count = random.below(6) as u8;
        let mut data = field(b"DEST", &[100, 0, 0, 0, count, 0, 0, 0]);
        for index in 0..count {
            let health = [0, 30, 30, 127, 128, 255][random.below(6) as usize];
            let mut stage = vec![health, index, index, 0];
            stage.extend([0; 16]);
            data.extend(field(b"DSTD", &stage));
            data.extend(field(b"DSTF", &[]));
        }
        let form = game.load_form(Weapon::TAG, 131, &data);
        let mut ours: Destructible = read::<Weapon>(131, &data).data.equipment.destructible.unwrap();
        let part = weapon_part(&form);
        for _ in 0..4 {
            let index = random.below(7);
            // SAFETY: the signatures of `SortStages` and `RemoveStage`.
            unsafe {
                if random.below(2) == 0 {
                    ours.sort_stages();
                    game.function::<unsafe extern "win64" fn(usize)>(0x1_4013_9f90)(part);
                } else {
                    ours.remove_stage(index as usize);
                    game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4013_a1a0)(part, index);
                }
            }
            // SAFETY: the places and types are those of `DestructibleObjectData` and its stages.
            let theirs: Vec<[u8; 2]> = unsafe {
                let data = GameForm { address: GameForm { address: part }.get(8) };
                let stages = GameForm { address: data.get(8) };
                let stage = |place: usize| GameForm { address: stages.get(place * 8) }.get(0);
                (0..data.get::<u8>(4).into()).map(stage).collect()
            };
            let ours = ours.stages.iter().map(|DestructionStage { model_stage, health, .. }| [*model_stage, *health]);
            assert_eq!(ours.collect::<Vec<_>>(), theirs);
        }
    }
}

/// Where a weapon has what says how it breaks.
fn weapon_part(weapon: &GameForm) -> usize {
    weapon.address + 0xe0
}

#[test]
#[ignore = "needs the game's executable"]
fn reactions_are_found_and_removed_the_same() {
    /// Where factions have a `TESReactionForm`, and where that has its list.
    const REACTIONS: usize = 0x30;
    const LIST: usize = 8;
    extern "win64" fn is_odd(form: usize, _: usize) -> bool {
        form % 2 == 1
    }
    type Find =
        unsafe extern "win64" fn(usize, *mut usize, Option<extern "win64" fn(usize, usize) -> bool>, usize) -> i32;
    let game = game();
    let mut random = Random::new(2);
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            let value = [i32::MIN, i32::MAX, -5, 0, 5, 5, 7][random.below(7) as usize];
            data.extend(field(b"XNAM", &numbers(&[0x900 + random.below(8), value.cast_unsigned(), random.below(2)])));
        }
        let form = game.load_form(Faction::TAG, 131, &data);
        let mut ours = read::<Faction>(131, &data).data.reactions;
        let part = form.address + REACTIONS;
        let only_odd = random.below(2) == 0;
        let wanted = |reaction: &Reaction| !only_odd || reaction.to.unwrap().id.0 % 2 == 1;
        let found = [Reaction::lowest(&ours, wanted), Reaction::highest(&ours, wanted)];
        for (ours, address) in found.into_iter().zip([0x1_4016_5710, 0x1_4016_57b0]) {
            let mut whom = 0;
            // SAFETY: the signature of `GetLowestReaction` and `GetHighestReaction`.
            let theirs =
                unsafe { game.function::<Find>(address)(part, &raw mut whom, only_odd.then_some(is_odd as _), 0) };
            let ours = ours.map_or((0, 0), |ours| (ours.reaction, ours.to.unwrap().id.0 as usize));
            assert_eq!(ours, (theirs, whom));
        }
        if ours.is_empty() {
            continue;
        }
        let place = random.below(ours.len() as u32) as usize;
        let item = list(part + LIST)[place];
        // SAFETY: the signature of `RemoveReactionItem`, and the places and types of a `GROUP_REACTION`.
        let theirs: Vec<_> = unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4016_5fd0)(part, item);
            let items = list(part + LIST).into_iter().map(|address| GameForm { address });
            items.map(|item| (item.get::<u64>(0), item.get::<[i32; 2]>(8))).collect()
        };
        Reaction::remove(&mut ours, place);
        let ours = ours.iter().map(|ours| (ours.to.unwrap().id.0.into(), [ours.reaction, ours.in_fight]));
        assert_eq!(ours.collect::<Vec<_>>(), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn values_of_forms_are_removed_the_same() {
    let game = game();
    let mut random = Random::new(3);
    for _ in 0..500 {
        let pairs: Vec<u32> = (0..random.below(5)).flat_map(|index| [0x900 + index, index * 3]).collect();
        let data = field(b"DAMA", &numbers(&pairs));
        let weapon = game.load_form(Weapon::TAG, 131, &data);
        let mut ours = read::<Weapon>(131, &data).data.equipment.damage_types;
        let place = weapon.address + DAMAGE_TYPES;
        for _ in 0..3 {
            let form = 0x900 + random.below(6);
            remove_form(&mut ours, Link::new(FormId(form)));
            // SAFETY: the signature of `BGSTypedFormValuePair::RemoveForm`, and the place of its array.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(usize, u64)>(0x1_4015_5280)(place, form.into());
                let pairs = GameForm { address: weapon.get(DAMAGE_TYPES) };
                if pairs.address == 0 { Vec::new() } else { pairs.array::<[u32; 4]>(0) }
            };
            let theirs: Vec<_> = theirs.iter().map(|&[form, _, number, _]| (form, number)).collect();
            assert_eq!(ours.iter().map(|(form, number)| (form.id.0, *number)).collect::<Vec<_>>(), theirs);
        }
    }
}

/// Where weapons have the address of their kinds of damage.
const DAMAGE_TYPES: usize = 0x198 + 0xb0;

#[test]
#[ignore = "needs the game's executable"]
fn books_teach_the_same() {
    /// Where books have their flags and what they teach.
    const FLAGS: usize = 0x170;
    const TEACHES: usize = 0x178;
    let game = game();
    let mut random = Random::new(4);
    for _ in 0..3000 {
        let data =
            field(b"DNAM", &[&[random.below(32) as u8][..], &numbers(&[random.below(2) * 0x900, 0, 0])].concat());
        let theirs = game.load_form(Book::TAG, 131, &data);
        let mut ours = read::<Book>(131, &data).data;
        for _ in 0..4 {
            let form = random.below(2) * (0x900 + random.below(9));
            let teaches = random.below(2) == 0;
            let id = FormId(form);
            let choice = random.below(6);
            match choice {
                0 => ours.set_value(id.link()),
                1 => ours.set_spell(id.link()),
                2 => ours.set_perk(id.link()),
                3 => ours.set_teaches_perk(teaches),
                4 => ours.set_teaches_value(teaches),
                _ => ours.set_teaches_spell(teaches),
            }
            // SAFETY: the signatures of the originals, and the places of `OBJ_BOOK`.
            let (flags, link) = unsafe {
                let argument = if choice < 3 { form as usize } else { teaches.into() };
                let addresses =
                    [0x1_4033_6940, 0x1_4033_69e0, 0x1_4033_6a80, 0x1_4033_8780, 0x1_4033_87d0, 0x1_4033_8910];
                let change: unsafe extern "win64" fn(usize, usize) = game.function(addresses[choice as usize]);
                change(theirs.address, argument);
                (theirs.get::<u8>(FLAGS), theirs.get::<u32>(TEACHES))
            };
            assert_eq!(ours.flags, flags);
            let link = FormId(link);
            let expected = if flags & Book::TEACHES_SPELL != 0 {
                Teaches::Spell(link.link())
            } else if flags & Book::TEACHES_VALUE != 0 {
                Teaches::Value(link.link::<ActorValue>())
            } else if flags & Book::TEACHES_PERK != 0 {
                Teaches::Perk(link.link())
            } else {
                // Nobody reads what stays there then. It would come back, and here it does not.
                set(&theirs, TEACHES, 0_usize);
                Teaches::Nothing
            };
            assert_eq!(ours.teaches, expected);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn actors_of_scenes_change_the_same() {
    let game = game();
    let mut random = Random::new(5);
    for _ in 0..300 {
        let theirs = game.load_form(Scene::TAG, 131, &[]);
        let mut ours = Scene::default();
        for _ in 0..12 {
            let alias = [0, 1, 2, 7, u32::MAX][random.below(5) as usize];
            if random.below(2) == 0 {
                ours.add_actor(alias);
                // SAFETY: the signature of `AddActorAlias`.
                unsafe { game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4058_aa30)(theirs.address, alias) };
            } else {
                let (bit, value) = (random.below(32) as u8, random.below(2) == 0);
                let is_there = ours.actors.iter().any(|actor| actor.alias == alias);
                ours.set_actor_flag(alias, bit, value);
                if is_there {
                    // SAFETY: the signature of `SetSceneActorFlagValue`.
                    unsafe {
                        game.function::<unsafe extern "win64" fn(usize, u32, u32, bool)>(0x1_4058_c870)(
                            theirs.address,
                            alias,
                            bit.into(),
                            value,
                        );
                    }
                }
            }
            // SAFETY: the places of three arrays of a `BGSScene`.
            let actors = unsafe { [0x48, 0x60, 0x78].map(|place| theirs.array::<u32>(place)) };
            let ours_of = |part: fn(&SceneActor) -> u32| ours.actors.iter().map(part).collect::<Vec<_>>();
            assert_eq!([ours_of(|a| a.alias), ours_of(|a| a.flags), ours_of(|a| a.progression)], actors);
        }
    }
}

/// Topics with these names and priorities, for the port and for the game, which only asks them for these two.
struct Topics {
    forms: Forms,
    links: Vec<Link<Topic>>,
    theirs: Vec<Box<Memory>>,
}

impl Topics {
    /// The game's function for the name of a form, in the table of all functions.
    const NAME: usize = 0x1d0 / 8;

    fn new(random: &mut Random) -> Self {
        unsafe extern "win64" fn name(topic: *const Memory) -> *const c_char {
            // SAFETY: `new` puts the address of the text there.
            unsafe { (*topic).get::<usize>(0x80) as *const c_char }
        }
        static FUNCTIONS: [unsafe extern "win64" fn(*const Memory) -> *const c_char; Topics::NAME + 1] =
            [name; Topics::NAME + 1];
        let (mut contents, mut links, mut theirs) = (Vec::new(), Vec::new(), Vec::new());
        for id in 0x800..0x808 {
            let priority = [10.0_f32, 50.0, 50.0, 200.0][random.below(4) as usize];
            // Few letters, so that some are alike but for their case.
            let text = ["Alpha", "beta", "Gamma", "_x", "Zeta", "alphabet"][random.below(6) as usize];
            let text = format!("{text}{id:x}");
            let text = if random.below(2) == 0 { text.to_uppercase() } else { text };
            let text = CString::new(text).unwrap();
            contents.push(record(
                Topic::TAG,
                id,
                &[(b"EDID", text.as_bytes_with_nul().to_vec()), (b"PNAM", priority.to_le_bytes().to_vec())],
            ));
            let mut topic = Memory::new();
            topic.set(0, FUNCTIONS.as_ptr());
            topic.set(0x34, if priority > 100.0 { u32::MAX } else { (priority as u32) << 24 | 77 });
            topic.set(0x80, text.into_raw());
            links.push(Link::new(FormId(id)));
            theirs.push(topic);
        }
        Self { forms: load(&contents), links, theirs }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn topics_are_sorted_the_same() {
    let game = game();
    let mut random = Random::new(6);
    for _ in 0..3000 {
        let topics = Topics::new(&mut random);
        let (order, by_priority) = [(TopicOrder::Name, false), (TopicOrder::Priority, true)][random.below(2) as usize];
        // Some topics are there twice.
        let places: Vec<usize> = (0..random.below(9)).map(|_| random.below(8) as usize).collect();
        let address = |place: usize| topics.theirs[place].address();
        for pair in places.windows(2) {
            let [one, other] = [pair[0], pair[1]].map(|place| topics.forms.get(topics.links[place]).unwrap());
            // SAFETY: the signature of `CompareTopics`.
            let theirs = unsafe {
                let compare: unsafe extern "win64" fn(usize, usize, bool) -> bool = game.function(0x1_4061_9db0);
                compare(address(pair[0]), address(pair[1]), by_priority)
            };
            assert_eq!(order.is_behind(one, other), theirs);
        }
        let place_of = |address: usize| topics.theirs.iter().position(|topic| topic.address() == address).unwrap();
        let mut theirs = [0_usize; 2];
        let mut ours = Vec::new();
        if random.below(2) == 0 {
            for &place in &places {
                order.insert(&mut ours, topics.links[place], &topics.forms);
                // SAFETY: the signature of `AddTopicToSortedList`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, *mut usize, bool)>(0x1_4061_9c80)(
                        address(place),
                        theirs.as_mut_ptr(),
                        by_priority,
                    );
                }
            }
        } else {
            ours.extend(places.iter().map(|&place| topics.links[place]));
            // The game frees the nodes, so they have to be its own.
            for &place in places.iter().rev() {
                let topic = address(place);
                // SAFETY: the signature of `BSSimpleList<TESTopic *>::AddHead`.
                unsafe { add_head(&game, &mut theirs, topic) };
            }
            order.sort(&mut ours, &topics.forms);
            // SAFETY: the signature of `SortTopics`.
            unsafe {
                game.function::<unsafe extern "win64" fn(bool, *mut usize)>(0x1_4061_9e70)(
                    by_priority,
                    theirs.as_mut_ptr(),
                );
            }
        }
        let theirs: Vec<_> =
            list(theirs.as_ptr().addr()).into_iter().map(|address| topics.links[place_of(address)]).collect();
        assert_eq!(ours, theirs, "{places:?} {order:?}");
    }
}

/// Memory of the game's own.
fn allocate(game: &Game, size: usize) -> usize {
    // SAFETY: the signature of `MemoryManager::Allocate`, and the place of the only one.
    unsafe {
        let manager = game.global::<u8>(0x1_438c_c980);
        game.function::<unsafe extern "win64" fn(*mut u8, usize, u32, bool) -> usize>(0x1_41b0_efd0)(
            manager, size, 0, false,
        )
    }
}

/// Puts something at the start of a `BSSimpleList`.
///
/// # Safety
///
/// It must be one whose nodes are the game's.
unsafe fn add_head(game: &Game, list: &mut [usize; 2], item: usize) {
    if list[0] != 0 {
        let node = allocate(game, 16);
        // SAFETY: there is room for a node.
        unsafe { ptr::with_exposed_provenance_mut::<[usize; 2]>(node).write(*list) };
        list[1] = node;
    }
    list[0] = item;
}

#[test]
#[ignore = "needs the game's executable"]
fn answers_are_inserted_the_same() {
    /// Where topics have their answers, how many there are, and for how many there is room.
    const ANSWERS: usize = 0x50;
    const COUNT: usize = 0x60;
    let game = game();
    let mut random = Random::new(7);
    for _ in 0..500 {
        let topic = game.load_form(Topic::TAG, 131, &[]);
        let mut ours = Topic::default();
        let mut next = 0x900;
        for _ in 0..6 {
            let new: Vec<u64> = (0..random.below(4)).map(|index| u64::from(next + index)).collect();
            next += 4;
            let place = random.below(ours.answers.len() as u32 + 1);
            let links: Vec<_> = new.iter().map(|&id| Link::new(FormId(id as u32))).collect();
            ours.insert_answers(place as usize, &links);
            let array = [0, new.as_ptr().addr(), new.len(), new.len()];
            // SAFETY: the signature of `InsertTopicInfosAt`, which reads a `BSScrapArray`, and the places of a topic.
            let theirs = unsafe {
                let insert: unsafe extern "win64" fn(usize, u32, *const usize) = game.function(0x1_4061_c240);
                insert(topic.address, place, array.as_ptr());
                let answers = GameForm { address: topic.get(ANSWERS) };
                (0..topic.get::<u32>(COUNT) as usize).map(|place| answers.get::<u32>(place * 8)).collect::<Vec<_>>()
            };
            assert_eq!(ours.answers.iter().map(|answer| answer.id.0).collect::<Vec<_>>(), theirs);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn collections_change_the_same() {
    /// Where collections have their map, and where references have their place, their object and their size.
    const MAP: usize = 0xa8;
    const ANGLES: usize = 0xc0;
    const POSITION: usize = 0xd0;
    const OBJECT: usize = 0xe0;
    const SCALE: usize = 0x108;
    let game = game();
    let mut random = Random::new(8);
    for _ in 0..300 {
        let theirs = game.load_form(StaticCollection::TAG, 131, &[]);
        let mut ours = StaticCollection::default();
        for _ in 0..10 {
            let object = 0x900 + random.below(3);
            if random.below(4) == 0 && !ours.objects.is_empty() {
                ours.remove(Link::new(FormId(object)));
                // SAFETY: the signature of `RemoveObjectFromDataMap`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_402f_d7c0)(
                        theirs.address,
                        object as usize,
                    );
                }
            } else {
                let mut number = || random.below(2000) as f32 * 0.37 - 300.0;
                let [position, angles, middle] = [(); 3].map(|()| [number(), number(), number()]);
                let hundredths = random.below(300) as u16;
                let mut reference = Memory::new();
                reference.set(ANGLES, angles);
                reference.set(POSITION, position);
                reference.set(OBJECT, u64::from(object));
                reference.set(SCALE, hundredths);
                let scale = f32::from(hundredths) * 0.01;
                ours.add(Link::new(FormId(object)), Placement { position, angles, scale }, Vec3::from(middle));
                // SAFETY: the signature of `AddRefToDataMap`, which reads these parts of the reference.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize, *const [f32; 3])>(0x1_402f_d4c0)(
                        theirs.address,
                        reference.address(),
                        &raw const middle,
                    );
                }
            }
            // SAFETY: the places and types are those of the original's classes. An entry of the map is used if it has a
            // link, and has the first node of a list whose items are in the nodes.
            let mut theirs: Vec<(u32, Vec<[u32; 7]>)> = unsafe {
                let map = GameForm { address: theirs.get(MAP) };
                let entries: usize = map.get(0x28);
                let entries = (0..map.get::<u32>(0xc) as usize).map(|place| GameForm { address: entries + place * 24 });
                let placements = |entry: GameForm| {
                    let first = Some(GameForm { address: entry.get(8) });
                    let nodes = iter::successors(first, |node| {
                        Some(GameForm { address: node.get(0x20) }).filter(|node| node.address != 0)
                    });
                    let mut placements: Vec<[u32; 7]> = nodes.map(|node| node.get(0)).collect();
                    placements.reverse();
                    (entry.get(0), placements)
                };
                entries.filter(|entry| entry.get::<usize>(0x10) != 0).map(placements).collect()
            };
            theirs.sort();
            let bits = |placement: &Placement| {
                let ([x, y, z], [a, b, c]) = (placement.position, placement.angles);
                [x, y, z, a, b, c, placement.scale].map(f32::to_bits)
            };
            let mut ours: Vec<_> =
                ours.objects.iter().map(|(object, all)| (object.id.0, all.iter().map(bits).collect())).collect();
            ours.sort();
            assert_eq!(ours, theirs);
        }
    }
}

thread_local! {
    /// The names that forms have, in small letters.
    static TAKEN: RefCell<HashSet<String>> = RefCell::default();
}

#[test]
#[ignore = "needs the game's executable"]
fn free_names_are_the_same() {
    /// `TESForm::GetFormByEditorID`.
    const FIND: usize = 0x1_4015_2d40;
    unsafe extern "win64" fn find(name: *const usize) -> usize {
        // SAFETY: a `BSFixedString` has the address of its entry, whose text comes after 24 bytes.
        let name = unsafe { CStr::from_ptr((*name + 24) as *const c_char) }.to_str().unwrap().to_lowercase();
        TAKEN.with_borrow(|taken| taken.contains(&name)).into()
    }
    let mut game = game();
    let mut random = Random::new(9);
    for _ in 0..3000 {
        let text = |random: &mut Random| {
            let word = ["Door", "D", "", "A1b", "9", "doorDuplicate"][random.below(6) as usize];
            let number = ["", "0", "1", "01", "007", "10", "099"][random.below(7) as usize];
            format!("{word}{number}")
        };
        let name = text(&mut random);
        if name.is_empty() {
            continue;
        }
        let new = NewName { says_duplicate: random.below(2) == 0, least_digits: random.below(4) as usize };
        // Some of the next names are taken as well.
        let mut taken: Vec<String> =
            (0..random.below(3)).map(|_| text(&mut random)).filter(|name| !name.is_empty()).collect();
        if random.below(4) != 0 {
            taken.push(name.clone());
        }
        let (ours, theirs) =
            loop {
                let contents = |name: &String| vec![(b"EDID", [name.as_bytes(), &[0]].concat())];
                let forms: Vec<_> =
                    (0x800..).zip(&taken).map(|(id, name)| record(Weapon::TAG, id, &contents(name))).collect();
                TAKEN.set(taken.iter().map(|name| name.to_lowercase()).collect());
                let ours = load(&forms).free_name(&name, new);
                let (base, mut theirs) = (CString::new(name.clone()).unwrap(), [0_u8; 260]);
                // SAFETY: the signature of `MakeUniqueEditorID`, and that of the function that stands in for another one.
                unsafe {
                    game.with_replaced(FIND, find as *const c_void, |game| {
                        game.function::<unsafe extern "win64" fn(*mut u8, u32, bool, *const c_char, u32)>(
                            0x1_4015_2770,
                        )(
                            theirs.as_mut_ptr(), 260, new.says_duplicate, base.as_ptr(), new.least_digits as u32
                        );
                    });
                }
                let theirs = CStr::from_bytes_until_nul(&theirs).unwrap().to_str().unwrap().to_owned();
                assert_eq!(ours, theirs, "{name} {new:?} {taken:?}");
                if random.below(3) != 0 {
                    break (ours, theirs);
                }
                // The next one after this.
                taken.push(theirs);
            };
        assert_eq!(ours, theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn armor_has_the_same_models() {
    /// Where armor has what it looks like on bodies, 16 bytes each, and how many there are.
    const WORN: usize = 0x2a8;
    let game = game();
    let models: Vec<_> = records(ArmorModel::TAG).iter().take(400).collect();
    let theirs: Vec<_> =
        models.iter().map(|(_, version, data)| game.load_form(ArmorModel::TAG, *version, data).address).collect();
    let contents: Vec<_> =
        (0x800..).zip(&models).map(|(id, (_, _, data))| with_head(ArmorModel::TAG, id, data)).collect();
    let forms = load(&contents);
    let mut random = Random::new(10);
    let mut count = 0;
    for _ in 0..1000 {
        let places: Vec<u32> = (0..random.below(4)).map(|_| random.below(models.len() as u32)).collect();
        let data: Vec<u8> = places.iter().flat_map(|place| field(b"MODL", &numbers(&[0x800 + place]))).collect();
        let armor = game.load_form(Armor::TAG, 131, &data);
        for (number, &place) in places.iter().enumerate() {
            // SAFETY: the place of the array, which has the number of the form where its address belongs.
            set(&GameForm { address: unsafe { armor.get(WORN) } }, number * 16 + 8, theirs[place as usize]);
        }
        let ours = read::<Armor>(131, &data).data;
        for (sex, number) in [(Some(Sex::Male), 0), (Some(Sex::Female), 1), (None, -1)] {
            let mut files = [0_usize; 2];
            // SAFETY: the signature of `BuildDefaultModelList`, which fills a `BSSimpleList` of texts.
            let files: Vec<_> = unsafe {
                game.function::<unsafe extern "win64" fn(usize, *mut usize, i32)>(0x1_4033_2c00)(
                    armor.address,
                    files.as_mut_ptr(),
                    number,
                );
                let files = list(files.as_ptr().addr()).into_iter();
                files.map(|file| CStr::from_ptr(file as *const c_char).to_str().unwrap().to_lowercase()).collect()
            };
            let ours: Vec<_> = ours.model_files(sex, &forms).iter().map(|file| file.to_lowercase()).collect();
            assert_eq!(ours, files);
            count += files.len();
        }
    }
    println!("{count} files");
    assert!(count > 1000);
}
