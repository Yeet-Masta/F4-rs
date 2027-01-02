//! Pictures and panels of made-up worlds. Commands themselves are tested with the table of the game, in `f4-oracle`.

use std::{mem, sync::Arc, time::Duration};

use f4_core::{
    crc::crc32,
    debug::{Color, Line},
    maths::Transform,
};
use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Plugin, Slot},
    navigation::{Border, Navigation},
    navmesh::{DoorTriangle, NavMesh, Triangle},
};
use f4_physics::{
    Body, Bounds, Filter, Layers, Material, Motion, Physics as _, Pose, Shape, System,
    body::{Damping, Mass, TopSpeed},
    engine::Space,
    shape::{Heights, Mesh, Triangle as SolidTriangle},
};
use f4_world::{Reference, ReferenceKey, cells::Place};
use glam::{Vec2, Vec3};

use super::{
    Node, PanelKind, PictureKind, ShownNodes, Sights, Solid, Times, Tools, WarningKind, Way, panels, picture,
    pictures::{draw_border, draw_mesh},
};
use crate::Engine;

const PLAYER: FormId = FormId(0x14);
const CHEST: FormId = FormId(0xff00_0001);

const RED: Color = Color { red: 1.0, green: 0.0, blue: 0.0, opacity: 1.0 };
const GREEN: Color = Color { green: 1.0, red: 0.0, ..RED };
const BLUE: Color = Color { red: 0.0, green: 0.4, blue: 1.0, opacity: 1.0 };
const YELLOW: Color = Color { green: 1.0, ..RED };
const WHITE: Color = Color { blue: 1.0, ..YELLOW };

/// Everything that the test says.
#[derive(Default)]
struct Known {
    solid: Option<Solid>,
    nodes: Vec<Node>,
    ways: Vec<Way>,
    way: Option<Vec<Vec3>>,
}

impl Sights for Known {
    fn solid(&self, _: f4_physics::BodyKey) -> Option<Solid> {
        self.solid.clone()
    }

    fn nodes(&self, _: ReferenceKey) -> Vec<Node> {
        self.nodes.clone()
    }

    fn navigation_mesh(&self, _: Link<Navigation>) -> Option<Arc<NavMesh>> {
        None
    }

    fn ways(&self) -> Vec<Way> {
        self.ways.clone()
    }

    fn way(&self, _: ReferenceKey, _: ReferenceKey) -> Option<Vec<Vec3>> {
        self.way.clone()
    }
}

/// The player at the origin, and a chest 100 units to the east that is turned to look west.
fn world() -> (Engine, [ReferenceKey; 2]) {
    let mut engine = Engine::default();
    let player = engine.references.add(Reference::actor(PLAYER)).unwrap();
    let mut chest = Reference::object(CHEST);
    chest.position = Vec3::new(100.0, 0.0, 0.0);
    chest.angle.z = 90_f32.to_radians();
    let chest = engine.references.add(chest).unwrap();
    (engine, [player, chest])
}

fn lines(engine: &Engine, sights: &Known) -> Vec<Line> {
    picture(engine, sights).world.lines
}

fn panel(engine: &Engine, sights: &Known) -> Vec<String> {
    let mut all = panels(engine, sights);
    assert_eq!(all.len(), 1);
    all.remove(0).lines
}

#[test]
fn nothing_is_shown_that_nobody_wants_to_see() {
    let (engine, _) = world();
    assert_eq!(picture(&engine, &Known::default()), super::Picture::default());
    assert_eq!(panels(&engine, &Known::default()), []);
}

