//! What is on the compass.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_ui::{
    hud::{
        compass::{Enemy, Landmark, Nearby, QuestPlace, QuestTarget, Showing, Surroundings},
        markers::{self, Icon, Kind, Marker, Place, Target, Viewer},
    },
    names::Named,
};
use glam::Vec3;

use super::{
    player::Replaced,
    things::{self, Thing, Things, display},
    world::{Address, Given, World, call, get, lock, memory, set, text},
};

static IS_BUILDING: AtomicBool = AtomicBool::new(false);
static IS_INSIDE: AtomicBool = AtomicBool::new(false);
static DIFFICULTY: AtomicU32 = AtomicU32::new(0);
/// The handles of all places on the map.
static PLACES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Each quest with the list of its targets, by their addresses.
static QUESTS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// An object of this has everything that the game keeps of default objects.
static DEFAULTS: AtomicU32 = AtomicU32::new(0);

extern "win64" fn nothing() {}

/// `UI::GetMenuOpen`
unsafe extern "win64" fn is_open(_: Address, menu: *const usize) -> bool {
    // SAFETY: the game gives a name.
    assert_eq!(text(unsafe { *menu }), "WorkshopMenu");
    IS_BUILDING.load(Ordering::Relaxed)
}

/// `TESObjectREFR::GetInterior`
extern "win64" fn is_inside(_: Address) -> bool {
    IS_INSIDE.load(Ordering::Relaxed)
}

/// `PlayerCharacter::GetDifficultyLevel`
extern "win64" fn difficulty() -> u32 {
    DIFFICULTY.load(Ordering::Relaxed)
}

/// `PlayerCharacter::GetMapMarkerArray`
extern "win64" fn all_places(_: Address, places: Address) {
    let handles = lock(&PLACES);
    set(places, 0x8, get::<Address>(list(&handles), 0));
    set(places, 0x18, handles.len() as u32);
}

/// `PlayerCharacter::ForEachQuestTarget`
extern "win64" fn each_quest(_: Address, functor: Address) {
    for (quest, targets) in lock(&QUESTS).iter() {
        // `CalculateCompassMarkersFunctor::operator()`
        call!(0x1_40a3_c150, (Address, *const usize, usize) -> u32, functor, quest, *targets);
    }
}

/// `MapMarker::GetTrackingRef`, without any way to go.
unsafe extern "win64" fn tracking(result: *mut u32, handle: *const u32) -> *mut u32 {
    // SAFETY: the game gives a handle, and room for one.
    unsafe { result.write(*handle) };
    result
}

/// `REF_DATA::GetReference`, and `REF_DATA::GetTrackingRef`, whose answers are behind the data.
unsafe extern "win64" fn quest_reference<const PLACE: usize>(data: Address, result: *mut u32) -> *mut u32 {
    // SAFETY: the game has room for a handle.
    unsafe { result.write(get(data, PLACE)) };
    result
}

/// `BGSDefaultObjectManager::QInstance`
extern "win64" fn default_objects() -> Address {
    static OBJECTS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    DEFAULTS.fetch_add(1, Ordering::Relaxed);
    *OBJECTS.get_or_init(|| memory(0x1000) as usize) as Address
}

/// `ActorValueOwner::GetActorValue`
extern "win64" fn perception(_: Address, _: Address) -> f32 {
    f32::from_bits(PERCEPTION.load(Ordering::Relaxed))
}
static PERCEPTION: AtomicU32 = AtomicU32::new(0);

/// Somebody or something, as both see it.
struct Seen {
    thing: Thing,
    target: Target,
}

impl Seen {
    fn new(things: &mut Things, position: Vec3, is_passage: bool) -> Self {
        let thing = things.add(position);
        if is_passage {
            thing.become_passage();
        }
        let target = Target { reference: thing.key, position, shown_at: display(position), is_passage };
        Self { thing, target }
    }
}

/// An array of the game.
fn list<T>(items: &[T]) -> Address {
    let (list, data) = (memory(0x20), memory(size_of_val(items).max(8)));
    for (index, item) in items.iter().enumerate() {
        // SAFETY: the items are numbers and addresses, and there is room for each.
        unsafe { data.cast::<T>().add(index).copy_from(item, 1) };
    }
    set(list, 0, data);
    set(list, 0x10, items.len() as u32);
    list
}

/// What a round is made of.
struct Scene {
    things: Things,
    random: Random,
}

