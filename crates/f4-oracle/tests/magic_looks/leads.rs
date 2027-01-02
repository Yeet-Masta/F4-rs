//! What effects are led by.

use std::{
    ffi::c_void,
    fs,
    sync::{Mutex, OnceLock},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Item, Items, Tag};
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder},
    magic::MagicEffect,
};
use f4_oracle::{data, game::Game, shading::Memory};
use f4_scene::effects::lead::{BothHands, GoreSettings, Hold, Influence, Lead};
use glam::Vec3;

use crate::{FORMS, PEOPLE, Person, at, game, nothing, replace_all};

/// What can be seen of magic, in an order in which links go to earlier ones.
const TYPES: [Tag; 4] = [Tag(*b"ARTO"), Tag(*b"EFSH"), Tag(*b"RFCT"), Tag(*b"MGEF")];

fn collect(items: Items<'_>, records: &mut Vec<(Tag, u32, u16, Vec<u8>)>) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if TYPES.contains(&record.tag) => {
                records.push((record.tag, record.id, record.version, without_scripts(&record.data().unwrap())));
            }
            Item::Record(_) => {}
            Item::Group(group) => collect(group.items, records),
        }
    }
}

/// The fields of a record but for its scripts, which the game would give to its script machine.
fn without_scripts(data: &[u8]) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut left = data;
    while let [a, b, c, d, low, high, ..] = *left {
        let (field, rest) = left.split_at(6 + usize::from(u16::from_le_bytes([low, high])));
        if [a, b, c, d] != *b"VMAD" {
            kept.extend(field);
        }
        left = rest;
    }
    kept
}

/// Changes every second `RFCT`, so that its model turns to somebody. None of the original does.
fn let_some_face_others(plugin: &mut [u8]) {
    /// Where the flags are in `DATA`, and the size of that.
    const FLAGS: usize = 8;
    const DATA: &[u8] = b"DATA\x0c\0";
    const LONGEST: usize = 200;
    let records: Vec<_> = plugin.windows(4).enumerate().filter(|(_, tag)| tag == b"RFCT").map(|(at, _)| at).collect();
    for at in records.into_iter().step_by(2) {
        let end = plugin.len().min(at + LONGEST);
        if let Some(field) = plugin[at..end].windows(DATA.len()).position(|bytes| bytes == DATA) {
            plugin[at + field + DATA.len() + FLAGS] |= 1;
        }
    }
}

/// Gives the game the magic of `Fallout4.esm`, and gives ours.
pub fn magic(game: &mut Game) -> &'static Forms {
    static OURS: OnceLock<Forms> = OnceLock::new();
    OURS.get_or_init(|| {
        // `BGSAudio::GetSoundDescriptor` and `BSTextureDB::GetDBID`: neither is there.
        let functions = [0x1_4082_f6b0, 0x1_41c9_6fb0].map(|address| (address, nothing as *const c_void));
        // SAFETY: the arguments are not used.
        unsafe { replace_all(game, &functions) };
        let path = data::files("esm").into_iter().find(|path| path.ends_with("Fallout4.esm")).unwrap();
        let mut data = fs::read(&path).unwrap();
        let_some_face_others(&mut data);
        let (header, items) = plugin::read(&data).unwrap();
        let mut records = Vec::new();
        collect(items, &mut records);
        for tag in TYPES {
            for (_, number, version, data) in records.iter().filter(|record| record.0 == tag) {
                let form = game.load_form(tag, *version, data);
                // `InitItemImpl` finds the links.
                let find_links = match &tag.0 {
                    b"RFCT" => Some(0x1_4038_d8f0),
                    b"MGEF" => Some(0x1_4006_ed90),
                    _ => None,
                };
                if let Some(find_links) = find_links {
                    // SAFETY: the signature of both.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(find_links)(form.address) };
                }
                FORMS.lock().unwrap().insert(*number, form.address);
            }
        }
        let written = path.metadata().unwrap().modified().unwrap();
        let found = Found { name: "Fallout4.esm".into(), written, header };
        let order = LoadOrder::new(vec![found], &[], "").unwrap();
        let mut ours = Forms::default();
        ours.load(&order.plugins()[0], &data, None).unwrap();
        ours
    })
}

/// Where the game has a form.
pub fn their<T>(link: Option<Link<T>>) -> usize {
    link.map_or(0, |link| FORMS.lock().unwrap()[&link.id.0])
}

/// Asks a controller of the game, whose functions have these places in its table.
pub fn ask<T>(game: &Game, controller: usize, place: usize) -> T {
    let function = at(at::<usize>(controller, 0), 8 * place);
    // SAFETY: all functions that the tests ask for take only the controller.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> T>(function)(controller) }
}

/// The functions of a `ReferenceEffectController`, by their places in its table.
mod function {
    pub const AGE: usize = 2;
    pub const SCALE: usize = 3;
    pub const ORIGIN: usize = 5;
    pub const HAS_ORIGIN: usize = 6;
    pub const HAS_NO_FLARE: usize = 7;
    pub const LASTS: usize = 8;
    pub const IS_GORY: usize = 9;
    pub const TARGET: usize = 11;
    pub const ART: usize = 12;
    pub const SHADER: usize = 13;
    pub const IS_SAVED: usize = 14;
    pub const ENDS_WITH_CELL: usize = 22;
    pub const FACES: usize = 23;
    pub const FACING: usize = 24;
    pub const IS_ON_CAMERA: usize = 26;
    pub const TURNS_WITH_CAMERA: usize = 27;
    pub const CAN_BE_ON_BODY: usize = 28;
}

