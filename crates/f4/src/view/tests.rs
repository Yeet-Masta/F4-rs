//! Pictures of the owner's rooms with and without what walls hide.

use std::{
    collections::{BTreeMap, HashSet},
    env,
    fmt::Write as _,
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, GroupKind, Item, Items};
use f4_forms::{form::FormType, load_order::Plugin, navigation::Navigation, navmesh::NavMesh, record::Origin};
use glam::Vec3;

use super::*;

/// Places where pictures had holes, with the angles in radians: two with thin things on a floor that one sees through narrow
/// gaps, one beside the cone of a lamp, and one at a door that stands open in its file.
const HARD: [(&str, [f32; 5]); 4] = [
    ("HestersRobotics01", [-735.2807, 1657.8878, 110.333_336, 3.164_378_6, 0.211_668_22]),
    ("HestersRobotics01", [-423.641_08, 501.6492, 110.737_53, 5.117_645_7, -0.100_529_94]),
    ("FortStrong01", [1568.8965, 477.6039, 110.0, 1.910_890_5, -0.155_311_21]),
    ("ArcjetSystems01", [2401.5923, -1053.6346, 496.1077, 2.258_887_8, 0.038_838_923]),
];

/// The folder is `private/data`, or the one that `F4_DATA` names.
fn folder() -> PathBuf {
    let usual = || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/data");
    env::var_os("F4_DATA").map_or_else(usual, PathBuf::from)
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

/// Draws a room from some places with and without what walls hide.
fn compare(game: &Game, card: &Card, room: &Form<Cell>, places: &[Viewpoint], outcome: &mut Outcome) {
    const SIZE: [u32; 2] = [320, 180];
    /// So much later than the last picture, the eye is used to the light of this one.
    const LATER: f32 = 1e9;
    let scene = Scene::new(game, room).unwrap();
    let Some((first, _)) = places.split_first().filter(|_| scene.map.is_some()) else { return };
    let (first, moment) = (first.camera(SIZE), scene.moment(NOON).unwrap());
    let (mut library, things, mut clouds, lights) = collect(&mut io::sink(), game, &scene, card, &first).unwrap();
    clouds.settle(first.position, moment.wind);
    let package = shaders(&library).unwrap();
    let groups = read_shaders(&package).unwrap();
    let mut canvas = Canvas::new(card, &groups, SIZE).unwrap();
    let ready = canvas.prepare(&mut library, &things);
    let colors = library.color_table(moment.image_space.colors.as_deref());
    outcome.rooms += 1;
    for viewpoint in places {
        let view = viewpoint.camera(SIZE);
        let Some(sight) = scene.sight(&view) else {
            outcome.from_walls += 1;
            continue;
        };
        let mut draw = |sight, time: &mut Duration| {
            let (view, lights, moment, clouds, colors) = (&view, &lights, &moment, &clouds, &colors);
            let shot = Shot { view, sight, lights, moment, seconds: 0.0, passed: LATER, clouds, colors };
            let begin = Instant::now();
            let (commands, drawn) = canvas.draw(&mut library, &things, &ready, &shot).unwrap();
            let drawn = card::Picture::read(&card.device, &card.queue, commands, &drawn).unwrap();
            *time += begin.elapsed();
            (drawn.pixels, canvas.left_out)
        };
        let [time_without, time_with] = &mut outcome.time;
        let (expected, nothing) = draw(None, time_without);
        assert_eq!(nothing, LeftOut::default());
        let (pixels, left_out) = draw(Some(&sight), time_with);
        outcome.pictures += 1;
        outcome.lamps += lights.lamps.len();
        outcome.left_out.parts += left_out.parts;
        outcome.left_out.lamps += left_out.lamps;
        outcome.left_out.clouds += left_out.clouds;
        let different = expected.iter().zip(&pixels).filter(|(a, b)| a != b).count();
        if different > 0 {
            writeln!(outcome.different, "{different} pixels in {:?} ({}) from {viewpoint}", room.name, room.id)
                .unwrap();
        }
    }
}

/// With `F4_ALL_ROOMS`, this looks at all rooms that have a map, and needs hours on a processor. It can have a number, to
/// look at only one room of so many.
///
/// A few pictures may differ then: where a room has holes, or one sees the back of a wall that is not drawn, the map says
/// that there is a wall.
#[test]
#[ignore = "needs the game's files"]
fn walls_hide_only_what_nobody_sees() {
    const ALL: &str = "F4_ALL_ROOMS";
    /// From how many places to look in each room, if all have their turn. More need more memory maps than a process may
    /// have on most systems, as the processor draws.
    const PLACES: usize = 3;
    /// One in so many pictures may differ.
    const RARE: usize = 25;

    let game = Game::load(&folder()).unwrap();
    let card = Card::new(InstanceDescriptor::new_without_display_handle()).unwrap();
    let mut outcome = Outcome::default();
    if let Ok(step) = env::var(ALL) {
        let mut rooms: Vec<_> = game.forms.cells.iter().filter(|cell| cell.data.is_room()).collect();
        rooms.sort_by_key(|room| room.id);
        rooms.retain(|room| room.data.visibility.date != 0);
        for room in rooms.iter().step_by(step.parse().unwrap_or(1).max(1)) {
            compare(&game, &card, room, &viewpoints(&game, room.id, PLACES), &mut outcome);
        }
        println!("{outcome:#?}");
        assert!(outcome.different.lines().count() * RARE <= outcome.pictures, "{outcome:#?}");
        return;
    }
    for (name, [x, y, z, heading, pitch]) in HARD {
        let room = game.forms.named(Name::new(name)).and_then(|id| game.forms.cells.get(id)).unwrap();
        let mut places = vec![Viewpoint { place: Vec3::new(x, y, z), heading, pitch }];
        places.extend(viewpoints(&game, room.id, 1));
        compare(&game, &card, room, &places, &mut outcome);
    }
    assert_eq!(outcome.pictures, 2 * HARD.len(), "{outcome:#?}");
    assert_eq!(outcome.different, "", "{outcome:#?}");
    let LeftOut { parts, lamps, .. } = outcome.left_out;
    assert!(parts > 0 && lamps * 4 > outcome.lamps, "{outcome:#?}");
}
