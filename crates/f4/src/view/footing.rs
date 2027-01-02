//! Walks where a person can: walls stop them, and the ground carries them.
//!
//! This is only for looking around. How somebody in the game walks, jumps and slides is not ported yet.

use std::{
    collections::{HashMap, hash_map::Entry},
    io::Write,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use f4_core::maths::Transform;
use f4_formats::nif::Nif;
use f4_physics::{Filter, Layers, Pose, Shape, Sought, Sweep, System, World};
use f4_platform::files::in_folder;
use f4_scene::{cell, collision, model::Appearance};
use glam::{Quat, Vec3};

use super::{load::Game, scene::Scene, viewpoint::Viewpoint};

/// Everything that can be in the way in a scene.
pub struct Surroundings {
    world: World,
    /// What stops a person.
    sought: Sought,
}

/// How a viewpoint moves.
pub struct Footing {
    surroundings: Surroundings,
    /// How fast it falls.
    fall: f32,
    flies: bool,
}

/// How far the eyes of a person are above the ground.
const EYES: f32 = 120.0;
/// How far a person reaches to each side.
const RADIUS: f32 = 20.0;
/// How high a step can be that does not stop them.
const STEP: f32 = 36.0;
/// How far a person stays away from walls.
const GAP: f32 = 1.0;

impl Surroundings {
    /// The bodies of a scene, and says how many there are and how long it took. `mesh` reads a mesh by its path.
    pub fn new(
        out: &mut impl Write,
        game: &Game,
        scene: &Scene<'_>,
        mut mesh: impl FnMut(&str) -> Option<Rc<Nif>>,
    ) -> Result<Self> {
        let mut world = World::new(collision::layers(&game.forms));
        let mut known: HashMap<String, Arc<System>> = HashMap::new();
        let (mut count, mut broken, mut read, mut added) = (0, 0, Duration::ZERO, Duration::ZERO);
        let mut add = |system: &System, place: &Transform| {
            let begin = Instant::now();
            world.add(system, place);
            count += system.bodies.len();
            added += begin.elapsed();
        };
        scene.lands.iter().for_each(|land| add(&land.bodies, &Transform::IDENTITY));
        let others = scene.things.iter().map(|thing| (thing.id, thing)).collect();
        for thing in scene.things.iter().filter(|thing| cell::is_there(thing, &others)) {
            let Some(look) = Appearance::of(&thing.data, &game.forms) else { continue };
            let system = match known.entry(in_folder(look.path, r"Meshes\").to_ascii_lowercase()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    let mesh = mesh(look.path);
                    let begin = Instant::now();
                    let system = mesh.map(|mesh| collision::of_mesh(&mesh)).transpose();
                    broken += usize::from(system.is_err());
                    read += begin.elapsed();
                    new.insert(Arc::new(system.ok().flatten().unwrap_or_default()))
                }
            };
            add(system, &cell::place(&thing.data));
        }
        writeln!(out, "{count} bodies to walk around, read in {read:.1?} and added in {added:.1?}")?;
        if broken > 0 {
            writeln!(out, "  the bodies of {broken} meshes cannot be read")?;
        }
        Ok(Self::of(world))
    }

    fn of(world: World) -> Self {
        /// The group of the player in the game.
        const PLAYER: u16 = 8;
        let filter = Filter { layer: Layers::CHARACTER, group: PLAYER, ..Filter::default() };
        // What only notices who comes is in nobody's way.
        let layers = world.layers().collides[usize::from(Layers::CHARACTER)] & !world.layers().triggers;
        Self { world, sought: Sought { filter, layers: Some(layers) } }
    }

    /// Where a person gets who wants to go a way on the level, without a look at the ground.
    fn walk(&self, feet: Vec3, way: Vec3) -> Vec3 {
        /// After so many walls, one is in a corner.
        const MOST_WALLS: usize = 4;
        let ends = [STEP + RADIUS, EYES - RADIUS].map(|height| Vec3::Z * height);
        let body = Shape::Capsule { ends, radius: RADIUS };
        let (mut feet, mut left) = (feet, way);
        for _ in 0..MOST_WALLS {
            let length = left.length();
            if length < f32::EPSILON {
                break;
            }
            let direction = left / length;
            let Some((distance, wall)) = self.first(&body, feet, direction * (length + GAP)) else {
                return feet + left;
            };
            let gone = (distance - GAP).clamp(0.0, length);
            feet += direction * gone;
            // Along the wall, as far as the way leads there.
            let wall = wall.with_z(0.0).try_normalize().unwrap_or(-direction);
            let rest = direction * (length - gone);
            left = rest - wall * rest.dot(wall).min(0.0);
            // Out of a corner there is no way along both walls.
            if left.dot(way) <= 0.0 {
                break;
            }
        }
        feet
    }

    /// How far a shape gets before something stops it, and the direction away from that. What it is in already does not
    /// keep it from going out.
    fn first(&self, shape: &Shape, place: Vec3, way: Vec3) -> Option<(f32, Vec3)> {
        let from = Pose { position: place, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        self.world.sweep_all(&Sweep { shape, from, to: place + way, sought: self.sought }, &mut hits);
        hits.iter().find(|hit| hit.normal.dot(way) < 0.0).map(|hit| (hit.distance, hit.normal))
    }

    /// How high the ground is below a person, if it is not further down than `reach`.
    fn ground(&self, feet: Vec3, reach: f32) -> Option<f32> {
        // Two floors can have a gap between them that stops nobody.
        let foot = Shape::Sphere { center: Vec3::Z * (STEP + RADIUS), radius: RADIUS };
        let (distance, _) = self.first(&foot, feet, Vec3::NEG_Z * (STEP + reach))?;
        Some(feet.z + STEP - distance)
    }
}

impl Footing {
    /// Somebody who walks.
    pub fn new(surroundings: Surroundings) -> Self {
        Self { surroundings, fall: 0.0, flies: false }
    }

    /// Lets it fly through everything, or not any more.
    pub fn fly(&mut self) {
        self.flies = !self.flies;
        self.fall = 0.0;
    }

    /// Moves a viewpoint forward, to the right and up for some seconds.
    pub fn go_on(&mut self, viewpoint: &mut Viewpoint, [ahead, side, up]: [f32; 3], speed: f32, seconds: f32) {
        /// How much faster everything falls each second.
        const GRAVITY: f32 = 686.0;
        /// No world is higher.
        const DEEPEST: f32 = 200_000.0;
        if self.flies {
            viewpoint.walk([ahead, side, up], speed * seconds);
            return;
        }
        // Where one looks up or down, one does not walk slower.
        let mut level = Viewpoint { place: Vec3::ZERO, pitch: 0.0, ..*viewpoint };
        level.walk([ahead, side, 0.0], speed * seconds);
        let mut feet = self.surroundings.walk(viewpoint.place - Vec3::Z * EYES, level.place);

        // Who stands also gets down a step.
        let reach = if self.fall == 0.0 { STEP } else { 0.0 };
        self.fall += GRAVITY * seconds;
        let way = self.fall * seconds;
        if let Some(ground) = self.surroundings.ground(feet, reach.max(way)) {
            feet.z = ground;
            self.fall = 0.0;
        } else if self.surroundings.ground(feet, DEEPEST).is_some() {
            feet.z -= way;
        } else {
            // Nobody falls out of the world.
            self.fall = 0.0;
        }
        viewpoint.place = feet + Vec3::Z * EYES;
    }
}

#[cfg(test)]
mod tests {
    use std::{
        f32::consts::{FRAC_PI_2, PI},
        hint,
        path::Path,
    };

    use f4_physics::{
        Body, Motion, Ray,
        body::{Damping, Mass, TopSpeed},
    };

    use super::{super::load::Options, *};

    const SPEED: f32 = 400.0;
    const PICTURE: f32 = 1.0 / 60.0;
    const STATIC: u8 = 1;
    const TRIGGER: u8 = 12;

    fn add(world: &mut World, layer: u8, low: [f32; 3], high: [f32; 3]) {
        let [low, high] = [low, high].map(Vec3::from_array);
        let body = Body {
            shape: Arc::new(Shape::block((high - low) * 0.5)),
            materials: Vec::new(),
            pose: Pose { position: (low + high) * 0.5, rotation: Quat::IDENTITY },
            motion: Motion::Fixed,
            mass: Mass::default(),
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter: Filter { layer, ..Filter::default() },
            is_trigger: false,
        };
        world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
    }

    /// A floor of 2000 by 2000 at a height of 0, and what `more` adds to it.
    fn footing(more: impl FnOnce(&mut World)) -> Footing {
        let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 1 << TRIGGER });
        add(&mut world, STATIC, [-1000.0, -1000.0, -10.0], [1000.0, 1000.0, 0.0]);
        more(&mut world);
        Footing::new(Surroundings::of(world))
    }

    /// Where the feet are after some seconds on the way ahead.
    fn walk(footing: &mut Footing, from: [f32; 3], heading: f32, seconds: f32) -> Vec3 {
        let place = Vec3::from_array(from) + Vec3::Z * EYES;
        let mut viewpoint = Viewpoint { place, heading, pitch: 0.5 };
        for _ in 0..(seconds / PICTURE).round() as u32 {
            footing.go_on(&mut viewpoint, [1.0, 0.0, 0.0], SPEED, PICTURE);
        }
        viewpoint.place - Vec3::Z * EYES
    }

    #[track_caller]
    fn assert_at(place: Vec3, expected: [f32; 3]) {
        assert!(place.abs_diff_eq(Vec3::from_array(expected), 0.5), "{place}, not {expected:?}");
    }

    #[test]
    fn walls_stop_and_lead_along() {
        let wall = |world: &mut World| add(world, STATIC, [-500.0, 200.0, 0.0], [500.0, 210.0, 300.0]);
        assert_at(walk(&mut footing(wall), [0.0; 3], 0.0, 1.0), [0.0, 179.0, 0.0]);
        // Half to the right, one gets on as far as that part of the way is.
        let along = SPEED * (PI / 4.0).sin();
        assert_at(walk(&mut footing(wall), [0.0; 3], PI / 4.0, 1.0), [along, 179.0, 0.0]);
        let corner = |world: &mut World| {
            wall(world);
            add(world, STATIC, [100.0, -500.0, 0.0], [110.0, 500.0, 300.0]);
        };
        assert_at(walk(&mut footing(corner), [0.0; 3], PI / 4.0, 2.0), [79.0, 179.0, 0.0]);
    }

    #[test]
    fn steps_carry_and_high_ones_stop() {
        let step = |height| move |world: &mut World| add(world, STATIC, [-50.0, 100.0, 0.0], [50.0, 300.0, height]);
        let mut low = footing(step(30.0));
        assert_at(walk(&mut low, [0.0; 3], 0.0, 0.5), [0.0, 200.0, 30.0]);
        // And down again on the other side.
        assert_at(walk(&mut low, [0.0, 200.0, 30.0], 0.0, 0.5), [0.0, 400.0, 0.0]);
        assert_at(walk(&mut footing(step(80.0)), [0.0; 3], 0.0, 0.5), [0.0, 79.0, 0.0]);
    }

    #[test]
    fn one_falls_to_the_ground_and_not_out_of_the_world() {
        let mut footing = footing(|_| {});
        let mut viewpoint = Viewpoint { place: Vec3::Z * (EYES + 343.0), heading: 0.0, pitch: 0.0 };
        let mut fall = |footing: &mut Footing, seconds: f32| {
            for _ in 0..(seconds / PICTURE).round() as u32 {
                footing.go_on(&mut viewpoint, [0.0; 3], SPEED, PICTURE);
            }
            viewpoint.place.z - EYES
        };
        // 343 units take a second.
        let height = fall(&mut footing, 0.5);
        assert!((height - 257.0).abs() < 5.0, "{height}");
        assert!(fall(&mut footing, 0.6).abs() < 0.5);
        // Beyond the floor, there is nothing. One only gets around its edge a bit.
        let place = walk(&mut footing, [0.0, 900.0, 0.0], 0.0, 1.0);
        assert!((place.y - 1300.0).abs() < 0.5 && (-RADIUS..=0.0).contains(&place.z), "{place}");
    }

    #[test]
    fn what_only_notices_stops_nobody_and_who_flies_passes_all() {
        let notice = |world: &mut World| add(world, TRIGGER, [-50.0, 100.0, 0.0], [50.0, 110.0, 300.0]);
        assert_at(walk(&mut footing(notice), [0.0; 3], 0.0, 0.5), [0.0, 200.0, 0.0]);
        let wall = |world: &mut World| add(world, STATIC, [100.0, -50.0, 0.0], [110.0, 50.0, 300.0]);
        let mut footing = footing(wall);
        footing.fly();
        let place = walk(&mut footing, [0.0; 3], FRAC_PI_2, 0.5);
        assert!(place.x > 170.0 && place.z < -90.0, "{place}");
        footing.fly();
        assert_at(walk(&mut footing, [0.0; 3], FRAC_PI_2, 0.5), [79.0, 0.0, 0.0]);
    }

    /// Who starts in something can leave it.
    #[test]
    fn nobody_is_stuck_in_a_wall() {
        let wall = |world: &mut World| add(world, STATIC, [-500.0, -5.0, 0.0], [500.0, 15.0, 300.0]);
        assert!(walk(&mut footing(wall), [0.0, 20.0, 0.0], 0.0, 0.5).y > 190.0);
    }

    /// Walks from the middle of a busy place outside and of a room into all directions, and prints what that takes.
    #[test]
    #[ignore = "needs the game's files"]
    fn nobody_falls_through_real_places() {
        const DIRECTIONS: u8 = 24;
        const SECONDS: f32 = 10.0;
        const RAYS: u32 = 20_000;
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/data");
        let nowhere = data.join("nothing");
        let (settings, plugins) = (Some(nowhere.clone()), Some(nowhere));
        let game = Game::load(&Options { data: Some(data), settings, plugins, language: None }).unwrap();
        for name in ["SanctuaryExt02", "Vault111Cryo"] {
            let cell = game.forms.named(f4_core::name::Name::new(name)).unwrap();
            let scene = Scene::new(&game, game.forms.cells.get(cell).unwrap()).unwrap();
            let read = |path: &str| {
                Nif::read(&game.installed.files.read(&in_folder(path, r"Meshes\")).ok()?).ok().map(Rc::new)
            };
            let mut out = Vec::new();
            let surroundings = Surroundings::new(&mut out, &game, &scene, read).unwrap();
            println!("{name}: {}", String::from_utf8_lossy(&out).trim_end());
            let mut footing = Footing::new(surroundings);
            let (start, _) = scene.start.unwrap();
            let (begin, mut farthest, mut lowest) = (Instant::now(), 0.0_f32, f32::INFINITY);
            for direction in 0..DIRECTIONS {
                let heading = f32::from(direction) / f32::from(DIRECTIONS) * 2.0 * PI;
                let place = walk(&mut footing, start.to_array(), heading, SECONDS);
                farthest = farthest.max(place.distance(start));
                lowest = lowest.min(place.z - start.z);
                let ground = footing.surroundings.ground(place, 1000.0);
                assert!(ground.is_some(), "{name}: there is nothing below {place}");
            }
            let pictures = f32::from(DIRECTIONS) * SECONDS / PICTURE;
            println!(
                "  {:.1?} a picture, at most {farthest:.0} away and {lowest:.0} up",
                begin.elapsed().div_f32(pictures)
            );
            assert!(farthest > 500.0, "{farthest}");

            let Surroundings { world, sought } = &footing.surroundings;
            let mut random = f4_core::random::Random::new(1);
            let begin = Instant::now();
            for _ in 0..RAYS {
                let way = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 4000.0;
                let from = start + Vec3::Z * EYES;
                hint::black_box(world.ray(&Ray { from, to: from + way, sought: *sought }));
            }
            println!("  {:.1?} a ray", begin.elapsed() / RAYS);
        }
    }
}
