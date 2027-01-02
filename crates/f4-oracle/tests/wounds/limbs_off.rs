//! Which limb is hit, and what comes with limbs that are crippled, burst or off.

use std::cell::{Cell, RefCell};

use f4_core::{maths::Transform, random::Random};
use f4_forms::{
    FormId, Link,
    body::{BodyPart, BodyPartNumbers, BodyParts},
    impact::Impact,
    race::Burst,
};
use f4_gameplay::wounds::{
    Rules,
    blood::{BreakRules, Limb},
    limbs::{
        self, Effect, hit_limb, hit_limb_of_corpse,
        lost::{Struck, Whole, bone_to_cut, casts_spell, clears_ends, is_on_lost_limb, to_cut_again, to_remove},
    },
};
use f4_oracle::game::{Game, game};
use f4_scene::limbs::{cut, cut::Flesh};
use glam::{Mat3, Vec3};

use super::{
    changes::{random_lost, write_lost},
    falls::call,
    game_side::{Cast, LOST, Patch, at, cast, near, object, place, prepare, write, zeros},
    stage::{Stage, chance, set_stage, vector},
};

/// Places in a `BGSBodyPart`.
mod part {
    pub const BLOOD: usize = 0x138;
    pub const FLAGS: usize = 0x114;
    pub const KIND: usize = 0x115;
    pub const SEGMENT: usize = 0x120;
    pub const VALUE: usize = 0x100;
    pub const ART: usize = 0x108;
    pub const LIMITS: usize = 0xcc;
    pub const ANGLES: usize = 0xd8;
}

/// Where a node has the one above it, and where it is in the world.
const ABOVE: usize = 0x28;
const WORLD: usize = 0x70;

thread_local! {
    /// The parts of the body, by their kinds. 0 for those that it does not have.
    static PARTS: Cell<[usize; 26]> = const { Cell::new([0; 26]) };
    static WAS_PLACED_DEAD: Cell<bool> = const { Cell::new(false) };
    static EFFECTS: RefCell<Vec<Effect>> = const { RefCell::new(Vec::new()) };
    static BURST: Cell<Burst> = const { Cell::new(NOTHING) };
    static GORE: Cell<Transform> = const { Cell::new(Transform::IDENTITY) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static IMPACT: Cell<usize> = const { Cell::new(0) };
    static HAS_GORE: Cell<bool> = const { Cell::new(false) };
    static REMOVED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SHOWN: Cell<u32> = const { Cell::new(0) };
    static WAITING: Cell<u32> = const { Cell::new(0) };
    static CUTS: RefCell<Vec<Request>> = const { RefCell::new(Vec::new()) };
}

const NOTHING: Burst =
    Burst { explosion: None, debris: None, impacts: None, debris_scale: 0.0, debris_count: 0, decal_count: 0 };

/// What the game asks for when a limb is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Request {
    kind: u8,
    segment: u8,
    bone: usize,
    offset: f32,
    flesh: Flesh,
    was_off: bool,
    sprays: bool,
    has_effects: bool,
    bursts: bool,
    comes_off_whole: bool,
    without_body: bool,
    finds_bone_below: bool,
}

fn link<T>(number: usize) -> Option<Link<T>> {
    (number != 0).then(|| Link::new(FormId(number as u32)))
}

fn raw<T>(link: Option<Link<T>>) -> usize {
    link.map_or(0, |link| link.id.0 as usize)
}

/// A matrix of the game, whose rows have four numbers, and the place behind it.
unsafe fn transform_at(address: usize) -> Transform {
    // SAFETY: as the caller says.
    let rows: [[f32; 4]; 4] = unsafe { at(address) };
    let [x, y, z, place] = rows.map(|row| Vec3::from_slice(&row));
    Transform { rotation: Mat3::from_cols(x, y, z), translation: place, scale: 1.0 }
}

fn rows(transform: &Transform) -> [[f32; 4]; 4] {
    let Mat3 { x_axis, y_axis, z_axis } = transform.rotation;
    let [x, y, z] = [x_axis, y_axis, z_axis].map(|axis| axis.extend(0.0).to_array());
    [x, y, z, transform.translation.extend(transform.scale).to_array()]
}

