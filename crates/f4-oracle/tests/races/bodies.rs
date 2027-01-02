//! Skeletons, parts of bodies, and what races can hold.

use std::ffi::{CStr, c_char, c_void};

use f4_core::random::Random;
use f4_forms::{
    Link,
    body::{BodyPart, BodyParts},
    equipment::WeaponKind,
    person::{Attack, Attacks},
    race::attack::AttackClip,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    GameName, entries,
    loaded::{Loaded, loaded},
    races, text,
};

/// Where the game's races have the names of their projects.
const PROJECTS: usize = 0x358;

#[test]
#[ignore = "needs the game's executable and files"]
fn races_have_the_same_files() {
    const SKELETON: usize = 0x1_405f_e450;
    const NAME_GRAPHS: usize = 0x1_4060_3780;
    const GRAPH_OF_PROJECT: usize = 0x1_4080_2910;

    thread_local! {
        static ASKED: std::cell::RefCell<Vec<[String; 2]>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    extern "win64" fn graph_of(folder: *const c_char, file: *const c_char, _: usize) -> bool {
        // SAFETY: the game passes two texts.
        let texts = [folder, file].map(|text| unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned());
        ASKED.with_borrow_mut(|asked| asked.push(texts));
        false
    }

    let (loaded, mut game) = (loaded(), game());
    let mut women = 0;
    for (race, theirs) in races() {
        for (sex, has_face_bones) in [(0, false), (1, false), (0, true), (1, true)] {
            // SAFETY: the signature is that of the original, which gives a text.
            let file = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, i32, bool) -> *const c_char>(SKELETON);
                CStr::from_ptr(ask(theirs.address, sex as i32, has_face_bones)).to_str().unwrap()
            };
            let ours = race.data.skeleton(sex, has_face_bones).unwrap_or_default();
            assert_eq!(ours.to_lowercase(), file.to_lowercase(), "{} {sex} {has_face_bones}", race.id);
        }
        // SAFETY: the signatures are those of the originals. Only this test needs the one that is replaced.
        unsafe {
            game.with_replaced(GRAPH_OF_PROJECT, graph_of as *const c_void, |game| {
                game.function::<unsafe extern "win64" fn(usize)>(NAME_GRAPHS)(theirs.address);
            });
        }
        let asked = ASKED.take();
        assert_eq!(asked.len(), 2);
        for (sex, [folder, file]) in asked.iter().enumerate() {
            let (our_folder, name) = race.data.project(sex);
            assert_eq!(our_folder.to_lowercase(), folder.to_lowercase(), "{} {sex}", race.id);
            assert!(file.to_lowercase().starts_with(&name.to_lowercase()), "{file} {name}");
            // SAFETY: the names are there.
            assert_eq!(name.to_lowercase(), unsafe { text(&game, &theirs, PROJECTS + sex * 8) }, "{} {sex}", race.id);
        }
        women += usize::from(race.data.project(0) != race.data.project(1));
    }
    assert!(women > 5 && loaded.forms.races.len() > 100);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn races_can_hold_the_same() {
    const IS_PLAYABLE: usize = 0x1_4060_f810;
    const CAN_USE: usize = 0x1_4060_3f90;
    const CAN_USE_WEAPONS: usize = 0x1_4060_3fb0;
    const CAN_USE_MELEE: usize = 0x1_4060_3fd0;
    const SLOTS: usize = 0x5d8;
    const KINDS: [WeaponKind; 12] = [
        WeaponKind::HandToHand,
        WeaponKind::OneHandSword,
        WeaponKind::Dagger,
        WeaponKind::OneHandAxe,
        WeaponKind::Mace,
        WeaponKind::TwoHandSword,
        WeaponKind::TwoHandAxe,
        WeaponKind::Bow,
        WeaponKind::Staff,
        WeaponKind::Gun,
        WeaponKind::Grenade,
        WeaponKind::Mine,
    ];

    let (loaded, game) = (loaded(), game());
    let mut seen = [[0; 2]; 3];
    for (race, theirs) in races() {
        // SAFETY: the signatures are those of the originals. Some give only the lowest byte.
        let ask =
            |function| unsafe { game.function::<unsafe extern "win64" fn(usize) -> u8>(function)(theirs.address) };
        let ours = [race.data.is_playable(), race.data.can_use_weapons(), race.data.can_use_melee_weapons()];
        assert_eq!(
            ours,
            [IS_PLAYABLE, CAN_USE_WEAPONS, CAN_USE_MELEE].map(|function| ask(function) != 0),
            "{}",
            race.id
        );
        seen.iter_mut().zip(ours).for_each(|(seen, holds)| seen[usize::from(holds)] += 1);
        for kind in KINDS {
            // SAFETY: as above.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(usize, i32) -> bool>(CAN_USE)(theirs.address, kind as i32)
            };
            assert_eq!(race.data.can_use(kind), theirs, "{} {kind:?}", race.id);
        }
        // SAFETY: a list of slots with a name each.
        let slots: Vec<_> = unsafe {
            let first: usize = theirs.get(SLOTS);
            let all =
                (0..theirs.get::<u32>(SLOTS + 0x10) as usize).map(|place| GameForm { address: first + place * 16 });
            all.map(|slot| (loaded.id(slot.get(0)).unwrap(), text(&game, &slot, 8))).collect()
        };
        let ours = race.data.equip_slots(&loaded.forms).into_iter().map(|(slot, bone)| (slot.id, bone.to_lowercase()));
        assert_eq!(ours.collect::<Vec<_>>(), slots, "{}", race.id);
    }
    assert!(seen.as_flattened().iter().all(|count| *count > 0), "{seen:?}");
}

