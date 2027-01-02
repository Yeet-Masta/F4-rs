//! What the compass, the crosshair and the markers that float ask of the game, made up.

use std::{ffi::c_void, sync::Mutex};

use f4_oracle::game::Game;
use f4_ui::{
    hud::{
        compass,
        crosshair::{self, Aim, Lens, Spread},
        facts::{Camera, Facts, Screen},
        markers::{self, Area, Height, Icon, Kind, Marker, Place, View},
        modes::Mode,
    },
    names::Named,
};
use f4_world::ReferenceKey;
use glam::{Vec3, Vec4};
use proptest::prelude::*;

use super::{
    player::Replaced,
    world::{Address, World, call, get, lock, memory, set},
};

/// What our game knows about all this.
#[derive(Clone, Debug)]
pub struct Sights {
    pub compass: compass::Settings,
    pub crosshair: crosshair::Settings,
    pub markers: Vec<Marker>,
    /// The direction of the camera, and that of north in the player's cell.
    pub direction: [f32; 2],
    pub is_waiting: bool,
    pub is_first_person: bool,
    pub is_mounted: bool,
    pub spread: Option<Spread>,
    pub lens: Lens,
    pub view: View,
    pub area: Area,
}

pub const SCREEN_WIDTH: u32 = 1920;

impl Sights {
    /// Lets ours know it.
    pub fn give(&self, facts: &mut Facts) {
        let [heading, north] = self.direction;
        let (is_first_person, lens, view) = (self.is_first_person, self.lens, Some(self.view));
        facts.present.camera = Camera { heading, north, is_first_person, lens, view };
        facts.present.screen = Screen { width: SCREEN_WIDTH, area: self.area };
        (facts.present.spread, facts.present.is_mounted) = (self.spread, self.is_mounted);
        facts.present.shows_waiting = self.is_waiting;
        (facts.settings.compass, facts.settings.crosshair) = (self.compass, self.crosshair);
        facts.nearby.markers.clone_from(&self.markers);
    }
}

impl Default for Sights {
    fn default() -> Self {
        Self {
            compass: compass::Settings::default(),
            crosshair: crosshair::Settings::default(),
            markers: Vec::new(),
            direction: [0.0; 2],
            is_waiting: false,
            is_first_person: false,
            is_mounted: false,
            spread: None,
            lens: Lens { picture_width: SCREEN_WIDTH, field_of_view: 70.0 },
            view: view(0.0),
            area: Area { first: [0.0; 2], last: [1280.0, 720.0] },
        }
    }
}

/// What the functions below answer, and whether the cockpit is there.
static ANSWERS: Mutex<Option<(Sights, bool)>> = Mutex::new(None);

fn answer<R>(read: impl FnOnce(&Sights) -> R) -> R {
    read(&lock(&ANSWERS).as_ref().expect("somebody set the answers").0)
}

/// `TESObjectCELL::GetNorthRotation`
extern "win64" fn north(_: Address) -> f32 {
    answer(|sights| sights.direction[1])
}

/// `PlayerCamera::QCameraEquals`
extern "win64" fn camera_is(_: Address, state: u32) -> bool {
    assert_eq!(state, 0, "the number for the player's eyes");
    answer(|sights| sights.is_first_person)
}

/// `Actor::IsOnMount`
extern "win64" fn is_mounted(_: Address) -> bool {
    answer(|sights| sights.is_mounted)
}

/// `UI::IsMenuVisible`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn is_menu_visible(_: Address, menu: *const usize) -> bool {
    // SAFETY: the game gives a name.
    assert_eq!(super::world::text(unsafe { *menu }), "SitWaitMenu");
    answer(|sights| sights.is_waiting)
}

/// `Actor::GetAimModel`, whose result only the next two functions get.
extern "win64" fn aim_model(_: Address) -> usize {
    answer(|sights| usize::from(sights.spread.is_some()))
}

/// `AimModel::GetFireConeRadiusExtents`
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn spread_limits(_: usize, most: *mut f32, least: *mut f32) {
    let spread = answer(|sights| sights.spread).expect("there is an aim model");
    // SAFETY: the game gives two places for numbers.
    unsafe {
        most.write(spread.most);
        least.write(spread.least);
    }
}

/// `AimModel::GetFireConeRadius`
extern "win64" fn spread_now(_: usize) -> f32 {
    answer(|sights| sights.spread).expect("there is an aim model").now
}

/// `PowerArmorGeometry::GetPowerArmorShouldBeVisible`, with who wears power armor by the modes.
extern "win64" fn shows_cockpit(cockpit: Address) -> bool {
    let wears = lock(&ANSWERS).as_ref().is_some_and(|(_, wears)| *wears);
    wears && get::<bool>(cockpit, 0x15c)
}

