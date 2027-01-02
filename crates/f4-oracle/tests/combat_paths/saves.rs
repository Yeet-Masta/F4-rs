//! Paths in saves: what both sides write, and what they make of it.
//!
//! Orders, ways and goals in the air have formats of their own, which are not looked at here. Their places in the save have
//! a number that says which one it was, and a sum over what is in it.

use std::{ffi::c_void, hash::Hasher, sync::Arc};

use f4_ai::{
    combat::{
        controller::{Class, KeptKey, Loaded, PathKey, Saved, Thing, Things},
        path::{AskKind, CombatPath, GuideKey, Kind, Order, SavedPaths, Ticket},
    },
    packages::places::Space,
};
use f4_formats::Result;
use f4_forms::FormId;
use f4_navigation::{Destination, Path};
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{Key, KeyData};

use crate::{
    buffers::{Loading, Manager, NEWEST, Saving, numbers},
    ours::{self, Ours},
    script::{FIGHTER, THINGS, bits, points},
    stage::{Object, replaced},
    theirs::{self, get, set},
};

/// Stands in our saves where the game writes what a search looks for.
const SEARCH: [u8; 16] = *b"what it looks at";
const FIRST: u32 = 0x101;
/// The class of requests to come along.
const COME_ALONG: &str = "CombatMovementRequestFollowActor";

/// A sum over something, as both sides show it.
fn sum(shown: &impl std::fmt::Debug) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    hasher.write(format!("{shown:?}").as_bytes());
    hasher.finish()
}

mod stand_ins {
    use super::*;

    unsafe fn buffer_of<T>(stream: usize) -> &'static mut T {
        // SAFETY: the game's streams have their buffer in the second word, and it lasts as long as they.
        unsafe { &mut *std::ptr::with_exposed_provenance_mut(get(stream + 8)) }
    }

    fn write(buffer: &mut Saving, object: usize, sum: impl FnOnce() -> u64) {
        if object == 0 {
            return buffer.push(&0_u32.to_le_bytes());
        }
        let number = theirs::with(|world| {
            world.saved.push(object);
            world.saved.len() as u32
        });
        buffer.push(&number.to_le_bytes());
        buffer.push(&sum().to_le_bytes());
    }

    fn read(buffer: &mut Loading<'_>) -> usize {
        match u32::from_le_bytes(buffer.take()) {
            0 => 0,
            number => {
                let _: [u8; 8] = buffer.take();
                theirs::with(|world| world.saved[number as usize - 1])
            }
        }
    }

    pub unsafe extern "win64" fn write_request(stream: usize, request: *const usize) {
        // SAFETY: the game gives a smart pointer.
        unsafe {
            let request = *request;
            write(buffer_of(stream), request, || sum(&theirs::route(request)));
        }
    }
    pub unsafe extern "win64" fn read_request(stream: usize, request: *mut usize) -> bool {
        // SAFETY: as above, and this one is empty. Requests count their users at 8.
        unsafe {
            let found = read(buffer_of(stream));
            if found != 0 {
                set(found + 8, get::<u32>(found + 8) + 1);
            }
            *request = found;
        }
        true
    }
    pub unsafe extern "win64" fn write_way(stream: usize, way: *const usize) {
        // SAFETY: as above.
        unsafe {
            let way = *way;
            write(buffer_of(stream), way, || sum(&theirs::way_points(way)));
        }
    }
    pub unsafe extern "win64" fn read_way(stream: usize, way: *mut usize) -> bool {
        // SAFETY: as above. Ways count their users at the start.
        unsafe {
            let found = read(buffer_of(stream));
            if found != 0 {
                set(found, get::<u32>(found) + 1);
            }
            *way = found;
        }
        true
    }
    pub unsafe extern "win64" fn write_goal(goal: usize, stream: usize) {
        // SAFETY: a goal begins with its place.
        unsafe { buffer_of::<Saving>(stream).push(&get::<[u8; 12]>(goal)) };
    }
    pub unsafe extern "win64" fn read_goal(goal: usize, stream: usize) {
        // SAFETY: as above, with the cell after the place.
        unsafe {
            set::<[u8; 12]>(goal, buffer_of::<Loading<'_>>(stream).take());
            set(goal + 0x20, theirs::with(|world| world.cells[0]));
        }
    }
    pub extern "win64" fn read_come_along(buffer: &mut Loading<'_>) -> usize {
        if u64::from_le_bytes(buffer.take()) == 0 {
            return 0;
        }
        assert_eq!(Class(u32::from_le_bytes(buffer.take())), Class::named(COME_ALONG));
        theirs::with(|world| world.saved_request)
    }
    pub extern "win64" fn save_form(buffer: &mut Saving, form: usize, _: bool) {
        // SAFETY: forms have their number there.
        buffer.push_form(FormId(if form == 0 { 0 } else { unsafe { get(form + 0x14) } }));
    }
    pub extern "win64" fn load_form(buffer: &mut Loading<'_>, place: &mut u32) -> bool {
        *place = buffer.take_form().0;
        true
    }
    pub extern "win64" fn form_by_number(number: u32) -> usize {
        theirs::with(|world| match number {
            0 => 0,
            1 | 2 => world.spaces[number as usize - 1],
            _ => world.actors[(number - FIRST) as usize],
        })
    }
    // Cover is none of our business. Who takes it has a stage of their own for it, which is the state of the path as long as
    // there is none. The game looks at that to tell whether the way is known.

    const STAGE: usize = 0x40;
    const STATE: usize = 0x14;

    pub unsafe extern "win64" fn save_covered(path: usize, buffer: &mut Saving) {
        // SAFETY: the function for all paths.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, &mut Saving)>(0x1_411d_ad90)(path, buffer);
            set(path + STAGE, get::<u32>(path + STATE));
        }
    }
    pub unsafe extern "win64" fn load_covered(path: usize, buffer: &mut Loading<'_>) {
        // SAFETY: as above.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, &mut Loading<'_>)>(0x1_411d_ae90)(
                path, buffer,
            );
            set(path + STAGE, get::<u32>(path + STATE));
        }
    }

    /// Casts a form to one of its classes. Nothing here has more than one that comes into question.
    pub extern "win64" fn cast(object: usize, _: usize, _from: usize, _to: usize, _is_reference: bool) -> usize {
        object
    }
}