#[test]
fn the_safe_zone_is_85_percent_of_the_screen() {
    let (mut engine, _) = world();
    engine.tools.toggle_picture(PictureKind::SafeZone);
    let screen = picture(&engine, &Known::default()).screen;
    assert_eq!(screen.len(), 4);
    for axis in [0, 1] {
        let ends = screen.iter().flatten().map(|end: &Vec2| end[axis]);
        let (low, high) = ends.fold((1.0_f32, 0.0_f32), |(low, high), at| (low.min(at), high.max(at)));
        assert!((low - 0.075).abs() < 1e-6 && (high - 0.925).abs() < 1e-6, "{low} {high}");
    }
    assert!(!engine.tools.toggle_picture(PictureKind::SafeZone));
}

#[test]
fn axes_turn_with_the_thing_and_pivots_do_not() {
    let (mut engine, _) = world();
    engine.tools.axes.insert(CHEST);
    let axes = lines(&engine, &Known::default());
    // Each arrow is a line with a head of four. Angles of the game go clockwise: its y axis looks east.
    let tips: Vec<_> = axes.chunks(5).map(|arrow| (arrow[0].ends[1], arrow[0].color)).collect();
    let expected =
        [(Vec3::new(100.0, -50.0, 0.0), RED), (Vec3::new(150.0, 0.0, 0.0), GREEN), (Vec3::new(100.0, 0.0, 50.0), BLUE)];
    for ((tip, color), (expected, expected_color)) in tips.into_iter().zip(expected) {
        assert!(tip.distance(expected) < 1e-3, "{tip}, not {expected}");
        assert_eq!(color, expected_color);
    }

    engine.tools.axes.clear();
    engine.tools.pivots.insert(CHEST);
    let pivot = lines(&engine, &Known::default());
    assert_eq!(pivot.len(), 3);
    assert!(pivot.iter().all(|line| line.color == YELLOW && line.ends[0].midpoint(line.ends[1]).x == 100.0));
}

#[test]
fn ways_are_green_and_missing_ones_red() {
    let (mut engine, _) = world();
    engine.tools.ways_from_player.insert(CHEST);
    let straight = lines(&engine, &Known::default());
    assert_eq!((straight[0].ends, straight[0].color), ([Vec3::ZERO, Vec3::new(100.0, 0.0, 0.0)], RED));
    engine.tools.ways_to_player = mem::take(&mut engine.tools.ways_from_player);
    assert_eq!(lines(&engine, &Known::default())[0].ends, [Vec3::new(100.0, 0.0, 0.0), Vec3::ZERO]);

    let corners = vec![Vec3::ZERO, Vec3::Y, Vec3::X];
    let way = lines(&engine, &Known { way: Some(corners), ..Known::default() });
    // Two parts, and a star at the goal.
    assert_eq!(way.len(), 5);
    assert_eq!((way[1].ends, way[1].color), ([Vec3::Y, Vec3::X], GREEN));
}

#[test]
fn paths_can_be_those_of_one_walker() {
    let (mut engine, [player, chest]) = world();
    let corners = vec![Vec3::ZERO, Vec3::X * 30.0, Vec3::new(30.0, 40.0, 0.0)];
    let ways = vec![Way { walker: player, corners: corners.clone() }, Way { walker: chest, corners }];
    let sights = Known { ways, ..Known::default() };
    engine.tools.toggle_picture(PictureKind::Paths);
    engine.tools.toggle_panel(PanelKind::Paths);
    assert_eq!(lines(&engine, &sights).len(), 10);
    engine.tools.path_of = Some(CHEST);
    assert_eq!(lines(&engine, &sights).len(), 5);
    assert_eq!(panel(&engine, &sights), ["(FF000001): 3 corners, 70 units"]);
}