/// Compares all answers of a controller. People are their addresses.
pub fn compare(game: &Game, theirs: usize, ours: &Lead<usize>, about: FormId) {
    use function::*;
    assert_eq!(ask::<usize>(game, theirs, ART), their(ours.art), "{about}");
    assert_eq!(ask::<usize>(game, theirs, SHADER), their(ours.shader), "{about}");
    assert_eq!(ask::<usize>(game, theirs, TARGET), ours.target.unwrap_or(0), "{about}");
    assert_eq!(ask::<bool>(game, theirs, FACES), ours.facing.is_some(), "{about}");
    if let Some(facing) = ours.facing {
        assert_eq!(ask::<usize>(game, theirs, FACING), facing, "{about}");
    }
    assert_eq!(ask::<bool>(game, theirs, HAS_ORIGIN), ours.place.is_some(), "{about}");
    if let Some(place) = ours.place {
        assert_eq!(at::<Vec3>(ask(game, theirs, ORIGIN), 0), place, "{about}");
    }
    assert_eq!(ask::<f32>(game, theirs, AGE), ours.age, "{about}");
    assert_eq!(ask::<f32>(game, theirs, SCALE), ours.scale, "{about}");
    assert_eq!(ask::<bool>(game, theirs, HAS_NO_FLARE), !ours.has_flare, "{about}");
    assert_eq!(ask::<bool>(game, theirs, LASTS), ours.lasts, "{about}");
    assert_eq!(ask::<bool>(game, theirs, IS_GORY), ours.is_gory, "{about}");
    assert_eq!(ask::<bool>(game, theirs, IS_SAVED), ours.is_saved, "{about}");
    assert_eq!(ask::<bool>(game, theirs, ENDS_WITH_CELL), ours.ends_with_cell, "{about}");
    let turns = ask::<bool>(game, theirs, TURNS_WITH_CAMERA);
    let hold = match ours.hold {
        Hold::Camera { turns } => Some(turns),
        Hold::Body | Hold::Part | Hold::Weapon => None,
    };
    assert_eq!(ask::<bool>(game, theirs, IS_ON_CAMERA).then_some(turns), hold, "{about}");
    assert_eq!(ask::<bool>(game, theirs, CAN_BE_ON_BODY), ours.hold != Hold::Weapon, "{about}");
}