crate::stand_ins! { limbs_of_game:
    0x1_4055_f600 part(_parts: usize, kind: u32) -> usize { PARTS.get().get(kind as usize).copied().unwrap_or(0) }
    0x1_403f_3ae0 was_placed_dead(_actor: usize) -> bool { WAS_PLACED_DEAD.get() }
    0x1_40ca_5b30 bone(_actor: usize, _model: usize, kind: &u32, _: bool) -> usize { cast().bones[*kind as usize] }
    0x1_40d6_fdc0 parts(_actor: usize) -> usize { 1 }

    0x1_4055_d120 show_wound(_model: usize, segment: u32, slot: u32, shows: bool, _: bool) {
        assert!(slot == 102 && !shows);
        push(Effect::Wound { segment: segment as u8 });
    }
    0x1_401c_6740 attach(_actor: usize, art: usize) -> usize { push(Effect::Attached(link(art).expect("art"))); 0 }
    0x1_41c9_3980 find(_model: usize, _name: usize, _: bool, _: bool) -> usize {
        if HAS_GORE.get() { cast().bones[20] } else { 0 }
    }
    0x1_40d9_ed50 place_gore(_actor: usize, _part: usize, _bone: usize, offset: f32, to: &mut [[f32; 4]; 4]) {
        assert_eq!(offset, 0.0);
        *to = rows(&GORE.get());
    }
    0x1_4060_3b40 crippled_explosion(_race: usize, _part: usize) -> usize { raw(BURST.get().explosion) }
    0x1_4060_3b70 crippled_debris(_race: usize, _part: usize) -> usize { raw(BURST.get().debris) }
    0x1_4060_3ba0 crippled_count(_race: usize, _part: usize) -> u8 { BURST.get().debris_count }
    0x1_4060_3bd0 crippled_scale(_race: usize, _part: usize) -> f32 { BURST.get().debris_scale }
    0x1_4060_3c00 crippled_set(_race: usize, _part: usize) -> usize { raw(BURST.get().impacts) }
    0x1_4060_3c30 crippled_decals(_race: usize, _part: usize) -> u8 { BURST.get().decal_count }
    0x1_4060_3d80 burst_explosion(_race: usize, _part: usize) -> usize { raw(BURST.get().explosion) }
    0x1_4060_3db0 burst_debris(_race: usize, _part: usize) -> usize { raw(BURST.get().debris) }
    0x1_4060_3de0 burst_count(_race: usize, _part: usize) -> u8 { BURST.get().debris_count }
    0x1_4060_3e10 burst_scale(_race: usize, _part: usize) -> f32 { BURST.get().debris_scale }
    0x1_40fa_b970 explode(data: usize) -> usize {
        // SAFETY: `SpawnExplosionData` has these there.
        let (explosion, place, turned): (usize, [f32; 3], Transform) =
            unsafe { (at(data + EXPLOSION), at(data + EXPLOSION_PLACE), transform_at(data + EXPLOSION_TURN)) };
        push(Effect::Explosion {
            explosion: link(explosion).expect("an explosion"),
            place: Vec3::from_array(place),
            rotation: turned.rotation,
        });
        0
    }
    0x1_402e_adf0 throw(debris: usize, _cell: usize, place: &[f32; 3], count: u8, scale: f32, _by: usize) {
        push(Effect::Pieces { debris: link(debris).expect("debris"), count, scale, place: Vec3::from_array(*place) });
    }
    0x1_403f_8540 scale(_actor: usize) -> f32 { SCALE.get() }
    0x1_40d7_16f0 blood(_actor: usize, _kind: u32) -> usize { 5 }
    0x1_404a_cde0 impact(_set: usize, material: usize) -> usize { assert_eq!(material, 5); IMPACT.get() }
    0x1_41b4_2170 length(_name: usize) -> u32 { u32::from(HAS_MODEL.get()) }
    0x1_4073_4770 spray(
        _cell: usize, _: f32, _model: usize, turned: usize, place: &[f32; 3], scale: f32, _: u32, _on: usize
    ) -> usize {
        // SAFETY: a matrix of a node, which has its place behind it.
        let rotation = unsafe { transform_at(turned) }.rotation;
        push(Effect::Spray {
            impact: link(IMPACT_NUMBER).expect("an impact"),
            place: Vec3::from_array(*place),
            rotation,
            scale,
            // Without textures nothing asks for decals, and here they always have some.
            decals: 0,
        });
        zeros(0x200)
    }
    0x1_4073_4cc0 set_decals(_spray: usize, _impact: usize) {}
    0x1_4018_2d90 emit(this: usize, _spray: usize, _impact: usize, count: u8) -> usize {
        EFFECTS.with_borrow_mut(|effects| match effects.last_mut() {
            Some(Effect::Spray { decals, .. }) => *decals = count,
            other => panic!("decals for {other:?}"),
        });
        this
    }

    0x1_4040_9990 remove(_actor: usize, kind: u32, is_off: bool) {
        assert!(is_off);
        REMOVED.with_borrow_mut(|removed| removed.push(kind as u8));
    }
    0x1_4009_71d0 limbs_extra(_extra: usize) -> usize { LOST.get() }
    0x1_40dc_95b0 leave_physics(_world: usize, _bone: usize, _kind: u32) {}
    0x1_40f0_db00 end_particles(_lists: usize, _bone: usize) {}
    0x1_4081_d450 look_anew(_holder: usize, _: u32) { GRAPHS.set(GRAPHS.get() + 1); }
    0x1_41b9_7a10 end_of_limb(above: usize, _name: usize) -> usize {
        // Each bone hangs on one that says whether it is the end of a limb that is off.
        let kind = cast().bones.iter().position(|bone| unsafe { at::<usize>(*bone + ABOVE) } == above);
        kind.filter(|kind| SHOWN.get() >> kind & 1 != 0).map_or(0, |kind| {
            let data = zeros(0x20);
            // SAFETY: the memory is that large.
            unsafe { write(data + 0x18, kind as u32) };
            data
        })
    }

    0x1_402a_db60 waiting(_manager: usize, _who: usize, limbs: usize) {
        /// What makes place for another one in such a list.
        const ADD: usize = 0x1_402c_0180;
        // SAFETY: the signature of that function of the game, which is at its address in this process.
        let add = unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> *mut u32>(ADD) };
        for kind in (0..26).filter(|kind| WAITING.get() >> kind & 1 != 0) {
            // SAFETY: the game passes a list, and the result is a place in it.
            unsafe { add(limbs).write(kind) };
        }
    }
    0x1_40d8_9690 handle(_actor: usize, to: &mut u32) -> *const u32 { *to = 1; to }
    0x1_4002_29c0 make_handle(to: &mut u32, _actor: usize) -> *const u32 { *to = 1; to }
    0x1_4029_9250 pose_at_rest(_actor: usize, _bone: usize, _to: usize) -> bool { true }
    0x1_4029_93d0 measure(_actor: usize) {}
    0x1_4060_3a60 flesh(_race: usize, _kind: u32) -> usize { 0 }
    0x1_4060_3ad0 cuff(_race: usize, _kind: u32) -> usize { 0 }
    0x1_402a_db30 cut(_manager: usize, data: usize) {
        // SAFETY: the places of `DISMEMBERMENT_CREATION_DATA`.
        unsafe {
            let flags: [bool; 8] = at(data + 0x98);
            let [was_off, sprays, has_effects, bursts, _, comes_off_whole, without_body, finds_bone_below] = flags;
            let [offset, radius, tessellation]: [f32; 3] = at(data + 0x80);
            CUTS.with_borrow_mut(|cuts| cuts.push(Request {
                kind: at::<u32>(data + 0x8c) as u8,
                segment: at::<u32>(data + 0x94) as u8,
                bone: at(data + 0x50),
                offset,
                flesh: Flesh { radius, tessellation },
                was_off,
                sprays,
                has_effects,
                bursts,
                comes_off_whole,
                without_body,
                finds_bone_below,
            }));
        }
    }
    0x1_402a_d7b0 free_cut(_data: usize) {}
    0x1_402a_f2a0 clear_ends(_manager: usize, _who: usize, _model: usize, _kind: i32) { CLEARED.set(true); }

    0x1_4002_3870 attacker(_handle: usize, to: &mut usize) -> bool {
        *to = if HAS_ATTACKER.get() { cast().other } else { 0 };
        *to != 0
    }
    0x1_4000_ac90 source(_handle: usize, to: &mut usize) -> bool { *to = 0; false }
    0x1_4040_9a60 is_off(_actor: usize, _kind: u32) -> bool { false }
    0x1_40dc_9790 decide(
        _actor: usize, _part: usize, _hit: usize, _with: usize, _mess: bool, severs: &mut bool, bursts: &mut bool
    ) { (*severs, *bursts) = FATE.get(); }
    0x1_40dd_9b00 each_part(_parts: usize, _: usize) {}
    0x1_40df_fd00 weapon(_actor: usize, to: &mut [usize; 2], _: u32) -> usize { *to = [0; 2]; to.as_ptr().addr() }
    0x1_4056_0d00 perks(which: u32, _who: usize, _: usize, _: usize, spell: &mut usize) {
        assert_eq!(which, 136);
        *spell = 9;
    }
    0x1_40e1_3ba0 cast_spell(_on: usize, spell: usize, _by: usize, _with: usize) {
        assert_eq!(spell, 9);
        CAST.set(true);
    }
}

