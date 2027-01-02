//! Which models one sees on somebody who wears several things, compared with the game.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
    time::SystemTime,
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Forms,
    form::FormId,
    load_order::{Found, LoadOrder},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::{Memory, nothing},
};
use f4_scene::actor::models_on;

/// The version of the editor's format.
const VERSION: u16 = 131;
/// How many of each there are.
const RACES: u32 = 4;
const MODELS: u32 = 12;
const PIECES: u32 = 6;
/// The numbers of the first form of each kind, and of two lists, of which the first is empty.
const FIRST_RACE: u32 = 0x800;
const FIRST_MODEL: u32 = 0x900;
const FIRST_PIECE: u32 = 0xa00;
const LISTS: [u32; 2] = [0xb00, 0xb01];

/// How something looks when it is worn.
struct Model {
    race: u32,
    other_races: Vec<u32>,
    places: u32,
    priorities: [u8; 2],
    /// Whether there is a model for men and one for women.
    has: [bool; 2],
    /// Which of `LISTS` has other textures for the skin of men.
    swaps: Option<u32>,
}

/// Something that can be worn: its places, its number, and its models with their numbers.
struct Piece {
    places: u32,
    index: u16,
    models: Vec<(u16, u32)>,
}

/// Made-up races, models and things to wear.
struct Wardrobe {
    /// The race whose armor fits each race.
    parents: Vec<Option<u32>>,
    models: Vec<Model>,
    pieces: Vec<Piece>,
}

/// One of the numbers below `count`.
fn below(random: &mut Random, count: u32) -> u32 {
    random.below(count)
}

fn is(random: &mut Random, one_of: u32) -> bool {
    random.below(one_of) == 0
}

impl Wardrobe {
    fn new(random: &mut Random) -> Self {
        /// Few places, so that things are often on the same ones.
        const PLACES: u32 = 6;
        let places = |random: &mut Random| {
            // The last one is the highest that there is.
            let places = random.below(1 << PLACES);
            places & 0x1f | (places >> 5) << 31
        };
        let parents = (0..RACES).map(|race| (race > 0 && !is(random, 3)).then(|| FIRST_RACE + below(random, race)));
        let parents = parents.collect();
        let race = |random: &mut Random| FIRST_RACE + random.below(RACES);
        let models = (0..MODELS).map(|_| Model {
            race: race(random),
            other_races: (0..random.below(3)).map(|_| race(random)).collect(),
            places: places(random),
            priorities: [random.below(3) as u8, random.below(3) as u8],
            has: [!is(random, 6), !is(random, 3)],
            swaps: (!is(random, 2)).then(|| LISTS[random.below(2) as usize]),
        });
        let models = models.collect();
        let pieces = (0..PIECES).map(|_| Piece {
            places: places(random),
            index: random.below(4) as u16,
            models: (0..random.below(5))
                .map(|_| (random.below(4) as u16, FIRST_MODEL + random.below(MODELS)))
                .collect(),
        });
        let pieces = pieces.collect();
        Self { parents, models, pieces }
    }

    /// The same as the records of a plugin.
    fn forms(&self) -> Forms {
        let mut data = record(b"TES4", 0, &[(b"HEDR", vec![0; 12])]);
        for (id, parent) in (FIRST_RACE..).zip(&self.parents) {
            let parent = parent.map(|parent| (b"RNAM", parent.to_le_bytes().to_vec()));
            data.extend(record(b"RACE", id, parent.as_slice()));
        }
        data.extend(record(b"FLST", LISTS[0], &[]));
        data.extend(record(b"FLST", LISTS[1], &[(b"LNAM", FIRST_RACE.to_le_bytes().to_vec())]));
        for (id, model) in (FIRST_MODEL..).zip(&self.models) {
            data.extend(record(b"ARMA", id, &model.fields(id)));
        }
        for (id, piece) in (FIRST_PIECE..).zip(&self.pieces) {
            data.extend(record(b"ARMO", id, &piece.fields()));
        }
        let header = Header { version: 1.0, ..Header::default() };
        let found = Found { name: "first.esm".to_owned(), written: SystemTime::UNIX_EPOCH, header };
        let order = LoadOrder::new(vec![found], &[], "*first.esm").unwrap();
        let mut forms = Forms::default();
        forms.load(&order.plugins()[0], &data, None).unwrap();
        forms
    }
}

