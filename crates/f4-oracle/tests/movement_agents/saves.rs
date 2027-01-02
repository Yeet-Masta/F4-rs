//! What a save has of somebody who moves, byte by byte.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};

use f4_ai::movement::agents::{
    saved::{Input, Output, SavedWithForms, Shared, Spot, Stream, kind},
    sprint::Sprint,
};
use f4_forms::{FormId, Link, navmesh::Place};
use f4_navigation::walk::saved::{Archive, Saved};
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Text, Writer};

use super::original::{
    Address, Choices, MANY_USERS, begin, call, get, memory, object, part, put, replace, set_functions,
};

/// `BGSSaveGameBuffer` and the stream that the game puts around it.
pub struct Saving {
    pub stream: Address,
    buffer: Address,
    room: Address,
}

impl Saving {
    pub fn new(game: &Game) -> Self {
        const ROOM: u32 = 0x4000;
        let (buffer, room, stream) = (memory(0x40), memory(ROOM as usize), memory(0x10));
        put(buffer, 8, room);
        put(buffer, 0x10, [ROOM, 0]);
        call!(game, 0x1_40f3_fe10, (Address, Address) -> Address, stream, buffer);
        Self { stream, buffer, room }
    }

    pub fn written(&self) -> Vec<u8> {
        let length = get::<u32>(self.buffer, 0x14) as usize;
        (0..length).map(|place| get(self.room, place)).collect()
    }
}

thread_local! {
    static VERSION: RefCell<u32> = const { RefCell::new(68) };
    /// The forms that the game has asked for.
    static FORMS: RefCell<HashMap<u32, Address>> = RefCell::default();
}

unsafe extern "win64" fn version(_: Address) -> u32 {
    VERSION.with_borrow(|version| *version)
}

/// `BGSLoadGameBuffer` and the stream that the game puts around it.
pub struct Loading {
    pub stream: Address,
    pub buffer: Address,
}

impl Loading {
    pub fn new(game: &Game, data: &[u8], as_of: u8) -> Self {
        VERSION.replace(as_of.into());
        let (buffer, room, stream) = (memory(0x80), memory(data.len() + 16), memory(0x10));
        data.iter().enumerate().for_each(|(place, &byte)| put(room, place, byte));
        set_functions(buffer, 0, &[(1, version as *const c_void)]);
        put(buffer, 8, room);
        put(buffer, 0x20, data.len() as u32);
        call!(game, 0x1_40f3_fa20, (Address, Address) -> Address, stream, buffer);
        Self { stream, buffer }
    }

    /// How many bytes the game has read.
    pub fn place(&self) -> usize {
        get::<u32>(self.buffer, 0x24) as usize
    }
}

/// What comes out of writing something.
pub fn write(write: impl FnOnce(&mut Output<'_, '_>)) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    write(&mut Output(&mut writer));
    writer.finish()
}

/// Reads something, all of it.
pub fn read<T>(data: &[u8], version: u8, read: impl FnOnce(&mut Input<'_, '_>) -> T) -> T {
    let forms = FormNumbers::default();
    let mut reader = Reader::new(data, &forms, version);
    let mut input = Input::new(&mut reader);
    let value = read(&mut input);
    input.finish().unwrap();
    reader.finish().unwrap();
    value
}

/// Forms with this number or a higher one do not exist any more, for the stand-ins.
const GONE: u32 = 0x3000;
/// Forms below this are worlds.
const FIRST_CELL: u32 = 0x100;

mod answers {
    use super::*;

    /// A world or a cell, if it exists. The same one each time.
    pub unsafe extern "win64" fn form(_: Address, number: u32) -> Address {
        const WORLD: u8 = 0x4a;
        const CELL: u8 = 0x3f;
        if number == 0 || number >= GONE {
            return ptr::null_mut();
        }
        FORMS.with_borrow_mut(|forms| {
            *forms.entry(number).or_insert_with(|| {
                let form = memory(0x20);
                put(form, 0x1a, if number < FIRST_CELL { WORLD } else { CELL });
                form
            })
        })
    }

    /// `BSNavmeshInfo`, which begins with its number.
    pub unsafe extern "win64" fn mesh(_: Address, number: u32) -> Address {
        if number >= GONE {
            return ptr::null_mut();
        }
        let info = memory(0x80);
        put(info, 0, number);
        info
    }