const EXPLOSION: usize = 0x0;
const EXPLOSION_PLACE: usize = 0x40;
const EXPLOSION_TURN: usize = 0x50;
const IMPACT_NUMBER: usize = 0x321;

thread_local! {
    static HAS_MODEL: Cell<bool> = const { Cell::new(false) };
    static GRAPHS: Cell<u32> = const { Cell::new(0) };
    static CLEARED: Cell<bool> = const { Cell::new(false) };
    static HAS_ATTACKER: Cell<bool> = const { Cell::new(false) };
    static CAST: Cell<bool> = const { Cell::new(false) };
    static FATE: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

fn push(effect: Effect) {
    EFFECTS.with_borrow_mut(|effects| effects.push(effect));
}

/// Random parts of a body, ours and where the game has them.
fn random_parts(random: &mut Random) -> BodyParts {
    let mut theirs = [0; 26];
    let mut parts = Vec::new();
    for kind in 0..26u8 {
        if chance(random, 3) {
            continue;
        }
        let limits = [random.between(-5.0, 5.0), if chance(random, 3) { 0.0 } else { random.between(5.0, 30.0) }];
        let numbers = BodyPartNumbers {
            flags: random.number() as u8,
            kind,
            segment: random.below(20) as u8,
            crippled_art: link(random.below(3) as usize),
            gore_position: [limits[0], limits[1], if chance(random, 3) { 0.0 } else { random.between(-1.0, 9.0) }],
            gore_angles: [0.0, 0.0, if chance(random, 3) { 0.0 } else { random.between(-5.0, 60.0) }],
            ..BodyPartNumbers::default()
        };
        let address = zeros(0x150);
        // SAFETY: the places of the original's fields.
        unsafe {
            write(address + part::FLAGS, numbers.flags);
            write(address + part::KIND, kind);
            write(address + part::SEGMENT, numbers.segment);
            write(address + part::ART, raw(numbers.crippled_art));
            write(address + part::LIMITS, numbers.gore_position);
            write(address + part::ANGLES, numbers.gore_angles);
        }
        theirs[usize::from(kind)] = address;
        parts.push(BodyPart { numbers, ..BodyPart::default() });
    }
    PARTS.set(theirs);
    BodyParts { parts, ..BodyParts::default() }
}

fn setup(game: &Game, cast: &Cast, random: &mut Random) -> Stage {
    let mut mine = Stage::random(random);
    mine.body.has_model = true;
    mine.body.thinks = true;
    mine.wounds.near = Some(mine.wounds.near.unwrap_or_default());
    cast.set(game, &mine);
    set_stage(mine.clone());
    // SAFETY: the process knows the bones of parts.
    unsafe { write(cast.near + near::BONES, cast.bones) };
    mine
}

#[test]
#[ignore = "needs the game's executable"]
fn hits_belong_to_the_same_limb() {
    const LEVEL: usize = 0xdf;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &limbs_of_game());
    let mut random = Random::new(91);
    let mut counts = [[0; 2]; 2];
    for case in 0..30_000 {
        setup(&game, &cast, &mut random);
        let parts = random_parts(&mut random);
        // A way up through some bones, in any order.
        let mut way: Vec<usize> = (0..random.below(6)).map(|_| cast.bones[random.below(26) as usize]).collect();
        way.sort_unstable();
        way.dedup();
        let strange = object(0x200, &[]);
        way.insert(0, strange);
        let mut bones = [None; 26];
        for (kind, bone) in cast.bones.iter().enumerate() {
            bones[kind] = (!chance(&mut random, 4)).then_some(*bone);
        }
        let is_far = chance(&mut random, 2);
        WAS_PLACED_DEAD.set(!chance(&mut random, 4));
        // SAFETY: nodes of the test, and the process with the bones and how closely the game looks.
        unsafe {
            write(cast.near + near::BONES, bones.map(|bone| bone.unwrap_or(0)));
            for (node, above) in way.iter().zip(way.iter().skip(1).chain([&cast.model])) {
                write(node + ABOVE, *above);
            }
            write(cast.process + LEVEL, if is_far { 2 + random.below(2) as u8 } else { random.below(2) as u8 });
        }
        let theirs = call!(game, 0x1_40d9_cab0, fn(usize, usize) -> i32, cast.actor, way[0]);
        let ours = match is_far {
            false => hit_limb(way.iter().copied(), &bones),
            true if WAS_PLACED_DEAD.get() => {
                hit_limb_of_corpse(&way, &parts, |part| Some(cast.bones[usize::from(part.numbers.kind)]))
            }
            true => None,
        };
        assert_eq!(theirs, ours.map_or(-1, i32::from), "case {case}: {is_far} {way:x?}");
        counts[usize::from(is_far)][usize::from(ours.is_some())] += 1;
    }
    assert!(counts.iter().flatten().all(|count| *count > 1_000), "{counts:?}");
}

