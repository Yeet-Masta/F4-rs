//! Which bodies of parts the game joins to others. The tree is that of made-up things, and so are the bodies: the game
//! only asks them which one they are, and whether they can move.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{Arc, LazyLock, Mutex},
};

use f4_core::random::Random;
use f4_formats::nif::Nif;
use f4_forms::instance::{Assembly, Attached};
use f4_oracle::shading::nothing;
use f4_physics::{
    Body, Filter, Joint, Motion, Pose, Shape, System,
    body::{Damping, Mass, TopSpeed},
};
use f4_scene::parts::{Joined, Order, Paint, Thing, Viewer, joined_bodies, put_together};
use f4_world::body::{Blueprint, Node, Tie, TieFlags};
use glam::Vec3;

use super::{
    Address, call, locked,
    made_up::{PLAIN, mesh, some_parts},
    original, read,
    things::{FORMS, Owned, forget_made_up, make_up},
    whole::compare,
    write, zeros,
};

/// A body: its number, whether nothing moves it, and whether a joint holds it.
#[derive(Clone, Copy)]
struct Made {
    number: u32,
    is_fixed: bool,
    hangs: bool,
}

static BODIES: Mutex<BTreeMap<Address, Made>> = Mutex::new(BTreeMap::new());
/// What the game has joined: one, and what goes along with it.
static JOINED: Mutex<Vec<(u32, Vec<u32>)>> = Mutex::new(Vec::new());

fn body(address: Address) -> Made {
    locked(&BODIES)[&address]
}

extern "win64" fn number_of(body_object: Address, number: &mut u32) -> &mut u32 {
    *number = body(body_object).number;
    number
}

extern "win64" fn is_fixed(object: Address) -> bool {
    body(object).is_fixed
}

extern "win64" fn hangs(object: Address) -> bool {
    body(object).hangs
}

extern "win64" fn itself(object: Address) -> Address {
    object
}

extern "win64" fn some_world(_: Address) -> Address {
    1
}

/// Stands for `GetbhkNPCollisionObject`.
extern "win64" fn body_of(object: Address) -> Address {
    read(object, 0x100)
}

extern "win64" fn no() -> bool {
    false
}

/// Stands for `bhkUtilFunctions::AttachBodies`, with an `hkArray` of numbers.
extern "win64" fn join(_: Address, to: u32, others: Address) {
    let (first, count): (Address, u32) = (read(others, 0), read(others, 8));
    locked(&JOINED).push((to, (0..count as usize).map(|place| read(first, place * 4)).collect()));
}

