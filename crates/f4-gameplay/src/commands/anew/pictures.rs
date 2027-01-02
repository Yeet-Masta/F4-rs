//! What is drawn over the world: lines and triangles.

use f4_core::{
    crc::crc32,
    debug::{Color, Drawing},
    maths::Transform,
};
use f4_forms::{
    FormId, Link,
    navigation::{Border, MeshInfo, Navigation},
    navmesh::{self, NavMesh},
    placed::{Shape as Primitive, ShapeKind},
};
use f4_physics::{BodyState, Bounds, Material, Shape, debug::Rounding, shape::Part};
use f4_world::{
    Reference, ReferenceKey,
    cells::{Place, PlacedThing},
};
use glam::{Vec2, Vec3};

use super::{Node, PictureKind, ShownNodes, Sights, Solid, Way, panels::bodies_near, player, things_near};
use crate::Engine;

/// What to draw over the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// Lines and triangles in the world.
    pub world: Drawing,
    /// White lines on the screen, from 0 at its left and its top to 1.
    pub screen: Vec<[Vec2; 2]>,
}

const RED: Color = color(1.0, 0.0, 0.0);
const GREEN: Color = color(0.0, 1.0, 0.0);
const BLUE: Color = color(0.0, 0.4, 1.0);
const YELLOW: Color = color(1.0, 1.0, 0.0);
const WHITE: Color = color(1.0, 1.0, 1.0);

const fn color(red: f32, green: f32, blue: f32) -> Color {
    Color { red, green, blue, opacity: 1.0 }
}

/// Draws everything that is switched on, as it is at this moment.
pub fn picture(engine: &Engine, sights: &dyn Sights) -> Picture {
    let mut picture = Picture::default();
    for kind in &engine.tools.pictures {
        let world = &mut picture.world;
        match kind {
            PictureKind::SafeZone => picture.screen.extend(safe_zone()),
            PictureKind::Collision | PictureKind::Materials | PictureKind::Stairs | PictureKind::Ground => {
                draw_bodies(engine, sights, *kind, world);
            }
            PictureKind::Primitives => draw_primitives(engine, world),
            PictureKind::Markers => draw_markers(engine, world),
            PictureKind::Bounds => things_near(engine).iter().for_each(|(_, thing)| draw_bounds(engine, thing, world)),
            PictureKind::NavigationMeshes => draw_navigation(engine, sights, world),
            PictureKind::MeshInfo => draw_mesh_info(engine, world),
            PictureKind::Paths => {
                shown_ways(engine, sights).iter().for_each(|way| draw_way(&way.corners, YELLOW, world));
            }
        }
    }
    draw_single_things(engine, sights, &mut picture.world);
    picture
}

/// What is switched on for single things. Those that are not in the world now are left out.
fn draw_single_things(engine: &Engine, sights: &dyn Sights, drawing: &mut Drawing) {
    /// How long the axes at a thing are.
    const AXIS: f32 = 50.0;
    /// How far a pivot reaches to each side.
    const PIVOT: f32 = 15.0;

    let tools = &engine.tools;
    let find = |id| {
        let key = engine.references.key(id)?;
        Some((key, engine.references.get(key)?))
    };
    for (_, thing) in tools.axes.iter().copied().filter_map(find) {
        draw_axes(&thing.place(), AXIS, drawing);
    }
    for (_, thing) in tools.pivots.iter().copied().filter_map(find) {
        drawing.star(thing.position, PIVOT, YELLOW);
    }
    for (_, thing) in tools.bounds.iter().copied().filter_map(find) {
        draw_bounds(engine, thing, drawing);
    }
    for (&id, shown) in &tools.nodes {
        if let Some((key, _)) = find(id) {
            draw_nodes(&sights.nodes(key), shown, drawing);
        }
    }
    let Some(player) = player(engine) else { return };
    let to_player = tools.ways_to_player.iter().copied().filter_map(find).map(|(key, _)| [key, player]);
    let from_player = tools.ways_from_player.iter().copied().filter_map(find).map(|(key, _)| [player, key]);
    for ends in to_player.chain(from_player) {
        match sights.way(ends[0], ends[1]) {
            Some(corners) => draw_way(&corners, GREEN, drawing),
            // Where there is no way, a straight red line shows between which two.
            None => draw_way(&ends.map(|key| position(engine, key)), RED, drawing),
        }
    }
}