/// What is only replaced while something is saved or loaded.
fn functions() -> [(usize, *const c_void); 15] {
    use stand_ins::*;
    const SAVE_GUIDE: usize = 0x1_411d_e7e0;
    const LOAD_GUIDE: usize = 0x1_411d_e820;
    let original = std::ptr::with_exposed_provenance;
    [
        (0x1_40f4_0290, write_request as _),
        (0x1_40f3_fd60, read_request as _),
        (0x1_40f4_02c0, write_way as _),
        (0x1_40f3_fd90, read_way as _),
        (0x1_4250_3970, write_goal as _),
        (0x1_4250_3a00, read_goal as _),
        (0x1_4108_b720, read_come_along as _),
        (0x1_40d0_9aa0, save_form as _),
        (0x1_40d0_6bc0, load_form as _),
        (0x1_4015_2c90, form_by_number as _),
        (0x1_4293_6c62, cast as _),
        // Of who walks behind somebody only what all guides have.
        (0x1_411f_a9c0, original(SAVE_GUIDE)),
        (0x1_411f_aaa0, original(LOAD_GUIDE)),
        (0x1_408a_bc70, save_covered as _),
        (0x1_408a_bd00, load_covered as _),
    ]
}

/// The places of virtual functions.
const SAVE: usize = 0x18;
const LOAD: usize = 0x20;

/// Lets the game begin with another save.
fn begin(game: &Game) -> (Manager, Object) {
    const SHARED: usize = 0x1_45a7_3640;
    let own = Manager::new(game);
    let mut shared = Object::new(0x40);
    shared.set(8 + 0x18, 0x1_4378_9d2c_usize);
    // SAFETY: a pointer in the image.
    unsafe { *game.global::<usize>(SHARED) = shared.address() };
    (own, shared)
}

