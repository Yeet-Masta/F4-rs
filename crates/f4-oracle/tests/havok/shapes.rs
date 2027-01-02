//! Questions to the owner's shapes: our world and the game's have the same bodies, and have to find the same.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    hkx::{Object, Packfile},
    nif::Nif,
};
use f4_oracle::{
    data,
    game::{Game, game},
};
use f4_physics::{
    Body, BodyKey, Bounds, Filter, Hit, Layers, METER, Motion, Near, Pose, Ray, Shape, Sought, Sweep, System, World,
    body::{Damping, Mass, TopSpeed},
    shape::Part,
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};

use super::{
    any_rotation, any_vector, collision_data,
    original::{self, Collision},
};

/// Which piece of a shape the game found. This is what its keys say: each level has some bits, from the highest down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Piece {
    part: Option<u32>,
    triangle: Option<u32>,
    solid: Option<u32>,
}

/// The pieces of a body by their keys.
#[derive(Clone, Debug, Default)]
struct Keys {
    pieces: BTreeMap<u32, Piece>,
    /// The second triangles of quads, with the first ones.
    seconds: BTreeMap<Piece, Piece>,
    /// The first triangles of quads.
    quads: BTreeSet<Piece>,
}

/// What kind of piece it is, which decides how exact an answer can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Ball,
    Capsule,
    /// A solid piece that is known by its sides.
    Sides,
    /// A solid piece that is known by its points.
    Points,
    Triangle,
    /// Two triangles that the file has as one piece.
    Quad,
}

/// A mesh in both worlds.
struct Both<'a> {
    path: String,
    system: System,
    ours: World,
    theirs: original::World<'a>,
    collision: Collision,
    /// The pieces of each body.
    keys: Vec<Keys>,
}

/// An answer of one of the worlds, in meters.
#[derive(Clone, Copy, Debug)]
struct Answer {
    body: usize,
    piece: Piece,
    point: Vec3,
    normal: Vec3,
    /// The part of the way, or the distance.
    distance: f32,
    surface: u32,
    /// Whether it is the back of a triangle, if that was asked.
    is_back: Option<bool>,
}

/// A solid shape that asks, in both worlds.
#[derive(Clone)]
pub struct Visitor {
    pub ours: Arc<Shape>,
    pub theirs: original::Shape,
}

/// How much of what was asked about a kind of piece had the same answer.
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    /// Both found the piece.
    both: u32,
    /// How far apart both answers are at the most, in meters. What that means depends on the question.
    farthest: f32,
    /// How many of both have another normal, as at an edge between two sides.
    turned: u32,
    /// Only one of them found the piece.
    one: u32,
    /// How far the other one was from finding it at the most.
    missed_by: f32,
}

impl Found {
    fn agree(&mut self, off: f32) {
        self.both += 1;
        self.farthest = self.farthest.max(off);
    }

    fn miss(&mut self, by: f32) {
        self.one += 1;
        self.missed_by = self.missed_by.max(by);
    }
}

/// The pieces of a shape by their keys. The file has the shapes of Havok, and we number the pieces in their order.
fn keys(shape: Object) -> Keys {
    let mut keys = Keys::default();
    add_keys(shape, (0, 0), None, &mut keys);
    keys
}

