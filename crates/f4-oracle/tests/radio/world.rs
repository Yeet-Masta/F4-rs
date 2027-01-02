//! One world with radios, here and in the game.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

use f4_core::random::Random;
use f4_forms::{FormId, FormType, Link, activator::RadioReceiver, cell::Cell, world::World};
use f4_gameplay::radio::{Click, Notice, Presence, Radio, Search, Station, Surroundings};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::{SecondaryMap, SlotMap};

use super::{
    original::{Object, PLAYER, Told, Way, call, form, name, read, stage, write},
    speakers::{Ours, Speakers},
};

const TRANSMITTERS: usize = 0x1_4378_95d8;
const SECONDS: usize = 0x1_45b5_b6d0;
const DISABLED: u32 = 1 << 11;
const DELETED: u32 = 1 << 4;
const FLAGS: usize = 0x10;
const CELL: usize = 0xb8;
const POSITION: usize = 0xd0;

/// A cell, with the world that it is in.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    id: FormId,
    object: Object,
    world: Option<FormId>,
}

/// Where a reference is.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub position: Vec3,
    pub cell: Option<usize>,
    pub is_disabled: bool,
}

/// The made-up world as we see it.
pub struct Ground<'g> {
    game: &'g Game,
    keys: Vec<ReferenceKey>,
    places: SecondaryMap<ReferenceKey, usize>,
    pub cells: Vec<Place>,
    pub deleted_cell: Option<usize>,
    pub spots: Vec<Spot>,
    objects: Vec<Object>,
    searches: HashMap<(usize, usize), u32>,
    /// How many ways were looked for to their end.
    pub searches_done: usize,
}

impl Surroundings for Ground<'_> {
    fn station(&self, transmitter: ReferenceKey) -> Option<Station> {
        stage(|stage| stage.stations[self.places[transmitter]])
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let Spot { position, cell, is_disabled } = self.spots[self.places[reference]];
        let space = cell.map(|cell| self.cells[cell].world.unwrap_or(self.cells[cell].id));
        let is_in_deleted_cell = cell.is_some() && cell == self.deleted_cell;
        Some(Presence { position, space, is_disabled, is_in_deleted_cell })
    }

    /// Asks the game, as this belongs to another part of it.
    fn distance(&self, receiver: ReferenceKey, transmitter: ReferenceKey) -> Option<f32> {
        let [receiver, transmitter] = [receiver, transmitter].map(|key| self.objects[self.places[key]]);
        let are_together =
            call!(self.game, 0x1_403e_b220, fn(Object, Object, bool) -> bool, transmitter, receiver, true);
        are_together.then(|| {
            call!(self.game, 0x1_4040_f620, fn(Object, Object, bool, bool) -> f32, receiver, transmitter, false, true)
        })
    }

    fn is_player_inside(&self) -> bool {
        self.spots[PLAYER].cell.is_some_and(|cell| self.cells[cell].world.is_none())
    }

    fn start_search(&mut self, transmitter: ReferenceKey, receiver: ReferenceKey) {
        let places = (self.places[transmitter], self.places[receiver]);
        let patience = stage(|stage| stage.ways.get(&places).map_or(0, |way| way.patience));
        self.searches.insert(places, patience);
    }

    fn search(&mut self, transmitter: ReferenceKey, receiver: ReferenceKey) -> Search {
        let places = (self.places[transmitter], self.places[receiver]);
        let patience = self.searches.get_mut(&places).expect("no search goes on");
        if *patience > 0 {
            *patience -= 1;
            return Search::GoesOn;
        }
        self.searches.remove(&places);
        self.searches_done += 1;
        let way = stage(|stage| stage.ways.get(&places).and_then(|way| way.length));
        way.map_or(Search::Failed, Search::Found)
    }

    fn distance_to_door(&self, transmitter: ReferenceKey, door: ReferenceKey, _: f32) -> f32 {
        stage(|stage| stage.door_distances[&(self.places[transmitter], self.places[door])])
    }
}

