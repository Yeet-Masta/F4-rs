//! Which region the weather of a place comes from.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_forms::{Link, cell::Cell, form::FormId, region::Region};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_world::weather::Course;
use glam::Vec2;

use super::records::Records;

/// Items of a list of the game, with the address of the next one.
type Nodes = Vec<[usize; 2]>;

static mut REGIONS: usize = 0;

/// Stands for `TESObjectCELL::GetRegionList`.
unsafe extern "win64" fn regions_of_cell() -> usize {
    // SAFETY: the test sets it while it holds the lock of the game, which calls this from the same thread.
    unsafe { REGIONS }
}

/// Takes the music out of a region of the game, as the number of a form stands there, and not its address.
fn forget_music(game: &Game, region: usize) {
    const ENTRIES: usize = 0x20;
    const SOUND: u32 = 7;
    const MUSIC: usize = 0x10;
    // SAFETY: the signature of `TESRegionDataList::Find`, and the fields of a region and of its entry for sound.
    unsafe {
        let entries = *((region + ENTRIES) as *const usize);
        let find: unsafe extern "win64" fn(usize, u32) -> usize = game.function(0x14028da80);
        let sound = if entries == 0 { 0 } else { find(entries, SOUND) };
        if sound != 0 {
            ((sound + MUSIC) as *mut usize).write(0);
        }
    }
}

/// The region that the game finds for a place in a cell outside.
fn original(game: &Game, records: &Records, cell: &Cell, place: Vec2) -> Option<FormId> {
    /// In a region and in a cell.
    const WORLD: usize = 0x30;
    const WORLD_OF_CELL: usize = 0xc8;
    /// In what the game finds.
    const WEATHER_REGION: usize = 0x30;
    let mut nodes: Nodes = Vec::with_capacity(cell.regions.len());
    for region in cell.regions.iter().rev() {
        let next = nodes.last().map_or(0, |node| node.as_ptr() as usize);
        nodes.push([records.address(region.id), next]);
        let world = records.forms.get(*region).unwrap().data.world.map_or(0, |world| world.id.0 as usize);
        // SAFETY: the address of a region, which has its world there. Any number is fine, as only equality counts.
        unsafe { ((records.address(region.id) + WORLD) as *mut usize).write(world) };
    }
    // The list begins behind a pointer to functions.
    let mut list = Memory::new();
    list.set(8, nodes.last().copied().unwrap_or_default());
    let mut original = Memory::new();
    original.set(WORLD_OF_CELL, cell.world.map_or(0, |world| world.id.0 as usize));
    let mut found = Memory::new();
    // SAFETY: the signature of `DetermineRegionStateFromLocation`, and a list that lives until it is over.
    unsafe {
        (&raw mut REGIONS).write(list.address());
        let find: unsafe extern "win64" fn(*mut Memory, *const [f32; 3], *mut Memory) = game.function(0x140f01e40);
        find(&raw mut *original, &[place.x, place.y, 0.0], &raw mut *found);
    }
    records.id(found.get(WEATHER_REGION))
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn places_have_the_weather_of_the_same_region() {
    const PLACES: usize = 40_000;
    let mut game = game();
    let records = Records::new(&mut game);
    // SAFETY: both have the signature of what they stand for. What does nothing gives the place of the cell, which only
    // matters for the border of the world.
    unsafe {
        game.replace(0x1403b4bb0, regions_of_cell as *const c_void);
        game.replace(0x1403b10f0, nothing as *const c_void);
    }
    for &id in &Records::ids(records.forms.regions.iter()) {
        forget_music(&game, records.address(id));
    }
    let mut random = Random::new(5);
    let regions: Vec<_> = records.forms.regions.iter().filter(|region| !region.data.areas.is_empty()).collect();
    let mut count = 0;
    for _ in 0..PLACES {
        // A place in the box around an area, and regions of its world that may be there.
        let region = regions[random.below(regions.len() as u32) as usize];
        let area = &region.data.areas[random.below(region.data.areas.len() as u32) as usize];
        let corners = || area.corners.iter().copied().map(Vec2::from);
        let (least, most) = (corners().reduce(Vec2::min).unwrap(), corners().reduce(Vec2::max).unwrap());
        let mut place = Vec2::new(random.between(least.x, most.x), random.between(least.y, most.y));
        if random.below(10) == 0 {
            // At the height of a corner, or right above or below one.
            place.y = area.corners[random.below(area.corners.len() as u32) as usize][1];
        }
        let mut cell = Cell::default();
        cell.world = region.data.world.map(|world| Link::new(world.id));
        let is_near =
            |other: &&&f4_forms::Form<Region>| other.data.world.map(|w| w.id) == region.data.world.map(|w| w.id);
        let mut others: Vec<_> = regions.iter().filter(is_near).map(|region| Link::<Region>::new(region.id)).collect();
        // Some other order for each place.
        for place in (1..others.len()).rev() {
            others.swap(place, random.below(place as u32 + 1) as usize);
        }
        others.extend(regions.first().map(|region| Link::new(region.id)).filter(|other| !others.contains(other)));
        cell.regions = others;
        let mut course = Course::default();
        course.enter(&cell, place, &records.forms);
        let ours = course.outside_region.map(|region| region.id);
        assert_eq!(ours, original(&game, &records, &cell, place), "{place} near {:?}", region.id);
        count += usize::from(ours.is_some());
    }
    assert!((PLACES / 10..PLACES).contains(&count), "{count} places have a region");
}
