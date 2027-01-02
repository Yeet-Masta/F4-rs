//! Markers of the compass and the map.

use std::{cell::Cell, collections::BTreeSet, ffi::c_void, fs, path::PathBuf};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Item, Items};
use f4_forms::FormId;
use f4_oracle::{data, game::game};
use f4_ui::{
    hud::markers::{Area, Height, Icon, Kind, Marker, Place, Settings, Target, Viewer},
    names::Named,
};
use f4_world::{Reference, ReferenceKey, References};
use glam::Vec3;

use super::{Address, call, get, memory, set, text};

/// Where the game keeps the address of the player.
const PLAYER: usize = 0x1_45aa_4388;
/// Where a marker of the game has its values.
mod place_of {
    pub const TARGET: usize = 0;
    pub const POSITION: usize = 0x4;
    pub const IN_MOVIE: usize = 0x10;
    pub const HEADING: usize = 0x18;
    pub const DISTANCE_SQUARED: usize = 0x1c;
    pub const DISTANCE: usize = 0x20;
    pub const ICON: usize = 0x24;
    pub const HEIGHT: usize = 0x28;
    pub const KIND: usize = 0x30;
    pub const FLOATS: usize = 0x34;
    pub const IS_HOSTILE: usize = 0x35;
}
/// The kind that stands for none.
const NO_KIND: u32 = 90;

/// All icons, in the order of the game's numbers, which begin with 1.
fn icons(place: Option<Place>) -> [Icon; 10] {
    [
        Icon::Quest,
        Icon::QuestDoor,
        Icon::PlayerSet,
        Icon::Enemy,
        Icon::Place(place),
        Icon::EnemyTargeted,
        Icon::PowerArmor,
        Icon::Dogmeat,
        Icon::Companion,
        Icon::Recon,
    ]
}

/// What the game asks about a reference and the player.
#[derive(Default)]
struct World {
    shown_at: Cell<[f32; 3]>,
    is_passage: Cell<bool>,
    place: Cell<usize>,
    north: Cell<f32>,
    shows_cockpit: Cell<bool>,
    on_screen: Cell<[f32; 3]>,
}
thread_local! {
    static WORLD: World = World::default();
}

unsafe extern "win64" fn shown_at(_: Address, result: *mut [f32; 3]) -> *mut [f32; 3] {
    // SAFETY: the game has room for three numbers.
    unsafe { result.write(WORLD.with(|world| world.shown_at.get())) };
    result
}
unsafe extern "win64" fn passage(_: Address) -> usize {
    WORLD.with(|world| world.is_passage.get().into())
}
unsafe extern "win64" fn place(_: Address) -> usize {
    WORLD.with(|world| world.place.get())
}
unsafe extern "win64" fn north(_: Address) -> f32 {
    WORLD.with(|world| world.north.get())
}
unsafe extern "win64" fn shows_cockpit(_: Address) -> bool {
    WORLD.with(|world| world.shows_cockpit.get())
}
unsafe extern "win64" fn to_screen(_: *const [f32; 3], result: *mut [f32; 3]) {
    // SAFETY: as above.
    unsafe { result.write(WORLD.with(|world| world.on_screen.get())) };
}