/// The effects, but for the last bits of numbers that the game works out in another order.
fn same(theirs: &[Effect], ours: &[Effect]) -> bool {
    theirs == ours
}

#[test]
#[ignore = "needs the game's executable"]
fn broken_limbs_have_the_same_effects() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &limbs_of_game());
    let mut random = Random::new(92);
    let model = extern_model();
    let mut counts = [0; 5];
    for case in 0..20_000 {
        setup(&game, &cast, &mut random);
        let parts = random_parts(&mut random);
        let Some(part) = parts.parts.first() else { continue };
        let theirs = PARTS.get()[usize::from(part.numbers.kind)];
        let number = |random: &mut Random| random.below(3) as usize;
        let burst = Burst {
            explosion: link(number(&mut random)),
            debris: link(number(&mut random)),
            impacts: link(number(&mut random)),
            debris_scale: random.between(0.0, 3.0),
            debris_count: random.below(4) as u8,
            decal_count: random.below(4) as u8,
        };
        let turn = Mat3::from_euler(glam::EulerRot::XYZ, random.angle(), random.angle(), random.angle());
        let place = Transform { rotation: turn, translation: vector(&mut random, 900.0), scale: 1.0 };
        let bone = Mat3::from_rotation_y(random.angle());
        let scale = random.between(0.3, 2.0);
        (BURST.set(burst), SCALE.set(scale));
        HAS_GORE.set(!chance(&mut random, 4));
        HAS_MODEL.set(!chance(&mut random, 4));
        IMPACT.set(if chance(&mut random, 4) { 0 } else { model });
        // Without a bone for the wound, the game has everything in the middle of the world.
        GORE.set(place);
        let place = if HAS_GORE.get() { place } else { Transform::IDENTITY };
        // SAFETY: a node has its place in the world there.
        unsafe { write(cast.bones[20] + WORLD, rows(&Transform { rotation: bone, ..Transform::IDENTITY })) };

        EFFECTS.take();
        call!(game, 0x1_40db_9ce0, fn(usize, usize), cast.actor, theirs);
        let impact = Impact {
            model: f4_forms::model::Model {
                path: Some(if HAS_MODEL.get() { "a".into() } else { String::new() }),
                ..Default::default()
            },
            ..Impact::default()
        };
        let found = |_| (IMPACT.get() != 0).then(|| (link(IMPACT_NUMBER).expect("an impact"), &impact));
        let ours = limbs::cripple(part, &burst, &place, HAS_GORE.get().then_some(bone), scale, found);
        let theirs_all = EFFECTS.take();
        assert!(same(&theirs_all, &ours), "case {case}: {part:?}\n{theirs_all:?}\n{ours:?}");
        for effect in &ours {
            counts[match effect {
                Effect::Wound { .. } => 0,
                Effect::Attached(_) => 1,
                Effect::Explosion { .. } => 2,
                Effect::Pieces { .. } => 3,
                Effect::Spray { .. } => 4,
            }] += 1;
        }

        let kind = u32::from(part.numbers.kind);
        let has_place = rows(&place);
        call!(
            game,
            0x1_40d9_ce10,
            fn(usize, u32, usize, *const [[f32; 4]; 4]),
            cast.actor,
            kind,
            cast.bones[20],
            &raw const has_place
        );
        let ours = limbs::burst(part, &burst, place.translation, bone, scale);
        assert_eq!(EFFECTS.take(), ours, "case {case}");
    }
    assert!(counts.iter().all(|count| *count > 1_000), "{counts:?}");
}

