//! The same markers in the game's tree of values and in ours, while random things happen.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::Game;
use f4_ui::pipboy::{
    data::{Entry, Group, Source, Tree, Value},
    map::{Change, Guide, Settings, SettlementValue, source::MapSource},
};
use f4_world::ReferenceKey;

use super::{
    original::{call, field, name_at, nothing, set_field, with_replaced},
    stage::{MARKERS, NO_HANDLE, Object, Stage, replaced, text_at, zeros},
};

/// The constructors of the groups other than the map.
const OTHER_GROUPS: [usize; 10] = [
    0x1_40c4_05b0,
    0x1_40c3_f890,
    0x1_40c3_3450,
    0x1_40c0_b7d0,
    0x1_40c3_50a0,
    0x1_40c4_7d90,
    0x1_40c1_db40,
    0x1_40c4_b8a0,
    0x1_40c3_ae40,
    0x1_40c4_4370,
];

/// Makes what all groups have in common, as the others are not needed.
unsafe extern "win64" fn make_group(group: usize, throttle: usize, value: usize) -> usize {
    type Make = unsafe extern "win64" fn(usize, usize, usize) -> usize;
    // SAFETY: the signature of the constructor of `PipboyDataGroup`, and the game gives it what it gives to groups.
    unsafe { std::mem::transmute::<usize, Make>(0x1_40c0_5010)(group, throttle, value) }
}

pub fn all_replaced() -> Vec<(usize, *const c_void)> {
    let mut all = replaced();
    all.extend(OTHER_GROUPS.map(|group| (group, make_group as *const c_void)));
    all.extend(
        [0x1_40c0_56c0_usize, 0x1_4204_3b70, 0x1_4204_3cc0, 0x1_40c4_52b0].map(|it| (it, nothing as *const c_void)),
    );
    all
}

/// The game's own `PipboyDataManager`, of which only the map is filled.
pub struct TheirMap<'a> {
    game: &'a Game,
    manager: Object,
}

impl<'a> TheirMap<'a> {
    const MAP: usize = 0x7f0;

    pub fn new(game: &'a Game, stage: &Stage) -> Self {
        /// The number that the next value gets, and where the game looks for its manager and for the place of the player.
        const NEXT: usize = 0x1_45a6_9d70;
        const MANAGER: usize = 0x1_458d_0af0;
        const MARKER_OF_PLAYER: usize = 0x1_45a6_6cf0;
        let manager = zeros(0x1000);
        // SAFETY: variables of the game with these types.
        unsafe {
            *game.global::<u32>(NEXT) = 0;
            *game.global::<u32>(MARKER_OF_PLAYER) = NO_HANDLE;
            *game.global::<usize>(MANAGER) = manager;
        }
        call!(game, 0x1_40c0_5b80, (usize) -> usize, manager);
        // The game makes this at the end of the next function, so that what leads to the player has no marker at first.
        call!(game, 0x1_40af_9200, (),);
        // SAFETY: as above.
        let marker = unsafe { *game.global::<u32>(MARKER_OF_PLAYER) };
        assert_ne!(marker, NO_HANDLE);
        let _ = stage;
        let theirs = Self { game, manager };
        call!(game, 0x1_40c2_39f0, (usize, bool), manager + Self::MAP, false);
        theirs
    }

    /// The object of the map in the tree.
    pub fn object(&self) -> Object {
        // SAFETY: a field of `PipboyMapData`.
        unsafe { field(self.manager + Self::MAP, 0xe8) }
    }

    pub fn use_settings(game: &Game, settings: &Settings) {
        const VALUES: [usize; 3] = [0x1_4373_0478, 0x1_4373_0f10, 0x1_4373_0f28];
        let numbers = [settings.height_difference, settings.door_height_difference, settings.raid_distance];
        for (address, number) in VALUES.into_iter().zip(numbers) {
            // SAFETY: the values of these three settings.
            unsafe { *game.global::<f32>(address) = number };
        }
    }

    /// Calls one of the map's functions for events. Each has its own part of the object.
    fn tell(&self, function: usize, part: usize, event: Object) {
        call!(self.game, function, (usize, usize, usize) -> u32, self.manager + Self::MAP + part, event, 0);
    }