/// The same world here and in the game.
pub struct Both<'g> {
    pub game: &'g Game,
    pub ground: Ground<'g>,
    pub radio: Radio,
    pub speakers: Speakers,
    /// All that others were told.
    pub told: Vec<Told>,
}

impl<'g> Both<'g> {
    /// The references of [`prepare`](super::original::prepare), in no cell, with four cells around them: two rooms and
    /// two worlds.
    pub fn new(game: &'g Game, seed: u32, failing: u32) -> Self {
        let worlds = [None, None, Some(FormId(0x900)), Some(FormId(0x901))];
        let cells: Vec<_> = (0x910..).map(FormId).zip(worlds).collect();
        Self::with_cells(game, seed, failing, &cells)
    }

    /// The same with other cells, each with its world if it is no room.
    pub fn with_cells(game: &'g Game, seed: u32, failing: u32, cells: &[(FormId, Option<FormId>)]) -> Self {
        let mut slots = SlotMap::with_key();
        let objects: Vec<_> = stage(|stage| stage.references.iter().map(|&(object, _)| object).collect());
        let keys: Vec<ReferenceKey> = objects.iter().map(|_| slots.insert(())).collect();
        let places = keys.iter().enumerate().map(|(place, &key)| (key, place)).collect();
        let nowhere = Spot { position: Vec3::ZERO, cell: None, is_disabled: false };
        let radio = Radio::new(game.settings(seed), keys[PLAYER]);
        let ground = Ground {
            game,
            spots: vec![nowhere; keys.len()],
            cells: make_cells(game, cells),
            deleted_cell: None,
            keys,
            places,
            objects,
            searches: HashMap::new(),
            searches_done: 0,
        };
        let mut both = Self { game, ground, radio, speakers: Speakers::new(failing), told: Vec::new() };
        both.delete_cell(None);
        both.warm_up();
        stage(|stage| {
            stage.speakers = Speakers::new(failing);
            stage.told.clear();
        });
        both
    }

    /// Lets the game begin anew. Its table of transmitters is made large enough first, so that each has a place of its
    /// own, and the game goes through them in the order that they have here.
    fn warm_up(&self) {
        for place in 0..self.ground.spots.len() {
            self.place(place);
        }
        call!(self.game, 0x1_40cc_0bc0, fn(bool), false);
        let silent = Station { frequency: 1.0, weak_from: 1.0, weak_to: 2.0, is_everywhere: false, is_repeater: false };
        let count = self.ground.objects.len();
        let receivers = stage(|stage| {
            stage.stations.fill(Some(silent));
            stage.references.iter().position(|(_, handle)| stage.ranks[handle] == 0 && *handle != stage.references[0].1)
        });
        for place in receivers.unwrap_or(count)..count {
            call!(self.game, 0x1_40cc_10c0, fn(Object, u32, Object), self.ground.objects[place], 0, 0);
        }
        stage(|stage| stage.stations.fill(None));
        call!(self.game, 0x1_40cc_0bc0, fn(bool), false);
        // What it forgets to put back: how many ways it looked for, and that it lost a signal.
        write(0x1_45a6_be38, 0, 0_u32);
        write(0x1_45a6_be3c, 0, false);
        assert_ne!(read::<Object>(TRANSMITTERS, 0x20), 0);
    }

    /// Puts a reference where its spot says.
    fn place(&self, place: usize) {
        let Spot { position, cell, is_disabled } = self.ground.spots[place];
        let object = self.ground.objects[place];
        write(object, POSITION, position.to_array());
        write(object, CELL, cell.map_or(0, |cell| self.ground.cells[cell].object));
        write(object, FLAGS, if is_disabled { DISABLED } else { 0 });
    }

    pub fn put(&mut self, place: usize, spot: Spot) {
        self.ground.spots[place] = spot;
        self.place(place);
    }

