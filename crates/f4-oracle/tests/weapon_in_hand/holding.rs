//! People lower their guns before walls and are at ease after a while, and shots begin and go where they should.

use std::cell::{Cell, RefCell};

use f4_ai::life::{Gun, Posture};
use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
};
use f4_forms::equipment::WeaponKind;
use f4_gameplay::armed::{
    holding::{Answer, Bearer, Handling, Hold, HoldingRules, Line, Look},
    muzzle::Barrel,
};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec2, Vec3};

use super::{
    forms::loaded,
    scene::{self, Person, STAND_INS, at, chance, pick},
    stage::{Object, offset, replaced, set_time},
};

/// One thing that happened, in either.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Looked { muzzle: [u32; 3], hand: [u32; 3], radius: u32, is_in_fight: bool },
    Changed(u32),
}

/// What physics and the body answer.
#[derive(Clone, Debug)]
struct World {
    answer: Answer,
    looks: bool,
    changes: bool,
    barrel: Option<Barrel>,
    player_talks: bool,
    uses_something: bool,
    is_in_active_combat: bool,
    notes: Vec<Note>,
}

/// A way from one place to another, and how thick it is.
type Way = ([f32; 3], [f32; 3], f32);

thread_local! {
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
    static ASKED: Cell<Option<Way>> = const { Cell::new(None) };
}

/// How many units of the game are one of physics, as it says itself.
const SCALE: usize = 0x1_45ac_74f4;

fn bits(place: [f32; 3]) -> [u32; 3] {
    place.map(f32::to_bits)
}

impl World {
    fn change(&mut self, state: u32) -> bool {
        self.notes.push(Note::Changed(state));
        self.changes
    }
}

/// Our side: what the world answers, and how large it is for physics.
struct Ours {
    world: World,
    scale: f32,
}

impl Handling for Ours {
    fn barrel(&mut self) -> Option<Barrel> {
        self.world.barrel
    }

    fn look(&mut self, line: Line) -> Option<Look> {
        let Line { muzzle, hand, radius, is_in_fight } = line;
        let [muzzle, hand] = [muzzle, hand].map(|place| bits((place * self.scale).to_array()));
        self.world.notes.push(Note::Looked { muzzle, hand, radius: (radius * self.scale).to_bits(), is_in_fight });
        self.world.looks.then_some(Look(1))
    }

    fn answer(&mut self, _: Look) -> Answer {
        self.world.answer
    }

    fn change(&mut self, gun: Gun, posture: &mut Posture) -> bool {
        let changes = self.world.change(gun as u32);
        if changes {
            posture.gun = gun;
        }
        changes
    }
}

fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(|world| action(world.as_mut().expect("a world was set")))
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

/// A node of a model that is at this place.
fn node_at(place: Option<Vec3>, number: usize) -> usize {
    static NODES: std::sync::LazyLock<[usize; 2]> = std::sync::LazyLock::new(|| [0; 2].map(|_| scene::leaked(0x200)));
    const TRANSLATION: usize = 0xa0;
    let Some(place) = place else { return 0 };
    // SAFETY: the node is never freed, and has its place there.
    unsafe { ((NODES[number] + TRANSLATION) as *mut [f32; 3]).write(place.to_array()) };
    NODES[number]
}

fn write<T>(address: usize, value: T) {
    // SAFETY: the game hands on places for such values.
    unsafe { (address as *mut T).write_unaligned(value) };
}

/// The layers that matter for a line, by whether somebody fights.
const FIGHT: u64 = 1 << 19;
const NO_FIGHT: u64 = FIGHT | 1 << 30;
const LAYERS: usize = 0x38;

