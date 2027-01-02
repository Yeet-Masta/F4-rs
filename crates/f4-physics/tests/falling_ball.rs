//! Shows that [`Physics`] can be implemented and is enough to let a ball fall, with an engine that only knows balls
//! and level floors.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, BodyState, Bounds, Change, Character, CharacterKey, CharacterState, Drive, Event, Filter, Hit,
    Material, Motion, Near, Physics, Pose, Ray, Shape, Sought, Steering, Sweep, System, SystemKey, Velocity,
    body::{Damping, Mass, TopSpeed},
    event::Impact,
};
use glam::{Quat, Vec3};
use slotmap::SlotMap;

/// Gravity in the units of the game.
const GRAVITY: f32 = -686.0;

#[derive(Default)]
struct BallsAndFloors {
    bodies: SlotMap<BodyKey, (Body, Velocity)>,
    systems: SlotMap<SystemKey, Vec<BodyKey>>,
}

impl BallsAndFloors {
    /// Floors and how high they are.
    fn floors(&self) -> impl Iterator<Item = (BodyKey, f32)> {
        let floors = self.bodies.iter().filter(|(_, (body, _))| body.motion == Motion::Fixed);
        floors.map(|(key, (body, _))| (key, body.pose.position.z))
    }
}

fn radius(body: &Body) -> f32 {
    if let Shape::Sphere { radius, .. } = *body.shape { radius } else { 0.0 }
}

impl Physics for BallsAndFloors {
    fn add(&mut self, system: &System, place: &Transform) -> SystemKey {
        let keys = system.bodies.iter().map(|body| {
            let pose = Pose { position: place.point(body.pose.position), ..body.pose };
            self.bodies.insert((Body { pose, ..body.clone() }, Velocity::default()))
        });
        let keys = keys.collect();
        self.systems.insert(keys)
    }

    fn remove(&mut self, system: SystemKey) {
        for body in self.systems.remove(system).unwrap_or_default() {
            self.bodies.remove(body);
        }
    }

    fn bodies(&self, system: SystemKey) -> &[BodyKey] {
        self.systems.get(system).map_or(&[], Vec::as_slice)
    }

    fn body(&self, body: BodyKey) -> Option<BodyState> {
        let (body, velocity) = self.bodies.get(body)?;
        let (center, size) = (body.pose.position, Vec3::splat(radius(body)));
        Some(BodyState {
            pose: body.pose,
            velocity: *velocity,
            motion: body.motion,
            kilograms: body.mass.kilograms,
            center,
            filter: body.filter,
            bounds: Bounds { min: center - size, max: center + size },
            is_awake: *velocity != Velocity::default(),
        })
    }

    fn change(&mut self, body: BodyKey, change: Change) {
        let Some((body, velocity)) = self.bodies.get_mut(body) else { return };
        match change {
            Change::Pose(pose) => body.pose = pose,
            Change::Velocity(new) => *velocity = new,
            Change::Push { impulse, .. } => velocity.linear += impulse / body.mass.kilograms,
            _ => {}
        }
    }

    fn sever(&mut self, _: BodyKey) {}

    fn drive(&mut self, _: SystemKey, _: Option<&Drive>) {}

    fn ray(&self, ray: &Ray) -> Option<Hit> {
        let mut hits = Vec::new();
        self.ray_all(ray, &mut hits);
        hits.into_iter().next()
    }

    fn ray_all(&self, ray: &Ray, hits: &mut Vec<Hit>) {
        let way = ray.to - ray.from;
        hits.extend(self.floors().filter_map(|(body, height)| {
            let part = (height - ray.from.z) / way.z;
            let hit = |part: f32| Hit {
                body,
                point: ray.from + way * part,
                normal: Vec3::Z,
                distance: way.length() * part,
                surface: self.bodies[body].0.materials[0].surface,
                part: None,
                triangle: None,
                solid: None,
            };
            (0.0..=1.0).contains(&part).then(|| hit(part))
        }));
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    }

    fn sweep(&self, sweep: &Sweep<'_>) -> Option<Hit> {
        self.ray(&Ray { from: sweep.from.position, to: sweep.to, sought: sweep.sought })
    }

    fn sweep_all(&self, sweep: &Sweep<'_>, hits: &mut Vec<Hit>) {
        self.ray_all(&Ray { from: sweep.from.position, to: sweep.to, sought: sweep.sought }, hits);
    }

    fn closest(&self, near: &Near<'_>, hits: &mut Vec<Hit>) {
        let from = near.pose.position;
        self.ray_all(&Ray { from, to: from - Vec3::Z * near.distance, sought: near.sought }, hits);
    }

    fn bodies_in(&self, bounds: Bounds, _: Sought, bodies: &mut Vec<BodyKey>) {
        let states = self.bodies.keys().filter_map(|key| Some((key, self.body(key)?)));
        bodies.extend(states.filter(|(_, state)| state.bounds.touches(&bounds)).map(|(key, _)| key));
    }