#[test]
fn nodes_hang_on_their_parents() {
    let node = |name: &str, parent, x, is_bone| Node {
        name: name.to_owned(),
        parent,
        place: Transform { translation: Vec3::X * x, ..Transform::IDENTITY },
        is_bone,
    };
    let nodes =
        vec![node("Root", None, 0.0, false), node("Spine", Some(0), 1.0, true), node("Head", Some(1), 2.0, true)];
    let sights = Known { nodes, ..Known::default() };
    let (mut engine, _) = world();
    let mut show = |only_bones, named: Option<&str>| {
        let shown = ShownNodes { only_bones, named: named.map(str::to_owned), length: 2.0 };
        engine.tools.nodes.insert(CHEST, shown);
        let lines = lines(&engine, &sights);
        let links = lines.iter().filter(|line| line.color == WHITE).map(|line| line.ends[1].x).collect::<Vec<_>>();
        (lines.len(), links)
    };
    // Each has three arrows of five lines.
    assert_eq!(show(false, None), (47, vec![1.0, 2.0]));
    assert_eq!(show(true, None), (31, vec![2.0]));
    assert_eq!(show(false, Some("spine")), (15, vec![]));

    engine.tools.tree_of = Some(CHEST);
    engine.tools.toggle_panel(PanelKind::Tree);
    assert_eq!(panel(&engine, &sights), ["(FF000001)", "  Root", "    Spine", "      Head"]);
}

/// A single triangle that lies on the ground, as a body in the layer for stairs.
fn stairs() -> (f4_physics::Engine, Solid) {
    let mesh = Mesh {
        points: vec![Vec3::ZERO, Vec3::X * 10.0, Vec3::Y * 10.0],
        triangles: vec![SolidTriangle { corners: [0, 1, 2], material: 1 }],
        ..Mesh::default()
    };
    let shape = Arc::new(Shape::Mesh(mesh));
    let material = |name: &str| Material { surface: crc32(0, name.bytes()), ..Material::default() };
    let materials = vec![material("wood"), material("metal")];
    let body = Body {
        shape: shape.clone(),
        materials: materials.clone(),
        pose: Pose::default(),
        motion: Motion::Fixed,
        mass: Mass::default(),
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer: 31, ..Filter::default() },
        is_trigger: false,
        shape_mass: None,
        reports_hits: false,
        starts_held: false,
    };
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    let mut world = f4_physics::Engine::new(layers, Space::EXTERIOR);
    world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
    (world, Solid { shape, materials: materials.into(), place: Transform::IDENTITY })
}

#[test]
fn bodies_are_boxes_until_somebody_knows_their_shape() {
    let (mut engine, _) = world();
    let (physics, solid) = stairs();
    engine.physics = Some(Box::new(physics));
    let known = Known { solid: Some(solid), ..Known::default() };
    for (kind, box_lines, edges, triangles) in [
        (PictureKind::Collision, 12, 3, 0),
        (PictureKind::Stairs, 12, 3, 0),
        (PictureKind::Ground, 0, 0, 0),
        (PictureKind::Materials, 0, 0, 1),
    ] {
        engine.tools.pictures = [kind].into();
        assert_eq!(lines(&engine, &Known::default()).len(), box_lines, "{kind:?}");
        let drawn = picture(&engine, &known).world;
        assert_eq!((drawn.lines.len(), drawn.triangles.len()), (edges, triangles), "{kind:?}");
    }
    engine.tools.toggle_panel(PanelKind::Collision);
    assert_eq!(panel(&engine, &known), ["1 fixed", "0 moved by the game", "0 that fall", "1 in layer 31"]);
}

#[test]
fn edges_of_navigation_meshes_say_where_they_lead() {
    const NONE: u16 = 0xffff;
    // A square of two triangles. The first goes on in another mesh at its first edge.
    let triangle = |vertices, neighbors, flags| Triangle { vertices, neighbors, flags, ..Triangle::default() };
    let mesh = NavMesh {
        place: None,
        vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![triangle([0, 1, 2], [0, NONE, 1], 1), triangle([0, 2, 3], [0, NONE, NONE], 0)],
        links: Vec::new(),
        doors: vec![DoorTriangle { triangle: 1, door: None }, DoorTriangle { triangle: 9, door: None }],
        covers: Vec::new(),
        cover_places: Default::default(),
        waypoints: Vec::new(),
        grid: Default::default(),
    };
    let draw = |marks_doors| {
        let mut drawing = f4_core::debug::Drawing::default();
        draw_mesh(&mesh, marks_doors, &mut drawing);
        drawing
    };
    let colors: Vec<_> = draw(false).lines.iter().map(|line| line.color).collect();
    assert_eq!(colors, [GREEN, RED, BLUE, RED, RED]);
    assert_eq!(draw(false).triangles, []);
    assert_eq!(draw(true).triangles.len(), 1);
}

