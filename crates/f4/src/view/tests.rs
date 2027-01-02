//! Walks through the owner's game, drawn without a window.

use std::{collections::BTreeMap, env, fs, path::PathBuf, process};

use f4_world::ReferenceKey;

use super::*;
use crate::view::script::{Step, follow};

/// A folder without any settings, so that the tests are the same for everybody.
struct NoSettings(PathBuf);

impl NoSettings {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("f4-view-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for NoSettings {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

/// Plays from a cell on, or from a place in it, and does something with the game and its pictures.
fn play<R>(
    name: &str,
    (cell, from): (&str, Option<[f32; 5]>),
    action: impl FnOnce(&mut Running, &mut Windowless<'_, '_, '_, '_>) -> R,
) -> R {
    let folder = NoSettings::new(name);
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../private/data");
    let options = Options {
        data: Some(data.into()),
        settings: Some(folder.0.clone()),
        plugins: Some(folder.0.clone()),
        language: None,
    };
    let wish = Wish { options, cell, from, hour: None, guest: None };
    without_window(&mut Vec::new(), &wish, |_, running, screen| Ok(action(running, screen))).unwrap()
}

/// What is around the player, by cell: the numbers of things in the world, and how much of what there is to draw.
type Around = BTreeMap<Place, (Vec<FormId>, [usize; 9])>;

fn around(running: &Running, screen: &Windowless<'_, '_, '_, '_>) -> Around {
    let cells = &running.engine.cells;
    let is_loaded = |place| cells.nearby().is_loaded(place);
    assert!(screen.viewer.places().all(is_loaded), "the viewer keeps a cell that is gone");
    let seen = screen.viewer.census().into_iter().map(|(place, drawn)| {
        let id = |&key: &ReferenceKey| running.engine.references.get(key).map(|reference| reference.id());
        let mut things: Vec<_> = cells.contents(place).iter().filter_map(id).collect();
        things.sort_unstable();
        (place, (things, drawn))
    });
    seen.collect()
}

/// The place and the angles that a viewpoint has, as one names them on the command line.
fn place_of(running: &Running) -> [f32; 5] {
    let Viewpoint { place, heading, pitch } = running.viewpoint;
    [place.x, place.y, place.z, heading.to_degrees(), pitch.to_degrees()]
}

/// Lets time go on until everything around the player is there. Outside, they go to the middle of the square that they
/// are in, as the cells only follow half a cell behind a border.
fn arrive(running: &mut Running, screen: &mut Windowless<'_, '_, '_, '_>) {
    if running.engine.cells.nearby().room().is_none() {
        let place = &mut running.viewpoint.place;
        let middle = (place.truncate() / Cell::SIZE).floor() + 0.5;
        *place = (middle * Cell::SIZE).extend(place.z);
    }
    /// One cell comes or goes in each frame, and there can be a whole grid of them.
    const FRAMES: f32 = 1.0;
    follow(&mut std::io::sink(), &[Step::Hold(FRAMES, Vec::new())], running, screen, Path::new("")).unwrap();
    screen.viewer.wait();
}

#[test]
#[ignore = "needs the owner's game files and a graphics card with Vulkan"]
fn who_walks_over_borders_has_the_same_around_them_as_who_begins_there() {
    let steps = script::read("look 120 0\nhold 2 W Shift\nlook 200 0\nhold 2.5 W Shift").unwrap();
    let (walked, place) = play("walks", ("SanctuaryExt", None), |running, screen| {
        let before = around(running, screen);
        follow(&mut std::io::sink(), &steps, running, screen, Path::new("")).unwrap();
        arrive(running, screen);
        let after = around(running, screen);
        assert!(before.keys().filter(|place| !after.contains_key(place)).count() >= 10, "that was not far");
        (after, place_of(running))
    });
    assert_eq!(walked.len(), 25);
    let begun = play("begins", ("SanctuaryExt", Some(place)), |running, screen| around(running, screen));
    assert_eq!(walked, begun);
}

#[test]
#[ignore = "needs the owner's game files and a graphics card with Vulkan"]
fn nothing_of_a_room_is_left_behind_its_door() {
    play("doors", ("ConcordMuseum01", None), |running, screen| {
        let inside = around(running, screen);
        assert_eq!(inside.len(), 1);
        let (out, back) = doors_outside(running);
        for (door, is_outside) in [(out, true), (back, false)] {
            stand_before(door, running);
            let steps = script::read("hold 0.05 E\nhold 0.05").unwrap();
            follow(&mut std::io::sink(), &steps, running, screen, Path::new("")).unwrap();
            arrive(running, screen);
            let here = around(running, screen);
            assert_eq!(running.engine.cells.nearby().room().is_none(), is_outside);
            if is_outside {
                assert_eq!(here.len(), 25);
                assert!(here.keys().all(|place| matches!(place, Place::Square(..))));
            } else {
                assert_eq!(here, inside);
            }
        }
    });
}

/// The door nearest to the player that leads out of their room, and the door on its other side.
fn doors_outside(running: &Running) -> (ReferenceKey, ReferenceKey) {
    let (references, cells) = (&running.engine.references, &running.engine.cells);
    let here = cells.nearby().room().map(Place::Room);
    let doors = references.extra.doors.keys().filter(|&key| cells.place(key) == here).filter_map(|key| {
        let door = references.get(key).filter(|door| !door.is_disabled())?;
        let other = references.other_door(key)?;
        let leads_out = matches!(cells.place(other), Some(Place::Square(..)));
        leads_out.then(|| (door.position.distance(running.viewpoint.place), key, other))
    });
    let (_, door, other) = doors.min_by(|(one, ..), (other, ..)| one.total_cmp(other)).unwrap();
    (door, other)
}

/// Brings the player before a door, so that they look at it.
fn stand_before(door: ReferenceKey, running: &mut Running) {
    let door = running.engine.references.get(door).unwrap().position;
    let place = door + glam::Vec3::new(0.0, -100.0, Viewpoint::HEIGHT);
    running.viewpoint = Viewpoint { place, heading: 0.0, pitch: 0.0 };
}
