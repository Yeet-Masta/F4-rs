//! What walls hide, and pictures of the owner's rooms with and without it.

use std::{
    collections::{BTreeMap, HashSet},
    env,
    f32::consts::FRAC_PI_2,
    fmt::Write as _,
    time::{Duration, Instant},
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{self, GroupKind, Item, Items};
use f4_forms::{
    Form, FormId, FormType, Link, cell::Cell, load_order::Plugin, navigation::Navigation, navmesh::NavMesh,
    record::Origin,
};
use f4_game::{Game as Running, Viewpoint};
use f4_gameplay::camera::Eye;
use f4_render::light::LampShape;
use f4_world::cells::Place;
use glam::Mat3;

use super::*;
use crate::view::{
    camera::camera,
    load::Game,
    script::{Keys, Windowless},
    tests::{NoSettings, play},
};

/// Places where pictures had holes, with the angles in radians: through a narrow gap to something thin on a floor, in a
/// corner, and in the light of a cone from far away.
const HARD: [(&str, [f32; 5]); 3] = [
    ("HestersRobotics01", [-735.2807, 1657.8878, 110.333_336, 3.164_378_6, 0.211_668_22]),
    ("FaneuilHall01", [4918.0, 1660.0, 4282.0, 0.209, -0.035]),
    ("GoodneighborWarehouse03", [1396.639, 77.849_495, 110.75, 1.934_406_5, -0.090_705_305]),
];

#[test]
fn lamps_reach_as_far_as_they_shine() {
    let place = Vec3::new(100.0, 200.0, 300.0);
    let of = |shape| reach(&Lamp { position: place, radius: 50.0, shape, ..Lamp::default() });
    assert_eq!(of(LampShape::Ball), Bounds { low: place - 50.0, high: place + 50.0 });
    let (middle, half_size) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, 5.0, 6.0));
    let placed = of(LampShape::Box { middle, half_size, rotation: Mat3::IDENTITY });
    assert_eq!(placed, Bounds { low: middle - half_size, high: middle + half_size });
    // It shines to the east, as far to each side as ahead, and the game's cones have flat sides outside of the round one.
    let Bounds { low, high } = of(LampShape::Cone { angle: FRAC_PI_2, power: 1.0 });
    assert!((low.x - 100.0).abs() < 1.0 && (high.x - 150.0).abs() < 1e-3, "{low} {high}");
    assert!(low.y < 150.0 && high.y > 250.0 && low.y > 100.0 && high.y < 300.0, "{low} {high}");
}

#[test]
fn what_has_no_known_box_is_drawn() {
    let view = camera(&Eye::default(), 80.0, [100, 100]);
    let mut hidden = Hidden::new(&view, None);
    assert!(hidden.shows_solid(None));
    assert_eq!(hidden.left_out, LeftOut::default());
}

/// The navigation meshes of a room.
fn meshes(game: &Game, room: FormId) -> Vec<NavMesh> {
    fn visit(items: Items<'_>, plugin: &Plugin, room: FormId, found: &mut BTreeMap<FormId, NavMesh>) {
        for item in items {
            match item.unwrap() {
                Item::Group(group) => {
                    let has_it = match group.kind {
                        GroupKind::Type(tag) => tag == Cell::TAG,
                        GroupKind::InteriorBlock(_) | GroupKind::InteriorSubBlock(_) => true,
                        GroupKind::Cell(id) | GroupKind::CellTemporary(id) => plugin.form_id(id) == room,
                        _ => false,
                    };
                    if has_it {
                        visit(group.items, plugin, room, found);
                    }
                }
                Item::Record(record) if record.tag == Navigation::TAG => {
                    let (form, _) = Form::<Navigation>::read(&record, Origin { plugin, texts: None }, None).unwrap();
                    found.extend(form.data.mesh.map(|mesh| (form.id, *mesh)));
                }
                Item::Record(_) => {}
            }
        }
    }
    let mut found = BTreeMap::new();
    for (plugin, data) in game.plugins() {
        visit(plugin::read(data).unwrap().1, plugin, room, &mut found);
    }
    found.into_values().collect()
}

/// Places where a player can stand, in turn in doorways, in the open, and at walls.
fn viewpoints(game: &Game, room: FormId, count: usize) -> Vec<Viewpoint> {
    /// How high eyes are, and how much room there has to be above them.
    const EYES: f32 = 110.0;
    const ABOVE: f32 = 20.0;
    /// How near one comes to a wall.
    const NEAR: f32 = 20.0;
    /// Stands for the triangle beside an edge where there is none.
    const WALL: u16 = u16::MAX;
    let [mut in_doorways, mut in_the_open, mut at_walls] = [const { Vec::new() }; 3];
    for mesh in meshes(game, room) {
        let doors: HashSet<_> = mesh.doors.iter().map(|door| usize::from(door.triangle)).collect();
        for (number, triangle) in mesh.triangles.iter().enumerate() {
            let corners = triangle.vertices.map(|corner| Vec3::from_array(mesh.vertices[usize::from(corner)]));
            let middle = corners.iter().sum::<Vec3>() / 3.0;
            let eyes = Vec3::Z * EYES.min(triangle.height - ABOVE);
            if doors.contains(&number) { &mut in_doorways } else { &mut in_the_open }.push(middle + eyes);
            for edge in (0..3).filter(|&edge| triangle.neighbors[edge] == WALL) {
                let wall = (corners[edge] + corners[(edge + 1) % 3]) * 0.5;
                at_walls.push(wall + (middle - wall).clamp_length_max(NEAR) + eyes);
            }
        }
    }
    let mut random = Random::new(room.0);
    let kinds: Vec<_> = [in_doorways, in_the_open, at_walls].into_iter().filter(|places| !places.is_empty()).collect();
    let mut view = |places: &Vec<Vec3>| {
        let place = places[random.below(places.len() as u32) as usize];
        Viewpoint { place, heading: random.angle(), pitch: random.between(-0.4, 0.4) }
    };
    let count = if kinds.is_empty() { 0 } else { count };
    kinds.iter().cycle().take(count).map(&mut view).collect()
}