    fn take(&self, change: &Change, stage: &Stage) {
        let event = zeros(0x20);
        // SAFETY: the events of the game, which this function makes.
        let set = |offset, value: usize| unsafe { set_field(event, offset, value) };
        match *change {
            Change::Marker { marker, chosen } => {
                const MARKER: usize = 0x188;
                let thing = stage.object(marker);
                set(0, thing.handle as usize);
                // SAFETY: what the marker shows.
                set(8, unsafe { field(thing.object, MARKER) });
                set(0x10, chosen.and_then(|chosen| self.number_of(chosen, stage)).unwrap_or(0) as usize);
                self.tell(0x1_40c2_4390, 0x98, event);
            }
            Change::Markers { are_others } => {
                set(0, are_others.into());
                self.tell(0x1_40c2_4870, 0xc8, event);
            }
            Change::Cell => {
                set(8, 0);
                self.tell(0x1_40c2_47a0, 0xa8, event);
            }
            Change::Quests => self.tell(0x1_40c2_4820, 0xb8, event),
            Change::Goals => self.tell(0x1_40c2_4840, 0xc0, event),
            Change::Camera => self.tell(0x1_40c2_4930, 0xd0, event),
            Change::Cleared(location) => {
                set(0, stage.records.object(location.id.0));
                self.tell(0x1_40c2_4950, 0xd8, event);
            }
            Change::Settlement { workbench, value, .. } => {
                let value = match value {
                    SettlementValue::Owned => {
                        let values = call!(self.game, 0x1_4006_b1f0, (usize) -> usize, 0);
                        // SAFETY: a field of the game's list of actor values.
                        unsafe { field(values, 0x3a0) }
                    }
                    // SAFETY: the game's variables with both values.
                    SettlementValue::Population => unsafe { *self.game.global::<usize>(0x1_459d_c670) },
                    // SAFETY: as above.
                    SettlementValue::Happiness => unsafe { *self.game.global::<usize>(0x1_459d_c6e0) },
                };
                set(0, value);
                // An actor value belongs to a part of its owner.
                set(8, stage.object(workbench).object);
                self.tell(0x1_40c2_4a60, 0xe0, event);
            }
        }
    }

    /// The number of the marker for something, which is what the movie has.
    fn number_of(&self, marker: ReferenceKey, stage: &Stage) -> Option<u32> {
        let id = stage.references.get(marker)?.id();
        let world = self.member(self.object(), "World")?;
        let places = self.items(self.member(world, "Locations")?);
        // SAFETY: the number of a value, and what one without parts has.
        unsafe {
            let is_this = |place: &usize| {
                self.member(*place, "LocationMarkerFormId").is_some_and(|form| field::<u32>(form, 0x18) == id.0)
            };
            places.into_iter().find(is_this).map(|place| field(place, 8))
        }
    }

    fn update(&self) {
        self.tell(0x1_40c2_4730, 0xa0, 0);
    }

    /// Takes over all that happened in a frame.
    pub fn follow(&self, stage: &Stage) {
        for change in &stage.changes {
            self.take(change, stage);
        }
        self.update();
    }

    /// The handle of what a marker of a place is for.
    pub fn handle_of(&self, number: u32) -> Option<u32> {
        let mut handle = 0_u32;
        call!(self.game, 0x1_40c2_36d0, (usize, *mut u32, u32) -> usize, self.manager + Self::MAP, &mut handle, number);
        Some(handle)
    }

    /// The groups that are different are not any more.
    fn take_changes(&self) {
        call!(self.game, 0x1_40c0_6300, (usize), self.manager);
    }

    fn kind(&self, value: Object) -> u8 {
        // SAFETY: the table of functions of `PipboyValue`.
        let function = unsafe { field::<usize>(field(value, 0), 4 * 8) };
        call!(self.game, function, (usize) -> u8, value)
    }

    fn members(object: Object) -> Vec<(String, Object)> {
        // SAFETY: the table in a `PipboyObject`: its size, where it is, and whether an entry is used.
        unsafe {
            let (size, table) = (field::<u32>(object, 0x24), field::<usize>(object, 0x40));
            let entries = (0..if table == 0 { 0 } else { size as usize }).map(|index| table + index * 24);
            let used = entries.filter(|entry| field::<usize>(*entry, 16) != 0);
            used.map(|entry| (name_at(entry), field(entry, 8))).collect()
        }
    }