answers! {
    0x1_40e0_f990 interaction(_actor: usize, to: &mut u32) -> *const u32 {
        *to = world(|world| u32::from(world.uses_something)) * 77;
        to
    }
    0x1_41db_cea0 results(_look: usize, _to: usize, _: usize) -> u32 {
        world(|world| match world.answer {
            Answer::Pending => 2,
            Answer::Known { .. } => 1,
            Answer::Lost => 0,
        })
    }
    0x1_41db_f500 has_hit(_result: usize) -> bool {
        world(|world| world.answer == Answer::Known { is_blocked: true })
    }
    0x1_40e0_5100 change(actor: usize, state: u32) -> bool {
        let changes = world(|world| world.change(state));
        if changes {
            const GUN: usize = 0x134;
            let now: u32 = at(actor + GUN);
            write(actor + GUN, now & !(0xf << 14) | state << 14);
        }
        changes
    }
    0x1_40df_ff60 ranged_index(_actor: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_40d9_79b0 fire_node(_actor: usize, _index: u32) -> usize {
        node_at(world(|world| world.barrel.and_then(|barrel| barrel.muzzle)), 0)
    }
    0x1_40e7_0ef0 weapon_bone(_process: usize, _actor: usize, _body: usize, _index: u32) -> usize {
        node_at(world(|world| world.barrel.and_then(|barrel| barrel.hand)), 1)
    }
    0x1_40db_6de0 aim_angles(_actor: usize, heading: &mut f32, pitch: &mut f32) -> bool {
        let arms = world(|world| world.barrel.map_or(Vec2::ZERO, |barrel| barrel.arms));
        (*heading, *pitch) = arms.into();
        true
    }
    0x1_40db_8e40 stance(_actor: usize, to: usize) -> usize { to }
    0x1_40e0_45e0 raised(_actor: usize, _index: u32, _stance: usize, _arms: usize, to: &mut [f32; 3]) -> bool {
        let raised = world(|world| world.barrel.and_then(|barrel| barrel.raised));
        *to = raised.unwrap_or_default().to_array();
        raised.is_some()
    }
    0x1_40d7_07c0 orientation(_actor: usize, to: usize) -> usize {
        let body = world(|world| world.barrel.map_or(Mat3::IDENTITY, |barrel| barrel.body));
        write(to, body.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]));
        to
    }
    0x1_40d9_61b0 filter(_actor: usize, to: &mut u32) -> *const u32 { *to = 0; to }
    0x1_41db_f010 make_request(to: usize, start: &[f32; 3], end: &[f32; 3], radius: f32, _: u32, _: bool) -> usize {
        ASKED.set(Some((*start, *end, radius)));
        // What the request holds on to is let go afterwards.
        write(to + LAYERS, 0_usize);
        to
    }
    0x1_41db_cc70 request(to: &mut i64, request: usize) -> *const i64 {
        /// Where a request has its layers.
        const OF_REQUEST: usize = 0x30;
        let (start, end, radius) = ASKED.take().expect("a request was made");
        let layers: u64 = at(request + OF_REQUEST);
        assert!([FIGHT, NO_FIGHT].contains(&layers), "{layers:#x}");
        world(|world| {
            let (muzzle, hand) = (bits(start), bits(end));
            let is_in_fight = layers == FIGHT;
            world.notes.push(Note::Looked { muzzle, hand, radius: radius.to_bits(), is_in_fight });
            *to = if world.looks { 5 } else { -1 };
        });
        to
    }
    0x1_40da_8e80 player_talks(_player: usize) -> bool { world(|world| world.player_talks) }
    0x1_40df_f2b0 fights_actively(_actor: usize) -> bool { world(|world| world.is_in_active_combat) }
}

thread_local! {
    static IS_DEAD: Cell<bool> = const { Cell::new(false) };
    static IS_IN_COMBAT: Cell<bool> = const { Cell::new(false) };
    static MODEL: Cell<usize> = const { Cell::new(0) };
}

extern "win64" fn is_dead(_actor: usize, _: bool) -> bool {
    IS_DEAD.get()
}

extern "win64" fn is_in_combat(_actor: usize) -> bool {
    IS_IN_COMBAT.get()
}

extern "win64" fn get_model(_actor: usize) -> usize {
    MODEL.get()
}

fn any_place(random: &mut Random) -> Vec3 {
    Vec3::from_array([0; 3].map(|_| random.between(-3000.0, 3000.0)))
}