/// Lets the game ask this, until it is dropped.
pub fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_403c_0960, north as *const c_void),
                (0x1_4124_e7f0, camera_is as *const c_void),
                (0x1_4002_4370, is_mounted as *const c_void),
                (0x1_4204_2070, is_menu_visible as *const c_void),
                (0x1_40e0_1600, aim_model as *const c_void),
                (0x1_4084_2c40, spread_limits as *const c_void),
                (0x1_4084_2f40, spread_now as *const c_void),
                (0x1_4127_aa80, shows_cockpit as *const c_void),
            ],
        )
    }
}

/// The objects of the game that have some of it.
pub struct Objects {
    /// The `HUDDataModel`, which has the markers.
    model: Address,
    camera: Address,
    /// The root of the world, which has the field of view.
    root: Address,
}

impl Objects {
    const MARKERS: usize = 0x1340;
    /// The game's variables for the settings that the player can change.
    const WISHES: [usize; 4] = [0x1_4375_f3c0, 0x1_4378_2760, 0x1_4378_25b0, 0x1_4375_fe98];
    /// How many pixels wide the picture and the screen are.
    const WIDTHS: [usize; 2] = [0x1_4654_1f68, 0x1_4654_1f70];

    pub fn new(world: &mut World) -> Self {
        let objects = Self { model: memory(0x1400), camera: memory(0x200), root: memory(0x200) };
        // The constructor of `CalculateCompassMarkersFunctor`.
        call!(0x1_40a3_bff0, (Address) -> Address, objects.markers());
        world.set_global(0x1_45a6_0a30, objects.model as u64);
        world.set_global(0x1_458c_eb28, objects.camera as u64);
        world.set_global(0x1_45aa_4358, objects.root as u64);
        for address in Self::WISHES.into_iter().chain(Self::WIDTHS) {
            // It gets its old value back with the world.
            // SAFETY: a setting or a number in the image.
            let value = unsafe { (address as *const u64).read_unaligned() };
            world.set_global(address, value);
        }
        for address in Self::WIDTHS {
            // SAFETY: a number in the image.
            unsafe { (address as *mut u32).write(SCREEN_WIDTH) };
        }
        set(world.player, 0xb8, memory(0x10));
        objects.tell(&Sights::default());
        objects
    }

    fn markers(&self) -> Address {
        self.model.wrapping_byte_add(Self::MARKERS)
    }

    /// Lets the modes say who wears power armor, and the game know all of this.
    pub fn prepare(&self, sights: &Sights, modes: &[Mode]) {
        *lock(&ANSWERS) = Some((sights.clone(), modes.contains(&Mode::PowerArmor)));
    }

    /// Changes what the game sees in its memory.
    pub fn tell(&self, sights: &Sights) {
        *lock(&ANSWERS) = Some((sights.clone(), false));
        set(self.camera, 0x194, sights.direction[0]);
        set(self.root, 0x15c, sights.lens.field_of_view);
        let [compass, crosshair, floating, alpha] = Self::WISHES;
        // SAFETY: settings and a number in the image.
        unsafe {
            (compass as *mut bool).write(sights.compass.strip.is_shown);
            (crosshair as *mut bool).write(sights.crosshair.is_shown);
            (floating as *mut bool).write(sights.compass.floating.is_shown);
            (alpha as *mut f32).write(sights.crosshair.alpha);
            (Self::WIDTHS[0] as *mut u32).write(sights.lens.picture_width);
        }
        // `HUDMenuUtils::CacheWorldToScreenMatrix`
        call!(0x1_40ae_2790, (Address), camera(&sights.view));
        // `CalculateCompassMarkersFunctor::ClearParamList`
        call!(0x1_40a3_c910, (Address), self.markers());
        for marker in &sights.markers {
            call!(0x1_40a3_d640, (Address, Address) -> u32, self.markers(), data(marker));
        }
    }
}

/// A `NiCamera` that sees this.
pub fn camera(view: &View) -> Address {
    let camera = memory(0x1a0);
    set(camera, 0x120, view.world_to_screen.map(|row| row.to_array()));
    set(camera, 0x184, view.port);
    camera
}

/// A `HUDMarkerData`.
fn data(marker: &Marker) -> Address {
    let (number, kind, known) = match marker.icon {
        Icon::Quest => (1_u32, None, 0_u32),
        Icon::QuestDoor => (2, None, 0),
        Icon::PlayerSet => (3, None, 0),
        Icon::Enemy => (4, None, 0),
        // The game never adds one of which nothing is known, and would not get on with it.
        Icon::Place(None) => unreachable!("places here are known"),
        Icon::Place(Some(place)) => (5, place.kind, 1 + u32::from(place.is_discovered)),
        Icon::EnemyTargeted => (6, None, 0),
        Icon::PowerArmor => (7, Some(Kind::PowerArmor), 0),
        Icon::Dogmeat => (8, Some(Kind::Dogmeat), 0),
        Icon::Companion => (9, Some(Kind::Companion), 0),
        Icon::Recon => (10, None, 0),
    };
    let kind = kind.map_or(90, |kind| Kind::ALL.iter().position(|other| *other == kind).unwrap());
    let height = match marker.height {
        Height::Below => 1_u32,
        Height::Level => 2,
        Height::Above => 3,
    };
    let data = memory(0x40);
    set(data, 0, handle(marker.target));
    set(data, 0x4, marker.position.to_array());
    set(data, 0x18, [marker.heading, marker.distance_squared, marker.distance]);
    set(data, 0x24, [number, height, known, kind as u32]);
    set(data, 0x34, [marker.floats, marker.is_hostile]);
    data
}