    pub fn member(&self, object: Object, name: &str) -> Option<Object> {
        Self::members(object).into_iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, member)| member)
    }

    fn items(&self, list: Object) -> Vec<Object> {
        let count = call!(self.game, 0x1_40c0_4260, (usize) -> u32, list);
        // SAFETY: the array in a `PipboyArray`.
        unsafe {
            let items = field::<usize>(list, 0x18);
            (0..count as usize).map(|index| field(items, index * 8)).collect()
        }
    }

    fn value(&self, entry: Object, kind: u8) -> Value {
        const VALUE: usize = 0x18;
        const OWN_TEXT: usize = 0x1_40c2_e810;
        // SAFETY: the table of functions of `PipboyValue`.
        if kind == 6 && unsafe { field::<usize>(field(entry, 0), 4 * 8) } != OWN_TEXT {
            return text_at(call!(self.game, 0x1_41b4_2900, (usize) -> *const u8, entry + VALUE)).as_str().into();
        }
        // SAFETY: the kind says what is there.
        unsafe {
            match kind {
                0 => field::<bool>(entry, VALUE).into(),
                2 => u32::from(field::<u8>(entry, VALUE)).into(),
                4 => field::<u32>(entry, VALUE).into(),
                5 => field::<f32>(entry, VALUE).into(),
                6 => text_at(field(entry, VALUE)).as_str().into(),
                other => panic!("a value of kind {other}"),
            }
        }
    }

    /// Compares a value with all that is in it.
    pub fn compare(&self, tree: &Tree, ours: Entry, theirs: Object, path: &str) -> usize {
        // SAFETY: fields of every `PipboyValue`.
        let (number, is_changed) = unsafe { (field::<u32>(theirs, 8), field::<bool>(theirs, 0xc)) };
        let kind = self.kind(theirs);
        let now = (tree.value(ours), (kind < 7).then(|| self.value(theirs, kind)));
        assert_eq!((ours.number(), tree.is_changed(ours)), (number, is_changed), "{path}, now {now:?}");
        match kind {
            7 => {
                let items = self.items(theirs);
                assert_eq!(tree.items(ours).len(), items.len(), "{path}");
                let both = tree.items(ours).iter().zip(items).enumerate();
                both.map(|(index, (ours, theirs))| self.compare(tree, *ours, theirs, &format!("{path}[{index}]"))).sum()
            }
            8 => {
                let small = |name: &str| name.to_ascii_lowercase();
                let ours: BTreeMap<_, _> =
                    tree.members(ours).iter().map(|(name, entry)| (small(name), *entry)).collect();
                let theirs: BTreeMap<_, _> =
                    Self::members(theirs).into_iter().map(|(name, entry)| (small(&name), entry)).collect();
                assert!(ours.keys().eq(theirs.keys()), "{path}: {ours:?}, in the game {theirs:?}");
                let both = ours.into_iter().zip(theirs.into_values());
                both.map(|((name, ours), theirs)| self.compare(tree, ours, theirs, &format!("{path}.{name}"))).sum()
            }
            kind => {
                let (ours, theirs) = (tree.value(ours), self.value(theirs, kind));
                assert_eq!(format!("{ours:?}"), format!("{:?}", Some(theirs)), "{path}");
                1
            }
        }
    }
}