fn position(engine: &Engine, key: ReferenceKey) -> Vec3 {
    engine.references.get(key).map(|thing| thing.position).unwrap_or_default()
}

/// The frame around the 85 % of the screen that televisions show for sure.
fn safe_zone() -> [[Vec2; 2]; 4] {
    const SHOWN: f32 = 0.85;
    const LOW: f32 = (1.0 - SHOWN) / 2.0;
    const HIGH: f32 = 1.0 - LOW;
    let corners = [Vec2::splat(LOW), Vec2::new(HIGH, LOW), Vec2::splat(HIGH), Vec2::new(LOW, HIGH)];
    [0, 1, 2, 3].map(|side| [corners[side], corners[(side + 1) % corners.len()]])
}

/// Within which bodies are shown.
pub(super) fn around_player(engine: &Engine) -> Bounds {
    /// Farther away, nobody could tell the lines apart. This is how wide a square of land is.
    const REACH: f32 = 4096.0;
    let middle = player(engine).map(|player| position(engine, player)).unwrap_or_default();
    Bounds { min: middle - REACH, max: middle + REACH }
}

/// The paths that are switched on: that of somebody, or all.
pub(super) fn shown_ways(engine: &Engine, sights: &dyn Sights) -> Vec<Way> {
    let only = engine.tools.path_of;
    let is_shown = |way: &Way| only.is_none() || engine.references.get(way.walker).map(Reference::id) == only;
    sights.ways().into_iter().filter(is_shown).collect()
}

fn draw_way(corners: &[Vec3], color: Color, drawing: &mut Drawing) {
    /// How far the star at the goal reaches.
    const GOAL: f32 = 10.0;
    for ends in corners.windows(2) {
        drawing.line(ends[0], ends[1], color);
    }
    if let Some(&goal) = corners.last() {
        drawing.star(goal, GOAL, color);
    }
}

/// X in red, y in green and z in blue.
fn draw_axes(place: &Transform, length: f32, drawing: &mut Drawing) {
    for (axis, color) in Vec3::AXES.into_iter().zip([RED, GREEN, BLUE]) {
        drawing.arrow(place.translation, place.rotation * axis * length, color);
    }
}

/// Adds lines that are in the space of something.
fn add_at(place: &Transform, local: &Drawing, drawing: &mut Drawing) {
    for line in &local.lines {
        let [start, end] = line.ends.map(|end| place.point(end));
        drawing.line(start, end, line.color);
    }
}

fn draw_box(place: &Transform, [low, high]: [Vec3; 2], color: Color, drawing: &mut Drawing) {
    let mut local = Drawing::default();
    local.edges_of_box(low, high, color);
    add_at(place, &local, drawing);
}

/// The box around the model of something, as its base says. What has none there is left out.
fn draw_bounds(engine: &Engine, thing: &Reference, drawing: &mut Drawing) {
    if let Some(corners) = thing.base.and_then(|base| corners_of(engine, base.id)) {
        draw_box(&thing.place(), corners, WHITE, drawing);
    }
}

/// The box around an object, if it is of a type that stands in the world and its box has a size.
fn corners_of(engine: &Engine, base: FormId) -> Option<[Vec3; 2]> {
    let forms = &engine.forms;
    macro_rules! first_of {
        ($($table:ident)*) => {
            None$(.or_else(|| forms.$table.get(base).map(|form| form.corners())))*
        };
    }
    let corners: Option<[Vec3; 2]> = first_of! {
        statics movable_statics static_collections activators talking_activators terminals furniture containers doors
        lights trees flora misc_items keys books holotapes weapons armor ammo ingestibles ingredients people
        leveled_characters projectiles hazards
    };
    corners.filter(|[low, high]| low != high)
}

