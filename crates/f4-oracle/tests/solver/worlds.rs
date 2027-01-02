//! Both worlds with their own solvers.

use f4_oracle::{game::Game, shading::Memory};
use f4_physics::BodyKey;
use glam::{Quat, Vec3};

use crate::{
    both::{Both, number},
    original::{self, World, half, vector},
    theirs,
};

/// A world of the game for one thread, as it is but for two things: nothing comes to rest, and contacts are found in all
/// layers.
fn world(game: &Game) -> World<'_> {
    const ALLOCATOR: usize = 0x30;
    const IS_MULTITHREADED: usize = 0x50;
    const GRAVITY: usize = 0x60;
    const BROAD_PHASE: usize = 0xa0;
    const COMES_TO_REST: usize = 0xdc;
    const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

    let gravity = game.havok().gravity();
    let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
    // SAFETY: as in `theirs::world`.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
        settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
        settings.set(IS_MULTITHREADED, false);
        settings.set(COMES_TO_REST, false);
        settings.set(GRAVITY, vector(gravity));
        let layers = Box::leak(Memory::new());
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_daf0)(layers);
        settings.set(BROAD_PHASE, &raw const *layers);
        let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
        create(&raw mut *memory, &raw const *settings);
    }
    World { game, memory }
}

/// Two empty worlds, of which each has its own solver.
pub fn both(game: &Game) -> Both<'_> {
    let mut both = Both::new(game);
    both.theirs = world(game);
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

/// Lets time pass in both.
pub fn step(both: &mut Both) {
    both.ours.begin_step(theirs::SECONDS, &mut Vec::new());
    both.ours.solve(&mut ());
    both.ours.finish();
    let found = theirs::collide(&mut both.theirs);
    theirs::solve(&mut both.theirs, found);
}

/// What is remembered of the contact of two solid bodies.
#[derive(Clone, Copy, Debug)]
pub struct Remembered {
    pub bodies: [u32; 2],
    pub impulses: [f32; 4],
    pub offsets: [f32; 4],
    pub last: [f32; 4],
    /// Which part of its push friction could give.
    pub held: f32,
}

/// What the game remembers of all contacts of solid bodies after a step.
pub fn remembered(world: &World) -> Vec<Remembered> {
    const MANAGER: usize = 0x1f0;
    const BLOCKS: usize = 0x20;
    const DATA: usize = 0x20;
    const SIZE: usize = 9;
    const HELD: usize = 0x20;
    /// Pairs that touch have more than this, in 16 bytes.
    const WITHOUT_CONTACT: usize = 2;

    let mut all = Vec::new();
    // SAFETY: as in `theirs::pairs`. What a pair that touches remembers of its points is at its end.
    unsafe {
        let manager = world.memory.get::<*const u8>(MANAGER);
        for &block in original::list::<*const u8>(manager.cast(), BLOCKS) {
            let mut cache = block.add(DATA);
            for _ in 0..block.cast::<u16>().read() {
                let size = usize::from(cache.add(SIZE).read());
                if size > WITHOUT_CONTACT {
                    let points = cache.add(size * 16).cast::<[f32; 4]>();
                    all.push(Remembered {
                        bodies: cache.cast::<[u32; 2]>().read(),
                        impulses: points.sub(3).read(),
                        offsets: points.sub(2).read(),
                        last: points.sub(1).read(),
                        held: half(cache.add(HELD).cast::<u16>().read()),
                    });
                }
                cache = cache.add(size * 16);
            }
        }
    }
    all
}
