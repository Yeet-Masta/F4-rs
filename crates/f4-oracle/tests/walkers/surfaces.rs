//! Gliding along surfaces, which is numbers alone.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::engine::walker::{Firmness, Friction, Glide, Surface, Wish, glide};
use glam::{Vec3, Vec4};

use crate::both::any_vector;

/// A `hkSurfaceConstraintInfo`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct Plane {
    plane: Vec4,
    velocity: Vec4,
    sticking: f32,
    up: f32,
    down: f32,
    sliding: f32,
    priority: i32,
}

/// A `hkSimplexSolverInput`.
#[repr(C, align(16))]
pub struct Input {
    position: Vec4,
    velocity: Vec4,
    top_speed: Vec4,
    up: Vec4,
    seconds: f32,
    least_seconds: f32,
    planes: *const Plane,
    pub count: i32,
}

impl Plane {
    pub const NONE: Self =
        Self { plane: Vec4::ZERO, velocity: Vec4::ZERO, sticking: 0.0, up: 0.0, down: 0.0, sliding: 0.0, priority: 0 };
}

impl From<&Surface> for Plane {
    fn from(surface: &Surface) -> Self {
        Self {
            plane: surface.normal.extend(surface.room),
            velocity: surface.velocity.extend(0.0),
            sticking: surface.friction.sticking,
            up: surface.friction.up,
            down: surface.friction.down,
            sliding: surface.friction.sliding,
            priority: surface.firmness as i32,
        }
    }
}

impl From<&Plane> for Surface {
    fn from(plane: &Plane) -> Self {
        let Plane { sticking, up, down, sliding, .. } = *plane;
        Self {
            normal: plane.plane.truncate(),
            room: plane.plane.w,
            velocity: plane.velocity.truncate(),
            friction: Friction { sticking, up, down, sliding },
            firmness: [Firmness::Loose, Firmness::Moved, Firmness::Fixed][plane.priority as usize],
        }
    }
}

impl Input {
    /// A wish among some surfaces, which have to stay where they are.
    pub fn new(wish: &Wish, planes: &[Plane]) -> Self {
        Self {
            position: Vec4::ZERO,
            velocity: wish.velocity.extend(0.0),
            top_speed: Vec3::splat(wish.top_speed).extend(0.0),
            up: wish.up.extend(0.0),
            seconds: wish.seconds,
            least_seconds: wish.least_seconds,
            planes: planes.as_ptr(),
            count: planes.len() as i32,
        }
    }
}

/// A `hkSurfaceConstraintInteraction`.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Meeting {
    is_touched: u8,
    stopped: u8,
    seconds: f32,
    penalty: f32,
    status: i32,
}

/// A `hkSimplexSolverOutput`.
#[repr(C, align(16))]
struct Output {
    position: Vec4,
    velocity: Vec4,
    seconds: f32,
    meetings: *mut Meeting,
}

const _: () = assert!(size_of::<Plane>() == 64 && size_of::<Input>() == 96);
const _: () = assert!(size_of::<Meeting>() == 16 && size_of::<Output>() == 48);

/// What the game makes of the same surfaces.
fn original(game: &Game, surfaces: &[Surface], wish: &Wish) -> Glide {
    let planes: Vec<_> = surfaces.iter().map(Plane::from).collect();
    let mut meetings = vec![Meeting::default(); planes.len()];
    let input = Input::new(wish, &planes);
    let mut output =
        Output { position: Vec4::ZERO, velocity: Vec4::ZERO, seconds: 0.0, meetings: meetings.as_mut_ptr() };
    // SAFETY: the signature of `hkSimplexSolverSolve`, which only uses what it is given here.
    unsafe {
        let solve: unsafe extern "win64" fn(*const Input, *mut Output) = game.function(0x1_41a8_c440);
        solve(&raw const input, &raw mut output);
    }
    Glide {
        way: output.position.truncate(),
        velocity: output.velocity.truncate(),
        seconds: output.seconds,
        touched: meetings.iter().map(|meeting| meeting.is_touched != 0).collect(),
    }
}

/// A surface as somebody meets them: walls, floors and slopes, which may move and may be sticky.
fn any_surface(random: &mut Random) -> Surface {
    let normal = match random.below(4) {
        0 => Vec3::Z,
        1 => Vec3::X.rotate_axis(Vec3::Z, random.below(8) as f32 * std::f32::consts::FRAC_PI_4),
        _ => any_vector(random).normalize_or(Vec3::Z),
    };
    let velocity = if random.below(3) == 0 { any_vector(random) * 3.0 } else { Vec3::ZERO };
    let mut share = |most: u32| if random.below(most) == 0 { random.unit() } else { 0.0 };
    let friction = Friction { sticking: share(3), up: share(4), down: share(4), sliding: 1.0 - share(3) };
    let room = share(2) * 0.1;
    let firmness = [Firmness::Loose, Firmness::Moved, Firmness::Fixed][random.below(3) as usize];
    Surface { normal, room, velocity, friction, firmness }
}

#[test]
#[ignore = "needs the game's executable"]
fn surfaces_lead_to_the_same_place() {
    const CASES: usize = 200_000;
    let game = game();
    let mut random = Random::new(3);
    let (mut same, mut others) = (0, [0; 7]);
    let mut largest = 0.0_f32;
    for _ in 0..CASES {
        let count = random.below(7) as usize;
        let surfaces: Vec<_> = (0..count).map(|_| any_surface(&mut random)).collect();
        let seconds = 1.0 / 60.0 + random.unit() * 0.1;
        let wish = Wish {
            velocity: any_vector(&mut random) * 6.0,
            up: Vec3::Z,
            top_speed: if random.below(4) == 0 { 2.0 } else { 10.0 },
            seconds,
            least_seconds: seconds * random.below(3) as f32 * 0.5,
        };
        let [ours, theirs] = [glide(&surfaces, &wish), original(&game, &surfaces, &wish)];
        let apart = ours.velocity.distance(theirs.velocity).max(ours.way.distance(theirs.way) * 10.0);
        // Rounding decides which of two surfaces is met first if they are in the same place.
        if apart < 0.01 && ours.touched == theirs.touched && (ours.seconds - theirs.seconds).abs() < 1e-4 {
            same += 1;
            largest = largest.max(apart);
        } else {
            others[count] += 1;
            if others.iter().sum::<usize>() <= 3 {
                println!("{surfaces:#?} {wish:?}\n{ours:?}\n{theirs:?}");
            }
        }
    }
    println!("{same} are the same, by number of surfaces {others:?} are not; up to {largest} apart");
    assert!(same * 1000 >= CASES * 999);
}