type Field = (&'static [u8; 4], Vec<u8>);

/// A record of a plugin.
fn record(tag: &[u8; 4], id: u32, fields: &[Field]) -> Vec<u8> {
    let fields = fields_of(fields);
    let head = [fields.len() as u32, 0, id, 0, VERSION.into()].map(u32::to_le_bytes);
    [&tag[..], head.as_flattened(), &fields].concat()
}

fn fields_of(fields: &[Field]) -> Vec<u8> {
    let bytes = |(tag, data): &Field| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    fields.iter().flat_map(bytes).collect()
}

impl Model {
    /// The file for men or women has the number of the form in its name.
    fn file(id: u32, sex: usize) -> String {
        format!("{id:x}-{sex}.nif")
    }

    fn fields(&self, id: u32) -> Vec<Field> {
        let mut fields: Vec<Field> = vec![
            (b"BOD2", self.places.to_le_bytes().to_vec()),
            (b"RNAM", self.race.to_le_bytes().to_vec()),
            (b"DNAM", [&self.priorities[..], &[0; 10]].concat()),
        ];
        for (sex, tag) in [b"MOD2", b"MOD3"].into_iter().enumerate() {
            if self.has[sex] {
                fields.push((tag, format!("{}\0", Self::file(id, sex)).into_bytes()));
            }
        }
        fields.extend(self.swaps.map(|list| (b"NAM2", list.to_le_bytes().to_vec())));
        fields.extend(self.other_races.iter().map(|race| (b"MODL", race.to_le_bytes().to_vec())));
        fields
    }
}

impl Piece {
    fn fields(&self) -> Vec<Field> {
        let mut fields: Vec<Field> = vec![
            (b"BOD2", self.places.to_le_bytes().to_vec()),
            (b"FNAM", [0, self.index, 0, 0].map(u16::to_le_bytes).concat()),
        ];
        for (number, model) in &self.models {
            fields.push((b"INDX", number.to_le_bytes().to_vec()));
            fields.push((b"MODL", model.to_le_bytes().to_vec()));
        }
        fields
    }
}

/// The reference that wears everything. It is not an actor, so that nobody asks for bones of the face.
static WEARER: AtomicUsize = AtomicUsize::new(0);
/// Where a reference counts who uses it.
const USERS: usize = 0x28;

/// Stands for `BSPointerHandleManagerInterface::GetSmartPointer`, which finds a reference by its handle.
///
/// # Safety
///
/// Only for the game, with a place for an address, after [`WEARER`] was set.
unsafe extern "win64" fn find_wearer(_: usize, found: *mut usize) -> bool {
    let wearer = WEARER.load(Ordering::Relaxed);
    // SAFETY: the caller vouches for both.
    unsafe {
        *((wearer + USERS) as *mut u32) += 1;
        *found = wearer;
    }
    true
}

/// Stands for what gives the body of the player as seen by the player, which is that of nobody here.
extern "win64" fn no_body(_: usize, _: bool) -> *const usize {
    static NOBODY: usize = 0;
    &raw const NOBODY
}

/// What the game has of a wardrobe.
struct Theirs {
    races: Vec<Box<Memory>>,
    models: Vec<GameForm>,
    pieces: Vec<GameForm>,
}

impl Theirs {
    fn new(game: &Game, wardrobe: &Wardrobe) -> Self {
        /// Where a race has the one whose armor fits it.
        const PARENT: usize = 0x608;
        /// Where a list has how many entries there are in it.
        const COUNT: usize = 0x30;
        let mut races: Vec<_> = wardrobe.parents.iter().map(|_| Memory::new()).collect();
        let addresses: Vec<_> = races.iter().map(|race| race.address()).collect();
        let race_of = |id: u32| addresses[(id - FIRST_RACE) as usize];
        for (race, parent) in races.iter_mut().zip(&wardrobe.parents) {
            race.set(PARENT, parent.map_or(0, race_of));
        }
        // These stay, as the game keeps forms too.
        let lists = [0_u32, 1].map(|count| {
            let mut list = Memory::new();
            list.set(COUNT, count);
            Box::leak(list).address()
        });
        let load = |tag: &[u8; 4], fields: &[Field]| game.load_form(Tag(*tag), VERSION, &fields_of(fields));
        let models: Vec<_> = (FIRST_MODEL..)
            .zip(&wardrobe.models)
            .map(|(id, model)| {
                let form = load(b"ARMA", &model.fields(id));
                let others: Vec<_> = model.other_races.iter().map(|&race| race_of(race)).collect();
                let swaps = model.swaps.map_or(0, |list| lists[(list - LISTS[0]) as usize]);
                // SAFETY: a `TESObjectARMA` has its race here, a list of others, and one of textures. Later steps of the
                // game put addresses in the place of the numbers from the file.
                unsafe {
                    set(&form, 0x28, race_of(model.race));
                    set(&form, 0x1f0, Vec::leak(others).as_ptr());
                    set(&form, 0x1e0, swaps);
                }
                form
            })
            .collect();
        let pieces = wardrobe.pieces.iter().map(|piece| {
            let form = load(b"ARMO", &piece.fields());
            let entry =
                |&(number, model): &(u16, u32)| (usize::from(number), models[(model - FIRST_MODEL) as usize].address);
            let entries: Vec<_> = piece.models.iter().map(entry).collect();
            // SAFETY: a `TESObjectARMO` has the list of its models here, each with its number.
            unsafe { set(&form, 0x2a8, Vec::leak(entries).as_ptr()) };
            form
        });
        let pieces = pieces.collect();
        Self { races, models, pieces }
    }

    /// The numbers of the models that somebody shows, and whether each is the one for women.
    fn shown(&self, game: &Game, race: usize, is_female: bool, worn: &[usize]) -> Vec<(u32, usize)> {
        /// Where a `BipedAnim` has the first place of the body, and how large each is.
        const PLACES: usize = 0x10;
        const PLACE: usize = 0x58;
        /// The type of a piece of armor, and of a person.
        const ARMOR: u8 = 0x1d;
        const PERSON: u8 = 0x2d;
        /// Where a model has the files for men and women.
        const FILES: usize = 0x50;
        const FILE: usize = 0x40;

        let mut person = Memory::new();
        person.set(0x1a, PERSON);
        person.set(0x70, u32::from(is_female));
        let mut wearer = Memory::new();
        // Nobody may think that it is not used any more.
        wearer.set(USERS, 1000_u32);
        wearer.set(0xe0, person.address());
        WEARER.store(wearer.address(), Ordering::Relaxed);
        let mut body = Memory::new();
        body.set(0, 1000_u32);
        let pointer = body.address();
        for &piece in worn {
            let piece = &self.pieces[piece];
            let instance = [piece.address, 0];
            // SAFETY: the signature of `TESObjectARMO::AddToBiped`. The number of a piece is here.
            unsafe {
                type Add = unsafe extern "win64" fn(*const usize, usize, *const usize, u32, u16);
                let add: Add = game.function(0x1_4033_2ac0);
                let race = self.races[race].address();
                add(instance.as_ptr(), race, &raw const pointer, u32::from(is_female), piece.get(0x2a6));
            }
        }
        let places = (0..32).map(|place| PLACES + place * PLACE);
        let shown = places.filter_map(|place| {
            // SAFETY: the memory is still that of the body, which the game has changed.
            let [parent, model, file] =
                [0, 0x18, 0x20].map(|offset| unsafe { ((pointer + place + offset) as *const usize).read_volatile() });
            // SAFETY: what is worn is a form, which has its type here.
            let is_shown = parent != 0 && unsafe { ((parent + 0x1a) as *const u8).read() } == ARMOR;
            let number = self.models.iter().position(|form| form.address == model)?;
            is_shown.then(|| (FIRST_MODEL + number as u32, (file - model - FILES) / FILE))
        });
        shown.collect()
    }
}

/// Sets a part of a form.
///
/// # Safety
///
/// The form must have a `T` there.
unsafe fn set<T>(form: &GameForm, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((form.address + offset) as *mut T).write_unaligned(value) };
}