fn any_barrel(random: &mut Random) -> Barrel {
    let angles = Vec3::new(0.0, 0.0, random.between(-3.0, 3.0));
    let tilted = Vec3::from_array([0; 3].map(|_| random.between(-3.0, 3.0)));
    Barrel {
        muzzle: (!chance(random, 4)).then(|| any_place(random)),
        hand: (!chance(random, 4)).then(|| any_place(random)),
        feet: any_place(random),
        body: rotation::from_angles(AngleOrder::Zxy, if chance(random, 4) { tilted } else { angles }),
        arms: Vec2::new(random.between(-1.0, 1.0), random.between(-1.0, 1.0)),
        raised: (!chance(random, 4)).then(|| any_place(random) / 50.0),
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn guns_are_held_the_same() {
    /// `AIProcess::UpdateGunState`, and `NotifyGunStateChanged`.
    const UPDATE: usize = 0x1_40e4_9790;
    const NOTE_CHANGE: usize = 0x1_40e4_9400;
    /// What is kept: the question, its timer, and when the gun changed.
    const LOOK: usize = 8;
    const TIMER: usize = 0x10;
    const CHANGED: usize = 0x18;
    const FILTER: usize = 0x1_458e_0ad8;
    const MODEL_FLAGS: usize = 0x108;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let rules: HoldingRules = game.settings(3);
    let mut random = Random::new(9);
    let mut notes = [0; 3];
    let answers = [STAND_INS, ANSWERS].concat();
    let mut model = Object::new(0x200);
    // SAFETY: as for drawing. The number of the scale and the pointer to the layers are the game's own.
    unsafe {
        *game.global::<usize>(FILTER) = scene::leaked(0x400);
        *game.global::<f32>(SCALE) = 1.0 / 70.0;
        replaced(game, &answers, || {
            let game = &*functions;
            for round in 0..super::rounds(400) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let is_player = chance(&mut random, 4);
                if is_player {
                    person.become_player(game);
                }
                person.body.functions[0x600 / 8] = is_dead as *const _;
                person.body.functions[0x7f0 / 8] = is_in_combat as *const _;
                person.body.functions[0x460 / 8] = get_model as *const _;
                person.body.functions[0x510 / 8] = scene::model as *const _;
                let mut posture = scene::posture(&mut random);
                person.set_posture(&posture);
                let high = &mut person.body.high;
                high.set(LOOK, -1_i64);
                high.set(TIMER, [f32::MIN, f32::MIN]);
                high.set(CHANGED, f32::MIN);
                let mut hold = Hold::default();
                let mut seconds = 10.0;
                let is_gun = person.held[0].form.data.stats.kind == Some(WeaponKind::Gun);
                for frame in 0..60 {
                    let at = format!("round {round}, frame {frame}");
                    seconds += pick(&[1.0 / 60.0, 0.05, 0.3, 3.0], &mut random);
                    let clock = set_time(game, seconds);
                    if chance(&mut random, 8) {
                        posture.gun = scene::posture(&mut random).gun;
                        person.set_posture(&posture);
                    }
                    let has_model = !chance(&mut random, 5);
                    let is_shown = !chance(&mut random, 6);
                    model.set(MODEL_FLAGS, if is_shown { 0_u64 } else { 1 << 39 });
                    MODEL.set(if has_model { model.address() } else { 0 });
                    IS_DEAD.set(chance(&mut random, 20));
                    IS_IN_COMBAT.set(chance(&mut random, 2));
                    let barrel = any_barrel(&mut random);
                    person.body.actor.set(offset::LOCATION, barrel.feet.to_array());
                    let is_blocked = chance(&mut random, 2);
                    let world = World {
                        answer: pick(&[Answer::Pending, Answer::Lost, Answer::Known { is_blocked }], &mut random),
                        looks: !chance(&mut random, 5),
                        changes: !chance(&mut random, 4),
                        barrel: Some(barrel),
                        player_talks: chance(&mut random, 4),
                        uses_something: chance(&mut random, 5),
                        is_in_active_combat: chance(&mut random, 3),
                        notes: Vec::new(),
                    };
                    let (actor, process) = (person.body.address(), person.body.process.address());
                    if chance(&mut random, 6) {
                        game.function::<unsafe extern "win64" fn(usize)>(NOTE_CHANGE)(process);
                        hold.note_change(clock);
                    }
                    WORLD.set(Some(world.clone()));
                    game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(process, actor);
                    let theirs = WORLD.take().unwrap().notes;

                    let bearer = Bearer {
                        is_player,
                        is_dead: IS_DEAD.get(),
                        uses_something: world.uses_something,
                        is_in_combat: IS_IN_COMBAT.get(),
                        is_in_active_combat: world.is_in_active_combat,
                        player_talks: world.player_talks,
                    };
                    let barrel = world.barrel.filter(|_| has_model && is_shown && is_gun);
                    let mut ours = Ours { world: World { barrel, ..world }, scale: *game.global::<f32>(SCALE) };
                    hold.update(&rules, &bearer, &mut posture, clock, &mut ours);
                    assert_eq!(ours.world.notes, theirs, "{at}: {bearer:?} {barrel:?}");
                    assert_eq!(posture.gun, person.posture().gun, "{at}");
                    for note in theirs {
                        let kind = match note {
                            Note::Looked { .. } => 0,
                            Note::Changed(1) => 1,
                            Note::Changed(_) => 2,
                        };
                        notes[kind] += 1;
                    }
                }
            }
        });
    }
    assert!(notes.iter().all(|&count| count > 100), "{notes:?}");
}