/// Lets something happen, and gives what the map hears of it.
pub fn happen(game: &Game, stage: &mut Stage, random: &mut Random) -> Vec<Change> {
    match random.below(12) {
        0 | 1 => {
            stage.move_player(game, random);
            let change = if random.below(2) == 0 { Change::Cell } else { Change::Markers { are_others: false } };
            vec![change]
        }
        2 => {
            stage.change_markers(game, random);
            vec![Change::Markers { are_others: true }]
        }
        3 | 4 => {
            let marker = stage.change_marker(random).key;
            // One can only choose what the map has.
            let markers = stage.travel_markers();
            let chosen = (random.below(4) > 0).then(|| markers.get(random.below(MARKERS) as usize).copied()).flatten();
            let others = (0..random.below(4)).map(|_| stage.change_marker(random).key).collect::<Vec<_>>();
            [marker].into_iter().chain(others).map(|marker| Change::Marker { marker, chosen }).collect()
        }
        5 => {
            stage.change_goals(random);
            vec![Change::Goals]
        }
        6 | 7 => {
            stage.change_quests(game, random);
            vec![Change::Quests]
        }
        8 => {
            stage.change_corners(random);
            vec![Change::Camera]
        }
        9 => vec![Change::Cleared(stage.change_location(random).0)],
        10 => {
            let change = stage.change_settlement(random);
            change
                .map(|(marker, workbench, value)| Change::Settlement {
                    marker: marker.key,
                    workbench: workbench.key,
                    value,
                })
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_are_on_the_map() {
    let rounds = std::env::var("F4_MAP_ROUNDS").map_or(60, |rounds| rounds.parse().unwrap());
    let mut compared = 0;
    let mut counts = BTreeMap::new();
    with_replaced(&all_replaced(), |game| {
        for round in 0..rounds {
            let mut random = Random::new(1000 + round);
            let settings = if round % 2 == 0 {
                Settings::default()
            } else {
                Settings { height_difference: 300.0, door_height_difference: 260.0, raid_distance: 20_000.0 }
            };
            TheirMap::use_settings(game, &settings);
            let mut stage = Stage::new(game, &mut random);
            let theirs = TheirMap::new(game, &stage);
            let mut tree = Tree::default();
            let mut ours = MapSource::new(settings);
            ours.fill(&mut tree, &stage, false);
            let map = tree.group(Group::Map);
            compared += theirs.compare(&tree, map, theirs.object(), &format!("round {round}, at first"));
            for step in 0..40 {
                stage.changes = happen(game, &mut stage, &mut random);
                ours.update(&mut tree, &stage);
                theirs.follow(&stage);
                let what = format!("round {round}, step {step}, after {:?}", stage.changes);
                compared += theirs.compare(&tree, map, theirs.object(), &what);
                count(&tree, map, &mut counts);
                if random.below(2) == 0 {
                    let _ = tree.take_changes();
                    theirs.take_changes();
                }
            }
        }
        TheirMap::use_settings(game, &Settings::default());
    });
    println!("{compared} values, {counts:#?}");
    let most_seen = [
        "Type 66",
        "Type 67",
        "Type 68",
        "Height 1",
        "Height 2",
        "Height 3",
        "Shared true",
        "OnDoor true",
        "ClearedStatus true",
        "ClearedStatus false",
        "WorkshopOwned true",
        "WorkshopOwned false",
        "Visible true",
        "Visible false",
        "a visible door",
        "two quests",
        "a visible goal",
    ];
    for what in most_seen {
        assert!(counts.get(what).is_some_and(|count| *count > 20), "{what} was hardly there");
    }
}

/// Counts what the map shows, so that one sees whether everything came up.
fn count(tree: &Tree, entry: Entry, counts: &mut BTreeMap<String, usize>) {
    let mut note = |what: String| *counts.entry(what).or_default() += 1;
    for (name, member) in tree.members(entry) {
        let is_shown = || {
            tree.members(*member)
                .iter()
                .any(|(name, flag)| *name == Name::new("Visible") && tree.value(*flag) == Some(&Value::Bool(true)))
        };
        match (&**name, tree.value(*member)) {
            ("Type" | "Height", Some(Value::Unsigned(number))) => note(format!("{name} {number}")),
            ("Shared" | "OnDoor" | "ClearedStatus" | "WorkshopOwned" | "Visible", Some(Value::Bool(truth))) => {
                note(format!("{name} {truth}"));
            }
            ("QuestId", _) if tree.items(*member).len() > 1 => note("two quests".into()),
            ("Custom" | "PowerArmor", _) if is_shown() => note("a visible goal".into()),
            _ => {}
        }
    }
    for (name, member) in tree.members(entry).to_vec() {
        count(tree, member, counts);
        for item in tree.items(member) {
            count(tree, *item, counts);
            let flag = tree.member(*item, Name::new("Visible")).and_then(|flag| tree.value(flag));
            if &*name == "Doors" && flag == Some(&Value::Bool(true)) {
                *counts.entry("a visible door".into()).or_default() += 1;
            }
        }
    }
}