/// `above` is the key so far, and how many bits of it are in use.
fn add_keys(shape: Object, above: (u32, u32), part: Option<u32>, keys: &mut Keys) {
    let number = |object: Object, name| object.get(name).unwrap().as_integer().unwrap() as u32;
    let below = |(key, used): (u32, u32), number: u32, bits: u32| {
        let used = used + bits;
        (key | number.checked_shl(32 - used).unwrap_or(0), used)
    };
    let rest = |(key, used): (u32, u32)| key | u32::MAX.checked_shr(used).unwrap_or(0);
    match shape.class_name() {
        "hknpStaticCompoundShape" | "hknpDynamicCompoundShape" => {
            let bits = number(shape, "numShapeKeyBits");
            let parts = shape.get("instances").unwrap().as_object().unwrap().get("elements").unwrap();
            for (index, instance) in (0..).zip(parts.as_list().unwrap().iter()) {
                let inner = instance.as_object().unwrap().get("shape").unwrap().as_object().unwrap();
                add_keys(inner, below(above, index, bits), Some(index), keys);
            }
        }
        "hknpCompressedMeshShape" => {
            let tree = shape.get("data").unwrap().as_object().unwrap().get("meshTree").unwrap().as_object().unwrap();
            let bits = number(tree, "bitsPerKey");
            let pieces = tree.get("primitives").unwrap().as_list().unwrap().bytes().as_chunks::<4>().0;
            let [mut triangles, mut solids] = [0..u32::MAX, 0..u32::MAX];
            for (section, fields) in (0..).zip(tree.get("sections").unwrap().as_list().unwrap().iter()) {
                let places = fields.as_object().unwrap().get("primitives").unwrap().as_object().unwrap();
                let places = number(places, "data");
                for piece in 0..places & 0xff {
                    let corners = pieces[((places >> 8) + piece) as usize];
                    let mut add = |second: u32, triangle, solid| {
                        let key = below(above, section << 8 | piece << 1 | second, bits);
                        let piece = Piece { part, triangle, solid };
                        keys.pieces.insert(rest(key), piece);
                        piece
                    };
                    match corners {
                        [0xde, 0xad, 0xde, 0xad] => {}
                        [_, b, c, d] if b == c && c == d => {
                            add(0, None, solids.next());
                        }
                        [_, _, c, d] => {
                            let first = add(0, triangles.next(), None);
                            if c != d {
                                let second = add(1, triangles.next(), None);
                                keys.seconds.insert(second, first);
                                keys.quads.insert(first);
                            }
                        }
                    }
                }
            }
        }
        _ => {
            keys.pieces.insert(rest(above), Piece { part, triangle: None, solid: None });
        }
    }
}

/// What a body or a part of it is.
fn kind_of(shape: &Shape, piece: Piece) -> Kind {
    match shape {
        Shape::Sphere { .. } => Kind::Ball,
        Shape::Capsule { .. } => Kind::Capsule,
        Shape::Convex { sides, .. } if sides.is_empty() => Kind::Points,
        Shape::Convex { .. } => Kind::Sides,
        Shape::Mesh(mesh) => {
            piece.solid.map_or(Kind::Triangle, |solid| kind_of(&mesh.solids[solid as usize].shape, piece))
        }
        Shape::Compound(parts) => {
            let part = &parts[piece.part.unwrap() as usize].shape;
            kind_of(part, Piece { part: None, ..piece })
        }
        Shape::Heights(_) => panic!("no mesh has these"),
    }
}

/// A transform in the units of the game.
pub fn in_units(place: &Transform) -> Transform {
    Transform { translation: place.translation * METER, ..*place }
}

/// Everything collides.
pub fn layers() -> Layers {
    Layers { collides: [u64::MAX; 64], triggers: 0 }
}

impl<'a> Both<'a> {
    /// Puts the bodies of a block of a mesh into two worlds, at a random place.
    fn new(game: &'a Game, path: &str, data: &[u8], random: &mut Random) -> Self {
        let system = collision::system(data).unwrap();
        let collision = Collision::load(game, data);
        let mut theirs = original::World::new(game);
        let rotation = any_rotation(random);
        theirs.add(collision, &Transform { rotation, translation: any_vector(random) * 50.0, scale: 1.0 });
        // The game keeps rotations with fewer bits. The place of the system follows from that of the first body.
        let mut ours = World::new(layers());
        let file = Packfile::read(data).unwrap();
        let bodies = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")).unwrap();
        let bodies = bodies.get("bodyCinfos").unwrap().as_list().unwrap();
        let keys = bodies.iter().map(|body| keys(body.as_object().unwrap().get("shape").unwrap().as_object().unwrap()));
        let key = ours.add(&system, &Transform::IDENTITY);
        for (index, &body) in ours.bodies(key).to_vec().iter().enumerate() {
            let place = in_units(&theirs.place(index));
            ours.put(body, Pose { position: place.translation, rotation: Quat::from_mat3(&place.rotation) });
        }
        Self { path: path.to_owned(), ours, collision, keys: keys.collect(), system, theirs }
    }