    fn add_character(&mut self, _: &Character, _: Pose) -> CharacterKey {
        CharacterKey::default()
    }

    fn remove_character(&mut self, _: CharacterKey) {}

    fn character(&self, _: CharacterKey) -> Option<CharacterState> {
        None
    }

    fn steer(&mut self, _: CharacterKey, _: &Steering) {}

    fn replace_character(&mut self, _: CharacterKey, _: &Character, _: Pose) {}

    fn step(&mut self, seconds: f32, events: &mut Vec<Event>) {
        let floors: Vec<_> = self.floors().collect();
        for (key, (ball, velocity)) in &mut self.bodies {
            if ball.motion != Motion::Dynamic {
                continue;
            }
            let (before, radius) = (ball.pose.position.z - radius(ball), radius(ball));
            velocity.linear.z += GRAVITY * seconds;
            ball.pose.position += velocity.linear * seconds;
            let landed = floors.iter().find(|(_, height)| before >= *height && ball.pose.position.z - radius < *height);
            let Some(&(floor, height)) = landed else { continue };
            ball.pose.position.z = height + radius;
            let speed = std::mem::take(velocity).linear.z;
            if before > height {
                events.push(Event::Hit(Impact {
                    bodies: [key, floor],
                    point: ball.pose.position.with_z(height),
                    normal: Vec3::Z,
                    impulse: -speed * ball.mass.kilograms,
                    surfaces: [0, 9],
                }));
            }
        }
    }
}

fn system(shape: Shape, motion: Motion, height: f32, surface: u32) -> System {
    let body = Body {
        shape: Arc::new(shape),
        materials: vec![Material { surface, ..Material::default() }],
        pose: Pose { position: Vec3::Z * height, rotation: Quat::IDENTITY },
        motion,
        mass: Mass { kilograms: 2.0, ..Mass::default() },
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    };
    System { bodies: vec![body], joints: Vec::new() }
}

/// A floor at a height of 10, and a ball with a radius of 5 that is 90 above it. The caller only knows [`Physics`].
fn room() -> (Box<dyn Physics>, SystemKey, SystemKey) {
    let mut physics: Box<dyn Physics> = Box::<BallsAndFloors>::default();
    let floor = Shape::block(Vec3::new(500.0, 500.0, 0.0));
    let raised = Transform { translation: Vec3::Z * 10.0, ..Transform::IDENTITY };
    let floor = physics.add(&system(floor, Motion::Fixed, 0.0, 9), &raised);
    let ball = system(Shape::Sphere { center: Vec3::ZERO, radius: 5.0 }, Motion::Dynamic, 100.0, 0);
    let ball = physics.add(&ball, &Transform::IDENTITY);
    (physics, floor, ball)
}

#[test]
fn a_ball_falls_onto_the_floor_and_rests() {
    let (mut physics, floor, ball) = room();
    let (floor, ball) = (physics.bodies(floor)[0], physics.bodies(ball)[0]);
    let below = Ray { from: Vec3::Z * 100.0, to: Vec3::ZERO, sought: Sought::default() };
    assert_eq!(physics.ray(&below).map(|hit| (hit.body, hit.point.z, hit.surface)), Some((floor, 10.0, 9)));

    let mut events = Vec::new();
    for _ in 0..120 {
        physics.step(1.0 / 60.0, &mut events);
    }

    let state = physics.body(ball).unwrap();
    assert_eq!((state.pose.position, state.is_awake), (Vec3::Z * 15.0, false));
    let [Event::Hit(impact)] = events[..] else { panic!("{events:?}") };
    assert_eq!((impact.bodies, impact.surfaces), ([ball, floor], [0, 9]));
    // It falls 85 units: v = sqrt(2 g s), and steps of 1/60 s are off by at most one step of gravity.
    let speed = (2.0 * -GRAVITY * 85.0).sqrt();
    assert!((impact.impulse / 2.0 - speed).abs() <= -GRAVITY / 60.0, "{impact:?}");
}

#[test]
fn a_push_moves_the_ball() {
    let (mut physics, _, ball) = room();
    let ball = physics.bodies(ball)[0];
    physics.change(ball, Change::Push { impulse: Vec3::X * 20.0, at: None });
    physics.step(0.5, &mut Vec::new());
    assert_eq!(physics.body(ball).unwrap().pose.position.x, 5.0);
}

#[test]
fn a_key_of_a_body_that_is_gone_finds_nothing() {
    let (mut physics, _, system) = room();
    let ball = physics.bodies(system)[0];
    physics.remove(system);
    physics.change(ball, Change::Wake);
    assert_eq!(physics.body(ball), None);
    assert!(physics.bodies(system).is_empty());
}