#[test]
fn times_are_counted_until_they_begin_anew() {
    let mut tools = Tools::default();
    assert_eq!(super::overlays::times(&tools.times), ["No frame was counted yet."]);
    for milliseconds in [10, 40, 10] {
        tools.watch(Duration::from_millis(milliseconds), None);
    }
    assert_eq!(
        super::overlays::times(&tools.times),
        ["3 frames, 50.0 in a second", "20.0 ms on average, 40.0 ms at most"]
    );
    tools.times = Times::default();
    assert_eq!(tools.times.average(), None);
}

#[test]
fn only_doors_are_noted_and_not_squares_of_land() {
    let room = |id| Place::Room(Link::new(FormId(id)));
    let square = |world, x| Place::Square(Link::new(FormId(world)), [x, 0]);
    let mut tools = Tools::default();
    let go = |tools: &mut Tools, place| tools.watch(Duration::ZERO, Some((place, Vec3::ZERO)));
    go(&mut tools, room(9));
    assert_eq!(tools.steps(), []);
    tools.begin_steps();
    for place in [room(1), room(1), square(2, 0), square(2, 1), square(3, 1), room(1)] {
        go(&mut tools, place);
    }
    let places: Vec<_> = tools.steps().iter().map(|(place, _)| *place).collect();
    assert_eq!(places, [room(1), square(2, 0), square(3, 1), room(1)]);
}

#[test]
fn hidden_warnings_are_kept_but_not_shown() {
    let (mut engine, _) = world();
    engine.tools.toggle_panel(PanelKind::Warnings);
    (0..25).for_each(|number| engine.tools.warn(number.to_string()));
    let shown = panel(&engine, &Known::default());
    assert_eq!((shown.len(), shown[0].as_str(), shown[19].as_str()), (20, "5", "24"));
    engine.tools.hidden_warnings.insert(WarningKind::Typed);
    assert_eq!(panel(&engine, &Known::default()), [""; 0]);

    // One field that no thing of this kind has.
    engine.forms = forms(&[record(b"STAT", 0x800, &[(b"QQQQ", Vec::new())])]);
    assert_eq!(panel(&engine, &Known::default()), ["1 records have something wrong"]);
    engine.tools.hidden_warnings.insert(WarningKind::Forms);
    assert_eq!(panel(&engine, &Known::default()), [""; 0]);
}

#[test]
fn panels_tell_about_people_and_forms() {
    let (mut engine, [_, chest]) = world();
    engine.tools.toggle_panel(PanelKind::Actors);
    assert_eq!(panel(&engine, &Known::default()), ["1 near", "0 far away", "0 disabled"]);
    engine.tools.hides_panels = true;
    assert_eq!(panels(&engine, &Known::default()), []);

    engine.tools = Tools::default();
    engine.references.get_mut(chest).unwrap().set_disabled(true);
    assert_eq!(engine.tools.add_custom("My chest".to_owned(), Some(CHEST)), 1);
    let about = ["(FF000001)", "at 100, 0, 0", "turned by 0, 0, 90", "disabled"];
    assert_eq!(panel(&engine, &Known::default()), about);
}

/// The bytes of a record of a plugin.
fn record(tag: &[u8; 4], id: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (tag, contents) in fields {
        data.extend([&tag[..], &(contents.len() as u16).to_le_bytes(), contents].concat());
    }
    let numbers = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [&tag[..], numbers.as_flattened(), &data].concat()
}