    fn their_answers(&self, hits: &[original::Hit]) -> Vec<Answer> {
        let shapes = self.collision.shapes();
        let answer = |hit: &original::Hit| {
            let original::Hit { body, key, point, normal, distance, surface, is_back } = *hit;
            let known = self.theirs.surface(shapes[body], key);
            assert!(surface == 0 || surface == known, "{}: surface {surface} and {known}", self.path);
            let piece = self.keys[body].pieces.get(&key);
            let piece = *piece.unwrap_or_else(|| panic!("{}: {key:#x} is no piece", self.path));
            Answer { body, piece, point, normal, distance, surface: known, is_back }
        };
        hits.iter().map(answer).collect()
    }

    /// Our bodies, which have the order of the file, as nothing else is in the world.
    fn all_bodies(&self) -> Vec<BodyKey> {
        let mut bodies = Vec::new();
        self.ours.bodies_in(Bounds { min: Vec3::MIN, max: Vec3::MAX }, Sought::default(), &mut bodies);
        bodies
    }

    fn our_answers(&self, hits: &[Hit], unit: f32) -> Vec<Answer> {
        let bodies = self.all_bodies();
        let answer = |hit: &Hit| {
            let Hit { body, point, normal, distance, surface, part, triangle, solid } = *hit;
            let is_back = Some(self.ours.is_back(hit));
            let body = bodies.iter().position(|&own| own == body).unwrap();
            let piece = Piece { part, triangle, solid };
            Answer { body, piece, point: point / METER, normal, distance: distance / unit, surface, is_back }
        };
        hits.iter().map(answer).collect()
    }

    /// Leaves only the first answer of each quad, and gives it to its first triangle. To moving shapes, the game treats
    /// both triangles as one shape if they are in one plane, so it does not say which of them is met,
    /// and not from which side if the quad is folded.
    fn join_quads(&self, mut answers: Vec<Answer>) -> Vec<Answer> {
        let mut known = BTreeSet::new();
        answers.retain_mut(|answer| {
            answer.piece = *self.keys[answer.body].seconds.get(&answer.piece).unwrap_or(&answer.piece);
            if self.is_quad(answer) {
                answer.is_back = None;
            }
            known.insert((answer.body, answer.piece))
        });
        answers
    }

    /// Whether the game has to say the same about the side of a triangle. It forgets how parts of something are turned, and
    /// shapes that only meet the edge of a triangle have any normal there. What begins within one can leave it on both.
    fn has_clear_side(&self, answer: &Answer) -> bool {
        let Answer { body, piece: Piece { part, triangle, .. }, normal, distance, .. } = *answer;
        let shape = &self.system.bodies[body].shape;
        let mesh = match (&**shape, part) {
            (Shape::Compound(parts), Some(part)) => {
                let Part { shape, place, .. } = &parts[part as usize];
                if !place.rotation.abs_diff_eq(Mat3::IDENTITY, 1e-6) {
                    return false;
                }
                shape
            }
            _ => shape,
        };
        let (Shape::Mesh(mesh), Some(triangle)) = (&**mesh, triangle) else { return true };
        let [a, b, c] = mesh.triangles[triangle as usize].corners.map(|corner| mesh.points[corner as usize]);
        let front = self.theirs.place(body).rotation * (b - a).cross(c - a).normalize_or_zero();
        front.dot(normal).abs() > 0.9 && distance > 0.0
    }

    /// Whether it is the first triangle of a quad.
    fn is_quad(&self, answer: &Answer) -> bool {
        self.keys[answer.body].quads.contains(&answer.piece)
    }

