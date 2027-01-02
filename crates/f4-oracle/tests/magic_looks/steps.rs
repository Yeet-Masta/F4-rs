//! Models and glows from their first moment to their last, step by step.

use std::{ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_forms::{Link, shader::EffectShader};
use f4_oracle::{game::Game, shading::Memory};
use f4_scene::{
    effects::{
        Target,
        cover::{self, Change, Cover, Look, Progress},
        lead::{Hold, Lead},
        model::{self, Model, ModelSettings, Motion, Stage},
    },
    temporary::glow::GlowSettings,
};

use crate::{
    PEOPLE, Person, at, game,
    leads::{magic, their},
    nothing,
    places::Node,
    replace_all,
};

/// Where a `BSTempEffect` and a `ReferenceEffect` have their fields.
mod field {
    pub const LIFETIME: usize = 0x10;
    pub const AGE: usize = 0x20;
    pub const CONTROLLER: usize = 0x30;
    pub const TARGET: usize = 0x38;
    pub const FACING: usize = 0x3c;
    pub const IS_OVER: usize = 0x40;
}

/// A copy of a table of the game with other functions at some offsets.
fn table(game: &Game, address: usize, others: &[(usize, *const c_void)]) -> usize {
    // SAFETY: the tables of effects are longer than that.
    let mut functions = unsafe { std::slice::from_raw_parts(game.global::<usize>(address), 0x44) }.to_vec();
    for &(offset, function) in others {
        functions[offset / 8] = function as usize;
    }
    Box::leak(functions.into_boxed_slice()).as_ptr() as usize
}

/// What the model of an effect does in the next step, and what was asked of it.
#[derive(Clone, Copy, Debug, Default)]
struct Played {
    is_loaded: bool,
    /// Whether it has a graph, and whether that is being loaded.
    has_graph: bool,
    graph_loads: bool,
    takes_event: bool,
    can_attach: bool,
    /// The `NiControllerManager` and its sequence, if the model has one.
    manager: usize,
    sequence: usize,
    phase: Option<f32>,
    starts: u32,
    stops: u32,
}

static PLAYED: Mutex<Played> = Mutex::new(Played {
    is_loaded: false,
    has_graph: false,
    graph_loads: false,
    takes_event: false,
    can_attach: false,
    manager: 0,
    sequence: 0,
    phase: None,
    starts: 0,
    stops: 0,
});

fn played<R>(action: impl FnOnce(&mut Played) -> R) -> R {
    action(&mut PLAYED.lock().unwrap())
}

unsafe extern "win64" fn is_loaded(_: usize) -> bool {
    played(|played| played.is_loaded)
}
unsafe extern "win64" fn load_graph(_: usize, _: usize, _: u32) -> bool {
    played(|played| {
        played.graph_loads = played.has_graph;
        played.has_graph
    })
}
unsafe extern "win64" fn graph_loads(_: usize) -> bool {
    played(|played| played.graph_loads)
}
unsafe extern "win64" fn has_graph(_: usize, _: usize) -> bool {
    played(|played| played.has_graph)
}
unsafe extern "win64" fn manager(_: usize) -> usize {
    played(|played| played.manager)
}
unsafe extern "win64" fn sequence(_: usize, _: usize) -> usize {
    played(|played| played.sequence)
}
unsafe extern "win64" fn start_sequence(_: usize, _: u32, _: bool, _: f32, _: f32) -> bool {
    played(|played| played.starts += 1);
    true
}
unsafe extern "win64" fn set_phase(_: usize, phase: f32) {
    played(|played| played.phase = Some(phase));
}
unsafe extern "win64" fn stop_sequence(_: usize, _: f32) -> bool {
    played(|played| played.stops += 1);
    true
}
unsafe extern "win64" fn attach(_: usize) -> bool {
    played(|played| played.can_attach)
}
/// Stands for `NotifyAnimationGraphImpl`.
unsafe extern "win64" fn notify(_: usize, event: *const usize) -> bool {
    /// `FixedStrings::strStopEffect`.
    const STOP_EFFECT: usize = 0x1_458d_5158;
    assert_eq!(event as usize, STOP_EFFECT);
    played(|played| played.takes_event)
}

/// A controller, whose answers are behind it.
struct Controller(Box<Memory>);

impl Controller {
    const SCALE: usize = 0x100;
    const PART: usize = 0x108;

    fn new() -> Self {
        let mut functions = vec![nothing as *const () as usize; 0x40];
        functions[3] = Self::scale as *const () as usize;
        functions[15] = Self::part as *const () as usize;
        functions[28] = Self::yes as *const () as usize;
        functions[29] = Self::yes as *const () as usize;
        let mut controller = Memory::new();
        controller.set(0, Box::leak(functions.into_boxed_slice()).as_ptr());
        controller.set(Self::SCALE, 1.0f32);
        Self(controller)
    }

    unsafe extern "win64" fn scale(controller: usize) -> f32 {
        at(controller, Self::SCALE)
    }

    unsafe extern "win64" fn part(controller: usize) -> usize {
        at(controller, Self::PART)
    }

    /// Stands for `GetAllowTargetRoot` and `IsReadyForAttach`.
    unsafe extern "win64" fn yes(_: usize) -> bool {
        true
    }
}

/// What a person is at a step.
fn change_target(random: &mut Random, person: &mut Person, node: &Node) -> Target {
    /// The flags of a form that is deleted or disabled.
    const OFF: [u32; 2] = [1 << 5, 1 << 11];
    let has_model = random.below(60) != 0;
    let is_off = random.below(80) == 0;
    person.0.set(Person::MODEL, if has_model { node.0.address() } else { 0 });
    person.0.set(0x10, if is_off { OFF[random.below(2) as usize] } else { 0 });
    if is_off { Target::Off { has_model } } else { Target::There { has_model } }
}

/// A model as the test lets it play.
#[derive(Debug, Default)]
struct Ours {
    is_loaded: bool,
    can_attach: bool,
    takes_event: bool,
    motion: Option<Motion>,
    started: Option<(f32, f32)>,
    stops: u32,
}

impl Stage for Ours {
    fn is_loaded(&mut self) -> bool {
        self.is_loaded
    }
    fn start(&mut self, scale: f32, age: f32) {
        self.started = Some((scale, age));
    }
    fn attach(&mut self) -> bool {
        self.can_attach
    }
    fn change_body(&mut self, _: bool) {}
    fn animate(&mut self, _: f32) -> Motion {
        self.motion.unwrap_or(Motion::Graph)
    }
    fn stop_sequence(&mut self) {
        self.stops += 1;
    }
    fn finish(&mut self) -> bool {
        self.takes_event
    }
}

#[test]
#[ignore = "needs the game's executable"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn models_begin_and_end_as_in_the_game() {
    const TABLE: usize = 0x1_42d3_06f8;
    const UPDATE: usize = 0x1_40c7_4c00;
    const PROCESS_EVENT: usize = 0x1_40c7_5a80;
    /// `FixedStrings::strEndAnim`.
    const END_ANIM: usize = 0x1_458d_5150;
    /// `GetSequenceByName`, which is also how other tables are searched.
    const FIND_SEQUENCE: usize = 0x1_4013_ec10;
    let mut game = game();
    let functions: [(usize, *const c_void); 16] = [
        // `BGSArtObjectCloneTask::PollAvailableState`.
        (0x1_402e_57d0, is_loaded as _),
        // `HasAnimationLoadingTask`, `CreateBackgroundSimpleManager` and `IsAnimationLoadingComplete`.
        (0x1_4082_1a80, graph_loads as _),
        (0x1_4082_18e0, load_graph as _),
        (0x1_4082_1a90, graph_loads as _),
        (0x1_4081_cf50, has_graph as _),
        // `SetAnimationGraphTargets`, `ProcessSelectiveUpdate` and `NiAVObject::Update`.
        (0x1_4081_dbb0, nothing as _),
        (0x1_41c9_3ad0, nothing as _),
        (0x1_41ba_3be0, nothing as _),
        (0x1_41c0_f840, manager as _),
        // `DeactivateAll`, `Activate` and `SetPhase`.
        (0x1_4042_a760, nothing as _),
        (0x1_41c1_5670, start_sequence as _),
        (0x1_41c1_36f0, set_phase as _),
        // `AttachHitEffectArt`, `RestoreLoadedAnimationData` and `ClearAnimationLoadingTask`.
        (0x1_40c7_5c20, attach as _),
        (0x1_40c7_64f0, nothing as _),
        (0x1_4082_1ab0, nothing as _),
        // `Actor::IsKnockedOut`.
        (0x1_40d8_9d90, nothing as _),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let table = table(&game, TABLE, &[]);
    let holder = {
        let mut functions = [nothing as *const () as usize; 0x40];
        functions[1] = notify as *const () as usize;
        functions
    };
    let mut random = Random::new(11);
    let [mut ends, mut last_animations, mut sequences, mut steps] = [0; 4];
    for round in 0..3000 {
        let settings: ModelSettings = game.settings(if round % 3 == 0 { round } else { 0 });
        let (mut art, node) = (Node::new(), Node::new());
        let (mut task, mut its_manager, mut its_sequence) = (Memory::new(), Memory::new(), Memory::new());
        art.0.set(8, 100u32);
        task.set(0x30, 100u32);
        task.set(0xc0, art.0.address());
        let mut person = Person::new();
        *PEOPLE.lock().unwrap() = vec![person.0.address()];
        let mut controller = Controller::new();
        let scale = [1.0, 2.5, -0.5][random.below(3) as usize];
        controller.0.set(Controller::SCALE, scale);

        // What moves it: a graph, a sequence that repeats or ends, one that does nothing, or none.
        let kind = random.below(5);
        let has_graph = kind == 0;
        let motion = match kind {
            1 => Motion::Repeats,
            2 => Motion::Ends,
            _ => Motion::Graph,
        };
        let mut functions_of_sequence = [nothing as *const () as usize; 0x40];
        functions_of_sequence[0x140 / 8] = stop_sequence as *const () as usize;
        its_sequence.set(0, functions_of_sequence.as_ptr());
        its_sequence.set(0x40, if kind == 2 { 2u32 } else { 0 });
        its_sequence.set(0x4c, 1.0f32);
        its_sequence.set(0x50, if kind == 3 { 1.0f32 } else { 4.0 });
        its_sequence.set(0x68, 1u32);
        let takes_event = has_graph && random.below(3) != 0;
        let can_attach = random.below(4) != 0;
        played(|played| {
            *played = Played {
                has_graph,
                takes_event,
                can_attach,
                manager: if (1..4).contains(&kind) { its_manager.address() } else { 0 },
                sequence: its_sequence.address(),
                ..Played::default()
            };
        });
        its_manager.set(0x10, 0u16);

        let lifetime = [None, Some(0.0), Some(random.between(0.5, 6.0)), Some(f32::MAX)][random.below(4) as usize];
        let lead = Lead { scale, ..Lead::own(Some(0u8), None, false) };
        let mut ours = Model::new(lead, lifetime, false);
        let mut stage = Ours { can_attach, takes_event, motion: Some(motion), ..Ours::default() };
        let mut theirs = Memory::new();
        theirs.set(0, table);
        theirs.set(0x48, holder.as_ptr());
        theirs.set(field::LIFETIME, lifetime.unwrap_or(-1.0));
        theirs.set(field::CONTROLLER, controller.0.address());
        theirs.set(field::TARGET, 1u32);
        theirs.set(0xc0, task.address());
        let loads_in = random.below(4);
        for step in 0..80 {
            let about = || format!("round {round}, step {step}");
            let mut target = change_target(&mut random, &mut person, &node);
            if has_graph && ours.flags.is_empty() {
                // In the original, an effect is gone if the model of its target goes while its own graph is loaded, and
                // waits if it goes before or after that. Ours always waits.
                person.0.set(Person::MODEL, node.0.address());
                target = match target {
                    Target::Off { .. } => Target::Off { has_model: true },
                    _ => Target::There { has_model: true },
                };
            }
            played(|played| played.is_loaded = step >= loads_in);
            // A graph is loaded in a step of its own, once the model is there.
            stage.is_loaded = step >= loads_in && (!has_graph || played(|played| played.graph_loads));
            // The original asks the lead for the size before the graph is loaded, and ours after that.
            if random.below(50) == 0 && !(has_graph && ours.flags.is_empty()) {
                theirs.set(field::CONTROLLER, 0usize);
                theirs.set(field::IS_OVER, true);
                ours.lead = None;
                ours.clock.is_over = true;
            }
            if random.below(60) == 0 {
                let mut event = Memory::new();
                event.set(8, at::<usize>(END_ANIM, 0));
                // SAFETY: the signature of `ProcessEvent`, for the part of the effect that listens.
                unsafe {
                    let hear = game.function::<unsafe extern "win64" fn(usize, usize, usize)>(PROCESS_EVENT);
                    hear(theirs.address() + 0x60, event.address(), 0);
                }
                ours.hear(model::END_EVENT);
            }
            let seconds = random.between(0.0, 0.4);
            // SAFETY: the signatures of `GetSequenceByName` and `Update`.
            let goes_on = unsafe {
                game.with_replaced(FIND_SEQUENCE, sequence as *const c_void, |game| {
                    let update = game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(UPDATE);
                    update(theirs.address(), seconds)
                })
            };
            let before = ours.clone();
            assert_eq!(ours.update(seconds, target, &settings, &mut stage), goes_on, "{target:?}, {before:?}");
            if !goes_on {
                ends += 1;
                assert_eq!(stage.stops, played(|played| played.stops), "{}", about());
                sequences += stage.stops;
                last_animations += u32::from(ours.flags.contains(model::Flags::LAST_ANIMATION));
                break;
            }
            steps += 1;
            assert_eq!(ours.clock.age, theirs.get::<f32>(field::AGE), "{}", about());
            assert_eq!(ours.clock.lifetime.unwrap_or(-1.0), theirs.get::<f32>(field::LIFETIME), "{}", about());
            assert_eq!(ours.clock.is_over, theirs.get::<bool>(field::IS_OVER), "{}", about());
            assert_eq!(ours.flags.bits(), theirs.get::<u32>(0xd0), "{}", about());
            let theirs_played = played(|played| *played);
            assert_eq!(stage.stops, theirs_played.stops, "{}", about());
            if let Some((scale, _)) = stage.started {
                assert_eq!(scale, art.0.get::<f32>(0x6c), "{}", about());
                assert_eq!(theirs_played.starts, u32::from((1..4).contains(&kind)), "{}", about());
            }
        }
    }
    let _: ModelSettings = game.settings(0);
    println!("{steps} steps, {ends} ends, {last_animations} last animations, {sequences} with a sequence stopped");
    assert!(ends > 2000 && sequences > 300 && last_animations > 50 && steps > 20_000);
}

/// What the game does with the shapes and the particles, by the address of the node.
static CHANGES: Mutex<Vec<Change<usize>>> = Mutex::new(Vec::new());

unsafe extern "win64" fn put_on(_: usize, node: usize, _: usize, _: bool) -> u32 {
    if node != 0 {
        CHANGES.lock().unwrap().push(Change::PutOn(node));
    }
    0
}
unsafe extern "win64" fn take_off(_: usize, node: usize, _: usize) {
    if node != 0 {
        CHANGES.lock().unwrap().push(Change::TakeOff(node));
    }
}
/// Where `BSMagicShaderParticles` says whether it is on somebody.
const IS_APPLIED: usize = 0x11;
unsafe extern "win64" fn move_particles(particles: usize, node: usize, _: u32) {
    let mut changes = CHANGES.lock().unwrap();
    // They are taken away from where they were just before that.
    changes.pop_if(|change| *change == Change::RemoveParticles);
    changes.push(Change::MoveParticles(node));
    // SAFETY: the effect has its particles there.
    unsafe { *((particles + IS_APPLIED) as *mut bool) = true };
}
unsafe extern "win64" fn remove_particles(particles: usize) {
    if at(particles, IS_APPLIED) {
        CHANGES.lock().unwrap().push(Change::RemoveParticles);
    }
    // SAFETY: as above.
    unsafe { *((particles + IS_APPLIED) as *mut bool) = false };
}
unsafe extern "win64" fn stop_particles(_: usize) {
    CHANGES.lock().unwrap().push(Change::StopParticles);
}
unsafe extern "win64" fn yes() -> bool {
    true
}
/// Stands for the look at textures that are awaited: all are there.
unsafe extern "win64" fn all_are_loaded(requests: usize, counter: *const *mut u32, _: bool) {
    // SAFETY: the game gives the list and the place of its counter.
    unsafe { **counter = at(requests, 0x10) };
}

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn glows_begin_and_end_as_in_the_game() {
    const TABLE: usize = 0x1_42d3_2050 - 0x178;
    const UPDATE: usize = 0x1_40c8_0570;
    const SUSPEND: usize = 0x1_40c8_0ae0;
    const DETACH: usize = 0x1_40c8_1520;
    const PUSH: usize = 0x1_40c8_12d0;
    const POP: usize = 0x1_40c8_12f0;
    /// `pPlayer_2`, whose two bodies are asked for.
    const PLAYER: usize = 0x1_45aa_4388;
    /// How many textures are awaited.
    const AWAITED: usize = 0x78;
    let mut game = game();
    let forms = magic(&mut game);
    let functions: [(usize, *const c_void); 9] = [
        // `StartEffectShader` and `StopEffectShader`.
        (0x1_4031_1af0, put_on as _),
        (0x1_4031_1cc0, take_off as _),
        // `Apply`, `Remove`, `Stop` and `QReady` of the particles.
        (0x1_401c_c790, move_particles as _),
        (0x1_401c_c960, remove_particles as _),
        (0x1_401c_ca40, stop_particles as _),
        (0x1_401c_c6c0, yes as _),
        (0x1_40c8_2330, all_are_loaded as _),
        (0x1_40c8_1710, nothing as _),
        // `BSSoundHandle::IsValid`.
        (0x1_41ac_81f0, nothing as _),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let table = table(&game, TABLE, &[]);
    let mut player = Person::new();
    player.0.set(0x28, 1u32);
    // SAFETY: the global is the address of the player.
    unsafe { game.global::<usize>(PLAYER).write(player.0.address()) };
    let settings = GlowSettings::default();
    let mut random = Random::new(13);
    let [mut ends, mut steps, mut moves, mut suspends, mut covered] = [0; 5];
    for form in forms.effect_shaders.iter().cycle().take(forms.effect_shaders.len() * 12) {
        let shader = &form.data;
        let has_texture = [&shader.texture, &shader.holes, &shader.palette].into_iter().flatten().count() > 0;
        if shader.flags & EffectShader::NO_TEXTURE != 0 || !has_texture {
            continue;
        }
        let nodes = [(); 3].map(|()| Node::new());
        let mut person = Person::new();
        *PEOPLE.lock().unwrap() = vec![person.0.address()];
        let mut controller = Controller::new();
        let is_on_weapon = random.below(4) == 0;
        let lifetime = [None, Some(random.between(0.5, 6.0)), Some(f32::MAX)][random.below(3) as usize];
        let link: Link<EffectShader> = Link::new(form.id);
        let lead = Lead {
            hold: if is_on_weapon { Hold::Weapon } else { Hold::Body },
            lasts: random.below(4) != 0,
            has_flare: random.below(4) != 0,
            age: if random.below(3) == 0 { random.between(0.0, 4.0) } else { 0.0 },
            ..Lead::own(Some(0u8), None, false)
        };
        let mut theirs = Memory::new();
        // SAFETY: the constructor fills an object that is large enough.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40c7_ffb0)(theirs.address()) };
        theirs.set(0, table);
        theirs.set(field::LIFETIME, lifetime.unwrap_or(-1.0));
        theirs.set(field::AGE, lead.age);
        theirs.set(field::IS_OVER, !lead.lasts);
        theirs.set(field::CONTROLLER, controller.0.address());
        theirs.set(field::TARGET, 1u32);
        theirs.set(field::FACING, 0u32);
        theirs.set(0x58, 1u8);
        theirs.set(AWAITED, 1u32);
        theirs.set(0xf0, their(Some(link)));
        theirs.set(0x108, if lead.has_flare { 0.0f32 } else { 100.0 });
        theirs.set(0x118, if is_on_weapon { 0x40u32 } else { 0 });
        let mut ours: Cover<u8, usize> = Cover::new(lead, (link, shader), lifetime);
        let mut body = 0;
        for step in 0..90 {
            let about = || format!("{} in step {step}", form.id);
            if random.below(30) == 0 {
                body = random.below(3) as usize;
            }
            let target = change_target(&mut random, &mut person, &nodes[body]);
            let (Target::There { has_model } | Target::Off { has_model }) = target else { unreachable!() };
            // A weapon has its root from its lead only.
            let root = has_model.then(|| nodes[body].0.address());
            controller.0.set(Controller::PART, if is_on_weapon { root.unwrap_or(0) } else { 0 });
            if random.below(60) == 0 {
                theirs.set(field::CONTROLLER, 0usize);
                theirs.set(field::IS_OVER, true);
                ours = release(ours);
            }
            if random.below(40) == 0 {
                theirs.set(0x118, theirs.get::<u32>(0x118) | 4);
                ours.flags |= cover::Flags::RESTARTS;
            }
            match random.below(24) {
                0 => {
                    // SAFETY: the signature of `Push`.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(PUSH)(theirs.address()) };
                    ours.cover();
                }
                // While it is taken off, the original keeps how strong it was, and ours starts again.
                1..4 if has_model && !ours.flags.contains(cover::Flags::SUSPENDED) => {
                    let was_covered = ours.glow.times().covered_by == 1;
                    // SAFETY: the signature of `Pop`.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(POP)(theirs.address()) };
                    ours.uncover(shader);
                    if was_covered {
                        // The original puts it on the shapes at once, and ours with the next step. So theirs does it
                        // once more then.
                        theirs.set(0x118, theirs.get::<u32>(0x118) | 4);
                    }
                }
                _ => {}
            }
            covered += ours.glow.times().covered_by;
            let root_now = root.filter(|_| !is_on_weapon || ours.lead.is_some());
            if random.below(40) == 0 && matches!(target, Target::There { .. }) {
                CHANGES.lock().unwrap().clear();
                // SAFETY: the signature of `Suspend`.
                unsafe { game.function::<unsafe extern "win64" fn(usize)>(SUSPEND)(theirs.address()) };
                assert_eq!(ours.suspend(root_now), *CHANGES.lock().unwrap(), "{}", about());
                suspends += 1;
            }
            let seconds = random.between(0.0, 0.3);
            let look = Look {
                target,
                root: root_now,
                // The original begins a step after it has seen that all is loaded.
                is_loaded: theirs.get::<u32>(0x118) & 8 != 0,
                visibility: 1.0,
                is_third_person: false,
            };
            CHANGES.lock().unwrap().clear();
            // SAFETY: the signature of `Update`.
            let goes_on = unsafe {
                game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(UPDATE)(theirs.address(), seconds)
            };
            let progress = ours.update(shader, seconds, &look, &settings);
            let changes = match progress {
                Progress::Ends => {
                    assert!(!goes_on, "{} is still there: {target:?}", about());
                    CHANGES.lock().unwrap().clear();
                    // SAFETY: the signature of `DetachImpl`.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(DETACH)(theirs.address()) };
                    let mut changes = ours.take_off(root_now);
                    // The original leaves somebody alone who is off, as nothing of them is seen.
                    if matches!(target, Target::Off { .. }) {
                        changes.retain(|change| *change == Change::RemoveParticles);
                    }
                    let mut theirs = CHANGES.lock().unwrap().clone();
                    if changes.last() == Some(&Change::RemoveParticles) && !theirs.contains(&Change::RemoveParticles) {
                        // They were taken away before.
                        theirs.push(Change::RemoveParticles);
                    }
                    assert_eq!(changes, theirs, "{}: {target:?}", about());
                    ends += 1;
                    break;
                }
                Progress::Waits(changes) | Progress::Shines(_, changes) => changes,
            };
            assert!(goes_on, "{} is gone: {target:?}", about());
            assert_eq!(changes, *CHANGES.lock().unwrap(), "{}", about());
            moves += u32::from(changes.iter().any(|change| matches!(change, Change::TakeOff(_))));
            let times = ours.glow.times();
            assert_eq!(times.age, theirs.get::<f32>(field::AGE), "{}", about());
            assert_eq!(times.progress, theirs.get::<f32>(0x108), "{}", about());
            assert_eq!(times.seen_for, theirs.get::<f32>(0x114), "{}", about());
            assert_eq!(times.is_over, theirs.get::<bool>(field::IS_OVER), "{}", about());
            assert_eq!(times.covered_by, theirs.get::<u32>(0x11c), "{}", about());
            assert_eq!((ours.flags | cover::Flags::LOADED).bits(), theirs.get::<u32>(0x118) | 8, "{}", about());
            steps += 1;
        }
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(PLAYER).write(0) };
    println!("{steps} steps, {ends} ends, {moves} moves, {suspends} times suspended");
    assert!(ends > 300 && steps > 10_000 && moves > 300 && covered > 500);
}

/// The lead of a glow is over.
fn release(cover: Cover<u8, usize>) -> Cover<u8, usize> {
    let mut effect = f4_scene::effects::Effect::Cover(cover);
    effect.release();
    match effect {
        f4_scene::effects::Effect::Cover(cover) => cover,
        f4_scene::effects::Effect::Model(_) => unreachable!("it was a glow"),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn glows_leave_out_the_same_nodes() {
    /// `MagicNodeFilterFunction`, and `CombinedNodeFilterFunction`, which leaves out weapons too.
    const FILTERS: [(usize, u32); 2] = [(0x1_40c8_1f00, 0), (0x1_40c8_1f30, EffectShader::NO_WEAPONS)];
    let game = game();
    // SAFETY: the signature of `WeaponUtils::InitializeArrays`, which fills the names of bones.
    unsafe { game.function::<unsafe extern "win64" fn()>(0x1_4035_9f00)() };
    let names = [
        "Head",
        "head",
        "NPC L MagicNode [LMag]",
        "NPC R MagicNode [RMag]",
        "Shield",
        "Quiver",
        "Weapon",
        "WeaponSword",
        "WeaponDagger",
        "WeaponAxe",
        "WeaponMace",
        "WeaponBack",
        "WeaponBow",
        "WeaponLeft",
        "WeaponStaff",
        "Chest",
        "",
    ];
    for name in names {
        let text = std::ffi::CString::new(name).unwrap();
        let mut fixed = 0usize;
        for (filter, flags) in FILTERS {
            // SAFETY: the signatures of the constructor of `BSFixedString` and of both functions.
            let theirs = unsafe {
                let make = game.function::<unsafe extern "win64" fn(*mut usize, *const i8)>(0x1_41b4_1d40);
                make(&raw mut fixed, text.as_ptr());
                game.function::<unsafe extern "win64" fn(*const usize) -> bool>(filter)(&raw const fixed)
            };
            let shader = EffectShader { flags, ..EffectShader::default() };
            assert_eq!(cover::leaves_out(name, &shader), theirs, "{name} with {flags:#x}");
        }
    }
}