    pub fn delete_cell(&mut self, cell: Option<usize>) {
        self.ground.deleted_cell = cell;
        for (place, known) in self.ground.cells.iter().enumerate() {
            write(known.object, FLAGS, if Some(place) == cell { DELETED } else { 0 });
        }
    }

    fn split(&mut self) -> (&mut Radio, &mut Ground<'g>, Speakers) {
        (&mut self.radio, &mut self.ground, std::mem::take(&mut self.speakers))
    }

    /// Does something here, with our side of everything.
    pub fn ours<R>(&mut self, action: impl FnOnce(&mut Radio, &mut Ground<'g>, &mut Ours<'_>) -> R) -> R {
        let (radio, ground, mut speakers) = self.split();
        let places = ground.places.clone();
        let result = action(radio, ground, &mut Ours { speakers: &mut speakers, places: &places });
        self.speakers = speakers;
        result
    }

    pub fn key(&self, place: usize) -> ReferenceKey {
        self.ground.keys[place]
    }

    pub fn object(&self, place: usize) -> Object {
        self.ground.objects[place]
    }

    fn handle(&self, place: usize) -> u32 {
        stage(|stage| stage.references[place].1)
    }

    pub fn update(&mut self, seconds: f32) {
        self.speakers.advance(seconds);
        stage(|stage| stage.speakers.advance(seconds));
        write(SECONDS, 0, seconds);
        call!(self.game, 0x1_40cc_3450, fn());
        self.ours(|radio, ground, sounds| radio.update(seconds, ground, sounds));
    }

    pub fn pause(&mut self, is_paused: bool) {
        self.speakers.are_paused = is_paused;
        stage(|stage| stage.speakers.are_paused = is_paused);
    }

    pub fn add_transmitter(&mut self, place: usize, source: Option<usize>) {
        let object = source.map_or(0, |source| self.object(source));
        call!(self.game, 0x1_40cc_10c0, fn(Object, u32, Object), self.object(place), 0, object);
        let (key, source) = (self.key(place), source.map(|source| self.key(source)));
        self.ours(|radio, ground, sounds| radio.add_transmitter(key, source, ground, sounds));
    }

    pub fn remove_transmitter(&mut self, place: usize) {
        call!(self.game, 0x1_40cc_10d0, fn(Object, u32), self.object(place), 0);
        let key = self.key(place);
        self.ours(|radio, ground, sounds| radio.remove_transmitter(key, ground, sounds));
    }

    pub fn add_receiver(&mut self, place: usize, receiver: &RadioReceiver) {
        let RadioReceiver { output, frequency, volume, is_on, is_clear } = *receiver;
        // The layout of `TESObjectACTIDefs::RadioReceiverData`.
        let mut data = [0_u32; 6];
        let object = output.map_or(0, |output| form(output.id.0)) as u64;
        data[0] = object as u32;
        data[1] = (object >> 32) as u32;
        data[2] = frequency.to_bits();
        data[3] = volume.to_bits();
        data[4] = u32::from_le_bytes([is_on.into(), is_clear.into(), 0, 0]);
        call!(self.game, 0x1_40cc_14c0, fn(Object, &[u32; 6]), self.object(place), &data);
        let key = self.key(place);
        self.ours(|radio, ground, sounds| radio.add_receiver(key, receiver, ground, sounds));
    }

    pub fn remove_receiver(&mut self, place: usize) {
        call!(self.game, 0x1_40cc_1720, fn(Object), self.object(place));
        let key = self.key(place);
        self.ours(|radio, _, sounds| radio.remove_receiver(key, sounds));
    }

    pub fn switch(&mut self, place: usize, is_on: bool) {
        let theirs = call!(self.game, 0x1_40cc_3120, fn(&u32, bool) -> bool, &self.handle(place), is_on);
        let key = self.key(place);
        assert_eq!(self.ours(|radio, ground, sounds| radio.switch(key, is_on, ground, sounds)), theirs);
    }