/// The game's part of a body, if it has the one that ours is.
fn same_part(ours: Option<&BodyPart>, body: &GameForm, theirs: usize) {
    const PARTS: usize = 0x58;

    // SAFETY: a body has a pointer for each of the 26 kinds.
    let parts: [usize; 26] = unsafe { body.get(PARTS) };
    let kind = parts.iter().position(|part| theirs != 0 && *part == theirs);
    assert_eq!(ours.map(|part| usize::from(part.numbers.kind)), kind, "{:x}", body.address);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_have_the_same_parts() {
    const BODY_OF_RACE: usize = 0x1_4060_2970;
    const OF_PLAYER: usize = 0x1_459d_a308;
    const OF_KIND: usize = 0x1_4055_f600;
    const OF_VALUE: usize = 0x1_4055_f620;
    const OF_SLOT: usize = 0x1_4055_f660;
    const CAN_BE_CRIPPLED: usize = 0x1_4055_d030;

    type Ask = unsafe extern "win64" fn(usize, usize) -> usize;

    let (loaded, game) = (loaded(), game());
    let forms = &loaded.forms;
    let mut usual = 0;
    for (race, theirs) in races() {
        // SAFETY: the signature is that of the original, which ignores the second argument.
        let body = unsafe { game.function::<Ask>(BODY_OF_RACE)(theirs.address, 0) };
        let ours = race.data.parts(forms).unwrap();
        assert_eq!(Some(ours.id), loaded.id(body), "{}", race.id);
        usual += usize::from(race.data.body_part_data.map(|body| body.id) != Some(ours.id));
    }
    // SAFETY: the game has a pointer there.
    let of_player = unsafe { game.global::<usize>(OF_PLAYER).read() };
    assert_eq!(BodyParts::of_player(forms).map(|body| body.id), loaded.id(of_player));

    let mut found = [0; 3];
    for body in &forms.body_parts {
        let (ours, theirs) = (&body.data, loaded.theirs(body.id));
        // SAFETY: the callers name functions with these arguments.
        let ask = |function, what| unsafe { game.function::<Ask>(function)(theirs.address, what) };
        for kind in 0..30 {
            same_part(ours.part(kind), &theirs, ask(OF_KIND, kind.into()));
            let Some(part) = ours.part(kind) else { continue };
            // SAFETY: the signature is that of the original.
            let can_be = unsafe {
                game.function::<unsafe extern "win64" fn(usize) -> bool>(CAN_BE_CRIPPLED)(ask(OF_KIND, kind.into()))
            };
            assert_eq!(part.can_be_crippled(forms), can_be, "{} {kind}", body.id);
            found[0] += usize::from(can_be);
        }
        for value in &forms.actor_values {
            let part = ours.part_with_condition(Link::new(value.id));
            same_part(part, &theirs, ask(OF_VALUE, loaded.address(value.id)));
            found[1] += usize::from(part.is_some());
        }
        for slot in &forms.equip_slots {
            let part = ours.part_for_slot(Link::new(slot.id), forms);
            same_part(part, &theirs, ask(OF_SLOT, loaded.address(slot.id)));
            found[2] += usize::from(part.is_some());
        }
    }
    println!("{usual} usual bodies, {found:?} parts");
    assert!(usual > 5 && found.iter().all(|count| *count > 50));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bones_differ_the_same() {
    const SCALES: usize = 0x1_4060_2910;
    const LIMITS: usize = 0x1_4060_64f0;

    // The forms first, as reading them needs the game too.
    let (_, game) = (loaded(), game());
    let mut counts = [0; 3];
    for (race, theirs) in races() {
        let shapes = &race.data.body_shapes;
        for sex in 0..2 {
            // SAFETY: the signatures are those of the originals. The first gives a table, whose values are nine numbers.
            let scales = unsafe {
                let table =
                    game.function::<unsafe extern "win64" fn(usize, i32) -> usize>(SCALES)(theirs.address, sex as i32);
                let all = if table == 0 { Vec::new() } else { entries(table) };
                let scales = |entry: &GameForm| GameForm { address: entry.get(8) }.get::<[[f32; 3]; 3]>(0);
                let mut all: Vec<_> = all.iter().map(|entry| (text(&game, entry, 0), scales(entry))).collect();
                all.sort_by(|(name, _), (other, _)| name.cmp(other));
                all
            };
            let mut ours: Vec<_> =
                race.data.bone_scales(sex).iter().map(|(name, scales)| (name.to_lowercase(), *scales)).collect();
            ours.sort_by(|(name, _), (other, _)| name.cmp(other));
            assert_eq!(ours, scales, "{} {sex}", race.id);
            counts[0] += ours.len();
            counts[1] += usize::from(sex == 1 && shapes[1].scales.is_empty() && !ours.is_empty());
            for bone in shapes.iter().flat_map(|shapes| &shapes.limits).map(|(bone, _)| bone.as_str()).chain(["None"]) {
                let name = GameName::new(&game, &bone.to_uppercase());
                // SAFETY: as above. This gives four numbers, or nothing.
                let limits = unsafe {
                    let ask = game.function::<unsafe extern "win64" fn(usize, i32, usize) -> *const [f32; 4]>(LIMITS);
                    ask(theirs.address, sex as i32, name.address()).as_ref()
                };
                assert_eq!(race.data.bone_limits(sex, bone).as_ref(), limits, "{} {sex} {bone}", race.id);
                counts[2] += usize::from(limits.is_some());
            }
        }
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 10));
}

/// What the game would collect about the animations of attacks.
#[repr(C)]
struct CombatData {
    _clip: usize,
    /// The data of the animation, which has its length at 0x30.
    animation: usize,
    _more: usize,
    event: [usize; 1],
    _end: usize,
}

#[derive(Clone)]
struct MadeUpClip {
    event: String,
    seconds: f32,
    next_attack: Option<f32>,
}

#[test]
#[ignore = "needs the game's executable and files"]
fn attacks_take_as_long() {
    const AVERAGE: usize = 0x1_4060_6ba0;
    const COLLECT: usize = 0x1_4019_9dc0;
    const ATTACKS: usize = 0xa0;
    const TIME_OF_EVENT: usize = 0x1_4160_e890;

    static CLIPS: std::sync::Mutex<Vec<MadeUpClip>> = std::sync::Mutex::new(Vec::new());

    /// Fills the list with the clips. It has the place of its memory at 8 and its length at 0x18.
    extern "win64" fn collect(_: usize, _sex: i32, _: usize, _: usize, list: usize) -> bool {
        let clips = CLIPS.lock().unwrap();
        let make = |clip: &MadeUpClip| {
            let mut animation = [0_f32; 14];
            animation[12] = clip.seconds;
            // For the function below.
            animation[13] = clip.next_attack.unwrap_or(-1.0);
            let event = std::ffi::CString::new(clip.event.as_str()).unwrap();
            let mut name = [0];
            // SAFETY: the constructor of `BSFixedString`. The test has the game, and waits for this function.
            unsafe {
                let make: unsafe extern "win64" fn(*mut usize, *const c_char) -> usize =
                    std::mem::transmute(0x1_41b4_1d40_usize);
                make(name.as_mut_ptr(), event.as_ptr());
            }
            let animation = Box::leak(Box::new(animation)).as_ptr().expose_provenance();
            CombatData { _clip: 0, animation, _more: 0, event: name, _end: 0 }
        };
        let data: Vec<_> = clips.iter().map(make).collect();
        let size = size_of::<CombatData>() * data.len();
        // SAFETY: the game frees the list with the function that belongs to this one, which the test program has both of.
        unsafe {
            let allocate: unsafe extern "win64" fn(usize, usize, u32) -> usize =
                std::mem::transmute(0x1_41b1_3f70_usize);
            if size > 0 {
                let memory = allocate(0, size, 8);
                (memory as *mut CombatData).copy_from_nonoverlapping(data.as_ptr(), data.len());
                ((list + 8) as *mut usize).write(memory);
                ((list + 0x10) as *mut u32).write(data.len() as u32);
            }
            ((list + 0x18) as *mut u32).write(data.len() as u32);
        }
        true
    }
    extern "win64" fn time_of_event(clip: &CombatData, event: usize, time: &mut f32) -> bool {
        // SAFETY: `collect` made the animation. The event is a `BSFixedString`.
        unsafe {
            let text: unsafe extern "win64" fn(usize) -> *const c_char = std::mem::transmute(0x1_41b4_1fe0_usize);
            assert!(CStr::from_ptr(text(event)).to_str().unwrap().eq_ignore_ascii_case("attackWinStart"));
            let next = (clip.animation as *const f32).add(13).read();
            if next >= 0.0 {
                *time = next;
            }
            next >= 0.0
        }
    }

    let loaded: &Loaded = loaded();
    let mut game = game();
    let mut random = Random::new(3);
    let average = |game: &mut Game, theirs: &GameForm, clips: &[MadeUpClip]| {
        *CLIPS.lock().unwrap() = clips.to_vec();
        // SAFETY: the signatures are those of the originals, and only this test needs them. The weapon is only handed on.
        unsafe {
            game.replace(COLLECT, collect as *const c_void);
            game.replace(TIME_OF_EVENT, time_of_event as *const c_void);
            game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(AVERAGE)(theirs.address, 0)
        }
    };
    let mut counts = [0; 2];
    for (race, theirs) in races() {
        let attacks: &Attacks = &race.data.attacks;
        // The original cannot look for attacks of a race that has no list of them.
        // SAFETY: races have a pointer to the list there.
        if unsafe { theirs.get::<usize>(ATTACKS) } == 0 {
            assert!(attacks.attacks.is_empty());
            continue;
        }
        for _ in 0..10 {
            let clips: Vec<_> = (0..random.below(6))
                .map(|_| {
                    let known = (!attacks.attacks.is_empty() && random.below(8) > 0)
                        .then(|| attacks.attacks[random.below(attacks.attacks.len() as u32) as usize].0.clone());
                    MadeUpClip {
                        event: known.unwrap_or_else(|| "unknown".to_owned()),
                        seconds: random.between(0.1, 5.0),
                        next_attack: (random.below(2) == 0).then(|| random.between(0.0, 3.0)),
                    }
                })
                .collect();
            let ours = attacks.average_seconds(clips.iter().map(|clip| AttackClip {
                event: &clip.event,
                seconds: clip.seconds,
                next_attack: clip.next_attack,
            }));
            let theirs = average(&mut game, &theirs, &clips);
            assert_eq!(ours.unwrap_or(-1.0).to_bits(), theirs.to_bits(), "{}", race.id);
            counts[usize::from(ours.is_some())] += 1;
        }
    }
    let flags = loaded.forms.races.iter().flat_map(|race| &race.data.attacks.attacks).map(|(_, attack)| attack.flags);
    let special = flags.filter(|flags| flags & (Attack::IS_BASH | Attack::IS_POWER_ATTACK) != 0).count();
    println!("{counts:?}, {special} special attacks");
    assert!(special > 10 && counts.iter().all(|count| *count > 50));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn effects_of_wounds_end() {
    const END_EFFECTS: usize = 0x1_4055_d170;
    const ACTOR_OF_EFFECT: usize = 0x1_40c7_c130;
    const REMOVE: usize = 0x1_40f0_d940;
    /// Where the game has the object with all effects, and where that has its list of them.
    const PROCESSES: usize = 0x1_458c_ee98;
    const EFFECTS: usize = 0x118 / 8;
    /// Where an effect has its actor for this test, and what it shows.
    const ACTOR: usize = 1;
    const ART: usize = 0xb8 / 8;
    /// Where parts of bodies have what is attached to them while they are crippled.
    const CRIPPLED_ART: usize = 0x108;

    thread_local! {
        static ENDED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    extern "win64" fn actor_of(effect: &[usize; 24]) -> usize {
        effect[ACTOR]
    }
    extern "win64" fn kind_of(effect: &[usize; 24]) -> u32 {
        /// The number of effects with a model.
        const MODEL: u32 = 9;
        // Some of this test are of another kind.
        if effect[2] == 0 { MODEL } else { MODEL - 1 }
    }
    extern "win64" fn remove(_: usize, effect: usize) {
        ENDED.with_borrow_mut(|ended| ended.push(effect));
    }

    let (loaded, mut game) = (loaded(), game());
    // SAFETY: the signatures are those of the originals, and no other test of this program needs them.
    unsafe {
        game.replace(ACTOR_OF_EFFECT, actor_of as *const c_void);
        game.replace(REMOVE, remove as *const c_void);
    }
    let functions = [kind_of as *const () as usize; 64];
    let mut random = Random::new(17);
    let mut ended = 0;
    for body in &loaded.forms.body_parts {
        for part in &body.data.parts {
            let theirs = loaded.theirs(body.id);
            // SAFETY: a body has a pointer for each of the 26 kinds.
            let address = unsafe { theirs.get::<[usize; 26]>(0x58) }[usize::from(part.numbers.kind)];
            // SAFETY: the part has a link there.
            let art: usize = unsafe { GameForm { address }.get(CRIPPLED_ART) };
            let effects: Vec<[usize; 24]> = (0..random.below(9))
                .map(|_| {
                    let mut effect = [0; 24];
                    effect[0] = functions.as_ptr().expose_provenance();
                    effect[ACTOR] = random.below(2) as usize;
                    effect[2] = usize::from(random.below(4) == 0);
                    effect[ART] = if random.below(4) == 0 { 0 } else { art };
                    effect
                })
                .collect();
            let addresses: Vec<_> = effects.iter().map(|effect| effect.as_ptr().expose_provenance()).collect();
            let mut processes = [0_usize; 64];
            processes[EFFECTS] = addresses.as_ptr().expose_provenance();
            processes[EFFECTS + 2] = addresses.len();
            let place = game.global::<usize>(PROCESSES);
            // SAFETY: the signature is that of the original, which reads only the list. Nothing else runs now.
            unsafe {
                let before = place.replace(processes.as_mut_ptr().expose_provenance());
                game.function::<unsafe extern "win64" fn(usize, usize)>(END_EFFECTS)(address, 1);
                *place = before;
            }
            let on_actor = effects.iter().zip(&addresses).filter(|(effect, _)| effect[ACTOR] == 1 && effect[2] == 0);
            let shown = on_actor.map(|(effect, address)| (*address, loaded.id(effect[ART]).map(Link::new)));
            let ours = part.effects_of_wound(shown);
            assert_eq!(ours, ENDED.take(), "{} {}", body.id, part.numbers.kind);
            ended += ours.len();
        }
    }
    assert!(ended > 20, "{ended}");
}