/// The shapes of triggers and other things that cannot be seen. They are only in the records.
fn draw_primitives(engine: &Engine, drawing: &mut Drawing) {
    for (key, thing) in things_near(engine) {
        if let Some(record) = engine.cells.record(key)
            && let PlacedThing::Object(record) = &**record
            && let Some(shape) = &record.data.shape
        {
            draw_primitive(shape, &thing.place(), drawing);
        }
    }
}

fn draw_primitive(shape: &Primitive, place: &Transform, drawing: &mut Drawing) {
    let [red, green, blue, _] = shape.color.to_array();
    let color = color(red, green, blue);
    let size = shape.size;
    match shape.kind {
        ShapeKind::Box | ShapeKind::Line => draw_box(place, [-size, size], color, drawing),
        ShapeKind::Plane => draw_box(place, [-size.with_y(0.0), size.with_y(0.0)], color, drawing),
        ShapeKind::Sphere => draw_ellipsoid(place, Vec3::splat(size.x), color, drawing),
        ShapeKind::Ellipsoid => draw_ellipsoid(place, size, color, drawing),
    }
}

/// Three rings around the axes.
fn draw_ellipsoid(place: &Transform, size: Vec3, color: Color, drawing: &mut Drawing) {
    const STEPS: u8 = 24;
    for (one, other) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
        let point = |step: u8| {
            let angle = f32::from(step % STEPS) / f32::from(STEPS) * std::f32::consts::TAU;
            place.point((one * angle.cos() + other * angle.sin()) * size)
        };
        for step in 0..STEPS {
            drawing.line(point(step), point(step + 1), color);
        }
    }
}

/// What only editors show: a star, and an arrow to where it looks.
fn draw_markers(engine: &Engine, drawing: &mut Drawing) {
    const SIZE: f32 = 20.0;
    for (_, thing) in things_near(engine) {
        if !thing.base.is_some_and(|base| engine.forms.is_marker(base.id)) {
            continue;
        }
        drawing.star(thing.position, SIZE, GREEN);
        drawing.arrow(thing.position, thing.place().rotation * Vec3::Y * SIZE * 2.0, GREEN);
    }
}

/// Lines between each node and its parent, and the axes of each.
fn draw_nodes(nodes: &[Node], shown: &ShownNodes, drawing: &mut Drawing) {
    let is_shown = |node: &Node| {
        (node.is_bone || !shown.only_bones)
            && shown.named.as_ref().is_none_or(|name| name.eq_ignore_ascii_case(&node.name))
    };
    for node in nodes.iter().filter(|node| is_shown(node)) {
        draw_axes(&node.place, shown.length, drawing);
        if let Some(parent) = node.parent.and_then(|parent| nodes.get(parent)).filter(|parent| is_shown(parent)) {
            drawing.line(parent.place.translation, node.place.translation, WHITE);
        }
    }
}

/// Bodies around the player as the edges of their triangles, or the box around each whose shape nobody knows.
fn draw_bodies(engine: &Engine, sights: &dyn Sights, kind: PictureKind, drawing: &mut Drawing) {
    /// The layer of ramps that make stairs smooth.
    const STAIRS: u8 = 31;

    let Some(physics) = &engine.physics else { return };
    for (key, body) in bodies_near(engine, &**physics) {
        if kind == PictureKind::Stairs && body.filter.layer != STAIRS {
            continue;
        }
        match (sights.solid(key), kind) {
            (Some(solid), PictureKind::Materials) => draw_materials(engine, &solid, drawing),
            (Some(solid), PictureKind::Ground) if !matches!(*solid.shape, Shape::Heights(_)) => {}
            (Some(solid), _) => {
                let surface = solid.shape.surface(Rounding::Round);
                surface.draw_edges(&solid.place, color_of_layer(engine, &body), drawing);
            }
            (None, PictureKind::Ground | PictureKind::Materials) => {}
            (None, _) => drawing.edges_of_box(body.bounds.min, body.bounds.max, color_of_layer(engine, &body)),
        }
    }
}