    pub fn set_volume(&mut self, place: usize, volume: f32) {
        let theirs = call!(self.game, 0x1_40cc_3260, fn(&u32, f32) -> bool, &self.handle(place), volume);
        assert_eq!(self.radio.set_volume(self.key(place), volume), theirs);
    }

    pub fn set_frequency(&mut self, place: usize, frequency: f32) {
        let theirs = call!(self.game, 0x1_40cc_3340, fn(&u32, f32) -> bool, &self.handle(place), frequency);
        let key = self.key(place);
        assert_eq!(self.ours(|radio, ground, sounds| radio.set_frequency(key, frequency, ground, sounds)), theirs);
    }

    pub fn switch_pip_boy(&mut self, is_on: bool, click: Click) {
        call!(self.game, 0x1_40cc_1b90, fn(bool, bool), is_on, click == Click::Heard);
        self.ours(|radio, ground, sounds| radio.switch_pip_boy(is_on, click, ground, sounds));
    }

    pub fn tune_pip_boy(&mut self, frequency: f32, is_passing: bool) {
        call!(self.game, 0x1_40cc_19d0, fn(f32, bool), frequency, is_passing);
        self.ours(|radio, ground, sounds| radio.tune_pip_boy(frequency, is_passing, ground, sounds));
    }

    pub fn play_music(&mut self, scene: u32, place: usize, music: u32, left: f32) {
        let music_form = form(music);
        let theirs = call!(
            self.game,
            0x1_40cc_1e00,
            fn(u32, Object, Object, f32) -> u32,
            scene,
            self.object(place),
            music_form,
            left
        );
        let key = self.key(place);
        let (scene, music) = (Link::new(FormId(scene)), Link::new(FormId(music)));
        let ours = self.ours(|radio, _, sounds| radio.play_music(scene, key, music, left, sounds));
        assert_eq!(if ours { music.id.0 } else { u32::MAX }, theirs);
    }

    pub fn play_voice(&mut self, scene: u32, place: usize, file: &str) {
        let (name, mut sound) = (format!("{file}\0"), [0_u32; 2]);
        call!(
            self.game,
            0x1_40cc_2340,
            fn(u32, Object, &mut [u32; 2], &[u32; 3], *const u8),
            scene,
            self.object(place),
            &mut sound,
            &[0; 3],
            name.as_ptr()
        );
        let key = self.key(place);
        let scene = Link::new(FormId(scene));
        let ours = self.ours(|radio, _, sounds| radio.play_voice(scene, key, file, sounds));
        assert_eq!(ours.map_or(u32::MAX, |sound| sound.0), sound[0]);
    }

    pub fn stop_scene(&mut self, scene: u32) {
        call!(self.game, 0x1_40cc_2830, fn(u32), scene);
        self.ours(|radio, _, sounds| radio.stop_scene(Link::new(FormId(scene)), sounds));
    }

    /// Lets the player enter a cell, or appear in theirs after a game was loaded.
    pub fn enter(&mut self, doors: Vec<usize>, is_loading: bool) {
        let cell = self.ground.spots[PLAYER].cell;
        let keys: Vec<_> = doors.iter().map(|&door| self.key(door)).collect();
        stage(|stage| stage.doors = doors);
        let object = cell.map_or(0, |cell| self.ground.cells[cell].object);
        let doors = self.ground.is_player_inside().then_some(&keys[..]);
        if is_loading {
            call!(self.game, 0x1_40cd_31a0, fn(Object, Object, Object) -> u32, 0, 0, 0);
            self.ours(|radio, ground, sounds| radio.after_loading(doors, ground, sounds));
        } else if let Some(doors) = doors {
            call!(self.game, 0x1_40cc_57a0, fn(Object), object);
            self.ours(|radio, ground, _| radio.enter_room(doors, ground));
        }
    }

    /// Ends everything. Searches that go on are forgotten on both sides.
    pub fn reset(&mut self) {
        call!(self.game, 0x1_40cc_0bc0, fn(bool), false);
        self.ours(|radio, ground, sounds| {
            radio.reset(sounds);
            ground.searches.clear();
        });
    }