/// A number for a reference, which is the same for the same one.
fn handle(key: ReferenceKey) -> u32 {
    static KEYS: Mutex<Vec<ReferenceKey>> = Mutex::new(Vec::new());
    let mut keys = lock(&KEYS);
    let index = keys.iter().position(|other| *other == key).unwrap_or_else(|| {
        keys.push(key);
        keys.len() - 1
    });
    index as u32 + 1
}

/// Something with a marker. The numbers say which of a few references it is, and which icon.
#[derive(Clone, Debug)]
pub struct Seen {
    target: usize,
    icon: usize,
    place: Place,
    position: [f32; 3],
    floats: bool,
    is_hostile: bool,
}

impl Seen {
    /// Where quests lead to in the north, so far away.
    pub fn quests(distances: &[f32]) -> Vec<Self> {
        let place = Place { kind: None, is_discovered: false };
        let quest = |(target, distance): (usize, &f32)| Self {
            target,
            icon: 0,
            place,
            position: [0.0, *distance, 0.0],
            floats: false,
            is_hostile: false,
        };
        distances.iter().enumerate().map(quest).collect()
    }

    pub fn marker(&self, keys: &[ReferenceKey], settings: &markers::Settings) -> Marker {
        let icons = [
            Icon::Quest,
            Icon::QuestDoor,
            Icon::PlayerSet,
            Icon::Enemy,
            Icon::Place(Some(self.place)),
            Icon::EnemyTargeted,
            Icon::PowerArmor,
            Icon::Dogmeat,
            Icon::Companion,
            Icon::Recon,
        ];
        let position = Vec3::from(self.position);
        let target = markers::Target { reference: keys[self.target], position, shown_at: position, is_passage: false };
        let viewer = markers::Viewer { position: Vec3::ZERO, north: 0.0 };
        let marker = Marker::new(&target, icons[self.icon], &viewer, settings);
        Marker { floats: self.floats, is_hostile: self.is_hostile, ..marker }
    }
}

/// How many references there are with markers.
pub const TARGETS: usize = 8;

pub fn any_seen() -> impl Strategy<Value = Seen> {
    let kind = prop::sample::select(vec![Kind::Vault, Kind::City, Kind::Farm, Kind::PointOfInterest]);
    let place = (kind, any::<bool>()).prop_map(|(kind, is_discovered)| Place { kind: Some(kind), is_discovered });
    // Many are so near that one sees how far it is, and that they float.
    let position = prop_oneof![
        prop::array::uniform3(-1_800.0..1_800.0_f32),
        prop::array::uniform3(-12_000.0..12_000.0_f32),
        prop::array::uniform3(-600.0..600.0_f32)
    ];
    let icon = prop_oneof![3 => 0..3_usize, 2 => Just(4_usize), 2 => 3..10_usize];
    (0..TARGETS, icon, place, position, any::<bool>(), prop::bool::weighted(0.3)).prop_map(
        |(target, icon, place, position, floats, is_hostile)| Seen {
            target,
            icon,
            place,
            position,
            floats,
            is_hostile,
        },
    )
}

pub fn any_aim() -> impl Strategy<Value = Aim> {
    prop::sample::select(vec![
        Aim::Holstered,
        Aim::Melee,
        Aim::Fists,
        Aim::Gun,
        Aim::Gun,
        Aim::Gun,
        Aim::Sights,
        Aim::Scope,
        Aim::Command,
        Aim::Activate,
    ])
}

/// The game's number for it, a `CrosshairMode`.
pub fn number(aim: Aim) -> u32 {
    match aim {
        Aim::Holstered => 1,
        Aim::Melee => 2,
        Aim::Fists => 3,
        Aim::Gun => 4,
        Aim::Sights => 5,
        Aim::Scope => 6,
        Aim::Command => 7,
        Aim::Activate => 8,
    }
}

/// Up to some 15 degrees, and mostly within its limits.
pub fn any_spread() -> impl Strategy<Value = Spread> {
    (0.0..0.12_f32, 0.0..0.15_f32, -0.25..1.25_f32).prop_map(|(least, more, share)| Spread {
        least,
        most: least + more,
        now: (least + more * share).max(0.0),
    })
}

/// A camera at the player that looks into this direction.
pub fn view(direction: f32) -> View {
    let (sine, cosine) = direction.sin_cos();
    View {
        world_to_screen: [
            Vec4::new(cosine * 1.4, -sine * 1.4, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 2.5, -30.0),
            Vec4::new(sine * 1.01, cosine * 1.01, 0.0, -15.0),
            Vec4::new(sine, cosine, 0.0, 0.0),
        ],
        port: [0.0, 1.0, 1.0, 0.0],
    }
}