#[test]
#[ignore = "needs the game's executable"]
fn markers_say_the_same() {
    /// The place of `GetDisplayLocation` in the table of a reference.
    const SHOWN_AT: usize = 0x3d8;
    const REPLACED: [(usize, *const c_void); 4] = [
        (0x1_4047_fc20, passage as *const c_void),
        (0x1_4047_fcc0, place as *const c_void),
        (0x1_403c_0960, north as *const c_void),
        (0x1_40ae_2840, to_screen as *const c_void),
    ];

    let mut game = game();
    for (address, function) in REPLACED {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, function) };
    }
    replace_cockpit(&mut game);

    let (functions, reference, player, marker_data, theirs) =
        (memory(0x800), memory(0x200), memory(0x400), memory(0x40), memory(0x40));
    set(functions, SHOWN_AT, shown_at as *const c_void);
    set(reference, 0, functions);
    // SAFETY: the player is only there for this test, which holds the game.
    unsafe { *game.global(PLAYER) = player };

    let mut random = Random::new(11);
    let mut heights = [0; 3];
    for round in 0..60_000u32 {
        // Every other group of markers has the settings as they are.
        let group = round / 100;
        let settings: Settings = game.settings(group * (group % 2));
        // `HUDMenuUtils::InitializeMarkerDistances`, which the HUD calls when it opens.
        call!(game, 0x1_40ae_2750, (),);
        let far = [1.0, 300.0, 3_000.0, 20_000.0][random.below(4) as usize];
        let mut any = |size: f32| if random.below(12) == 0 { 0.0 } else { random.signed_unit() * size };
        let mut viewer = Viewer { position: Vec3::new(any(5_000.0), any(5_000.0), any(900.0)), north: any(3.0) };
        let mut position = viewer.position + Vec3::new(any(far), any(far), any(far.min(2_000.0)));
        if round % 8 == 0 {
            // Exactly as far away as it takes for the height not to matter any more.
            (viewer.position, position) = (Vec3::ZERO, Vec3::new(6_000.0, 0.0, 8_000.0));
        }
        let target = Target {
            reference: ReferenceKey::default(),
            position,
            shown_at: position + Vec3::new(any(9.0), any(9.0), any(99.0)),
            is_passage: any(1.0) > 0.0,
        };
        let has_cell = any(1.0) >= 0.0;
        let on_screen = Vec3::new(any(0.9) + 0.5, any(0.9) + 0.5, any(2.0) + 1.0);
        let number = random.below(95) as u16;
        let place = (random.below(10) > 0)
            .then(|| Place { kind: Kind::from_number(number), is_discovered: random.below(2) == 1 });
        let index = random.below(10);
        let icon = icons(place)[index as usize];
        let (floats, is_hostile, cockpit) = (random.below(2) == 1, random.below(2) == 1, random.below(4) == 0);

        WORLD.with(|world| {
            world.shown_at.set(target.shown_at.to_array());
            world.is_passage.set(target.is_passage);
            world.north.set(viewer.north);
            world.place.set(if place.is_some() { marker_data as usize } else { 0 });
            world.shows_cockpit.set(cockpit);
            world.on_screen.set(on_screen.to_array());
        });
        set(reference, 0xd0, position.to_array());
        set(player, 0xd0, viewer.position.to_array());
        set(player, 0xb8, usize::from(has_cell));
        set(marker_data, 0x10, if place.is_some_and(|place| place.is_discovered) { 0xffu8 } else { 0xfd });
        set(marker_data, 0x12, number);
        call!(game, 0x1_40a3_86e0, (Address, Address, u32, bool, bool) -> Address,
            theirs, reference, index + 1, floats, is_hostile);

        let viewer = Viewer { north: if has_cell { viewer.north } else { 0.0 }, ..viewer };
        let ours = Marker { floats, is_hostile, ..Marker::new(&target, icon, &viewer, &settings) };
        let values = [ours.heading, ours.distance_squared, ours.distance];
        let expected: [f32; 3] =
            [place_of::HEADING, place_of::DISTANCE_SQUARED, place_of::DISTANCE].map(|place| get(theirs, place));
        assert_eq!(values.map(f32::to_bits), expected.map(f32::to_bits), "{values:?} {expected:?} {target:?} {icon:?}");
        assert_eq!(ours.position.to_array(), get::<[f32; 3]>(theirs, place_of::POSITION));
        assert_eq!(ours.height as u32 + 1, get::<u32>(theirs, place_of::HEIGHT), "{ours:?}");
        heights[ours.height as usize] += 1;
        assert_eq!(get::<[bool; 2]>(theirs, place_of::FLOATS), [floats, is_hostile]);
        assert_eq!(place_of::IS_HOSTILE, place_of::FLOATS + 1);

        let read = |address| text(&game, call!(game, address, (Address) -> *const usize, theirs));
        assert_eq!(ours.frame(), read(0x1_40a3_8940), "{ours:?}");
        assert_eq!(ours.detail(cockpit), read(0x1_40a3_8a20), "{ours:?}");
        assert_eq!(ours.symbol(), read(0x1_40a3_8b10), "{ours:?} {number}");

        for (ours, address) in [
            (ours.quest_size(&settings), 0x1_40a3_9000),
            (ours.place_size(&settings), 0x1_40a3_9060),
            (ours.place_alpha(&settings), 0x1_40a3_90d0),
            (ours.floating_alpha(&settings), 0x1_40a3_92c0),
        ] {
            let theirs = call!(game, address, (Address) -> f32, theirs);
            assert!(ours == theirs || ours.is_nan() && theirs.is_nan(), "{address:x}: {ours} {theirs}");
        }

        let corner = [random.signed_unit() * 50.0, random.signed_unit() * 50.0];
        let area = Area { first: corner, last: [corner[0] + 1280.0, corner[1] + 720.0] };
        let rectangle = [area.first, area.last];
        let is_seen = call!(game, 0x1_40a3_9170, (Address, *const [[f32; 2]; 2]) -> bool, theirs, &rectangle);
        let in_movie = is_seen.then(|| get::<[f32; 2]>(theirs, place_of::IN_MOVIE));
        assert_eq!(ours.place_in_movie(on_screen, &area, &settings), in_movie, "{ours:?} {on_screen}");
    }
    assert!(heights.iter().all(|count| *count > 1_000), "{heights:?}");
}