extern "win64" fn path(_: usize) -> *const u8 {
    c"a".as_ptr().cast()
}

/// An impact of the game with textures for decals and a model.
fn extern_model() -> usize {
    let impact = object(0xc0, &[]);
    let model = object(0x30, &[(0x38, path as *const std::ffi::c_void)]);
    // SAFETY: the impact is that large, and its model begins there.
    unsafe {
        write(impact + 0x20, at::<usize>(model));
        write(impact + 0x68, 1usize);
    }
    impact
}

#[test]
#[ignore = "needs the game's executable"]
fn models_lose_the_same_limbs_again() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &limbs_of_game());
    let mut random = Random::new(93);
    let mut counts = [0; 3];
    for case in 0..20_000 {
        let mine = setup(&game, &cast, &mut random);
        let parts = random_parts(&mut random);
        let mut lost = random_lost(&mut random);
        if chance(&mut random, 8) {
            lost.limbs = 0;
        }
        let extra = zeros(0x50);
        // SAFETY: the extra data is that large, and each bone hangs on another node.
        unsafe {
            write_lost(extra, &lost);
            for bone in cast.bones {
                write(bone + ABOVE, bone + 1);
            }
        }
        LOST.set(extra);
        let about = || format!("case {case}: {lost:?}");

        let segment = random.below(20) as u8;
        let theirs = call!(game, 0x1_40d9_cd20, fn(usize, u8) -> bool, cast.actor, segment);
        assert_eq!(theirs, is_on_lost_limb(&lost, &parts, segment), "{}", about());
        counts[0] += usize::from(theirs);

        SHOWN.set(random.number() & random.number());
        GRAPHS.set(0);
        REMOVED.take();
        call!(game, 0x1_40d9_ea70, fn(usize), cast.actor);
        let ours: Vec<_> = to_remove(&lost, &parts, |kind| SHOWN.get() >> kind & 1 != 0).collect();
        assert_eq!(REMOVED.take(), ours, "{}", about());
        // The behavior graph looks at the bones anew, once.
        assert_eq!(GRAPHS.get(), u32::from(!ours.is_empty()));
        counts[1] += ours.len();

        let shown = (random.number() & random.number()) as u16;
        WAITING.set(random.number() & random.number());
        HAS_GORE.set(!chance(&mut random, 4));
        CUTS.take();
        // SAFETY: the extra data has a bit there for each limb that the model has lost.
        unsafe { write(extra + 0x1a, shown) };
        call!(game, 0x1_40d9_d510, fn(usize), cast.actor);
        let without_body = lost.lost.iter().any(|limb| limb.limb == 0 && limb.is_exploded);
        let again = to_cut_again(&lost, &parts, shown, |_| HAS_GORE.get(), |kind| WAITING.get() >> kind & 1 != 0);
        let ours: Vec<_> = again
            .map(|limb| {
                let part = parts.part(limb.limb).expect("a part");
                Request {
                    kind: limb.limb,
                    segment: part.numbers.segment,
                    bone: cast.bones[20],
                    offset: limb.offset,
                    flesh: Flesh::of(part),
                    was_off: true,
                    sprays: false,
                    has_effects: false,
                    bursts: limb.is_exploded,
                    comes_off_whole: f4_scene::limbs::comes_off_whole(part),
                    without_body,
                    finds_bone_below: false,
                }
            })
            .collect();
        assert_eq!(CUTS.take(), ours, "{}", about());
        counts[2] += ours.len();
        let _ = &mine;
    }
    LOST.set(0);
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