    /// Goes through the pieces that either of both has found.
    fn each_piece(
        &self,
        ours: &[Answer],
        theirs: &[Answer],
        mut each: impl FnMut(Kind, Option<&Answer>, Option<&Answer>),
    ) {
        let key = |answer: &Answer| (answer.body, answer.piece);
        let kind = |answer: &Answer| kind_of(&self.system.bodies[answer.body].shape, answer.piece);
        for own in ours {
            let their = theirs.iter().find(|their| key(their) == key(own));
            let is_same = their.is_none_or(|their| {
                let knows_back = their.is_back.is_some() && self.has_clear_side(own);
                own.surface == their.surface && (!knows_back || own.is_back == their.is_back)
            });
            assert!(is_same, "{}: {own:?} and {their:?}", self.path);
            each(kind(own), Some(own), their);
        }
        for their in theirs.iter().filter(|their| !ours.iter().any(|own| key(own) == key(their))) {
            each(kind(their), None, Some(their));
        }
    }

    /// What is within a distance of a visitor at a place, by our world.
    fn near(&self, visitor: &Shape, place: &Transform, distance: f32) -> Vec<Answer> {
        let near = Near { shape: visitor, pose: pose(place), distance: distance * METER, sought: Sought::default() };
        let mut hits = Vec::new();
        self.ours.closest(&near, &mut hits);
        self.our_answers(&hits, METER)
    }
}

/// A place for our world.
pub fn pose(place: &Transform) -> Pose {
    Pose { position: place.translation * METER, rotation: Quat::from_mat3(&place.rotation) }
}

/// Calls `ask` for a sample of the meshes of the base game.
fn each_mesh<'a>(game: &'a Game, every: usize, seed: u32, mut ask: impl FnMut(&Both<'a>, &mut Random)) {
    let mut random = Random::new(seed);
    game.havok();
    original::set_layers(game, &layers());
    let mut count = 0;
    each_collision(every, seed as usize, |path, data| {
        count += 1;
        ask(&Both::new(game, path, data, &mut random), &mut random);
    });
    println!("{count} meshes with collision were asked");
}

/// Calls `each` for the collision data of a sample of the meshes of the base game.
pub fn each_collision(every: usize, skipped: usize, mut each: impl FnMut(&str, &[u8])) {
    const ARCHIVES: [&str; 2] = ["Fallout4 - Meshes.ba2", "Fallout4 - MeshesExtra.ba2"];
    for name in ARCHIVES {
        let archive = Archive::open(data::folder().join(name)).unwrap();
        let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
        for entry in archive.entries().iter().filter(is_mesh).skip(skipped).step_by(every) {
            // Some are of newer versions, which the game does not read either.
            let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
            let path = data::path_of(entry);
            for data in collision_data(&mesh) {
                each(path, data);
            }
        }
    }
}

/// A point around the bodies of a mesh, in meters, and how large they are.
fn any_target(both: &Both, random: &mut Random) -> (Vec3, f32) {
    let bodies = both.all_bodies();
    let body = bodies[random.below(bodies.len() as u32) as usize];
    let bounds = both.ours.bounds(body).unwrap();
    let target = bounds.center() + any_vector(random) * bounds.half_size();
    (target / METER, bounds.half_size().length() / METER)
}

impl Visitor {
    /// The kind that decides how exact an answer is. A capsule among both does.
    ///
    /// To moving shapes and for what is near, Havok takes eight points that it stores around the line of a capsule for
    /// the line itself. These are in the corners of a block, so its capsules are some millimeters thicker there than ours.
    fn or_capsule(&self, kind: Kind) -> Kind {
        if self.is_capsule() { Kind::Capsule } else { kind }
    }

    pub fn is_capsule(&self) -> bool {
        matches!(*self.ours, Shape::Capsule { .. })
    }
}