/// Saves a path on both sides, compares that, and gives new ones in their place that were loaded from it.
pub unsafe fn save_and_load(
    game: &mut Game,
    (path, key, kind): (usize, PathKey, Kind),
    ours: &mut Ours,
    when: &str,
) -> (usize, PathKey) {
    let class = ours.paths.get(key).unwrap().class();
    let request_place = path + if kind.walk.is_covered { 0x98 } else { 0x60 };
    // SAFETY: the caller has a path. It has the request at that place if it is for two.
    let request: usize = if kind.walk.is_shared { unsafe { get(request_place) } } else { 0 };
    theirs::with(|world| (world.saved, world.saved_request) = (Vec::new(), request));
    let _managers = begin(game);
    let mut buffer = Saving::new();
    // SAFETY: a virtual function, which takes the buffer, and stand-ins with the signatures of the original.
    unsafe {
        replaced(game, &functions(), || {
            theirs::virtual_function::<unsafe extern "win64" fn(usize, &mut Saving)>(path, SAVE)(path, &mut buffer);
        });
    }
    // SAFETY: the caller has a path.
    let theirs_saved = count_things(buffer.written().to_vec(), &unsafe { things_in(path, kind) });

    ours.saved = Default::default();
    ours.come_along = ours.paths.get(key).unwrap().sharing().and_then(|sharing| sharing.request());
    let ours_saved = numbers(|numbers| {
        let mut writer = Writer::new(numbers);
        ours.paths.get(key).unwrap().save(ours, &mut Saved::default(), ours.clock, &mut writer);
        writer.finish()
    });
    let place = ours_saved.windows(SEARCH.len()).position(|bytes| bytes == SEARCH);
    match place {
        None => assert_eq!(ours_saved, theirs_saved, "ours and theirs, {when}"),
        Some(place) => {
            let (before, after) = (&ours_saved[..place], &ours_saved[place + SEARCH.len()..]);
            assert_eq!(before, &theirs_saved[..place], "ours and theirs before the search, {when}");
            assert!(theirs_saved.len() >= before.len() + after.len(), "{when}");
            let rest = theirs_saved.len() - after.len();
            assert_eq!(after, &theirs_saved[rest..], "ours and theirs after the search, {when}");
            ours.search_size = rest - place;
        }
    }

    // Both load what the game wrote.
    let _managers = begin(game);
    // SAFETY: as above.
    let loaded = unsafe {
        replaced(game, &functions(), || {
            let loaded = theirs::create(class).unwrap();
            let mut buffer = Loading::new(&theirs_saved, NEWEST);
            let load = theirs::virtual_function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(loaded, LOAD);
            load(loaded, &mut buffer);
            assert_eq!(buffer.position as usize, theirs_saved.len(), "the game leaves something, {when}");
            // The list of what was loaded has them too, until the game clears it.
            for thing in things_in(loaded, kind).into_iter().filter(|thing| *thing != request) {
                set(thing + 8, get::<u32>(thing + 8) - 1);
            }
            if request != 0 {
                // The old path does not have it any more.
                set(request + 8, get::<u32>(request + 8) - 1);
            }
            loaded
        })
    };
    let forms = numbers(|numbers| numbers.clone());
    let mut reader = Reader::new(&theirs_saved, &forms, NEWEST);
    let clock = ours.clock;
    let Some(Thing::Path(new)) = ours.create(class) else { panic!("there is such a class") };
    ours.load(Thing::Path(new), &mut Loaded::default(), clock, &mut reader).unwrap();
    reader.finish().unwrap();
    let all = std::mem::take(&mut ours.loaded);
    for path in all {
        ours.act(path, |path, scene, _| path.resume_search(scene));
    }
    (loaded, new)
}

/// The addresses of the things that are saved with a path.
unsafe fn things_in(path: usize, kind: Kind) -> Vec<usize> {
    let sharing = path + if kind.walk.is_covered { 0x78 } else { 0x40 };
    // SAFETY: the caller has a path of this kind. Guides are at 0x30.
    unsafe {
        let parts = if kind.walk.is_shared { get::<[usize; 4]>(sharing + 8).to_vec() } else { Vec::new() };
        let paths = [path].into_iter().chain(parts.iter().take(3).copied().filter(|part| *part != 0));
        let guides: Vec<usize> = paths.map(|path| get(path + 0x30)).collect();
        parts.into_iter().chain(guides).filter(|thing| *thing != 0).collect()
    }
}

/// The game names things in saves by their addresses, and we count them.
fn count_things(mut saved: Vec<u8>, things: &[usize]) -> Vec<u8> {
    let mut known = Vec::new();
    for place in 0..saved.len().saturating_sub(7) {
        let number = u64::from_le_bytes(saved[place..place + 8].try_into().unwrap());
        let thing = number as usize & !1;
        if !things.contains(&thing) {
            continue;
        }
        let count = known.iter().position(|it| *it == thing).unwrap_or_else(|| {
            known.push(thing);
            known.len() - 1
        });
        saved[place..place + 8].copy_from_slice(&(((count as u64 + 1) * 2) | (number & 1)).to_le_bytes());
    }
    saved
}

fn guide_as_thing(guide: GuideKey) -> Thing {
    Thing::Kept(KeptKey::from(guide.data()))
}