/// Lets the game ask this program whether one sees the cockpit.
fn replace_cockpit(game: &mut f4_oracle::game::Game) {
    /// Where the game keeps the address of the cockpit, and its function that says whether one sees it.
    const COCKPIT: usize = 0x1_45a6_01b0;
    const IS_SEEN: usize = 0x1_4127_aa80;

    // SAFETY: the signature of `PowerArmorGeometry::GetPowerArmorShouldBeVisible`, which gets the address.
    unsafe {
        game.replace(IS_SEEN, shows_cockpit as *const c_void);
        *game.global(COCKPIT) = memory(0x10);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn symbols_belong_to_the_same_numbers() {
    let game = game();
    let marker = memory(0x40);
    for number in 0..200u32 {
        set(marker, place_of::KIND, number);
        let theirs = text(&game, call!(game, 0x1_40a3_8b10, (Address) -> *const usize, marker));
        assert_eq!(Kind::from_number(number as u16).map_or("", Kind::text), theirs, "{number}");
    }
    assert_eq!(Kind::from_number(NO_KIND as u16), None);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_markers_are_alike() {
    let game = game();
    let mut references = References::default();
    let keys = [1, 2].map(|id| references.add(Reference::object(FormId(id))).unwrap());
    let place = |number, is_discovered| Some(Place { kind: Kind::from_number(number), is_discovered });
    let (viewer, settings) = (Viewer { position: Vec3::ZERO, north: 0.0 }, Settings::default());
    let all: Vec<_> = [(0, place(3, false)), (0, place(4, true)), (1, None)]
        .into_iter()
        .flat_map(|(key, place)| (1u32..).zip(icons(place)).map(move |(number, icon)| (key, number, icon)))
        .map(|(key, number, icon)| {
            let target = Target { reference: keys[key], position: Vec3::ONE, shown_at: Vec3::ONE, is_passage: false };
            let theirs = memory(0x40);
            set(theirs, place_of::TARGET, key as u32);
            set(theirs, place_of::ICON, number);
            (Marker::new(&target, icon, &viewer, &settings), theirs)
        })
        .collect();
    for (one, their_one) in &all {
        for (other, their_other) in &all {
            let theirs = call!(game, 0x1_40a3_9150, (Address, Address) -> bool, *their_one, *their_other);
            assert_eq!(one.is_like(other), theirs, "{one:?} {other:?}");
        }
    }
    assert_eq!(all[0].0.height, Height::Level);
}

/// Collects the kinds of all places on the map in a part of a plugin.
fn collect_kinds(items: Items, kinds: &mut BTreeSet<u16>) -> Result<(), f4_formats::Error> {
    for item in items {
        match item? {
            Item::Group(group) => collect_kinds(group.items, kinds)?,
            Item::Record(record) if &record.tag.0 == b"REFR" => {
                let data = record.data()?;
                let fields = Fields::new(&data).collect::<Result<Vec<_>, _>>()?;
                if fields.iter().any(|field| &field.tag.0 == b"XMRK") {
                    let kind = fields.iter().find(|field| &field.tag.0 == b"TNAM").expect("a place has a kind");
                    kinds.insert(u16::from_le_bytes(kind.data[..2].try_into().unwrap()));
                }
            }
            Item::Record(_) => {}
        }
    }
    Ok(())
}

/// The game's own plugins that have places. The owner can have others.
const PLUGINS: [&str; 7] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
];

#[test]
#[ignore = "needs the game's files"]
fn every_place_of_the_plugins_has_a_symbol() {
    let kinds = std::sync::Mutex::new(BTreeSet::new());
    let plugins: Vec<PathBuf> =
        PLUGINS.iter().map(|name| data::folder().join(name)).filter(|path| path.exists()).collect();
    assert!(plugins.contains(&data::folder().join(PLUGINS[0])));
    data::each(&plugins, |path| {
        let contents = fs::read(path).map_err(|error| error.to_string())?;
        let (_, items) = plugin::read(&contents).map_err(|error| error.to_string())?;
        let mut found = BTreeSet::new();
        collect_kinds(items, &mut found).map_err(|error| error.to_string())?;
        kinds.lock().unwrap().extend(found);
        Ok(())
    });
    let kinds = kinds.into_inner().unwrap();
    println!("{kinds:?}");
    assert!(kinds.len() > 40, "{kinds:?}");
    for kind in kinds {
        assert!(Kind::from_number(kind).is_some(), "{kind}");
    }
}