impl Scene {
    fn chance(&mut self, one_in: u32) -> bool {
        self.random.below(one_in) == 0
    }

    fn position(&mut self, size: f32) -> Vec3 {
        let mut number = |size: f32| self.random.signed_unit() * size;
        Vec3::new(number(size), number(size), number(600.0))
    }

    fn place(&mut self) -> (u16, Place) {
        let number = self.random.below(80) as u16;
        (number, Place { kind: Kind::from_number(number), is_discovered: self.chance(2) })
    }

    fn landmark(&mut self) -> (Thing, Landmark) {
        let position = self.position(9_000.0);
        let Seen { thing, target } = Seen::new(&mut self.things, position, false);
        let (is_known, is_hidden) = (!self.chance(8), self.chance(8));
        let (is_disabled, is_in_this_world) = (self.chance(8), !self.chance(6));
        let (number, place) = self.place();
        if is_known {
            thing.become_place(number, place.is_discovered, is_hidden);
        }
        if is_disabled {
            thing.disable();
        }
        thing.set_world(if is_in_this_world { 1 } else { 2 });
        let place = is_known.then_some(place);
        let is_hidden = is_known && is_hidden;
        (thing, Landmark { target, place, is_hidden, is_disabled, is_in_this_world })
    }

    /// A target of a quest: its `REF_DATA`, and ours.
    fn quest_place(&mut self, player: u32) -> (usize, QuestPlace) {
        let (is_behind_door, is_hidden, is_lost) = (self.chance(4), self.chance(6), self.chance(8));
        let position = self.position(7_000.0);
        let Seen { thing, target } = Seen::new(&mut self.things, position, false);
        let place = self.chance(5).then(|| self.place());
        if let Some((number, place)) = place {
            thing.add_keyword();
            thing.become_place(number, place.is_discovered, false);
        }
        let is_actor = place.is_none() && self.chance(2);
        let [is_dead, is_unconscious] = [(); 2].map(|()| self.chance(4));
        let fights = !self.chance(3);
        if is_actor {
            thing.become_actor(is_dead, is_unconscious, fights, false);
        }

        let data = memory(0x60);
        // How many doors there are on the way, and how many references are on it in all.
        set(data, 0x28, u32::from(is_behind_door));
        set(data, 0x10, u32::from(!is_lost));
        set(data, 0x48, is_hidden);
        set(data, 0x50, thing.handle);
        let (mut shown, mut handle) = (Some(target), thing.handle);
        if is_behind_door {
            let position = self.position(3_000.0);
            let door = Seen::new(&mut self.things, position, true);
            (shown, handle) = (Some(door.target), door.thing.handle);
        } else if is_lost {
            shown = None;
        } else if self.chance(20) {
            // It is the player.
            (shown, handle) = (None, player);
        }
        set(data, 0x54, handle);
        let ours = QuestPlace {
            target: shown,
            is_behind_door,
            is_hidden,
            place: place.map(|(_, place)| place),
            fights_player: is_actor && !is_dead && !is_unconscious && fights,
        };
        (data as usize, ours)
    }

    /// A `TESQuestTarget` with its quest, and ours.
    fn quest(&mut self, player: u32) -> ((usize, usize), Vec<QuestTarget>) {
        let is_followed = !self.chance(4);
        let quest = memory(0x100);
        set(quest, 0xf4, u16::from(is_followed) << 11);
        let (mut targets, mut ours) = (Vec::new(), Vec::new());
        for _ in 0..self.random.below(4) {
            let is_hostile = self.chance(4);
            let count = self.random.below(5);
            let (data, places): (Vec<_>, Vec<_>) = (0..count).map(|_| self.quest_place(player)).unzip();
            let target = memory(0x40);
            set(target, 0, u8::from(is_hostile) << 1 | 1);
            let array = list(&data);
            set(target, 0x20, get::<[usize; 3]>(array, 0));
            targets.push(target as usize);
            ours.push(QuestTarget { is_followed, is_hostile, places });
        }
        ((quest as usize, list(&targets) as usize), ours)
    }
}

/// What the compass of the game has: for which handle, with which icon and kind, where, and the two answers.
type Entry = (u32, [u32; 4], [u32; 6], [bool; 2]);