/// What the game has begun last: models as 1 and glows as 2.
static BEGUN: Mutex<u32> = Mutex::new(0);
/// The table of an effect whose `Init` works.
static WORKS: [unsafe extern "win64" fn() -> usize; 0x40] = [yes; 0x40];
unsafe extern "win64" fn yes() -> usize {
    1
}
unsafe extern "win64" fn begin_model(effect: *mut usize, _: usize) -> *mut usize {
    *BEGUN.lock().unwrap() |= 1;
    // SAFETY: an effect is larger than that.
    unsafe { *effect = WORKS.as_ptr() as usize };
    effect
}
unsafe extern "win64" fn begin_glow(effect: *mut usize, _: usize) -> *mut usize {
    *BEGUN.lock().unwrap() |= 2;
    // SAFETY: as above.
    unsafe { *effect = WORKS.as_ptr() as usize };
    effect
}

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn magic_says_what_it_looks_like() {
    const PLAYER: usize = 0x1_459d_6fd0;
    const IS_BUSY: usize = 0x1_45aa_4258;
    const NO_GORE: usize = 0x1_4379_28c8;
    let mut game = game();
    let forms = magic(&mut game);
    let functions = [
        // The constructors of both kinds of effects, and `AddTempEffect`.
        (0x1_40c7_4950, begin_model as *const c_void),
        (0x1_40c8_00b0, begin_glow as *const c_void),
        (0x1_40f0_d920, nothing as *const c_void),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let [mut target, caster] = [(); 2].map(|()| Person::new());
    target.0.set(Person::KIND, Person::ACTOR);
    let people = [&target, &caster].map(|person| person.0.address());
    *PEOPLE.lock().unwrap() = people.to_vec();
    let mut random = Random::new(5);
    let arts: Vec<_> = forms.art_objects.iter().map(|form| Link::new(form.id)).collect();
    let visuals: Vec<_> = forms.reference_effects.iter().map(|form| Link::new(form.id)).collect();
    let shaders: Vec<_> = forms.effect_shaders.iter().map(|form| Link::new(form.id)).collect();
    let [mut begun, mut facing, mut larger, mut gory] = [0; 4];
    for (number, form) in forms.magic_effects.iter().cycle().take(forms.magic_effects.len() * 8).enumerate() {
        let mut maybe = |odds: u32| random.below(odds) == 0;
        let (mut active, mut controller, mut both, mut magic, mut item) =
            (Memory::new(), Memory::new(), Memory::new(), Memory::new(), Memory::new());
        let [no_shader, no_art, no_flare, has_both_hands] = [4, 4, 4, 3].map(&mut maybe);
        let [is_aimed, is_own, has_origin, other_art, other_shader, scales_art] = [2, 2, 2, 2, 2, 2].map(&mut maybe);
        let other = BothHands {
            art: other_art.then(|| arts[number % arts.len()]),
            shader: other_shader.then(|| shaders[number % shaders.len()]),
            scales_art,
        };
        let has_other = maybe(2);
        // Few records have what makes a difference.
        let mut data = form.data.clone();
        if maybe(2) {
            data.hit_visuals = Some(visuals[number % visuals.len()]);
        }
        data.flags ^= random.below(4) << 12 | random.below(2) << 14;
        data.dual_cast_scale = random.between(0.5, 3.0);
        let theirs = their(Some(Link::<MagicEffect>::new(form.id)));
        both.set(0x78, their(other.shader));
        both.set(0x80, their(other.art));
        both.set(0x90, u32::from(scales_art));
        // SAFETY: an `EffectSetting` has these there, among them its `BGSDualCastData`.
        unsafe {
            *((theirs + 0x70) as *mut u32) = data.flags;
            *((theirs + 0x120) as *mut usize) = if has_other { both.address() } else { 0 };
            *((theirs + 0x128) as *mut f32) = data.dual_cast_scale;
            *((theirs + 0x138) as *mut usize) = their(data.hit_visuals);
        }

        // An `ActiveEffect`. It has its `EffectItem` at 0x50, which has the record at 0x10.
        let mut functions = [nothing as *const () as usize; 0x40];
        functions[4] = target_of_active as *const () as usize;
        active.set(0, functions.as_ptr());
        let flags = [(no_shader, 1), (no_art, 2), (no_flare, 4), (has_both_hands, 12)];
        active.set(0x84, flags.iter().filter(|flag| flag.0).fold(0u32, |all, flag| all | 1 << flag.1));
        active.set(0x38, if is_own { 1u32 } else { 2 });
        active.set(0x200, people[0]);
        active.set(0x50, item.address());
        item.set(0x10, theirs);
        let age = random.between(0.0, 9.0);
        active.set(0x78, age);
        let mut functions_of_magic = [nothing as *const () as usize; 0x80];
        functions_of_magic[0x348 / 8] = delivery as *const () as usize;
        magic.set(0, functions_of_magic.as_ptr());
        magic.set(0x200, if is_aimed { 2u32 } else { 3 });
        active.set(0x48, magic.address());
        let mut node = Memory::new();
        let origin = Vec3::new(1.0, age, number as f32);
        node.set(0xa0, origin);
        active.set(0x40, if has_origin { node.address() } else { 0 });
        // An `ActiveEffectReferenceEffectController`.
        controller.set(0, 0x1_42d2_d228_usize);
        controller.set(0x08, active.address());
        controller.set(0x1c, 1u32);

        let influence = Influence {
            target: people[0],
            caster: Some(people[usize::from(!is_own)]),
            age,
            shows_art: !no_art,
            shows_shader: !no_shader,
            has_flare: !no_flare,
            both_hands: has_both_hands.then(|| if has_other { other } else { BothHands::default() }),
            origin: (is_own && is_aimed && has_origin).then_some(origin),
        };
        let ours = Lead::of_magic(&data, influence, forms);
        compare(&game, controller.address(), &ours, form.id);

        let [is_busy, is_on_player, is_off] = [random.below(2), random.below(2), random.below(2)].map(|half| half == 0);
        *BEGUN.lock().unwrap() = 0;
        // SAFETY: the signature of `InstantiateHitEffects`, without a list. The globals have these types.
        unsafe {
            game.global::<u32>(IS_BUSY).write(is_busy.into());
            game.global::<bool>(NO_GORE).write(is_off);
            game.global::<usize>(PLAYER).write(people[usize::from(!is_on_player)]);
            let begin = game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40c7_bbb0);
            begin(controller.address(), 0);
            game.global::<u32>(IS_BUSY).write(0);
            game.global::<bool>(NO_GORE).write(false);
            game.global::<usize>(PLAYER).write(0);
        }
        let shown = ours.shown(is_busy, is_on_player, &GoreSettings { is_off });
        let theirs = *BEGUN.lock().unwrap();
        assert_eq!([shown.art.is_some(), shown.shader.is_some()], [theirs & 1 != 0, theirs & 2 != 0], "{}", form.id);
        begun += theirs.count_ones();
        facing += u32::from(ours.facing.is_some());
        larger += u32::from(ours.scale != 1.0);
        gory += u32::from(ours.is_gory);
    }
    println!("{begun} effects begin, {facing} face somebody, {larger} are larger, {gory} are gory");
    assert!([begun, facing, larger, gory].iter().all(|&count| count > 200));
}

unsafe extern "win64" fn target_of_active(active: usize) -> usize {
    at(active, 0x200)
}
unsafe extern "win64" fn delivery(magic: usize) -> u32 {
    at(magic, 0x200)
}