    /// Checks that all that one can hear or ask is the same.
    pub fn check(&mut self, scenes: u32, context: &str) {
        let (theirs, told) = stage(|stage| (stage.speakers.clone(), std::mem::take(&mut stage.told)));
        let ours = std::mem::take(&mut self.radio.notices);
        let ours: Vec<_> = ours.into_iter().map(|notice| self.told(notice)).collect();
        assert_eq!(ours, told, "{context}: told others");
        self.told.extend(told);
        assert_eq!(self.speakers.made.len(), theirs.made.len(), "{context}: number of sounds");
        for (number, (ours, theirs)) in self.speakers.made.iter().zip(&theirs.made).enumerate() {
            assert_eq!(ours, theirs, "{context}: sound {number}");
        }
        self.check_pip_boy(context);
        for place in 0..self.ground.spots.len() {
            self.check_transmitter(place, scenes, context);
        }
    }

    fn check_pip_boy(&self, context: &str) {
        let frequency = call!(self.game, 0x1_40cc_1a60, fn() -> f32);
        assert_eq!(self.radio.pip_boy_frequency().to_bits(), frequency.to_bits(), "{context}");
        assert_eq!(self.radio.is_pip_boy_on(), call!(self.game, 0x1_40cc_1cf0, fn() -> bool), "{context}");
        for station in [frequency, 80.0, 95.0, 95.01, 95.2, 100.0] {
            let listening = call!(self.game, 0x1_40cc_1b20, fn(f32) -> bool, station);
            assert_eq!(self.radio.is_player_listening(station), listening, "{context}");
            let in_range = call!(self.game, 0x1_40cc_1ab0, fn(f32) -> bool, station);
            assert_eq!(self.radio.is_player_in_range(station), in_range, "{context}: {station}");
            let named = call!(self.game, 0x1_40cc_1950, fn(f32) -> *const u8, station);
            // SAFETY: the stand-in gave the text.
            let named = (!named.is_null()).then(|| unsafe { f4_oracle::game::text(named) });
            let ours = self.radio.transmitter_on(station).map(|key| name(self.ground.places[key]));
            assert_eq!(ours, named, "{context}");
        }
    }

    fn check_transmitter(&mut self, place: usize, scenes: u32, context: &str) {
        let (key, object) = (self.key(place), self.object(place));
        let distance = call!(self.game, 0x1_40cc_1d40, fn(&u32) -> f32, &self.handle(place));
        assert_eq!(self.radio.player_distance(key).to_bits(), distance.to_bits(), "{context}: {place}");
        let heard = call!(self.game, 0x1_40cc_28b0, fn(Object) -> bool, object);
        assert_eq!(self.radio.is_heard(key), heard, "{context}: {place}");
        for scene in 1..=scenes {
            let has_music = call!(self.game, 0x1_40cc_2900, fn(u32, Object) -> bool, scene, object);
            let music = call!(self.game, 0x1_40cc_2ce0, fn(u32, Object) -> u32, scene, object);
            let length = call!(self.game, 0x1_40cc_2f00, fn(u32, Object) -> u64, scene, object);
            let (mut is_there, mut is_paused) = (false, false);
            let states = (&mut is_there, &mut is_paused);
            call!(self.game, 0x1_40cc_2b30, fn(u32, Object, &mut bool, &mut bool), scene, object, states.0, states.1);
            let scene = Link::new(FormId(scene));
            let ours = self.ours(|radio, _, sounds| {
                let state = radio.music_state(scene, key, sounds);
                let music = radio.music(scene, key, sounds).map_or(u32::MAX, |music| music.id.0);
                let length = radio.music_length(scene, key, sounds);
                (radio.has_music(scene, key, sounds), music, u64::from(length), state.is_there, state.is_paused)
            });
            assert_eq!(ours, (has_music, music, length, is_there, is_paused), "{context}: {place}, {scene:?}");
        }
    }