extern "win64" fn is_root(node: usize) -> bool {
    // SAFETY: a mark of the test in a node.
    unsafe { at::<u32>(node + 0x1f0) != 0 }
}

extern "win64" fn is_child(_: usize) -> bool {
    WAS_PLACED_DEAD.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn limbs_come_off_at_the_same_bone() {
    const LEVEL: usize = 0xdf;
    const KIND_OF_END: usize = 0x132;
    const COMES_OFF_WHOLE: u8 = 0x10;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &limbs_of_game());
    // SAFETY: the tables of the test's own objects.
    unsafe {
        for node in cast.bones.iter().chain([&cast.model]) {
            write(at::<usize>(*node) + 0x30, is_root as *const std::ffi::c_void);
        }
        write(at::<usize>(cast.actor) + 0x3f0, is_child as *const std::ffi::c_void);
    }
    let mut random = Random::new(94);
    let mut counts = [0; 5];
    for case in 0..40_000u32 {
        /// An explosion, as a bit of a hit.
        const IS_EXPLOSION: u32 = 1 << 5;
        let mine = setup(&game, &cast, &mut random);
        let parts = random_parts(&mut random);
        let kind = if chance(&mut random, 4) { 0 } else { random.below(20) as u8 };
        if kind == 0 && parts.part(kind).is_none() {
            // The game goes on with a trunk that the body does not have, and ends.
            continue;
        }
        WAITING.set(0);
        LOST.set(0);
        // The place with the ends of limbs is not there, so nothing was cut before.
        HAS_GORE.set(false);
        let race_flag = chance(&mut random, 4);
        let is_essential = chance(&mut random, 8);
        WAS_PLACED_DEAD.set(chance(&mut random, 8));
        let gore: f4_gameplay::wounds::blood::BloodRules = game.settings(if case % 4 == 0 { case + 1 } else { 0 });
        FATE.set((chance(&mut random, 2), chance(&mut random, 2)));
        HAS_ATTACKER.set(chance(&mut random, 2));
        let (is_explosion, is_mess) = (chance(&mut random, 2), chance(&mut random, 2));
        let struck = match random.below(4) {
            0 => Struck::Nothing,
            1 => Struck::Root,
            _ => Struck::Bone(cast.bones[21]),
        };
        let own = chance(&mut random, 2).then_some(cast.bones[usize::from(kind)]);
        let is_low = chance(&mut random, 3);

        #[repr(align(16))]
        struct Hit([u32; 0x38]);
        let mut data = Hit([0; 0x38]);
        let (body, place) = (zeros(0x20), vector(&mut random, 40.0));
        let node = match struck {
            Struck::Nothing => 0,
            Struck::Root => cast.model,
            Struck::Bone(bone) => bone,
        };
        for (to, number) in data.0.iter_mut().zip(place.to_array()) {
            *to = number.to_bits();
        }
        let holder = data.0.as_mut_ptr().addr();
        let turned = Transform {
            rotation: Mat3::from_rotation_z(random.angle()),
            translation: vector(&mut random, 20.0),
            scale: 1.0,
        };
        // SAFETY: the places of the original's fields.
        unsafe {
            // Both the flag and the function say that it is the root.
            write(cast.model + 0x1f0, 1u32);
            write(cast.model + 0x108, 1u32 << 14);
            write(body + 0x10, node);
            write(holder + 0x30, if node == 0 { 0 } else { body });
            write(holder + 0xc4, if is_explosion { IS_EXPLOSION } else { 0 });
            write(holder + 0xd0, u32::from(kind));
            write(cast.near + near::BONES + usize::from(kind) * 8, own.unwrap_or(0));
            write(cast.process + LEVEL, if is_low { 3u8 } else { 0 });
            write(cast.race + 0x1d8, u32::from(race_flag) << 12);
            write(cast.actor + place::OTHER_FLAGS, u32::from(is_essential) << 18);
            write(cast.bones[21] + WORLD, rows(&turned));
            write(cast.model + WORLD, rows(&turned));
            write(cast.model + KIND_OF_END, 0u16);
        }
        let with = [0usize; 2];
        (CUTS.take(), CAST.set(false), CLEARED.set(false));
        type Break = unsafe extern "win64" fn(usize, usize, &[usize; 2], u32, bool, bool, bool);
        // SAFETY: the signature of the original.
        unsafe { game.function::<Break>(0x1_40d9_da90)(cast.actor, holder, &with, 0, is_mess, false, false) };
        // The perk of the attacker counts as well. Each value of theirs is this one here.
        let is_mess = is_mess || HAS_ATTACKER.get() && mine.strength > 0;

        let whole = Whole {
            is_living_player: mine.body.is_player && mine.body.life == f4_ai::life::LifeState::Alive,
            is_gore_off: gore.is_off,
            is_essential,
            is_child: WAS_PLACED_DEAD.get(),
            has_model: true,
        };
        let (severs, bursts) = FATE.get();
        let part = parts.part(kind);
        let is_trunk_blown = is_explosion && is_mess && kind == 0;
        // Which limbs break is up to `f4_scene::limbs::fate`. Here one does, as the stand-in says.
        let broken = part.filter(|part| {
            let may = !race_flag || part.numbers.flags & COMES_OFF_WHOLE != 0;
            let always_bursts = part.numbers.flags & 0x40 != 0;
            if is_trunk_blown {
                bursts && may
            } else {
                (kind != 0 || bursts && always_bursts || severs && may) && (severs || bursts)
            }
        });
        let mut ours = Vec::new();
        if let Some(part) = broken.filter(|_| whole.can_break()) {
            let without_body = is_trunk_blown;
            let is_forced = bursts || is_mess || part.numbers.flags & COMES_OFF_WHOLE != 0;
            assert_eq!(CLEARED.get(), clears_ends(kind, false, without_body), "case {case}");
            let bone = bone_to_cut(struck, is_forced, own, || None);
            if let Some(bone) = bone {
                let local = turned.inverse().point(place).x;
                ours.push(Request {
                    kind,
                    segment: part.numbers.segment,
                    bone,
                    offset: cut::wanted_offset(&part.numbers, if node == 0 { 0.0 } else { local }),
                    flesh: Flesh::of(part),
                    was_off: false,
                    sprays: !without_body,
                    has_effects: true,
                    bursts,
                    comes_off_whole: f4_scene::limbs::comes_off_whole(part),
                    without_body,
                    finds_bone_below: is_mess,
                });
                counts[match struck {
                    Struck::Nothing => 0,
                    Struck::Root => 1,
                    Struck::Bone(_) => 2,
                }] += 1;
            }
        }
        let theirs = CUTS.take();
        let about = || format!("case {case}: {part:?} {struck:?} {own:?} {is_mess} {severs} {bursts} {mine:#?}");
        assert_eq!(theirs.len(), ours.len(), "{theirs:?} {ours:?} {}", about());
        for (theirs, ours) in theirs.iter().zip(&mut ours) {
            assert!((theirs.offset - ours.offset).abs() < 1e-3, "{theirs:?} {ours:?} {}", about());
            ours.offset = theirs.offset;
            assert_eq!(theirs, ours, "{}", about());
        }
        let casts = whole.can_break() && casts_spell(is_explosion, is_mess && kind == 0, bursts, HAS_ATTACKER.get());
        assert_eq!(CAST.get(), casts, "{}", about());
        counts[3] += usize::from(casts);
        counts[4] += usize::from(!whole.can_break());
    }
    assert!(counts.iter().all(|count| *count > 300), "{counts:?}");
}