/// The solid shapes that ask: balls, and those of the meshes so far.
#[derive(Default)]
pub struct Visitors(Vec<Visitor>);

impl Visitors {
    /// How many shapes are kept.
    const MOST: u32 = 200;

    /// Adds the solid bodies of a mesh.
    pub fn add(&mut self, system: &System, collision: Collision, random: &mut Random) {
        let is_solid = |shape: &Shape| !matches!(shape, Shape::Mesh(_) | Shape::Compound(_));
        let solids = system.bodies.iter().zip(collision.shapes()).filter(|(body, _)| is_solid(&body.shape));
        for (body, theirs) in solids {
            let visitor = Visitor { ours: Arc::clone(&body.shape), theirs };
            if self.0.len() < Self::MOST as usize {
                self.0.push(visitor);
            } else {
                self.0[random.below(Self::MOST) as usize] = visitor;
            }
        }
    }

    /// Adds a capsule that the game makes.
    pub fn add_capsule(&mut self, game: &Game, random: &mut Random) {
        let (ends, radius) = ([(); 2].map(|()| any_vector(random) * 0.5), random.between(0.01, 0.3));
        let theirs = original::capsule(game, ends, radius);
        let ours = Shape::Capsule { ends: ends.map(|end| end * METER), radius: radius * METER };
        self.0.push(Visitor { ours: Arc::new(ours), theirs });
    }

    /// One of them, or a new ball.
    pub fn any(&self, game: &Game, random: &mut Random) -> Visitor {
        if self.0.is_empty() || random.below(2) == 0 {
            let radius = random.between(0.01, 0.4);
            let ours = Shape::Sphere { center: Vec3::ZERO, radius: radius * METER };
            return Visitor { ours: Arc::new(ours), theirs: original::ball(game, radius) };
        }
        self.0[random.below(self.0.len() as u32) as usize].clone()
    }
}