/// What came out of comparing pictures.
#[derive(Debug, Default)]
struct Outcome {
    rooms: usize,
    pictures: usize,
    from_walls: usize,
    left_out: LeftOut,
    /// What would have been drawn in all of the pictures: lamps, as the other numbers depend on where one looks.
    lamps: usize,
    /// How long it took without and with leaving things out.
    time: [Duration; 2],
    /// The pictures that are not the same.
    different: String,
}

/// Goes to a room, and draws it from some places with and without what walls hide.
fn compare(
    running: &mut Running,
    screen: &mut Windowless<'_, '_, '_, '_>,
    (room, places): (FormId, &[Viewpoint]),
    outcome: &mut Outcome,
) {
    let Some(&first) = places.first() else { return };
    running.go_to(Place::Room(Link::new(room)), first);
    let mut draw = |from: Viewpoint, screen: &mut Windowless<'_, '_, '_, '_>| {
        running.put(from);
        let begin = Instant::now();
        // No time goes by, so that smoke and the eye's adaption to the light stay as they are.
        running.frame(0.0, &mut Keys::default(), screen).unwrap();
        (screen.read().unwrap().pixels, screen.viewer.left_out(), begin.elapsed())
    };
    draw(first, screen);
    if screen.viewer.walls.is_none() {
        return;
    }
    outcome.rooms += 1;
    for &from in places {
        let (pixels, left_out, with) = draw(from, screen);
        let Some(left_out) = left_out else {
            outcome.from_walls += 1;
            continue;
        };
        let walls = screen.viewer.walls.take();
        let (expected, nothing, without) = draw(from, screen);
        screen.viewer.walls = walls;
        assert_eq!(nothing, None);
        outcome.time[0] += without;
        outcome.time[1] += with;
        outcome.pictures += 1;
        outcome.lamps += screen.viewer.lamps();
        outcome.left_out.parts += left_out.parts;
        outcome.left_out.lamps += left_out.lamps;
        outcome.left_out.clouds += left_out.clouds;
        let different = expected.iter().zip(&pixels).filter(|(a, b)| a != b).count();
        if different > 0 {
            writeln!(outcome.different, "{different} pixels in {room} from {from}").unwrap();
        }
    }
}

/// With `F4_ALL_ROOMS`, this looks at all rooms that have a map, which takes more than an hour without a graphics card. The
/// variable can be a number, to look at only one room of so many.
///
/// A few pictures may differ then: where a room has holes, or one sees the back of a wall that is not drawn, the map says
/// that there is a wall.
#[test]
#[ignore = "needs the owner's game files"]
fn walls_hide_only_what_nobody_sees() {
    const ALL: &str = "F4_ALL_ROOMS";
    /// From how many places to look in each room, if all have their turn. More need more memory maps than a process may
    /// have on most systems, as the processor draws.
    const PLACES: usize = 3;
    /// One in so many pictures may differ.
    const RARE: usize = 100;

    /// The size of the pictures.
    const SIZE: [u32; 2] = [320, 180];

    let all: Option<Vec<_>> = env::var(ALL).ok().map(|step| {
        let game = Game::load(&NoSettings::new("rooms-with-walls").options()).unwrap();
        let mut rooms: Vec<_> = game.forms.cells.iter().filter(|cell| cell.data.is_room()).collect();
        rooms.sort_by_key(|room| room.id);
        rooms.retain(|room| room.data.visibility.date != 0);
        let some = rooms.iter().step_by(step.parse().unwrap_or(1).max(1));
        some.map(|room| (room.id, viewpoints(&game, room.id, PLACES))).collect()
    });
    let mut outcome = Outcome::default();
    play("walls", (HARD[0].0, None), |running, screen| {
        screen.viewer.resize(SIZE);
        if let Some(rooms) = &all {
            for (room, places) in rooms {
                compare(running, screen, (*room, places), &mut outcome);
            }
            return;
        }
        for (name, [x, y, z, heading, pitch]) in HARD {
            let room = running.engine.forms.named(Name::new(name)).unwrap();
            let place = Viewpoint { place: Vec3::new(x, y, z), heading, pitch };
            compare(running, screen, (room, &[place]), &mut outcome);
        }
    });
    println!("{outcome:#?}");
    if all.is_some() {
        assert!(outcome.different.lines().count() * RARE <= outcome.pictures);
        return;
    }
    assert_eq!(outcome.pictures, HARD.len());
    assert_eq!(outcome.different, "");
    let LeftOut { parts, lamps, .. } = outcome.left_out;
    assert!(parts > 0 && lamps * 4 > outcome.lamps);
}