crate::stand_ins! { material:
    0x1_4060_39a0 of_race(race: usize, _kind: u32) -> usize { race }
    0x1_409c_cdd0 is_in_armor(_actor: usize, _kind: &u32) -> bool { HAS_MODEL.get() }
    0x1_4055_f600 one_part(_parts: usize, _kind: u32) -> usize { PARTS.get()[0] }
}

thread_local!(static CONDITION: Cell<f32> = const { Cell::new(0.0) });

extern "win64" fn condition(_: usize, _value: usize) -> f32 {
    CONDITION.get()
}

#[test]
#[ignore = "needs the game's executable"]
fn blood_is_that_of_the_same_race() {
    /// The bit of parts that bleed otherwise while they are crippled.
    const BLEEDS_OTHERWISE: u8 = 1 << 5;
    const OTHER_BLOOD: usize = 0x77;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &material());
    let mut random = Random::new(95);
    // SAFETY: the actor has tables of their own.
    unsafe {
        let table: usize = at(cast.actor + place::VALUES);
        write(table + 8, condition as *const std::ffi::c_void);
    }
    let armor = zeros(0x800);
    let mut counts = [0; 3];
    for case in 0..10_000u32 {
        setup(&game, &cast, &mut random);
        let rules: BreakRules = game.settings(if case % 3 == 0 { 0 } else { case });
        let theirs = zeros(0x150);
        let mut parts = PARTS.get();
        parts[0] = theirs;
        PARTS.set(parts);
        let breaks = chance(&mut random, 2);
        HAS_MODEL.set(chance(&mut random, 2));
        CONDITION.set(if chance(&mut random, 4) { 0.0 } else { random.between(-10.0, 80.0) });
        // SAFETY: the places of the original's fields. The race of the body as it looks is that of the armor.
        unsafe {
            write(theirs + part::FLAGS, BLEEDS_OTHERWISE);
            write(theirs + part::BLOOD, OTHER_BLOOD);
            write(theirs + part::VALUE, 1usize);
            write(cast.race + 0x1d8, u32::from(breaks) << 12);
            write(cast.actor + place::RACE, armor);
        }
        let answer = call!(game, 0x1_40d7_16f0, fn(usize, i32) -> usize, cast.actor, 3);
        let limb =
            Limb { condition: Some(CONDITION.get()), is_in_power_armor: HAS_MODEL.get(), has_breakable_armor: breaks };
        let ours = match limb {
            _ if limb.is_crippled(&rules) => OTHER_BLOOD,
            // Here the two are the other way around: the one that the actor looks like is in `cast.race`.
            Limb { is_in_power_armor: true, .. } => cast.race,
            _ => armor,
        };
        assert_eq!(answer, ours, "{limb:?} {rules:?}");
        counts[if ours == OTHER_BLOOD { 0 } else { 1 + usize::from(ours == armor) }] += 1;
        // Nothing was hit.
        assert_eq!(
            call!(game, 0x1_40d7_16f0, fn(usize, i32) -> usize, cast.actor, -1),
            if HAS_MODEL.get() { cast.race } else { armor }
        );
    }
    let _ = Rules::default();
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}