    fn told(&self, notice: Notice) -> Told {
        let place = |key: ReferenceKey| self.ground.places[key];
        match notice {
            Notice::Message { named_after, is_found } => {
                let name = name(place(named_after));
                // What the game calls a station without a name.
                Told::Message { name: if name.is_empty() { "Radio".to_owned() } else { name }, is_found }
            }
            Notice::Frequency { frequency, is_heard } => Told::Frequency(frequency.to_bits(), is_heard),
            Notice::Transmitter { transmitter, is_heard } => Told::Transmitter(place(transmitter), is_heard),
            Notice::PipBoyTuned { frequency, is_passing } => Told::Tuned(frequency.to_bits(), is_passing),
            Notice::PipBoyClick { is_on } => Told::Click(is_on),
            Notice::GameMusic { is_silent } => Told::GameMusic(is_silent),
            Notice::ReceiverShown { receiver, is_on } => Told::Shown(place(receiver), is_on),
        }
    }

    /// The frequencies that the game saves as found by the player, in any order.
    pub fn saved_stations(&self) -> Vec<f32> {
        let mut bytes = [0_u8; 1024];
        // `BGSSaveGameBuffer`: a table of functions, the bytes, how many fit, and how many there are.
        let mut buffer = [0, bytes.as_mut_ptr().addr(), bytes.len()];
        call!(self.game, 0x1_40cc_0e80, fn(Object), buffer.as_mut_ptr().addr());
        let length = buffer[2] >> 32;
        // The lowest two bits say that the count takes one byte.
        let (count, frequencies) = (usize::from(bytes[0] >> 2), &bytes[1..length]);
        assert_eq!((bytes[0] & 3, frequencies.len()), (0, count * 4));
        frequencies.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect()
    }

    /// Lets both sides load these stations.
    pub fn load_stations(&mut self, frequencies: &[f32]) {
        *LOADED.lock().unwrap() = frequencies.iter().rev().copied().collect();
        call!(self.game, 0x1_40cc_0ed0, fn(Object), 0);
        self.radio.restore_found_stations(frequencies);
    }
}

/// What the game reads from a save, from the end.
static LOADED: Mutex<Vec<f32>> = Mutex::new(Vec::new());

/// Stands for reading a count.
pub extern "win64" fn load_count(_: Object) -> u32 {
    LOADED.lock().unwrap().len() as u32
}

/// Stands for reading a number.
pub extern "win64" fn load_number(_: Object, number: &mut f32, size: u32, _: u32) {
    assert_eq!(size, 4);
    *number = LOADED.lock().unwrap().pop().unwrap();
}

/// Makes cells and their worlds in the game. What the game keeps in them stays 0.
fn make_cells(game: &Game, cells: &[(FormId, Option<FormId>)]) -> Vec<Place> {
    const CELL_FLAGS: usize = 0x40;
    const CELL_WORLD: usize = 0xc8;
    /// All that were ever made, as the game cannot take them away again.
    static MADE: Mutex<BTreeMap<FormId, Object>> = Mutex::new(BTreeMap::new());
    let mut made = MADE.lock().unwrap();
    let mut make = |tag, id: FormId| {
        *made.entry(id).or_insert_with(|| {
            let object = game.create_form(tag).unwrap().address;
            write(object, 0x14, id.0);
            object
        })
    };
    let cell = |&(id, world): &(FormId, Option<FormId>)| {
        let object = make(Cell::TAG, id);
        write(object, CELL_FLAGS, u16::from(world.is_none()));
        write(object, CELL_WORLD, world.map_or(0, |world| make(World::TAG, world)));
        Place { id, object, world }
    };
    cells.iter().map(cell).collect()
}

/// A way that is found after some frames, or never.
pub fn any_way(random: &mut Random) -> Way {
    let length = match random.below(6) {
        0 => None,
        // What the game gives for a way without any place in it.
        1 => Some(-1.0),
        _ => Some(random.between(0.0, 6000.0)),
    };
    Way { length, patience: random.below(4) }
}