impl Things for Ours {
    fn id(&self, reference: ReferenceKey) -> FormId {
        match ours::index(reference.data()) {
            Some(number) if self.script.things[number].is_there => FormId(FIRST + number as u32),
            _ => FormId(0),
        }
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        id.0.checked_sub(FIRST).filter(|number| *number < THINGS as u32).map(|number| ours::thing(number as usize))
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        self.reference(id).map(|reference| reference.data().into())
    }
    fn space(&self, id: FormId) -> Option<Space> {
        id.0.checked_sub(1).map(|number| ours::space(number as usize))
    }
    fn class(&self, thing: Thing) -> Class {
        match thing {
            Thing::Path(path) => self.paths.get(path).unwrap().class(),
            Thing::Request(_) => Class::named(COME_ALONG),
            Thing::Kept(guide) => self.guide_class_of(guide.data().into()),
            other => unreachable!("{other:?}"),
        }
    }
    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        match thing {
            Thing::Path(path) => self.paths.get(path).unwrap().save(self, saved, clock, writer),
            // The only one that there is here, so there is no next one.
            Thing::Kept(_) => saved.save(None, self, clock, writer),
            other => unreachable!("{other:?}"),
        }
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        if class == Class::named(COME_ALONG) {
            return self.come_along.map(Thing::Request);
        }
        if let Some(path) = CombatPath::of_class(class, ours::actor(FIGHTER)) {
            return Some(Thing::Path(self.add(path)));
        }
        let guide = self.guides.insert(None);
        (class == self.guide_class_of(guide)).then(|| guide_as_thing(guide))
    }
    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        match thing {
            Thing::Path(key) => {
                let mut path = self.paths.get(key).unwrap().clone();
                path.load(self, loaded, clock, reader)?;
                *self.paths.get_mut(key).unwrap() = path;
                self.loaded.push(key);
            }
            Thing::Kept(_) => assert_eq!(loaded.load(self, clock, reader)?, None),
            other => unreachable!("{other:?}"),
        }
        Ok(())
    }
}

/// What ours has saved in this save.
#[derive(Default)]
pub struct Kept {
    orders: Vec<(usize, Order, Option<Ticket>)>,
    ways: Vec<(usize, Arc<Path>)>,
}

impl Kept {
    /// The number of the next one. Orders and ways count together.
    fn next(&self) -> usize {
        self.orders.len() + self.ways.len() + 1
    }
}

fn write_number(number: usize, sum: u64, writer: &mut Writer<'_>) {
    writer.bytes((number as u32).to_le_bytes());
    writer.bytes(sum.to_le_bytes());
}

fn read_number(reader: &mut Reader<'_>) -> Result<Option<usize>> {
    let number: u32 = reader.read()?;
    if number == 0 {
        return Ok(None);
    }
    let _: u64 = reader.read()?;
    Ok(Some(number as usize))
}

impl SavedPaths for Ours {
    fn save_order(&self, order: Option<&Order>, ticket: Option<Ticket>, writer: &mut Writer<'_>) {
        let Some(order) = order else { return writer.bytes(0_u32.to_le_bytes()) };
        let mut kept = self.saved.borrow_mut();
        let number = kept.next();
        write_number(number, sum(&ours::route(order)), writer);
        kept.orders.push((number, order.clone(), ticket));
    }
    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<(Order, Option<Ticket>)>> {
        let number = read_number(reader)?;
        let kept = self.saved.borrow();
        Ok(number.map(|number| {
            let (_, order, ticket) = kept.orders.iter().find(|it| it.0 == number).unwrap();
            (order.clone(), *ticket)
        }))
    }
    fn save_way(&self, way: Option<&Path>, writer: &mut Writer<'_>) {
        let Some(way) = way else { return writer.bytes(0_u32.to_le_bytes()) };
        let mut kept = self.saved.borrow_mut();
        let number = kept.next();
        write_number(number, sum(&points(way)), writer);
        kept.ways.push((number, Arc::new(way.clone())));
    }
    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<Arc<Path>>> {
        let number = read_number(reader)?;
        let kept = self.saved.borrow();
        Ok(number.map(|number| kept.ways.iter().find(|it| it.0 == number).unwrap().1.clone()))
    }
    fn save_goal(&self, goal: &Destination, writer: &mut Writer<'_>) {
        for number in bits(goal.position) {
            writer.bytes(number.to_le_bytes());
        }
    }
    fn load_goal(&mut self, reader: &mut Reader<'_>) -> Result<Destination> {
        Ok(Destination::new(Vec3::from_array(reader.read()?), ours::cell(0)))
    }
    fn save_search(&self, _: &CombatPath, _: Clock, writer: &mut Writer<'_>) {
        writer.bytes(SEARCH);
    }
    fn load_search(&mut self, _: AskKind, _: Clock, reader: &mut Reader<'_>) -> Result<()> {
        for _ in 0..self.search_size {
            let _: u8 = reader.read()?;
        }
        Ok(())
    }
    fn save_guides(&self, guides: &[GuideKey], saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        assert!(guides.len() < 2, "only who walks behind somebody guides here");
        saved.save(guides.first().copied().map(guide_as_thing), self, clock, writer);
    }
    fn load_guides(&mut self, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<Vec<GuideKey>> {
        let guide = loaded.load(self, clock, reader)?;
        Ok(guide
            .into_iter()
            .map(|guide| match guide {
                Thing::Kept(key) => GuideKey::from(KeyData::from_ffi(key.data().as_ffi())),
                other => unreachable!("{other:?}"),
            })
            .collect())
    }
    fn save_cover(&self, _: &CombatPath, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn load_cover(&mut self, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}
