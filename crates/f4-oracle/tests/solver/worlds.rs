//! Both worlds with their own solvers.

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{
    BodyKey, Engine, Layers, METER,
    engine::{Space, contact::Found},
};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, number},
    original::{self, World, half, vector},
    theirs,
};

/// A world of the game for one thread, as it is, but that contacts are found in all layers.
fn world(game: &Game) -> World<'_> {
    const ALLOCATOR: usize = 0x30;
    const IS_MULTITHREADED: usize = 0x50;
    const GRAVITY: usize = 0x60;
    const BROAD_PHASE: usize = 0xa0;
    const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

    let gravity = game.havok().gravity();
    let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
    // SAFETY: as in `theirs::world`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
        settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
        settings.set(IS_MULTITHREADED, false);
        settings.set(GRAVITY, vector(gravity));
        let layers = Box::leak(Memory::new());
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_daf0)(layers);
        settings.set(BROAD_PHASE, &raw const *layers);
        let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
        create(&raw mut *memory, &raw const *settings);
    }
    let mut world = World { game, memory };
    world.open_backs();
    world
}

/// Two empty worlds, of which each has its own solver.
pub fn both(game: &Game) -> Both<'_> {
    let mut both = Both::new(game);
    both.theirs = world(game);
    // With one thread, the game has a single cell.
    let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
    both.ours = Engine::with_one_cell(Layers { collides: [u64::MAX; 64], triggers: 0 }, space);
    both
}

/// How a motion is and moves.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub center: Vec3,
    pub axes: Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
    pub last_velocity: Vec3,
    pub last_spin: Vec3,
}

/// What moves a body in our world and in that of the game.
pub fn states(both: &Both, body: BodyKey) -> [State; 2] {
    let ours = both.ours.motion(body).unwrap();
    let theirs = both.theirs.motion(both.theirs.body(number(body)).motion);
    [
        State {
            center: ours.center,
            axes: ours.axes,
            velocity: ours.velocity,
            spin: ours.spin,
            last_velocity: ours.last_velocity,
            last_spin: ours.last_spin,
        },
        State {
            center: theirs.center.vector(),
            axes: theirs.axes.rotation(),
            velocity: theirs.velocity.vector(),
            spin: theirs.spin.vector(),
            last_velocity: theirs.last_velocity.vector(),
            last_spin: theirs.last_spin.vector(),
        },
    ]
}

/// Lets time pass in both, and returns what touched in ours.
pub fn step(both: &mut Both) -> Vec<Found> {
    both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
    let found = both.ours.contacts().found().to_vec();
    both.ours.solve(&mut ());
    both.ours.finish();
    let collided = theirs::collide(&mut both.theirs);
    theirs::solve(&mut both.theirs, collided);
    found
}

/// Takes all motions of our world to where they are in that of the game, so that the next step begins from the same state.
pub fn follow(both: &mut Both) {
    let Both { ours, theirs, .. } = both;
    ours.go(|motion| {
        let key = theirs.body(number(motion.bodies[0])).motion;
        let [steps, sights] = theirs.rest_of(key);
        (motion.rest.steps, motion.rest.sights) = (steps, (sights != u8::MAX).then_some(sights));
        let theirs = theirs.motion(key);
        motion.center = theirs.center.vector();
        // Of two that mean the same rotation, both worlds may have begun with another one.
        let axes = theirs.axes.rotation();
        motion.axes = if axes.dot(motion.axes) < 0.0 { -axes } else { axes };
        motion.velocity = theirs.velocity.vector();
        motion.spin = theirs.spin.vector();
        motion.last_velocity = theirs.last_velocity.vector();
        motion.last_spin = theirs.last_spin.vector();
    });
}

/// What the game remembers of a contact.
#[derive(Clone, Copy, Debug)]
pub struct Remembered {
    pub count: usize,
    pub impulses: [f32; 4],
    pub offsets: [f32; 4],
    pub last: [f32; 4],
    /// Which part of its push friction could give.
    pub held: f32,
}

/// Goes through what the game remembers in one of its lists. Each item begins with two numbers, and says how many lines of
/// 16 bytes it has.
fn each_memory(world: &World, list: usize, mut action: impl FnMut([u32; 2], &[[f32; 4]])) {
    const MANAGER: usize = 0x1f0;
    const BLOCKS: usize = 0x20;
    const DATA: usize = 0x20;
    const SIZE: usize = 9;

    // SAFETY: as in `theirs::pairs`.
    unsafe {
        let manager = world.memory.get::<*const u8>(MANAGER).add(list);
        for &block in original::list::<*const u8>(manager.cast(), BLOCKS) {
            let mut item = block.add(DATA);
            for _ in 0..block.cast::<u16>().read() {
                let size = usize::from(item.add(SIZE).read());
                action(item.cast::<[u32; 2]>().read(), std::slice::from_raw_parts(item.cast(), size));
                item = item.add(size * 16);
            }
        }
    }
}

/// What the game remembers of all contacts after a step: those of two solid bodies with their numbers, and those of the
/// pieces of others, each in its order.
pub fn remembered(world: &World) -> (Vec<([u32; 2], Remembered)>, Vec<Remembered>) {
    const PAIRS: usize = 0;
    const PIECES: usize = 0x100;
    /// The kind of two solid pieces, which is in the lowest byte of the third number. Others only say what comes next.
    const SOLID: u32 = 1;
    /// What does not touch has only so many lines.
    const WITHOUT_CONTACT: usize = 2;

    let contact = |lines: &[[f32; 4]]| {
        let [.., impulses, offsets, last] = *lines else { unreachable!() };
        let count = (lines[3][2].to_bits() >> 24) as usize;
        Remembered { count, impulses, offsets, last, held: half(lines[2][0].to_bits() as u16) }
    };
    /// What is behind a triangle touches it, but does not get to the solver.
    const IS_BEHIND: u32 = 0x200;
    let touches = |lines: &[[f32; 4]]| {
        lines.len() > WITHOUT_CONTACT && lines[0][2].to_bits() & 0xff == SOLID && lines[2][1].to_bits() & IS_BEHIND == 0
    };
    let (mut solids, mut pieces) = (Vec::new(), Vec::new());
    each_memory(world, PAIRS, |bodies, lines| {
        if touches(lines) {
            solids.push((bodies, contact(lines)));
        }
    });
    each_memory(world, PIECES, |_, lines| {
        if touches(lines) {
            pieces.push(contact(lines));
        }
    });
    (solids, pieces)
}