/// The color that the plugins give a layer for pictures like this.
fn color_of_layer(engine: &Engine, body: &BodyState) -> Color {
    let number = u32::from(body.filter.layer);
    let layer = engine.forms.collision_layers.iter().find(|layer| layer.data.index == number);
    layer.map_or(WHITE, |layer| {
        let [red, green, blue, _] = layer.data.debug_color;
        Color::opaque([red, green, blue])
    })
}

/// Filled triangles in the colors of their materials.
fn draw_materials(engine: &Engine, solid: &Solid, drawing: &mut Drawing) {
    let colors: Vec<_> = solid.materials.iter().map(|material| color_of_material(engine, material)).collect();
    let color = |material: u16| colors.get(usize::from(material)).or(colors.first()).copied().unwrap_or(WHITE);
    fill(&solid.shape, 0, &solid.place, &color, drawing);
}

/// Fills a shape. Parts and triangles have their own materials, and everything else that of the whole.
fn fill(shape: &Shape, material: u16, place: &Transform, color: &dyn Fn(u16) -> Color, drawing: &mut Drawing) {
    let fill_part = |part: &Part, drawing: &mut Drawing| {
        let inner = &part.place;
        let place = Transform {
            rotation: place.rotation * inner.rotation,
            translation: place.point(inner.translation),
            scale: place.scale * inner.scale,
        };
        fill(&part.shape, part.material, &place, color, drawing);
    };
    match shape {
        Shape::Compound(parts) => parts.iter().for_each(|part| fill_part(part, drawing)),
        Shape::Mesh(mesh) => {
            for triangle in &mesh.triangles {
                let corners = triangle.corners.map(|corner| mesh.points.get(corner as usize));
                if let [Some(&a), Some(&b), Some(&c)] = corners {
                    drawing.triangle([a, b, c].map(|corner| place.point(corner)), color(triangle.material));
                }
            }
            mesh.solids.iter().for_each(|part| fill_part(part, drawing));
        }
        Shape::Heights(heights) => {
            let surface = shape.surface(Rounding::Round);
            // Each square of the ground has two triangles.
            for (index, triangle) in surface.triangles.iter().enumerate() {
                let material = heights.materials.get(index / 2).copied().unwrap_or(0);
                if let [Some(&a), Some(&b), Some(&c)] = triangle.map(|corner| surface.points.get(corner as usize)) {
                    drawing.triangle([a, b, c].map(|corner| place.point(corner)), color(material));
                }
            }
        }
        Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } => {
            shape.surface(Rounding::Round).draw(place, color(material), drawing);
        }
    }
}

/// The color that the plugins give a material.
fn color_of_material(engine: &Engine, material: &Material) -> Color {
    let number = |name: &str| crc32(0, name.bytes().map(|letter| letter.to_ascii_lowercase()));
    let found = engine.forms.material_types.iter().find(|kind| number(&kind.data.name) == material.surface);
    found.map_or(WHITE, |kind| {
        let [red, green, blue] = kind.data.color.to_array();
        color(red, green, blue)
    })
}

/// The meshes in the cells that are loaded, in the order of their numbers.
fn meshes_near(engine: &Engine) -> Vec<(Link<Navigation>, &MeshInfo)> {
    let is_loaded = |info: &MeshInfo| {
        let place = match info.place {
            Some(navmesh::Place::World { world, x, y }) => Place::Square(Link::new(world.id), [x, y]),
            Some(navmesh::Place::Cell(Some(cell))) => Place::Room(Link::new(cell.id)),
            Some(navmesh::Place::Cell(None)) | None => return false,
        };
        engine.cells.nearby().is_loaded(place)
    };
    let maps = engine.forms.navigation_maps.iter();
    let meshes = maps.flat_map(|map| &map.data.meshes).filter(|(_, info)| is_loaded(info));
    meshes.map(|(&mesh, info)| (mesh, info)).collect()
}