/// Prints what was found, and checks it against how far apart and how far from found answers about a kind may be.
fn check(found: &BTreeMap<Kind, Found>, allowed: impl Fn(Kind) -> (f32, f32)) {
    for (kind, found) in found {
        println!("{kind:?}: {found:?}");
    }
    for kind in [Kind::Capsule, Kind::Sides, Kind::Points, Kind::Triangle] {
        assert!(found.get(&kind).is_some_and(|found| found.both > 20), "too little was found of {kind:?}");
    }
    for (&kind, found) in found {
        let (farthest, missed_by) = allowed(kind);
        assert!(found.farthest <= farthest && found.missed_by <= missed_by, "{kind:?}: {found:?}");
        assert!(found.one <= 5 + found.both / 50, "{kind:?}: {found:?}");
        assert!(found.turned * 500 <= found.both, "{kind:?}: {found:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn rays_meet_the_same() {
    let game = game();
    let mut all = BTreeMap::<Kind, Found>::new();
    each_mesh(&game, 97, 1, |both, random| {
        for _ in 0..50 {
            let (target, size) = any_target(both, random);
            let way = any_vector(random).normalize() * (size * 2.0 + 0.1);
            let (from, to) = (target - way, target + way);
            let theirs = both.their_answers(&both.theirs.ray(from, to));
            let mut ours = Vec::new();
            both.ours.ray_all(&Ray { from: from * METER, to: to * METER, sought: Sought::default() }, &mut ours);
            let ours = both.our_answers(&ours, (to - from).length() * METER);
            both.each_piece(&ours, &theirs, |kind, own, their| {
                let found = all.entry(kind).or_default();
                match (own, their) {
                    // Straight from the surface: along a ray that only just touches it, the smallest difference is far.
                    (Some(own), Some(their)) => {
                        // Around points, a small way along the surface turns it.
                        let is_same = kind == Kind::Points || own.normal.abs_diff_eq(their.normal, 2e-3);
                        found.turned += u32::from(!is_same);
                        found.agree((own.point - their.point).dot(their.normal).abs());
                    }
                    _ => found.miss(0.0),
                }
            });
        }
    });
    check(&all, |kind| match kind {
        // Both stop somewhere in the last millimeter before the radius is reached.
        Kind::Points => (2e-3, 0.0),
        _ => (1e-4, 0.0),
    });
}

/// Few meshes of the base game have balls, so the game makes them here.
#[test]
#[ignore = "needs the game's executable"]
fn rays_meet_balls_at_the_same_place() {
    let game = game();
    let mut random = Random::new(5);
    let mut hits = 0;
    for _ in 0..50 {
        let radius = random.between(0.01, 3.0);
        let theirs = game.havok().ball(radius);
        let body = Body {
            shape: Arc::new(Shape::Sphere { center: Vec3::ZERO, radius: radius * METER }),
            materials: Vec::new(),
            pose: Pose::default(),
            motion: Motion::Fixed,
            mass: Mass::default(),
            shape_mass: None,
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter: Filter::default(),
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        };
        let mut ours = World::new(layers());
        ours.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
        for _ in 0..200 {
            // Some start in it.
            let [from, to] = [(); 2].map(|()| any_vector(&mut random) * radius * 3.0);
            let theirs = theirs.cast_ray(from, to);
            let ours = ours.ray(&Ray { from: from * METER, to: to * METER, sought: Sought::default() });
            assert_eq!(ours.is_some(), theirs.is_some(), "{radius}, {from} to {to}");
            if let (Some(ours), Some(theirs)) = (ours, theirs) {
                hits += 1;
                assert!((ours.point / METER).abs_diff_eq(theirs.position, 1e-4), "{ours:?} and {theirs:?}");
                assert!(ours.normal.abs_diff_eq(theirs.normal, 1e-4), "{ours:?} and {theirs:?}");
            }
        }
    }
    assert!(hits > 500, "only {hits} rays hit");
}

/// Where a moving shape stops differs by how exact both are. So this asks how far it is from each piece when the game
/// says that it is there.
#[test]
#[ignore = "needs the game's executable and files"]
fn moving_shapes_meet_the_same() {
    /// How deep a shape is in the way when it stops.
    const DEPTH: f32 = 1e-3;
    /// What is as far away as this is looked for no further.
    const FAR: f32 = 0.05;
    /// The steps in which a part of the way is looked at.
    const STEPS: u8 = 200;

    let game = game();
    let mut all = BTreeMap::<Kind, Found>::new();
    let mut visitors = Visitors::default();
    each_mesh(&game, 97, 2, |both, random| {
        visitors.add(&both.system, both.collision, random);
        for _ in 0..10 {
            let (target, size) = any_target(both, random);
            let way = any_vector(random).normalize() * (size * 2.0 + 0.5);
            let (from, to) = (target - way, target + way);
            let visitor = visitors.any(&game, random);
            let place = Transform { rotation: any_rotation(random), translation: from, scale: 1.0 };
            let theirs = both.their_answers(&both.theirs.sweep(visitor.theirs, &place, to));
            let sweep = Sweep { shape: &visitor.ours, from: pose(&place), to: to * METER, sought: Sought::default() };
            let mut ours = Vec::new();
            both.ours.sweep_all(&sweep, &mut ours);
            let ours = both.our_answers(&ours, (to - from).length() * METER);
            let [ours, theirs] = [ours, theirs].map(|answers| both.join_quads(answers));
            // How far the visitor is from a piece after a part of its way.
            let gap = |piece: &Answer, part: f32| {
                let place = Transform { translation: from.lerp(to, part), ..place };
                let near = both.join_quads(both.near(&visitor.ours, &place, FAR));
                let found = near.iter().find(|near| (near.body, near.piece) == (piece.body, piece.piece));
                found.map_or(FAR, |near| near.distance)
            };
            both.each_piece(&ours, &theirs, |kind, own, their| {
                let is_quad = own.or(their).is_some_and(|piece| both.is_quad(piece));
                let kind = if is_quad { Kind::Quad } else { kind };
                let found = all.entry(visitor.or_capsule(kind)).or_default();
                match (own, their) {
                    // It is in the way from the start, maybe deep.
                    (Some(own), Some(their)) if own.distance == 0.0 && their.distance == 0.0 => found.agree(0.0),
                    (Some(_), Some(their)) => found.agree((gap(their, their.distance) + DEPTH).abs()),
                    (None, Some(their)) => found.miss((gap(their, their.distance) + DEPTH).abs()),
                    (Some(own), None) => {
                        // How deep it gets at all, close to where we have found it.
                        let parts =
                            (0..=STEPS).map(|step| own.distance + (f32::from(step) / f32::from(STEPS) - 0.5) * 0.1);
                        let least = parts.map(|part| gap(own, part)).fold(0.0, f32::min);
                        found.miss(-least - DEPTH);
                    }
                    (None, None) => {}
                }
            });
        }
    });
    check(&all, |kind| match kind {
        Kind::Capsule => (3e-3, 3e-3),
        // The game takes two triangles for one solid shape if they are almost in one plane. Where they are not quite, it
        // fills the hollow between them.
        Kind::Quad => (3e-2, 3e-3),
        _ => (3e-3, 3e-3),
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_is_near_is_the_same() {
    let game = game();
    let mut all = BTreeMap::<Kind, Found>::new();
    let mut visitors = Visitors::default();
    each_mesh(&game, 97, 3, |both, random| {
        visitors.add(&both.system, both.collision, random);
        for _ in 0..20 {
            let (target, size) = any_target(both, random);
            let distance = random.between(0.0, size.min(2.0));
            let visitor = visitors.any(&game, random);
            let place = Transform { rotation: any_rotation(random), translation: target, scale: 1.0 };
            let theirs = both.their_answers(&both.theirs.closest(visitor.theirs, &place, distance));
            let ours = both.near(&visitor.ours, &place, distance);
            both.each_piece(&ours, &theirs, |kind, own, their| {
                let found = all.entry(visitor.or_capsule(kind)).or_default();
                match (own, their) {
                    (Some(own), Some(their)) => {
                        // Close to the surface, and for a way out of something, the smallest difference turns it.
                        let is_same = own.distance < 0.1 || own.normal.abs_diff_eq(their.normal, 0.05);
                        found.turned += u32::from(!is_same);
                        found.agree((own.distance - their.distance).abs());
                    }
                    (Some(one), None) | (None, Some(one)) => found.miss((distance - one.distance).abs()),
                    (None, None) => {}
                }
            });
        }
    });
    check(&all, |kind| match kind {
        Kind::Capsule => (3e-3, 3e-3),
        _ => (2e-3, 2e-3),
    });
}

/// The game's boxes around bodies are larger than ours, those of compounds above all, so it can find some more.
#[test]
#[ignore = "needs the game's executable and files"]
fn boxes_have_the_same_bodies() {
    let game = game();
    let [mut bodies, mut nearly] = [0; 2];
    each_mesh(&game, 97, 4, |both, random| {
        for _ in 0..20 {
            let (center, size) = any_target(both, random);
            let half_size = any_vector(random).abs() * size;
            let bounds = Bounds { min: (center - half_size) * METER, max: (center + half_size) * METER };
            let mut found = Vec::new();
            both.ours.bodies_in(bounds, Sought::default(), &mut found);
            let theirs = both.theirs.bodies_in(center - half_size, center + half_size);
            let all = both.all_bodies();
            let is_theirs = |body: &BodyKey| theirs.iter().any(|&their| all[their] == *body);
            assert!(found.iter().all(is_theirs), "{}: {found:?}, not {theirs:?}", both.path);
            bodies += found.len();
            nearly += theirs.len() - found.len();
        }
    });
    println!("{bodies} bodies are in the boxes, and {nearly} only for the game");
    assert!(bodies > 10_000 && nearly * 20 < bodies, "{bodies} and {nearly}");
}