    /// No cell knows its meshes.
    pub unsafe extern "win64" fn no_meshes(_: Address, _: Address) -> Address {
        ptr::null_mut()
    }

    /// The cell around a position, which is in the same space as another one.
    pub unsafe extern "win64" fn cell_around(
        _: Address,
        position: *const [f32; 3],
        hint: *const Address,
        place: *mut Address,
    ) -> bool {
        // SAFETY: the game passes a position and two smart pointers, and cells that `cell` has made.
        unsafe {
            let [world, mut square]: [u32; 2] = get(*hint, 0x10);
            if world != 0 {
                let [x, y, _] = *position;
                let [x, y] = [x, y].map(|side| (side / 4096.0).floor() as i16 as u16);
                square = u32::from(x) << 16 | u32::from(y);
            }
            place.write(new_cell([world, square]));
        }
        true
    }

    /// Writes the only number that a made-up request has.
    pub unsafe extern "win64" fn write_request(request: Address, stream: Address) {
        let write: unsafe extern "win64" fn(Address, u32) = get(get(stream, 0), 4 * 8);
        // SAFETY: the function of a stream that writes a whole number.
        unsafe { write(stream, get(request, 0x10)) };
    }

    /// What animations did counts its users with functions of its own.
    pub unsafe extern "win64" fn count_users(_: Address) -> u32 {
        1
    }

    pub unsafe extern "win64" fn request_kind(_: Address) -> u32 {
        kind(REQUEST)
    }
}

/// The name of a made-up kind of request.
const REQUEST: &str = "MadeUp";

/// `PathingCell`: a world and the place in it, or 0 and a cell inside.
pub type Cell = [u32; 2];

pub fn cell_of(place: Place) -> Cell {
    match place {
        Place::World { world, x, y } => [world.id.0, (x as u32) << 16 | u32::from(y as u16)],
        Place::Cell(cell) => [0, cell.map_or(0, |cell| cell.id.0)],
    }
}

/// Makes a `PathingCell`, as its constructor does.
pub fn new_cell(cell: Cell) -> Address {
    const FUNCTIONS: usize = 0x1_42cf_f848;
    let address = memory(0x20);
    put(address, 0, FUNCTIONS);
    put(address, 8, MANY_USERS);
    put(address, 0x10, cell);
    address
}

pub fn any_place(choices: &mut Choices) -> Place {
    if choices.one_in(3) {
        return Place::Cell(Some(Link::new(FormId(choices.0.below(3) + 0x800))));
    }
    let [x, y] = [0; 2].map(|_| choices.0.below(40) as i16 - 20);
    Place::World { world: Link::new(FormId(choices.0.below(2) + 0x3c)), x, y }
}

/// Prepares what the game asks while it reads and writes places and the numbers of forms.
pub fn prepare(game: &mut Game) {
    /// Where the game has the address of what writes a file. It asks it whether something went wrong.
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    /// Where the game has the address of what loads and saves, and the place of the list of numbers in there.
    const SAVE: usize = 0x1_45a7_3360;
    const NUMBERS: usize = 0x2b8;
    const CELLS: usize = 0x1_45a0_60e0;
    const MESH_MAP: usize = 0x1_45a0_5f90;
    const MESHES: usize = 0x1_458c_eb18;
    FORMS.take();
    replace! { game, 0x1_4076_c940 => answers::form, }
    // `Pathing::IsCloseTo`, the game's own.
    const IS_CLOSE: usize = 0x1_4076_b920;
    let cells = object(&[(1, answers::cell_around as *const c_void), (2, ptr::with_exposed_provenance(IS_CLOSE))]);
    let save = memory(0x600);
    call!(game, 0x1_40cd_af60, (Address) -> Address, part(save, NUMBERS));
    // SAFETY: the game has pointers there.
    unsafe {
        *game.global::<Address>(SAVE) = save;
        *game.global::<Address>(SAVE_FILE) = memory(0x800);
        *game.global::<Address>(CELLS) = cells;
        *game.global::<Address>(MESH_MAP) = object(&[(2, answers::mesh as *const c_void)]);
        *game.global::<Address>(MESHES) = object(&[(1, answers::no_meshes as *const c_void)]);
        // What registers the kind of cell when the game starts.
        game.function::<unsafe extern "win64" fn()>(0x1_42a6_54c0)();
    }
}