/// The forms of a plugin with these records.
fn forms(records: &[Vec<u8>]) -> Arc<Forms> {
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(b"TES4", 0, &[]), records.concat()].concat(), None).unwrap();
    Arc::new(forms)
}

fn with_box(id: FormId, corners: [[i16; 3]; 2]) -> Arc<Forms> {
    let corners = corners.as_flattened().iter().flat_map(|number| number.to_le_bytes()).collect();
    forms(&[record(b"STAT", id.0, &[(b"OBND", corners)])])
}

#[test]
fn triangles_and_squares_have_the_colors_of_their_materials() {
    let material = |id, name: &[u8], color: [f32; 3]| {
        let color = color.map(f32::to_le_bytes).as_flattened().to_vec();
        record(b"MATT", id, &[(b"MNAM", [name, b"\0"].concat()), (b"CNAM", color)])
    };
    let (mut engine, _) = world();
    engine.forms = forms(&[material(0x800, b"Wood", [1.0, 0.0, 0.0]), material(0x801, b"Metal", [0.0, 1.0, 0.0])]);
    let (physics, solid) = stairs();
    engine.physics = Some(Box::new(physics));
    engine.tools.toggle_picture(PictureKind::Materials);
    let colors = |engine: &Engine, solid| {
        let drawn = picture(engine, &Known { solid: Some(solid), ..Known::default() }).world.triangles;
        drawn.iter().map(|triangle| triangle.color).collect::<Vec<_>>()
    };
    assert_eq!(colors(&engine, solid.clone()), [GREEN]);

    // Two squares from west to east.
    let ground = Heights { width: 3, spacing: Vec2::ONE, heights: vec![0.0; 6], materials: vec![0, 1] };
    let ground = Solid { shape: Arc::new(Shape::Heights(ground)), ..solid };
    assert_eq!(colors(&engine, ground), [RED, RED, GREEN, GREEN]);
}

#[test]
fn rough_shapes_fill_their_box() {
    let border = Border {
        corners: [[10.0, 20.0, 5.0], [30.0, 60.0, 5.0]],
        triangles: vec![[0, 1, 2], [0, 1, 9]],
        vertices: vec![[0, 0, 0], [250, 0, 0], [125, 250, 0]],
    };
    let mut drawing = f4_core::debug::Drawing::default();
    draw_border(&border, &mut drawing);
    // The second triangle has a corner that is not there.
    let corners: Vec<_> = drawing.lines.iter().map(|line| line.ends[0]).collect();
    assert_eq!(corners, [Vec3::new(10.0, 20.0, 5.0), Vec3::new(30.0, 20.0, 5.0), Vec3::new(20.0, 60.0, 5.0)]);
}

#[test]
fn bounds_are_those_of_the_base() {
    const BASE: FormId = FormId(0x800);

    let (mut engine, [_, chest]) = world();
    engine.references.get_mut(chest).unwrap().base = BASE.link();
    engine.tools.toggle_picture(PictureKind::Bounds);
    // Without a base that is there, there is no box.
    assert_eq!(lines(&engine, &Known::default()), []);

    engine.forms = with_box(BASE, [[-1, -2, 0], [3, 2, 12]]);
    let edges = lines(&engine, &Known::default());
    assert_eq!(edges.len(), 12);
    // Turned to the right by 90 degrees, x becomes -y and y becomes x.
    let box_of_lines = Bounds::around(edges.iter().flat_map(|line| line.ends));
    assert!(box_of_lines.min.distance(Vec3::new(98.0, -3.0, 0.0)) < 1e-4, "{box_of_lines:?}");
    assert!(box_of_lines.max.distance(Vec3::new(102.0, 1.0, 12.0)) < 1e-4, "{box_of_lines:?}");

    engine.forms = with_box(BASE, [[0; 3]; 2]);
    assert_eq!(lines(&engine, &Known::default()), []);
}
