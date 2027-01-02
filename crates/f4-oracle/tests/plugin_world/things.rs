//! Things that use each other, that are far away, and that are found by name.

use std::{
    ffi::{CString, c_void},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_ai::extra::aim_of_weapon;
use f4_core::{maths::rotation, name::Name, random::Random};
use f4_formats::plugin::{Header, Record};
use f4_forms::{
    FormId, FormType, Link,
    combat::DamageType,
    destructible::Destructible,
    furnishing::Static,
    image::ImageModifier,
    item::MiscItem,
    load_order::{Plugin, Slot},
    placed::{ActivateParents, PlacedObject, PlacedPerson, extra::FarThing},
    record::Origin,
};
use f4_gameplay::{
    activate::parents::Parents,
    furnishings::destruction::{resisted, resisted_kind},
};
use f4_scene::mesh::below::stretched;
use f4_world::{Reference, References, world::extra::squares_around};
use glam::{Mat3, Vec3};

use crate::{
    field, get, load, numbers, put, record,
    stage::{Stage, alone, id_of},
};

fn zeros(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lists of parents, by the extra data of whoever has them.
static PARENTS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

extern "win64" fn parents_of(list: usize) -> usize {
    lock(&PARENTS).iter().find(|&&(of, _)| of == list).map_or(0, |&(_, parents)| parents)
}

/// A `BSSimpleList` with these items.
fn simple_list(items: &[usize]) -> usize {
    items.iter().rev().fold(0, |next, &item| {
        let node = zeros(0x10);
        put(node, 0, item);
        put(node, 8, next);
        node
    })
}

#[test]
#[ignore = "needs the game's executable"]
fn things_use_themselves_the_same() {
    let mut game = alone();
    // SAFETY: the signature is that of `ExtraDataList::GetActivateParentList`, and only this test wants it.
    unsafe { game.replace(0x1_4008_e7f0, parents_of as *const c_void) };
    let mut random = Random::new(1);
    let mut seen = [0; 2];
    for _ in 0..400 {
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let count = 2 + random.below(5);
        let things: Vec<usize> = (0..count).map(|_| stage.add(Some(0))).collect();
        let mut parents = Parents::default();
        lock(&PARENTS).clear();
        for &thing in &things {
            let of: Vec<usize> = (0..random.below(3)).map(|_| random.below(count) as usize).collect();
            let links = of.iter().map(|&parent| (Some(stage.link(things[parent])), 0.0)).collect();
            let id = stage.link(thing).id;
            parents.add(stage.keys[thing], id, &ActivateParents { flags: 0, parents: links });
            let items: Vec<usize> = of
                .iter()
                .map(|&parent| {
                    let item = zeros(0x10);
                    put(item, 0, stage.handle(things[parent]));
                    item
                })
                .collect();
            lock(&PARENTS).push((stage.list(thing), simple_list(&items)));
        }
        for &thing in &things {
            // The game says whether there is no circle.
            let theirs = !call!(game, 0x1_4048_12d0, fn(usize) -> bool, stage.theirs[thing]);
            assert_eq!(parents.goes_around(stage.keys[thing], &stage.ours), theirs);
            seen[usize::from(theirs)] += 1;
        }
    }
    println!("{seen:?} that do not use themselves, and that do");
    assert!(seen.iter().all(|&count| count > 300));
}

#[test]
#[ignore = "needs the game's executable"]
fn far_things_are_read_the_same() {
    let game = alone();
    let stage = Stage::new(&game, &[(Static::TAG, Vec::new())]);
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut random = Random::new(1);
    let mut seen = [0; 2];
    for _ in 0..3000 {
        let bytes = |numbers: &[f32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
        let mut side = |size: f32| (random.unit() - 0.5) * size;
        let normal = [side(2.2), side(2.2), side(2.2)];
        let place = [side(90_000.0), side(90_000.0), side(9000.0), side(6.0), side(6.0), side(6.0)];
        let scale = side(4.0) + 2.0;
        let mut fields = Vec::new();
        if random.below(5) != 0 {
            fields.push(field(b"NAME", &numbers(&[0x800])));
        }
        if random.below(3) != 0 {
            fields.push(field(b"XLOD", &bytes(&normal)));
        }
        if random.below(3) != 0 {
            fields.push(field(b"XSCL", &bytes(&[scale])));
        }
        // What comes behind the place does not count.
        let at = if random.below(4) == 0 { random.below(fields.len() as u32 + 1) as usize } else { fields.len() };
        fields.insert(at, field(b"DATA", &bytes(&place)));
        let fields = fields.concat();
        let record = Record::new(PlacedObject::TAG, 0x9000, 131, &fields);
        let ours = FarThing::read(&record, Origin { plugin: &plugin, texts: None }).unwrap();
        let theirs = zeros(0x30);
        let mut is_there = false;
        game.with_record(&record, |file| {
            is_there = call!(game, 0x1_4040_e9e0, fn(*mut c_void, usize) -> bool, file, theirs);
        });
        assert_eq!(ours.is_some(), is_there);
        seen[usize::from(is_there)] += 1;
        let Some(ours) = ours else { continue };
        assert_eq!(get::<usize>(theirs, 0), stage.bases[0]);
        assert_eq!(ours.base.id, FormId(0x800));
        assert_eq!(ours.packed().map(f32::to_bits), get::<[u32; 4]>(theirs, 8));
        assert_eq!(ours.angle.to_array(), get::<[f32; 3]>(theirs, 0x18));
    }
    println!("{seen:?} without and with a base");
    assert!(seen.iter().all(|&count| count > 400));
}

/// The squares that the game asked for.
static ASKED: Mutex<Vec<[i16; 2]>> = Mutex::new(Vec::new());
static LAND: Mutex<usize> = Mutex::new(0);

extern "win64" fn cell_at(_: usize, x: i16, y: i16) -> usize {
    lock(&ASKED).push([x, y]);
    1
}

extern "win64" fn land_of(_: usize) -> usize {
    *lock(&LAND)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_squares_are_around() {
    let mut game = alone();
    // SAFETY: the signatures are those of the originals, as far as the stand-ins look at what they get.
    unsafe {
        game.replace(0x1_4011_3480, cell_at as *const c_void);
        game.replace(0x1_403b_1530, land_of as *const c_void);
    }
    let (land, loaded) = (zeros(0x100), zeros(0x7000));
    put(land, 0x40, loaded);
    *lock(&LAND) = land;
    for square in [[0_i16, 0], [-3, 7], [100, -100], [i16::MAX, i16::MIN]] {
        put(loaded, 0x6560, square.map(i32::from));
        let found = [0_usize; 8];
        call!(game, 0x1_4039_d150, fn(usize, *const usize, bool, usize), land, found.as_ptr(), false, 0);
        assert_eq!(squares_around(square).to_vec(), std::mem::take(&mut *lock(&ASKED)));
        // SAFETY: the game wrote there.
        assert_eq!(unsafe { (&raw const found).read_volatile() }, [land; 8]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn modifiers_of_the_image_are_found_by_the_same_name() {
    /// Where the object with all forms has the lists of all types, and how long each is.
    const LISTS: usize = 0x68;
    const LIST_SIZE: usize = 0x18;
    const TYPE: u32 = 9;
    extern "win64" fn name_of(form: usize) -> usize {
        get(form, 0x80)
    }
    let game = alone();
    let names = ["GetHit", "Blur01", "blur01b", "Flash"];
    let records: Vec<_> = (0x800..)
        .zip(names)
        .map(|(id, name)| record(ImageModifier::TAG, id, &field(b"EDID", &[name.as_bytes(), &[0]].concat())))
        .collect();
    let forms = load(&records);
    let functions = vec![name_of as *const () as usize; 0x40].leak().as_ptr();
    let theirs: Vec<usize> = (0x800_u32..)
        .zip(names)
        .map(|(id, name)| {
            let form = zeros(0x100);
            put(form, 0, functions);
            put(form, 0x14, id);
            put(form, 0x80, CString::new(name).unwrap().into_raw());
            form
        })
        .collect();
    let all = zeros(0x200);
    put(all, LISTS + TYPE as usize * LIST_SIZE, theirs.as_ptr());
    put(all, LISTS + TYPE as usize * LIST_SIZE + 0x10, theirs.len() as u32);
    for name in ["GetHit", "gethit", "BLUR01", "Blur01b", "Blur", "Flash", "nothing"] {
        let text = CString::new(name).unwrap();
        let sought = zeros(8);
        call!(game, 0x1_41b4_1d40, fn(usize, *const i8) -> usize, sought, text.as_ptr());
        let finder = [0_usize, sought];
        call!(game, 0x1_4039_8060, fn(usize, u32, *const usize), all, TYPE, finder.as_ptr());
        // SAFETY: the game wrote there.
        let found = id_of(unsafe { (&raw const finder).read_volatile() }[0]);
        let ours = forms.named(Name::new(name)).and_then(|id| forms.image_modifiers.get(id));
        assert_eq!(ours.map_or(0, |form| form.id.0), found, "{name}");
    }
}

/// The value with which the game protects a thing.
static RESISTANCE: AtomicU32 = AtomicU32::new(0);

extern "win64" fn damage_with(_: usize, value: usize, amount: f32, _: bool) {
    assert_eq!(amount, 10.0);
    RESISTANCE.store(id_of(value), Ordering::Relaxed);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_value_resists_a_kind_of_damage() {
    let mut game = alone();
    // SAFETY: the signature is that of `TESObjectREFR::DamageObject`, and only this test wants it.
    unsafe { game.replace(0x1_403e_f2e0, damage_with as *const c_void) };
    let fields = |value: u32| field(b"DNAM", &numbers(&[value]));
    let forms = load(&[record(DamageType::TAG, 0x800, &fields(0x2c0)), record(DamageType::TAG, 0x801, &fields(0x2c1))]);
    let [one, other] = [0x800, 0x801].map(|id| Link::new(FormId(id)));
    let mut thing = Destructible::default();
    thing.resistances = vec![(one, 50), (other, 100)];
    let mut lefts = Vec::new();
    for kind in [one, other] {
        let data = &forms.get(kind).unwrap().data;
        let theirs = zeros(0x40);
        let value = zeros(0x40);
        put(value, 0x14, data.resistance.unwrap().id.0);
        put(theirs, 0x20, value);
        call!(game, 0x1_403e_f2d0, fn(usize, usize, f32, bool), 1, theirs, 10.0, false);
        let value = FormId(RESISTANCE.load(Ordering::Relaxed)).link();
        let left = resisted_kind(&thing, 10.0, data, &forms);
        assert_eq!(left, resisted(&thing, 10.0, value, &forms));
        lefts.push(left);
    }
    assert_eq!(lefts, [5.0, 0.0]);
}

/// What holds the weapon, and how far somebody wants to look up or down.
static BONE: Mutex<(usize, f32)> = Mutex::new((0, 0.0));

extern "win64" fn weapon_place(_: usize, to: usize) -> usize {
    put(to, 0, if lock(&BONE).0 == 1 { -1 } else { 0_i32 });
    to
}

extern "win64" fn weapon_bone(_: usize) -> usize {
    lock(&BONE).0
}

extern "win64" fn wanted_aim(_: usize) -> f32 {
    lock(&BONE).1
}

/// Writes a rotation as the game has it: a column after the other, each with a gap behind it.
fn put_rotation(object: usize, offset: usize, rotation: &Mat3) {
    for (place, column) in rotation.to_cols_array_2d().into_iter().enumerate() {
        put(object, offset + place * 0x10, column);
    }
}

fn some_rotation(random: &mut Random) -> Mat3 {
    let mut angle = || (random.unit() - 0.5) * 3.0;
    rotation::from_angles(rotation::AngleOrder::Zxy, Vec3::new(angle(), angle(), angle()))
}

#[test]
#[ignore = "needs the game's executable"]
fn weapons_point_up_the_same() {
    let mut game = alone();
    // SAFETY: the signatures are those of the originals, as far as the stand-ins look at what they get.
    unsafe {
        game.replace(0x1_40df_ff60, weapon_place as *const c_void);
        game.replace(0x1_40e7_0ef0, weapon_bone as *const c_void);
        game.replace(0x1_40db_7010, wanted_aim as *const c_void);
    }
    let actor = zeros(0x400);
    put(actor, 0, vec![weapon_bone as *const () as usize; 0x100].leak().as_ptr());
    let mut random = Random::new(1);
    for _ in 0..1000 {
        let bone = zeros(0x200);
        let rotation = some_rotation(&mut random);
        put_rotation(bone, 0x70, &rotation);
        // No weapon for shooting, one without a bone, and one with a bone.
        let which = random.below(4);
        let want = random.unit();
        *lock(&BONE) = ([1, 0, bone, bone][which as usize], want);
        let theirs = call!(game, 0x1_40db_75d0, fn(usize) -> f32, actor);
        let ours = aim_of_weapon((which > 1).then_some(&rotation), want);
        // The angles are of another library.
        assert!((ours - theirs).abs() < 1e-3, "{ours} {theirs}");
    }
}

static FOUND_BONE: Mutex<usize> = Mutex::new(0);

extern "win64" fn bone_named(_: usize, _: usize) -> usize {
    *lock(&FOUND_BONE)
}

extern "win64" fn no_tree(_: usize) -> usize {
    0
}

#[test]
#[ignore = "needs the game's executable"]
fn bones_are_stretched_the_same() {
    /// Where a node has how it is turned in its parent.
    const ROTATION: usize = 0x30;
    let mut game = alone();
    // SAFETY: the signature is that of `BSUtilities::GetFlattenedBoneTree`, and only this test wants it.
    unsafe { game.replace(0x1_41c9_4fb0, no_tree as *const c_void) };
    let root = zeros(0x200);
    put(root, 0, vec![bone_named as *const () as usize; 0x40].leak().as_ptr());
    let mut random = Random::new(1);
    for _ in 0..1000 {
        let bone = zeros(0x200);
        // Maybe it is stretched already.
        let before = some_rotation(&mut random) * Mat3::from_diagonal(Vec3::new(1.0, 0.5 + random.unit(), 2.0));
        put_rotation(bone, ROTATION, &before);
        *lock(&FOUND_BONE) = bone;
        let scale = [random.unit(), random.unit() * 2.0, random.unit() * 2.0];
        call!(game, 0x1_405b_26d0, fn(usize, *const u8, &[f32; 3]), root, c"Chest_skin".as_ptr().cast(), &scale);
        let ours = stretched(&before, [scale[1], scale[2]]).to_cols_array_2d();
        for (place, column) in ours.into_iter().enumerate() {
            let theirs = get::<[f32; 3]>(bone, ROTATION + place * 0x10);
            let is_close = column.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < 1e-5);
            assert!(is_close, "{column:?} {theirs:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_found_by_the_same_number() {
    /// Where somebody has how they move.
    const MOVEMENT: usize = 0x128;
    let game = alone();
    let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
    let thing = stage.add(Some(0));
    let mut references = References::default();
    let person = Reference::actor(FormId(0x9100));
    references.add(Reference::object(stage.link(thing).id)).unwrap();
    references.add(person).unwrap();
    let theirs = game.create_form(PlacedPerson::TAG).unwrap().address;
    put(theirs, 0x14, 0x9100);
    crate::stage::know(0x9100, theirs);
    for id in [0x9000, 0x9100, 0x9200] {
        let found = call!(game, 0x1_40f1_0af0, fn(usize, u32) -> usize, 0, id);
        let ours = references.key(FormId(id)).and_then(|key| references.actor(key));
        assert_eq!(ours.map_or(0, |_| theirs + MOVEMENT), found);
    }
}