/// Writes a place into a `BSPathingLocation` of the game.
pub fn put_spot(object: Address, offset: usize, spot: &Spot) {
    put(object, offset, spot.position.to_array());
    let mesh = spot.mesh.map_or(ptr::null_mut(), |mesh| {
        let info = memory(0x80);
        put(info, 0, mesh.id.0);
        info
    });
    put(object, offset + 0x10, mesh);
    put(object, offset + 0x18, 0_usize);
    put(object, offset + 0x20, spot.place.map_or(ptr::null_mut(), |place| new_cell(cell_of(place))));
    put(object, offset + 0x28, spot.triangle.unwrap_or(u16::MAX));
    put(object, offset + 0x2a, [spot.unknown_flags, spot.unknown_notes]);
}

/// Any place, which can be nowhere.
pub fn any_spot(choices: &mut Choices) -> Spot {
    let mesh = (!choices.one_in(3)).then(|| Link::new(FormId(choices.0.below(0x2000) + 1)));
    Spot {
        position: choices.vector(9000.0),
        place: (!choices.one_in(6)).then(|| any_place(choices)),
        mesh,
        triangle: mesh.and_then(|_| (!choices.one_in(3)).then(|| choices.0.below(900) as u16)),
        unknown_flags: choices.0.below(4) as u8,
        unknown_notes: choices.0.below(256) as u8,
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn places_are_saved_in_the_same_way() {
    let mut game = game();
    let mut worlds_gone = 0;
    for seed in 0..5_000 {
        begin();
        prepare(&mut game);
        let choices = &mut Choices::new(seed);
        let mut spot = any_spot(choices);
        let original = memory(0x30);
        call!(game, 0x1_4248_8da0, (Address) -> Address, original);
        if choices.one_in(20) {
            spot = Spot::default();
        } else {
            put_spot(original, 0, &spot);
        }
        let saving = Saving::new(&game);
        call!(game, 0x1_4248_b260, (Address, Address), original, saving.stream);
        let bytes = write(|output| spot.visit(output));
        assert_eq!(bytes, saving.written(), "{seed}: {spot:?}");

        // Another one takes its place, with a mesh, a cell or a world that can be gone.
        let mut other = any_spot(choices);
        let (world, cell) = (choices.one_of(&[0x3c, 0x3d, GONE]), choices.one_of(&[0x800, 0x2fff, GONE]));
        other.mesh = other.mesh.map(|_| Link::new(FormId(cell)));
        other.place = other.place.map(|place| match place {
            Place::World { x, y, .. } => Place::World { world: Link::new(FormId(world)), x, y },
            Place::Cell(_) => Place::Cell(Some(Link::new(FormId(cell)))),
        });
        let bytes = write(|output| other.visit(output));
        let loading = Loading::new(&game, &bytes, 68);
        call!(game, 0x1_4248_b130, (Address, Address), original, loading.stream);
        assert_eq!(loading.place(), bytes.len());
        spot = read(&bytes, 68, |input| {
            spot.visit(input);
            spot
        });
        assert_eq!(spot, other);
        // Here, whoever looks up a mesh, a cell or a world finds out that it is gone. The game does it at once.
        let exists = |number: FormId| number.0 < GONE;
        spot.place = spot.place.filter(|place| match place {
            Place::World { world, .. } => exists(world.id),
            Place::Cell(cell) => cell.is_some_and(|cell| exists(cell.id)),
        });
        spot.mesh = spot.mesh.filter(|mesh| exists(mesh.id));
        spot.triangle = spot.mesh.and(spot.triangle);
        let saving = Saving::new(&game);
        call!(game, 0x1_4248_b260, (Address, Address), original, saving.stream);
        let mut theirs = Spot::default();
        read(&saving.written(), 68, |input| theirs.visit(input));
        if let Some(Place::World { world, .. }) = other.place
            && !exists(world.id)
        {
            // The game takes the square in a world that is gone for the number of a cell inside. Here it is nowhere.
            let [_, square] = cell_of(other.place.unwrap());
            let cell: Address = get(original, 0x20);
            let theirs = (!cell.is_null()).then(|| get::<Cell>(cell, 0x10));
            assert_eq!(theirs, (square != 0).then_some([0, square]));
            assert_eq!(spot.place, None);
            worlds_gone += 1;
        } else {
            assert_eq!(theirs.place, spot.place, "{seed}");
        }
        assert_eq!(
            (theirs.position, theirs.mesh, theirs.triangle),
            (spot.position, spot.mesh, spot.triangle),
            "{seed}"
        );
    }
    assert!(worlds_gone > 100, "{worlds_gone}");
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_of_all_sizes_are_saved_in_the_same_way() {
    let mut game = game();
    for seed in 0..1_000 {
        begin();
        prepare(&mut game);
        let choices = &mut Choices::new(seed);
        let saving = Saving::new(&game);
        let stream = saving.stream;
        let wide = u64::from(choices.0.below(u32::MAX)) << 32 | u64::from(choices.0.below(u32::MAX));
        let (whole, short, byte) = (wide as u32, (wide >> 32) as u16, (wide >> 48) as u8);
        let (number, flag) = (choices.between(-9.0, 9.0), choices.one_in(2));
        let text = &b"IdleStand\0"[choices.0.below(10) as usize..];
        let form = FormId(choices.one_of(&[0, 0x14, 0x3f_ffff]));
        // `BSFixedString` is a pointer to text behind a head.
        let entry = memory(0x40);
        text.iter().enumerate().for_each(|(place, &letter)| put(entry, 0x18 + place, letter));
        put(entry, 0x10, text.len() as u32 - 1);
        call!(game, 0x1_40f3_fed0, (Address, bool) -> bool, stream, flag);
        call!(game, 0x1_40f3_ff20, (Address, u8) -> bool, stream, byte);
        call!(game, 0x1_40f3_ff70, (Address, u8) -> bool, stream, byte);
        call!(game, 0x1_40f3_ffc0, (Address, u16) -> bool, stream, short);
        call!(game, 0x1_40f4_0020, (Address, u16) -> bool, stream, short);
        call!(game, 0x1_40f4_0080, (Address, u32) -> bool, stream, whole);
        call!(game, 0x1_40f4_00d0, (Address, u32) -> bool, stream, whole);
        call!(game, 0x1_40f4_0120, (Address, u64) -> bool, stream, wide);
        call!(game, 0x1_40f4_0180, (Address, u64) -> bool, stream, wide);
        call!(game, 0x1_40f4_01e0, (Address, f32) -> bool, stream, number);
        call!(game, 0x1_40f4_0240, (Address, u32) -> bool, stream, form.0);
        call!(game, 0x1_40f4_0260, (Address, *const Address) -> bool, stream, &entry);

        let visit = |stream: &mut dyn FnMut(Step<'_>)| {
            let (mut flag, mut byte, mut short, mut whole) = (flag, byte, short, whole);
            let (mut wide, mut number, mut form) = (wide, number, form);
            let mut text = Text(text[..text.len() - 1].into());
            stream(Step::Flag(&mut flag));
            (0..2).for_each(|_| stream(Step::Byte(&mut byte)));
            (0..2).for_each(|_| stream(Step::Short(&mut short)));
            (0..2).for_each(|_| stream(Step::Whole(&mut whole)));
            (0..2).for_each(|_| stream(Step::Wide(&mut wide)));
            stream(Step::Number(&mut number));
            stream(Step::Form(&mut form));
            stream(Step::Text(&mut text));
        };
        let bytes = write(|output| visit(&mut |mut step| step.take(output)));
        assert_eq!(bytes, saving.written(), "{seed}");

        // Both read the same out of it.
        let loading = Loading::new(&game, &bytes, 68);
        let stream = loading.stream;
        let place = memory(8);
        macro_rules! load {
            ($address:literal, $type:ty) => {{
                call!(game, $address, (Address, Address) -> bool, stream, place);
                get::<$type>(place, 0)
            }};
        }
        let theirs = (
            load!(0x1_40f3_fb10, bool),
            [load!(0x1_40f3_fb40, u8), load!(0x1_40f3_fb70, u8)],
            [load!(0x1_40f3_fba0, u16), load!(0x1_40f3_fbd0, u16)],
            [load!(0x1_40f3_fc00, u32), load!(0x1_40f3_fc30, u32)],
            [load!(0x1_40f3_fc60, u64), load!(0x1_40f3_fc90, u64)],
            load!(0x1_40f3_fcc0, u32),
        );
        assert_eq!(theirs, (flag, [byte; 2], [short; 2], [whole; 2], [wide; 2], number.to_bits()));
        assert_eq!(load!(0x1_40f3_fcf0, u32), form.0);
        read(&bytes, 68, |input| {
            visit(&mut |mut step| {
                let before = step.bits();
                step.clear();
                step.take(input);
                assert_eq!(step.bits(), before);
            });
        });
    }
}

/// A value of any kind that a stream has.
enum Step<'a> {
    Flag(&'a mut bool),
    Byte(&'a mut u8),
    Short(&'a mut u16),
    Whole(&'a mut u32),
    Wide(&'a mut u64),
    Number(&'a mut f32),
    Form(&'a mut FormId),
    Text(&'a mut Text),
}

impl Step<'_> {
    fn bits(&self) -> Vec<u8> {
        match self {
            Self::Flag(value) => vec![u8::from(**value)],
            Self::Byte(value) => vec![**value],
            Self::Short(value) => value.to_le_bytes().to_vec(),
            Self::Whole(value) => value.to_le_bytes().to_vec(),
            Self::Wide(value) => value.to_le_bytes().to_vec(),
            Self::Number(value) => value.to_le_bytes().to_vec(),
            Self::Form(value) => value.0.to_le_bytes().to_vec(),
            Self::Text(value) => value.0.to_vec(),
        }
    }

    fn clear(&mut self) {
        match self {
            Self::Flag(value) => **value = !**value,
            Self::Byte(value) => **value = !**value,
            Self::Short(value) => **value = !**value,
            Self::Whole(value) => **value = !**value,
            Self::Wide(value) => **value = !**value,
            Self::Number(value) => **value = f32::NAN,
            Self::Form(value) => value.0 = !value.0,
            Self::Text(value) => **value = Text::default(),
        }
    }

    /// Shows it to a stream.
    fn take(&mut self, stream: &mut impl Stream) {
        match self {
            Self::Flag(value) => stream.flag(value),
            Self::Byte(value) => stream.byte(value),
            Self::Short(value) => stream.short(value),
            Self::Whole(value) => stream.whole(value),
            Self::Wide(value) => stream.wide(value),
            Self::Number(value) => stream.number(value),
            Self::Form(value) => assert_eq!(stream.form(value), value.0 != 0),
            Self::Text(value) => stream.text(value),
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn sprinting_is_saved_in_the_same_way() {
    let game = game();
    for seed in 0..1_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let mut sprint =
            Sprint { is_wanted: choices.one_in(2), is_crippled: choices.one_in(2), is_off: choices.one_in(2) };
        let agent = memory(0x40);
        call!(game, 0x1_40f3_9610, (Address) -> Address, agent);
        put(agent, 0x38, u32::from(sprint.is_off));
        put(agent, 0x3c, [sprint.is_wanted, sprint.is_crippled]);
        let saving = Saving::new(&game);
        call!(game, 0x1_40f3_9e00, (Address, Address), agent, saving.stream);
        assert_eq!(write(|output| sprint.visit(output)), saving.written());

        let version = choices.one_of(&[1, 35, 36, 68]);
        let mut bytes = vec![choices.0.below(2) as u8, 0, 0, 0];
        let flags = if version < 36 { 3 } else { 2 };
        bytes.extend((0..flags).map(|_| choices.0.below(2) as u8));
        let loading = Loading::new(&game, &bytes, version);
        call!(game, 0x1_40f3_9e50, (Address, Address), agent, loading.stream);
        read(&bytes, version, |input| sprint.visit(input));
        assert_eq!(loading.place(), bytes.len());
        assert_eq!(
            (u32::from(sprint.is_off), [sprint.is_wanted, sprint.is_crippled]),
            (get(agent, 0x38), get(agent, 0x3c))
        );
    }
}

/// How numbers stand for things: each new one is called by how many came before it.
fn renumber(words: &mut [u32], is_number: impl Fn(usize) -> bool) {
    let mut known = Vec::new();
    for place in (0..words.len()).filter(|&place| is_number(place)) {
        if words[place] != 0 {
            let at = known.iter().position(|&known| known == words[place]).unwrap_or_else(|| {
                known.push(words[place]);
                known.len() - 1
            });
            words[place] = at as u32 + 1;
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn what_is_shared_is_saved_in_the_same_way() {
    /// Where a thread has the address of the lists for the save that is written.
    const LISTS: usize = 0x8d8;
    const COUNT: u32 = 4;
    let game = game();
    for seed in 0..1_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let lists = memory(0x80);
        call!(game, 0x1_40de_2910, (Address) -> Address, lists);
        // SAFETY: the constructor has put the lists there.
        assert_eq!(unsafe { *game.thread_local::<Address>(LISTS) }, lists);
        let requests = [(); COUNT as usize].map(|()| {
            object(&[(1, answers::request_kind as *const c_void), (3, answers::write_request as *const c_void)])
        });
        (0..COUNT).for_each(|number| put(requests[number as usize], 0x10, number + 100));
        let order: Vec<_> = (0..12).map(|_| choices.0.below(COUNT + 1)).collect();
        let counts_itself: Vec<_> = (0..8).map(|index| (index, answers::count_users as *const c_void)).collect();
        let played = [(); COUNT as usize].map(|()| object(&counts_itself));
        let chosen = |number: u32| requests.get(number as usize).copied().unwrap_or(ptr::null_mut());

        let saving = Saving::new(&game);
        let (mut shared, mut animations) = (Shared::default(), Shared::default());
        let mut is_number = Vec::new();
        for &number in &order {
            call!(game, 0x1_40f4_0290, (Address, *const Address) -> bool, saving.stream, &chosen(number));
            // Where numbers of things are: each new thing has its kind and what it says behind that.
            let is_new = number < COUNT && !is_number.iter().any(|&(other, _)| other == number);
            is_number.extend([(number, true)]);
            if is_new {
                is_number.extend([(u32::MAX, false); 2]);
            }
        }
        // Of animations, there is only the number.
        for &number in &order {
            let played = played.get(number as usize).copied().unwrap_or(ptr::null_mut());
            call!(game, 0x1_40f4_0300, (Address, *const Address) -> bool, saving.stream, &played);
        }
        let bytes = write(|output| {
            for &number in &order {
                let thing = (number < COUNT).then_some(number);
                shared.write(thing.as_ref(), kind(REQUEST), output, |number, output| output.whole(&mut (number + 100)));
            }
            for &number in &order {
                animations.write_number((number < COUNT).then_some(number).as_ref(), output);
            }
        });
        let words = |bytes: &[u8]| bytes.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word)).collect::<Vec<_>>();
        let (mut ours, mut theirs) = (words(&bytes), words(&saving.written()));
        let first = is_number.len();
        let counts = |place: usize| is_number.get(place).is_some_and(|&(_, counts)| counts);
        // Both take any number for a thing, as long as it is always the same.
        renumber(&mut theirs[..first], counts);
        renumber(&mut theirs[first..], |_| true);
        renumber(&mut ours[..first], counts);
        renumber(&mut ours[first..], |_| true);
        assert_eq!(ours, theirs, "{seed}: {order:?}");

        // What the game has written is read again as the same things.
        let written = saving.written();
        let (mut shared, mut animations) = (Shared::default(), Shared::default());
        read(&written, 68, |input| {
            for &number in &order {
                let thing = shared.read(input, |found, input| {
                    let mut number = 0;
                    input.whole(&mut number);
                    (found == kind(REQUEST)).then(|| number - 100)
                });
                assert_eq!(thing, (number < COUNT).then_some(number));
            }
            for &number in &order {
                let found = animations.read_number(input, |_| Some(number));
                assert_eq!(found, (number < COUNT).then_some(number));
            }
        });
        // The game's destructor of the lists would free what is not its own.
        // SAFETY: a pointer of the game.
        unsafe { *game.thread_local::<Address>(LISTS) = ptr::null_mut() };
        assert!(part(lists, 0) == lists);
    }
}
