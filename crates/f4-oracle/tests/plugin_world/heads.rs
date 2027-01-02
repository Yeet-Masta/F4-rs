//! Parts and textures of heads.

use std::{
    ffi::{CStr, c_void},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::{body::read_bone_limits, plugin::Header};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    color::ColorForm,
    head::HeadPart,
    load_order::{Plugin, Slot},
    material::TextureSet,
    person::Person,
    race::{BodyShapes, Head, Race, extra::bone_limits_file},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_scene::head::{HeadSettings, Source, finished};

use crate::{addresses, field, get, load, numbers, put, read, record, set};

/// Where a part of a head has its kind and what comes with it.
const KIND: usize = 0x74;
const EXTRA: usize = 0x78;
/// Where a race has its heads, a head its parts, and its textures.
const HEADS: usize = 0x698;
const PARTS: usize = 0x30;
const FACES: usize = 8;

const COUNT: u32 = 8;
const FIRST: u32 = 0x800;

/// Parts of heads, here and in the game.
struct Parts {
    forms: Forms,
    theirs: Vec<GameForm>,
}

impl Parts {
    /// Parts of all kinds, some of which come with others that come later.
    fn new(game: &Game, random: &mut Random) -> Self {
        let mut all: Vec<(u32, Vec<u32>)> = Vec::new();
        for place in 0..COUNT {
            let extra = (0..random.below(3)).filter(|_| place + 1 < COUNT);
            all.push((random.below(11), extra.map(|_| place + 1 + random.below(COUNT - place - 1)).collect()));
        }
        let fields = |(kind, extra): &(u32, Vec<u32>)| {
            // A record has the last one first.
            let extra = extra.iter().rev().flat_map(|place| field(b"HNAM", &(FIRST + place).to_le_bytes()));
            field(b"PNAM", &kind.to_le_bytes()).into_iter().chain(extra).collect::<Vec<_>>()
        };
        let records: Vec<_> = (FIRST..).zip(&all).map(|(id, part)| record(HeadPart::TAG, id, &fields(part))).collect();
        let theirs: Vec<_> = all.iter().map(|_| game.create_form(HeadPart::TAG).unwrap()).collect();
        for (part, (kind, extra)) in theirs.iter().zip(&all) {
            set(part, KIND, *kind);
            let extra: Vec<_> = extra.iter().map(|&place| theirs[place as usize].address).collect();
            set(part, EXTRA + 0x10, extra.len() as u32);
            set(part, EXTRA, extra.leak().as_ptr() as usize);
        }
        Self { forms: load(&records), theirs }
    }

    fn place(&self, address: usize) -> u32 {
        FIRST + self.theirs.iter().position(|part| part.address == address).unwrap() as u32
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn parts_are_taken_off_the_same() {
    /// Where a person has the parts of the head, and how many.
    const OWN: usize = 0x2d0;
    const OWN_COUNT: usize = 0x2e8;
    let game = game();
    let mut random = Random::new(1);
    let mut shorter = 0;
    for _ in 0..3000 {
        let parts = Parts::new(&game, &mut random);
        let own: Vec<_> = (0..random.below(6)).map(|_| random.below(COUNT)).collect();
        let theirs = game.create_form(Person::TAG).unwrap();
        // The game frees this list.
        let listed = call!(game, 0x1_41b3_d6c0, fn(usize) -> usize, 8 * COUNT as usize);
        for (place, &part) in own.iter().enumerate() {
            set(&GameForm { address: listed }, place * 8, parts.theirs[part as usize].address);
        }
        set(&theirs, OWN, listed);
        set(&theirs, OWN_COUNT, own.len() as u8);
        let mut ours = Person::default();
        ours.looks.head_parts = own.iter().map(|part| FormId(FIRST + part).link()).collect();
        let kind = random.below(11);
        ours.remove_head_part(kind, &parts.forms);
        call!(game, 0x1_405b_9e50, fn(usize, u32), theirs.address, kind);
        let left = addresses(get(theirs.address, OWN), get::<u8>(theirs.address, OWN_COUNT).into());
        let left: Vec<_> = left.into_iter().map(|part| parts.place(part)).collect();
        assert_eq!(ours.looks.head_parts.iter().map(|part| part.unwrap().id.0).collect::<Vec<_>>(), left);
        shorter += usize::from(left.len() < own.len());
    }
    assert!(shorter > 500);
}

/// The items of a `BSTArray` whose address a head has.
fn items(race: &GameForm, offset: usize) -> Vec<usize> {
    let head: usize = get(race.address, HEADS + 8);
    let array: usize = if head == 0 { 0 } else { get(head, offset) };
    if array == 0 { Vec::new() } else { addresses(get(array, 0), get::<u32>(array, 0x10) as usize) }
}

#[test]
#[ignore = "needs the game's executable"]
fn races_get_parts_the_same() {
    let game = game();
    let mut random = Random::new(1);
    let mut replaced = 0;
    for _ in 0..1000 {
        let parts = Parts::new(&game, &mut random);
        let theirs = game.create_form(Race::TAG).unwrap();
        let mut ours = Head::default();
        for _ in 0..12 {
            let place = random.below(COUNT);
            let part = Link::<HeadPart>::new(FormId(FIRST + place));
            let address = parts.theirs[place as usize].address;
            let before = ours.parts.len();
            match random.below(4) {
                0 | 1 => {
                    let is_new = ours.add_part(part, &parts.forms);
                    replaced += usize::from(is_new && ours.parts.len() == before);
                    let theirs = call!(game, 0x1_4060_2c50, fn(usize, i32, usize) -> bool, theirs.address, 1, address);
                    assert_eq!(is_new, theirs);
                }
                2 => {
                    ours.remove_part(part);
                    call!(game, 0x1_4060_30a0, fn(usize, i32, usize), theirs.address, 1, address);
                }
                // Beyond the end, the original leaves gaps. For the first one, it fills the memory with them.
                _ if before > 0 => {
                    let place = random.below(before as u32 + 1);
                    ours.set_part(place as usize, part);
                    call!(game, 0x1_4060_2eb0, fn(usize, i32, u32, usize), theirs.address, 1, place, address);
                }
                _ => {}
            }
            let found = items(&theirs, PARTS).into_iter().map(|part| parts.place(part));
            assert_eq!(ours.parts.iter().map(|part| part.id.0).collect::<Vec<_>>(), found.collect::<Vec<_>>());
        }
    }
    assert!(replaced > 500);
}

#[test]
#[ignore = "needs the game's executable"]
fn races_get_textures_the_same() {
    let game = game();
    let mut random = Random::new(1);
    for _ in 0..500 {
        let theirs = game.create_form(Race::TAG).unwrap();
        let mut ours = Head::default();
        // Place 1 of an empty list is the first one that the original can fill.
        for place in iter_places(&mut random) {
            let textures = 0x900 + random.below(100);
            ours.set_face(place as usize, Link::<TextureSet>::new(FormId(textures)));
            call!(game, 0x1_4060_6780, fn(usize, i32, u32, usize), theirs.address, 1, place, textures as usize);
            let found: Vec<_> = items(&theirs, FACES).into_iter().map(|textures| textures as u32).collect();
            assert_eq!(ours.faces.iter().map(|textures| textures.id.0).collect::<Vec<_>>(), found);
        }
    }
}

/// Places that change a list without gaps.
fn iter_places(random: &mut Random) -> Vec<u32> {
    let mut count = 0;
    (0..8)
        .map(|_| {
            let place = if count == 0 { 1 } else { random.below(count + 1) };
            count = if count == 0 { 1 } else { count.max(place + 1) };
            place
        })
        .collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn beards_have_the_same_color() {
    /// Where a person has their flags, race and colors, and a head the usual color of the hair.
    const FLAGS: usize = 0x70;
    const RACE: usize = 0x1b8;
    const COLORS: usize = 0x248;
    const USUAL_HAIR: usize = 0x28;
    const RACE_NUMBER: u32 = 0x810;
    let game = game();
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let color = |random: &mut Random| [0, FIRST + random.below(3)][random.below(2) as usize];
        let [hair, beard, of_men, of_women] = [(); 4].map(|()| color(&mut random));
        let is_female = random.below(2);
        let has_race = random.below(4) != 0;
        let colors = (0..3).map(|place| record(ColorForm::TAG, FIRST + place, &[]));
        let usual = [&b"NAM0\0\0"[..], &field(b"HCLF", &numbers(&[of_men, of_women]))].concat();
        let forms = load(&colors.chain([record(Race::TAG, RACE_NUMBER, &usual)]).collect::<Vec<_>>());
        let mut ours = Person { race: has_race.then(|| Link::new(FormId(RACE_NUMBER))), ..Person::default() };
        ours.stats.flags = is_female;
        (ours.looks.hair_color, ours.looks.beard_color) = (FormId(hair).link(), FormId(beard).link());

        let theirs = game.create_form(Person::TAG).unwrap();
        let heads = [of_men, of_women].map(|usual| {
            let mut head = vec![0_usize; 0x68 / 8];
            head[USUAL_HAIR / 8] = usual as usize;
            head.leak().as_ptr() as usize
        });
        let mut race = vec![0_usize; 0x6d8 / 8];
        race[HEADS / 8..][..2].copy_from_slice(&heads);
        set(&theirs, RACE, if has_race { race.as_ptr() as usize } else { 0 });
        set(&theirs, FLAGS, is_female);
        let colors = [hair as usize, beard as usize, 0];
        set(&theirs, COLORS, if hair | beard == 0 { 0 } else { colors.as_ptr() as usize });
        let found = call!(game, 0x1_405b_5140, fn(usize) -> usize, theirs.address);
        assert_eq!(ours.beard_color(&forms).map_or(0, |color| color.id.0 as usize), found);
    }
}

/// The plugin that the game says somebody is from.
static PLUGIN: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn plugin_of(_: usize, _: i32) -> usize {
    PLUGIN.load(Ordering::Relaxed)
}

#[test]
#[ignore = "needs the game's executable"]
fn finished_faces_have_the_same_files() {
    /// Where somebody has whose face they have, and a plugin its name and its flags.
    const FACE_OF: usize = 0x270;
    const NAME: usize = 0x70;
    const FLAGS: usize = 0x334;
    const IS_SMALL: u32 = 1 << 9;
    let mut game = game();
    // SAFETY: the signature is that of `TESForm::GetFile`, and no other test of this program looks for a plugin.
    unsafe { game.replace(0x1_4015_3690, plugin_of as *const c_void) };
    for (slot, name) in [(Slot::Normal(0), "Fallout4.esm"), (Slot::Small(5), "ccTest.esl")] {
        let is_small = matches!(slot, Slot::Small(_));
        let first = if is_small { 0xfe00_5801 } else { 0x0004_5801 };
        let header = Header { master: true, ..Header::default() };
        let plugin = Plugin { name: name.to_owned(), header, slot, masters: Vec::new() };
        let source = Source { made_by: &plugin, changed_by: &plugin, creations: &["ccTest.esl"] };
        let file: &mut [u8] = vec![0; 0x400].leak();
        file[NAME..NAME + name.len()].copy_from_slice(name.as_bytes());
        let file = file.as_mut_ptr().expose_provenance();
        put(file, FLAGS, if is_small { IS_SMALL } else { 0 });
        PLUGIN.store(file, Ordering::Relaxed);

        // The first one has the face of the second one, who has that of the third one.
        let people: Vec<Form<Person>> = (0..3)
            .map(|place| {
                let mut data = Person::default();
                data.looks.face_of = FormId(first + place + 1).link().filter(|_| place < 2);
                Form { id: FormId(first + place), data, ..Form::default() }
            })
            .collect();
        let theirs: Vec<usize> = people
            .iter()
            .map(|person| {
                let there = game.create_form(Person::TAG).unwrap().address;
                put(there, 0x14, person.id.0);
                there
            })
            .collect();
        put(theirs[0], FACE_OF, theirs[1]);
        put(theirs[1], FACE_OF, theirs[2]);
        let ours = finished(&people[2], source, &Forms::default(), &HeadSettings::default()).unwrap();
        for (kind, face) in [0, 1, 7].into_iter().zip(&ours.face) {
            for &person in &theirs {
                let mut text = [0_u8; 260];
                let size = text.len() as u32;
                let found = call!(
                    game,
                    0x1_405b_57f0,
                    fn(usize, *mut u8, u32, u32) -> bool,
                    person,
                    text.as_mut_ptr(),
                    size,
                    kind
                );
                let text = CStr::from_bytes_until_nul(&text).unwrap().to_str().unwrap();
                assert!(found);
                assert_eq!(format!(r"data\{face}"), text);
            }
        }
    }
}

/// The file that the game reads next, if there is one, the function with which it reads the text, and the name.
static FILE: Mutex<(Option<String>, usize, String)> = Mutex::new((None, 0, String::new()));

/// Stands in for what opens a file and reads JSON from it.
extern "win64" fn read_json(name: *const i8, value: usize) -> bool {
    type Parse = extern "win64" fn(*const [usize; 2], *mut u8, usize);
    let mut file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: the game gives a text with an end.
    file.2 = unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_owned();
    let Some(text) = &file.0 else { return false };
    let mut text = [text.as_bytes(), &[0; 8]].concat();
    let length = text.len() - 8;
    let mut is_read = false;
    // SAFETY: the test put a function with this signature there, which gets a text and where to write.
    unsafe {
        let parse = std::mem::transmute::<usize, Parse>(file.1);
        parse(&[&raw mut is_read as usize, value], text.as_mut_ptr(), length);
        (&raw const is_read).read_volatile()
    }
}

/// The limits of bones that a race of the game has, sorted.
fn limits_there(game: &Game, race: usize, sex: usize) -> Vec<(String, [f32; 4])> {
    /// Where a race has the shapes of bodies, and where those have a table with limits.
    const SHAPES: usize = 0x6a8;
    const LIMITS: usize = 0x30;
    const ENTRY: usize = 0x18;
    let shapes: usize = get(race, SHAPES + sex * 8);
    if shapes == 0 {
        return Vec::new();
    }
    let table = shapes + LIMITS;
    let (entries, count) = (get::<usize>(table, 0x28), get::<u32>(table, 0xc) as usize);
    let count = if entries == 0 { 0 } else { count };
    let taken = (0..count).map(|place| entries + place * ENTRY).filter(|&entry| get::<usize>(entry, 0x10) != 0);
    // SAFETY: an entry begins with a text of the game.
    let mut all: Vec<_> = taken.map(|entry| (unsafe { game.text(entry) }, get(get(entry, 8), 0))).collect();
    all.sort_by(|(one, _), (other, _)| one.cmp(other));
    all
}

#[test]
#[ignore = "needs the game's executable"]
fn races_get_limits_for_bones_the_same() {
    extern "win64" fn race_name(_: usize) -> *const i8 {
        c"HumanRace".as_ptr()
    }
    let mut game = game();
    // SAFETY: the signature is that of `BSUtilities::ReadJSONFile`, and only this test wants it.
    unsafe { game.replace(0x1_401c_f850, read_json as *const c_void) };
    // SAFETY: the signature is that of the part of the same function that gets the text.
    let parse = unsafe { game.function::<unsafe extern "win64" fn(*const [usize; 2], *mut u8, usize)>(0x1_401d_0700) };
    FILE.lock().unwrap_or_else(PoisonError::into_inner).1 = parse as usize;
    let mut random = Random::new(1);
    let bones = ["Chest", "Belly", "UpperArm", "Thigh", "Neck"];
    for _ in 0..200 {
        // Some have sizes for a bone: with the sex, the name of the bone, and three for each of three bodies.
        let has_sizes = random.below(2) == 0;
        let sex = random.below(2);
        let sizes = [field(b"BSMP", &numbers(&[sex])), field(b"BSMB", b"Chest\0"), field(b"BSMS", &[0; 36])];
        let fields = if has_sizes { sizes.concat() } else { Vec::new() };
        let mut ours = read::<Race>(&fields).data.body_shapes[sex as usize].clone();
        assert_eq!(ours.scales.len(), usize::from(has_sizes));
        let sex = sex as usize;
        let race = game.load_form(Race::TAG, 131, &fields).address;
        // This race has a name.
        let functions: Vec<usize> = addresses(get(race, 0), 0x80);
        let functions = functions.leak();
        functions[0x1d0 / 8] = race_name as *const () as usize;
        put(race, 0, functions.as_ptr());
        for _ in 0..4 {
            let entries: Vec<String> = (0..random.below(5))
                .map(|_| {
                    let bone = bones[random.below(5) as usize];
                    let [a, b, c, d] = [(); 4].map(|()| random.below(200) as f32 * 0.25 - 20.0);
                    format!(r#"{{"bone": "{bone}", "maxy": {c:.2}, "miny": {a:.2}, "maxz": {d:.2}, "minz": {b:.2}}}"#)
                })
                .collect();
            let text = (random.below(4) != 0).then(|| format!("[{}]", entries.join(", ")));
            FILE.lock().unwrap_or_else(PoisonError::into_inner).0.clone_from(&text);
            let needs_file = random.below(2) == 0;
            let is_read = call!(game, 0x1_4060_4f90, fn(usize, i32, bool) -> bool, race, sex as i32, needs_file);
            assert_eq!(is_read, text.is_some());
            let name = FILE.lock().unwrap_or_else(PoisonError::into_inner).2.clone();
            assert_eq!(bone_limits_file("HumanRace", sex == 1), name);
            ours.take_limits(text.map(|text| read_bone_limits(text.as_bytes()).unwrap()), needs_file);
            let mut limits = ours.limits.clone();
            limits.sort_by(|(one, _), (other, _)| one.cmp(other));
            assert_eq!(limits, limits_there(&game, race, sex));
        }
    }
}