fn theirs(model: Address) -> Vec<Entry> {
    let markers = model.wrapping_byte_add(0x1340);
    let (first, count) = (get::<Address>(markers, 0), get::<u32>(markers, 0x30));
    let entry = |index: u32| {
        let data = first.wrapping_byte_add(index as usize * 0x38);
        let [x, y, z] = get::<[u32; 3]>(data, 0x4);
        let [heading, squared, distance] = get::<[u32; 3]>(data, 0x18);
        let numbers = [x, y, z, heading, squared, distance];
        (get(data, 0), get(data, 0x24), numbers, get(data, 0x34))
    };
    (0..count).map(entry).collect()
}

fn ours(marker: &Marker, handle_of: impl Fn(&Marker) -> u32) -> Entry {
    let (icon, place, kind) = match marker.icon {
        Icon::Quest => (1, None, None),
        Icon::QuestDoor => (2, None, None),
        Icon::PlayerSet => (3, None, None),
        Icon::Enemy => (4, None, None),
        Icon::Place(place) => (5, place, place.and_then(|place| place.kind)),
        Icon::EnemyTargeted => (6, None, None),
        Icon::PowerArmor => (7, None, Some(Kind::PowerArmor)),
        Icon::Dogmeat => (8, None, Some(Kind::Dogmeat)),
        Icon::Companion => (9, None, Some(Kind::Companion)),
        Icon::Recon => (10, None, None),
    };
    // Several kinds have the same symbol, but not below 80, and these three are the last.
    let kind = kind.map_or(90, |kind| Kind::ALL.iter().position(|other| *other == kind).unwrap() as u32);
    let known = place.map_or(0, |place| 1 + u32::from(place.is_discovered));
    let [x, y, z] = marker.position.to_array();
    let numbers = [x, y, z, marker.heading, marker.distance_squared, marker.distance].map(f32::to_bits);
    (handle_of(marker), [icon, marker.height as u32 + 1, known, kind], numbers, [marker.floats, marker.is_hostile])
}