/// The functions of a made-up body.
static FUNCTIONS: LazyLock<Address> = LazyLock::new(|| {
    /// `NiCollisionObject::IsbhkNPCollisionObject`.
    const IS_BODY: usize = 0xc8 / 8;
    let mut functions = vec![nothing as *const c_void; 64];
    functions[IS_BODY] = itself as *const c_void;
    functions.leak().as_ptr().expose_provenance()
});

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_bodies_are_joined() {
    const ROUNDS: u32 = 1500;
    let mut game = original::ready();
    game.havok();
    let replaced: [(usize, *const c_void); 8] = [
        (0x1_41d7_f7c0, number_of as *const c_void),
        (0x1_41d8_0d70, is_fixed as *const c_void),
        (0x1_41d8_0a50, hangs as *const c_void),
        // `IsCompoundBody`: no two bodies of a file move as one here.
        (0x1_41d8_0ae0, no as *const c_void),
        (0x1_41d7_f880, some_world as *const c_void),
        (0x1_41d7_f370, body_of as *const c_void),
        (0x1_41d8_dae0, join as *const c_void),
        // `bhkUtilFunctions::SyncInstanceTo3d`.
        (0x1_41d8_c540, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures are those of the originals. No other test here needs them.
        unsafe { game.replace(address, function) };
    }
    let mut random = Random::new(21);
    let parts = some_parts();
    let (mut groups, mut alone) = (0, 0);
    for round in 0..ROUNDS {
        let base = mesh(&mut random, &PLAIN, [true, false, false]);
        let mut assembly = Assembly::default();
        for &part in &parts[..1 + random.below(3) as usize] {
            let path = FORMS.get(part).unwrap().data.model.model.path.as_deref().unwrap();
            make_up(path, mesh(&mut random, &PLAIN, [false, true, false]));
            assembly.parts.push(Attached { part, index: 0, rank: 1, is_disabled: false });
        }
        let paint = Paint::default();
        let thing =
            Thing { assembly: &assembly, paint, additions: None, viewer: Viewer::Anybody, order: Order::ThingLast };
        let ours = put_together(Nif::read(&base).unwrap(), &thing, &FORMS, &Owned).unwrap();
        let (theirs, _) = original::put_together(&game, &base, &thing, &[]);
        let pairs = compare(&ours, theirs).unwrap_or_else(|problem| panic!("round {round}: {problem}")).pairs;

        // Half of the objects have a body.
        locked(&BODIES).clear();
        let mut blueprint = Blueprint::default();
        let mut system = System::default();
        for &(block, object) in &pairs {
            let placed = ours.mesh.blocks[block].placed().unwrap();
            let parent = pairs.iter().position(|&(other, _)| {
                ours.mesh.blocks[other]
                    .node()
                    .is_some_and(|node| node.children.iter().any(|child| child.0 == Some(block)))
            });
            let has_body = random.below(2) == 0;
            let number = system.bodies.len();
            let made = Made { number: number as u32, is_fixed: random.below(4) == 0, hangs: random.below(6) == 0 };
            if has_body {
                let address = zeros(0x40);
                write(address, 0, *FUNCTIONS);
                write(address, 0x10, object.address());
                write(object.address(), 0x100, address);
                locked(&BODIES).insert(address, made);
                system.bodies.push(Body {
                    shape: Arc::new(Shape::Sphere { center: Vec3::ZERO, radius: 1.0 }),
                    materials: Vec::new(),
                    pose: Pose::default(),
                    motion: if made.is_fixed { Motion::Fixed } else { Motion::Dynamic },
                    mass: Mass::default(),
                    shape_mass: None,
                    damping: Damping::default(),
                    top_speed: TopSpeed::default(),
                    filter: Filter::default(),
                    is_trigger: false,
                    reports_hits: false,
                    starts_held: false,
                });
                if made.hangs {
                    system.joints.push(Joint {
                        bodies: (number, None),
                        frames: [Pose::default(); 2],
                        slide: Default::default(),
                        turn: Default::default(),
                        lean: [None; 2],
                        length: None,
                        stiffness: 1.0,
                        strength: Default::default(),
                        friction: Default::default(),
                        motor: Default::default(),
                    });
                }
            }
            let tie = has_body.then_some(Tie { system: 0, body: number, flags: TieFlags::default() });
            blueprint.nodes.push(Node { name: placed.object.name, block, parent, place: placed.transform, tie });
        }
        blueprint.systems = vec![Arc::new(system)];
        let number = |node: usize| blueprint.nodes[node].tie.unwrap().body as u32;
        let ours: Vec<(u32, Vec<u32>)> = joined_bodies(&ours.mesh, &blueprint)
            .into_iter()
            .map(|Joined { to, parts }| (number(to), parts.into_iter().map(number).collect()))
            .collect();
        locked(&JOINED).clear();
        call!(
            game,
            0x1_4040_2d50,
            fn(Address, Address, Address, bool),
            zeros(0x100),
            theirs.address(),
            original::make_parts(&game, &assembly),
            false
        );
        let theirs = std::mem::take(&mut *locked(&JOINED));
        assert_eq!(ours, theirs, "round {round}");
        groups += theirs.iter().filter(|(_, parts)| !parts.is_empty()).count();
        alone += theirs.iter().filter(|(_, parts)| parts.is_empty()).count();
    }
    forget_made_up();
    println!("{groups} joined, {alone} with nothing to join");
    assert!(groups > 200, "{groups}");
}