#[test]
#[ignore = "needs the game's executable"]
fn clothes_cover_each_other_as_in_the_game() {
    /// The one player, and the number of the function that gives the body of the player.
    const PLAYER: usize = 0x1_45aa_4388;
    const BODY: usize = 0x508 / size_of::<usize>();
    let mut game = game();
    let mut functions = [nothing as *const c_void; BODY + 1];
    functions[BODY] = no_body as *const c_void;
    let player = ptr::from_ref(&functions);
    let mut random = Random::new(4);
    // SAFETY: the signatures are those of the functions that are replaced, and nothing else of the player is used.
    unsafe {
        let before = game.global::<*const c_void>(PLAYER).replace((&raw const player).cast());
        game.with_replaced(0x1_4000_ab60, find_wearer as *const c_void, |game| compare(game, &mut random));
        game.global::<*const c_void>(PLAYER).write(before);
    }
}

fn compare(game: &Game, random: &mut Random) {
    let (mut shown, mut covered) = (0, 0);
    for _ in 0..200 {
        let wardrobe = Wardrobe::new(random);
        let (forms, theirs) = (wardrobe.forms(), Theirs::new(game, &wardrobe));
        for _ in 0..20 {
            let race = random.below(RACES) as usize;
            let is_female = is(random, 2);
            let worn: Vec<_> = (0..1 + random.below(4)).map(|_| random.below(PIECES) as usize).collect();
            let pieces = worn.iter().map(|&piece| forms.armor.get(FormId(FIRST_PIECE + piece as u32)).unwrap());
            let ours = models_on(pieces, forms.races.get(FormId(FIRST_RACE + race as u32)).unwrap(), is_female, &forms);
            let ours: Vec<_> = ours.iter().map(|look| look.model.path.clone().unwrap()).collect();
            let all = theirs.shown(game, race, is_female, &worn);
            covered += usize::from(all.len() < worn.len());
            // The game also keeps those without a file, and then loads nothing.
            let has_file = |&(id, sex): &(u32, usize)| wardrobe.models[(id - FIRST_MODEL) as usize].has[sex];
            let original: Vec<_> = all.into_iter().filter(has_file).map(|(id, sex)| Model::file(id, sex)).collect();
            assert_eq!(ours, original, "{worn:?}");
            shown += ours.len();
        }
    }
    println!("{shown} models shown, less than one for each piece in {covered} cases");
    assert!(shown > 1000 && covered > 1000);
}