/// Lets the game ask this, until it is dropped.
fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures, as far as arguments are looked at.
    unsafe {
        Replaced::new(
            game,
            [
                // `RefreshQuestTargets` and `FindActorsToDisplayOnTheHUD` belong to the player.
                (0x1_40ea_4e80, nothing as *const c_void),
                (0x1_40ef_bed0, nothing as *const c_void),
                (0x1_4204_2160, is_open as *const c_void),
                (0x1_4040_f230, is_inside as *const c_void),
                (0x1_40eb_06b0, difficulty as *const c_void),
                (0x1_40eb_78b0, all_places as *const c_void),
                (0x1_40a5_3160, each_quest as *const c_void),
                (0x1_40af_8790, tracking as *const c_void),
                (0x1_405f_af50, quest_reference::<0x50> as *const c_void),
                (0x1_405f_b040, quest_reference::<0x54> as *const c_void),
                (0x1_4006_b2a0, default_objects as *const c_void),
                // `BSScrapArrayAllocator::Deallocate`, as the list of places is in memory of ours.
                (0x1_41b1_14b0, nothing as *const c_void),
            ],
        )
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_on_the_compass() {
    let mut game = game();
    let (_things, _replaced) = (things::stand_ins(&mut game), stand_ins(&mut game));
    let mut world = World::new(Given::default());
    let null: u32 = {
        // SAFETY: the handle of nothing.
        unsafe { *game.global(0x1_438c_ce04) }
    };

    let mut counts = [0_usize; 11];
    let mut most = 0;
    for round in 0..600_u32 {
        let seed = round * (round % 2);
        let (showing, settings): (Showing, markers::Settings) = (game.settings(seed), game.settings(seed));
        let mut scene = Scene { things: Things::new(), random: Random::new(round + 77) };
        let model = memory(0x1400);
        call!(0x1_40a3_bff0, (Address) -> Address, model.wrapping_byte_add(0x1340));
        let player = scene.things.add(Vec3::ZERO);
        player.set_world(1);
        // The world has put its own player there.
        world.set_global(0x1_45aa_4388, player.address as u64);

        let mut nearby = Nearby::default();
        // Of many, more are near than the compass shows.
        let crowd = if round % 8 == 0 { 250 } else { 12 };
        let (handles, mut places): (Vec<_>, Vec<_>) = (0..scene.random.below(crowd)).map(|_| scene.landmark()).unzip();
        *lock(&PLACES) = handles.iter().map(|thing| thing.handle).collect();
        for frame in 0..if round % 8 == 0 { 24 } else { 8 } {
            let position = scene.position(3_000.0);
            player.move_to(position);
            let viewer = Viewer { position, north: 0.0 };
            if frame == 5 && !places.is_empty() {
                // Somebody goes to another world, and back later.
                for (thing, landmark) in handles.iter().zip(&mut places) {
                    landmark.is_in_this_world = !scene.chance(4);
                    thing.set_world(if landmark.is_in_this_world { 1 } else { 2 });
                }
            }
            let crowd = if round % 8 == 1 { 30 } else { 6 };
            let quests = scene.random.below(crowd);
            let (addresses, quests): (Vec<_>, Vec<_>) = (0..quests).map(|_| scene.quest(player.handle)).unzip();
            *lock(&QUESTS) = addresses;
            let quests = quests.concat();
            let (enemies, handles): (Vec<_>, Vec<_>) = (0..scene.random.below(crowd + 10))
                .map(|_| {
                    let position = scene.position(1_500.0);
                    let Seen { thing, target } = Seen::new(&mut scene.things, position, false);
                    let is_recon = scene.chance(3);
                    thing.become_actor(false, false, true, is_recon);
                    (Enemy { target, is_recon }, thing.handle)
                })
                .unzip();
            set(player.address(), 0xc80, get::<Address>(list(&handles), 0));
            set(player.address(), 0xc90, handles.len() as u32);
            // What a homing weapon aims at, the player's marker, and the power armor.
            let [homing, player_marker, power_armor] = [0xc68, 0xbc4, 0xd90].map(|offset| {
                let found = scene.chance(2).then(|| {
                    let (position, is_passage) = (scene.position(9_000.0), scene.chance(3));
                    Seen::new(&mut scene.things, position, is_passage)
                });
                set(player.address(), offset, found.as_ref().map_or(null, |seen| seen.thing.handle));
                found.map(|seen| seen.target)
            });
            let [is_building, is_inside, is_survival] = [(); 3].map(|()| scene.chance(6));
            IS_BUILDING.store(is_building, Ordering::Relaxed);
            IS_INSIDE.store(is_inside, Ordering::Relaxed);
            DIFFICULTY.store(if is_survival { 6 } else { scene.random.below(6) }, Ordering::Relaxed);

            let around = Surroundings {
                viewer,
                quests: &quests,
                is_building,
                is_inside,
                is_survival,
                places: &places,
                enemies: &enemies,
                homing,
                player_marker,
                power_armor,
            };
            nearby.update(&around, &showing, &settings);
            // `HUDDataModel::UpdateCompassModel`
            call!(0x1_40a5_1c40, (Address), model);

            let handle_of = |marker: &Marker| scene.things.handle_of(marker.target);
            let found: Vec<_> = nearby.markers().iter().map(|marker| ours(marker, handle_of)).collect();
            assert_eq!(found, theirs(model), "round {round}, frame {frame}: {around:#?}");
            found.iter().for_each(|(_, [icon, ..], ..)| counts[*icon as usize] += 1);
            most = most.max(found.len());
        }
    }
    assert!([1, 2, 3, 4, 5, 6, 7, 10].iter().all(|icon| counts[*icon] > 100), "{counts:?}");
    assert_eq!(most, Nearby::MOST);
    assert!(DEFAULTS.load(Ordering::Relaxed) > 0);
    let _: (Showing, markers::Settings) = (game.settings(0), game.settings(0));
}

#[test]
#[ignore = "needs the game's executable"]
fn perception_reaches_as_far() {
    let mut game = game();
    // SAFETY: the signature of the function.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_40eb_06b0, difficulty as *const c_void)]) };
    let world = World::new(Given::default());
    let values = memory(0x40);
    set(values, 0x8, perception as *const c_void);
    set(world.player, 0x58, values);
    let mut random = Random::new(1);
    for round in 0..2_000 {
        let showing: Showing = game.settings(round);
        let (points, level) = (random.signed_unit() * 20.0 + 15.0, random.below(8));
        PERCEPTION.store(points.to_bits(), Ordering::Relaxed);
        DIFFICULTY.store(level, Ordering::Relaxed);
        // `HUDMarkerUtils::GetHostileEnemyMaxDistance`
        let theirs = call!(0x1_40a3_bdb0, () -> f32,);
        assert_eq!(showing.reach_for_enemies(points, level == 6).to_bits(), theirs.to_bits(), "{points} {level}");
    }
    let _: Showing = game.settings(0);
}