fn draw_navigation(engine: &Engine, sights: &dyn Sights, drawing: &mut Drawing) {
    for mesh in meshes_near(engine).into_iter().filter_map(|(mesh, _)| sights.navigation_mesh(mesh)) {
        draw_mesh(&mesh, engine.tools.marks_doors, drawing);
    }
}

/// The edges of a mesh: blue between two of its triangles, green where it goes on in another mesh, and red where it ends.
pub(super) fn draw_mesh(mesh: &NavMesh, marks_doors: bool, drawing: &mut Drawing) {
    /// What stands for no neighbor.
    const NOTHING: u16 = u16::MAX;
    /// So much higher than the mesh, which lies in the floor.
    const ABOVE_FLOOR: Vec3 = Vec3::new(0.0, 0.0, 2.0);

    let corners = |triangle: &navmesh::Triangle| {
        let corner = |vertex: u16| mesh.vertices.get(usize::from(vertex)).map(|&at| Vec3::from_array(at) + ABOVE_FLOOR);
        let [a, b, c] = triangle.vertices.map(corner);
        Some([a?, b?, c?])
    };
    for (index, triangle) in mesh.triangles.iter().enumerate() {
        let Some(corners) = corners(triangle) else { continue };
        for (edge, &neighbor) in triangle.neighbors.iter().enumerate() {
            let leads_out = triangle.flags & 1 << edge != 0;
            let color = match neighbor {
                _ if leads_out => GREEN,
                NOTHING => RED,
                // The other triangle draws it.
                other if usize::from(other) < index => continue,
                _ => BLUE,
            };
            drawing.line(corners[edge], corners[(edge + 1) % corners.len()], color);
        }
    }
    if marks_doors {
        let at_doors = mesh.doors.iter().filter_map(|door| mesh.triangles.get(usize::from(door.triangle)));
        at_doors.filter_map(corners).for_each(|corners| drawing.triangle(corners, RED));
    }
}

/// The rough shape of each mesh, the box around it, and lines to the meshes beside it.
fn draw_mesh_info(engine: &Engine, drawing: &mut Drawing) {
    let meshes = meshes_near(engine);
    for (mesh, info) in &meshes {
        if let Some(border) = &info.border {
            let [low, high] = border.corners.map(Vec3::from_array);
            drawing.edges_of_box(low, high, WHITE);
            draw_border(border, drawing);
        }
        let middle = Vec3::from_array(info.position);
        for neighbor in info.neighbors.iter().flatten().filter(|neighbor| *neighbor > mesh) {
            if let Some((_, other)) = meshes.iter().find(|(other, _)| other == neighbor) {
                drawing.line(middle, Vec3::from_array(other.position), GREEN);
            }
        }
    }
}

pub(super) fn draw_border(border: &Border, drawing: &mut Drawing) {
    /// The number of a corner at the far side of the box.
    const LAST: f32 = 250.0;
    let [low, high] = border.corners.map(Vec3::from_array);
    // The box counts as at least 1 wide.
    let size = (high - low).max(Vec3::ONE);
    let corner = |vertex: u8| {
        let vertex = border.vertices.get(usize::from(vertex))?;
        Some(low + Vec3::from_array(vertex.map(f32::from)) / LAST * size)
    };
    for triangle in &border.triangles {
        if let [Some(a), Some(b), Some(c)] = triangle.map(corner) {
            [(a, b), (b, c), (c, a)].into_iter().for_each(|(start, end)| drawing.line(start, end, BLUE));
        }
    }
}
