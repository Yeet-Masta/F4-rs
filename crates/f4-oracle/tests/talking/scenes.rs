//! How scenes go on, phase by phase.
//!
//! What actors do is replaced on both sides by something that only takes some time. Everything else of the game runs.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Link,
    condition::Condition,
    quest::Quest,
    scene::{Action, ActionKind, Scene},
};
use f4_gameplay::{
    dialogue::{Circumstances, Talk},
    scenes::{Cast, Director, Disturbance, Doing, Event, Part, Performance, Plan, Presence, SceneSettings},
};
use f4_oracle::{game::Game, records::GameForm};
use f4_world::ReferenceKey;

use crate::stage::{Plugins, Stage, World, chance, changed_plugins, is_running, plugins, put, with_stage};

/// Something that an actor is told, or that is asked about all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Call {
    Start(usize),
    Update(usize),
    End(usize),
    Leave(usize),
    CanBegin,
    Gather,
    Dismiss,
    Greet(u32),
}

/// What is the same on both sides: how long things take, and who is where.
#[derive(Clone, Copy, Default)]
struct Script {
    seed: u32,
    frame: u32,
    /// The actor who can be the player.
    first_actor: u32,
}

impl Script {
    fn chance(self, what: u32) -> u32 {
        chance(self.seed, what)
    }

    fn changing(self, what: u32, frames: u32) -> u32 {
        chance(self.seed ^ 0x5555_0000, what.wrapping_add(1000 * (self.frame / frames)))
    }

    fn start(self, place: usize) -> Doing {
        if self.changing(place as u32, 1) % 12 == 0 { Doing::IsOver } else { Doing::GoesOn }
    }

    fn update(self, place: usize, is_package: bool) -> Doing {
        match self.changing(200 + place as u32, 1) % 32 {
            0..8 => Doing::IsOver,
            8 => Doing::BeginsSceneAnew,
            9..12 if is_package => Doing::BeginsAgain,
            _ => Doing::GoesOn,
        }
    }

    fn presence(self, actor: u32) -> Presence {
        if actor == Action::NOBODY {
            return Presence::Nobody;
        }
        match self.changing(actor.wrapping_add(400), 10) % 16 {
            0 => Presence::Nobody,
            1 => Presence::Thing { is_elsewhere: false },
            2 => Presence::Thing { is_elsewhere: true },
            3 if actor == self.first_actor => Presence::Player,
            4 => Presence::Actor { is_unavailable: true, is_elsewhere: false },
            5 => Presence::Actor { is_unavailable: false, is_elsewhere: true },
            _ => Presence::Actor { is_unavailable: false, is_elsewhere: false },
        }
    }

    fn is_out_of_reach(self) -> bool {
        self.changing(600, 20) % 8 == 0
    }

    fn can_begin(self) -> bool {
        self.changing(601, 1) % 3 != 0
    }

    fn is_disturbed(self, by: Disturbance) -> bool {
        self.changing(602 + by as u32, 2) % 3 != 0
    }

    fn player_is_elsewhere(self) -> bool {
        self.changing(609, 6) % 3 == 0
    }

    fn has_menu(self) -> bool {
        self.chance(606) % 8 == 0
    }

    fn quest_waits(self) -> bool {
        self.chance(607) % 3 != 0
    }

    fn distance(self, scene: u32) -> f32 {
        (self.chance(scene) % 2500) as f32
    }
}

/// The actors as the port sees them.
struct Actors {
    script: Script,
    world: World,
    calls: Vec<Call>,
}

impl Circumstances for Actors {
    fn is_true(&mut self, condition: &Condition, _: Talk, _: Option<Link<Quest>>) -> bool {
        self.world.ask(condition)
    }

    fn is_running(&self, quest: Link<Quest>) -> bool {
        self.world.is_running(quest)
    }

    fn player(&self) -> Option<ReferenceKey> {
        self.world.player()
    }

    fn is_activated(&self, somebody: ReferenceKey) -> bool {
        self.world.is_activated(somebody)
    }
}

impl Cast for Actors {
    fn presence(&self, _: &Plan, actor: u32) -> Presence {
        self.script.presence(actor)
    }

    fn reference(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn is_out_of_reach(&self, _: Link<Quest>, _: u32) -> bool {
        self.script.is_out_of_reach()
    }

    fn is_optional(&self, plan: &Plan, actor: u32) -> bool {
        plan.is_optional(actor)
    }

    fn can_begin(&mut self, _: &mut Performance, _: &mut Random) -> bool {
        self.calls.push(Call::CanBegin);
        self.script.can_begin()
    }

    fn gather(&mut self, _: &mut Performance) {
        self.calls.push(Call::Gather);
    }

    fn note_begin(&mut self, _: &Performance) {}

    fn dismiss(&mut self, _: &mut Performance) {
        self.calls.push(Call::Dismiss);
    }

    fn start(&mut self, _: &mut Performance, place: usize, _: &mut Random) -> Doing {
        self.calls.push(Call::Start(place));
        self.script.start(place)
    }

    fn update(&mut self, scene: &mut Performance, place: usize, _: &mut Random) -> Doing {
        self.calls.push(Call::Update(place));
        self.script.update(place, matches!(scene.plan().actions[place].kind, ActionKind::Packages(_)))
    }

    fn end(&mut self, _: &mut Performance, place: usize, _: &mut Random) -> bool {
        self.calls.push(Call::End(place));
        true
    }

    fn forget(&mut self, _: &mut Performance, _: usize) {}

    fn is_talking(&self, _: &Performance, _: usize) -> bool {
        true
    }

    fn leave(&mut self, _: &mut Performance, place: usize) {
        self.calls.push(Call::Leave(place));
    }

    fn heed_player(&mut self, _: &Performance) {}

    fn lose_player(&mut self, _: &Performance) {}

    fn is_disturbed(&self, _: &Plan, by: Disturbance) -> bool {
        self.script.is_disturbed(by)
    }

    fn player_is_elsewhere(&self, _: &Plan) -> bool {
        self.script.player_is_elsewhere()
    }

    fn distance(&self, scene: Link<Scene>) -> f32 {
        self.script.distance(scene.id.0)
    }

    fn greet(&mut self, _: Link<Quest>, actor: u32) {
        self.calls.push(Call::Greet(actor));
    }

    fn ends_at_once(&self, quest: Option<Link<Quest>>) -> bool {
        self.script.has_menu() || !self.script.quest_waits() || !quest.is_some_and(|quest| self.is_running(quest))
    }
}

/// What the game's stand-ins for actors know.
#[derive(Default)]
struct GameActors {
    script: Script,
    /// The places of actions, by their addresses.
    places: HashMap<usize, usize>,
    /// For each actor, something that is an actor and something that is none.
    pool: BTreeMap<u32, [usize; 2]>,
    player: usize,
    /// The scene whose middle was asked for last.
    middle_of: u32,
    calls: Vec<Call>,
    events: Vec<Event>,
}

thread_local! {
    static ACTORS: RefCell<GameActors> = RefCell::default();
}

/// Places of a scene, an action and a reference.
const SCENE_STATE: usize = 0x28;
const PHASES: usize = 0x30;
const ACTIONS: usize = 0x90;
const QUEST: usize = 0xa8;
const TEMPLATE: usize = 0xb0;
const PHASE: usize = 0xcc;
const NEXT_PHASE: usize = 0xd0;
const ACTION_STATE: usize = 0x14;
const FORM_FLAGS: usize = 0x10;
const CELL: usize = 0xb8;
const IS_DISABLED: u32 = 0x800;

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    /// A scene that is not looked into.
    const OTHER_SCENE: usize = 0x10;

    fn call(call: Call) {
        ACTORS.with_borrow_mut(|actors| actors.calls.push(call));
    }

    fn event(event: Event) {
        ACTORS.with_borrow_mut(|actors| actors.events.push(event));
    }

    fn script() -> Script {
        ACTORS.with_borrow(|actors| actors.script)
    }

    fn place(action: usize) -> usize {
        ACTORS.with_borrow(|actors| actors.places[&action])
    }

    /// Changes bits of an action or a scene.
    unsafe fn change<T: Copy>(address: usize, offset: usize, new: impl FnOnce(T) -> T) {
        let form = GameForm { address };
        // SAFETY: the callers give what is there.
        unsafe { put(&form, offset, new(form.get(offset))) };
    }

    fn finish(action: usize) {
        call(Call::End(place(action)));
        // SAFETY: a byte with two flags: that it goes on, and that it is complete.
        unsafe { change::<u8>(action, ACTION_STATE, |state| state & !1 | 2) };
    }

    pub extern "win64" fn start(action: usize, _: usize) {
        let place = place(action);
        call(Call::Start(place));
        // SAFETY: as above.
        unsafe { change::<u8>(action, ACTION_STATE, |state| state | 1) };
        if script().start(place) == Doing::IsOver {
            finish(action);
        }
    }

    pub extern "win64" fn update(action: usize, scene: usize) {
        let place = place(action);
        call(Call::Update(place));
        match script().update(place, false) {
            Doing::GoesOn | Doing::BeginsAgain | Doing::IsImpossible | Doing::IsComplete => {}
            Doing::IsOver => finish(action),
            // SAFETY: the flags of a scene.
            Doing::BeginsSceneAnew => unsafe { change::<u32>(scene, SCENE_STATE, |state| state | 0x400) },
        }
    }

    pub extern "win64" fn end(action: usize, _: usize) {
        finish(action);
    }

    /// Packages are complete when they end, and go on until somebody leaves them.
    pub extern "win64" fn end_package(action: usize, _: usize) {
        call(Call::End(place(action)));
        // SAFETY: as above.
        unsafe { change::<u8>(action, ACTION_STATE, |state| state | 2) };
    }

    pub extern "win64" fn start_package(action: usize, scene: usize) {
        let place = place(action);
        call(Call::Start(place));
        // SAFETY: as above.
        unsafe { change::<u8>(action, ACTION_STATE, |state| state | 1) };
        if script().start(place) == Doing::IsOver {
            end_package(action, scene);
        }
    }

    pub extern "win64" fn update_package(action: usize, scene: usize) {
        let place = place(action);
        call(Call::Update(place));
        match script().update(place, true) {
            Doing::GoesOn | Doing::IsImpossible | Doing::IsComplete => {}
            Doing::IsOver => end_package(action, scene),
            // SAFETY: the flags of a scene.
            Doing::BeginsSceneAnew => unsafe { change::<u32>(scene, SCENE_STATE, |state| state | 0x400) },
            Doing::BeginsAgain => {
                // SAFETY: as above.
                unsafe { change::<u8>(action, ACTION_STATE, |state| state & !2) };
                start_package(action, scene);
            }
        }
    }

    pub extern "win64" fn leave_package(action: usize, _: usize) {
        call(Call::Leave(place(action)));
        // SAFETY: as above.
        unsafe { change::<u8>(action, ACTION_STATE, |state| state & !1) };
    }

    pub extern "win64" fn nothing() {}

    pub extern "win64" fn actor_of_quest(_: usize, out: &mut u32, actor: u32) -> &mut u32 {
        *out = actor.wrapping_add(1);
        out
    }

    pub extern "win64" fn reference(handle: &u32, out: &mut usize) -> bool {
        *out = ACTORS.with_borrow_mut(|actors| {
            let Some(actor) = handle.checked_sub(1) else { return 0 };
            let presence = actors.script.presence(actor);
            let Some(&[person, thing]) = actors.pool.get(&actor) else { return 0 };
            match presence {
                Presence::Nobody => 0,
                Presence::Player => actors.player,
                Presence::Thing { .. } => thing,
                Presence::Actor { is_unavailable, .. } => {
                    // SAFETY: the flags of a form.
                    unsafe {
                        change::<u32>(person, FORM_FLAGS, |flags| {
                            if is_unavailable { flags | IS_DISABLED } else { flags & !IS_DISABLED }
                        });
                    }
                    person
                }
            }
        });
        if *out != 0 {
            // SAFETY: references count there how often they are used.
            unsafe { change::<u32>(*out, 0x28, |uses| uses + 1) };
        }
        *out != 0
    }

    pub extern "win64" fn scene_of(reference: usize) -> usize {
        let is_elsewhere = ACTORS.with_borrow(|actors| {
            let owner = actors.pool.iter().find(|(_, pair)| pair.contains(&reference));
            owner.is_none_or(|(&actor, _)| {
                matches!(
                    actors.script.presence(actor),
                    Presence::Thing { is_elsewhere: true } | Presence::Actor { is_elsewhere: true, .. }
                )
            })
        });
        if is_elsewhere { OTHER_SCENE } else { 0 }
    }

    pub extern "win64" fn scene_of_player(_: usize) -> usize {
        if script().player_is_elsewhere() { OTHER_SCENE } else { 0 }
    }

    pub extern "win64" fn can_begin(_: usize) -> bool {
        call(Call::CanBegin);
        script().can_begin()
    }

    pub extern "win64" fn gather(_: usize, adds: bool) {
        call(if adds { Call::Gather } else { Call::Dismiss });
    }

    pub extern "win64" fn is_fighting(_: usize) -> bool {
        script().is_disturbed(Disturbance::Combat)
    }

    pub extern "win64" fn is_watching(_: usize) -> bool {
        script().is_disturbed(Disturbance::WatchedCombat)
    }

    pub extern "win64" fn middle(scene: usize, out: usize, _: bool) -> usize {
        // SAFETY: the number of a form.
        let id = unsafe { GameForm { address: scene }.get(0x14) };
        ACTORS.with_borrow_mut(|actors| actors.middle_of = id);
        out
    }

    pub extern "win64" fn distance(_: usize, _: usize) -> f32 {
        ACTORS.with_borrow(|actors| actors.script.distance(actors.middle_of))
    }

    pub extern "win64" fn greet(actor: usize, _: usize, _: bool) -> bool {
        let pool = ACTORS.with_borrow(|actors| actors.pool.clone());
        let found = pool.iter().find(|(_, pair)| pair[0] == actor);
        call(Call::Greet(found.map_or(script().first_actor, |(&actor, _)| actor)));
        true
    }

    fn stage(number: u16) -> Option<u16> {
        (number != u16::MAX).then_some(number)
    }

    pub extern "win64" fn tell_scene(_: u32, is_end: u32, number: u16, _: usize) {
        let (part, stage) = (Part::Scene, stage(number));
        event(if is_end == 0 { Event::Begins { part, stage } } else { Event::Ends { part, stage } });
    }

    pub extern "win64" fn tell_phase(_: u32, phase: u32, is_end: u32, number: u16, _: usize) {
        let (part, stage) = (Part::Phase(phase as usize), stage(number));
        event(if is_end == 0 { Event::Begins { part, stage } } else { Event::Ends { part, stage } });
    }

    pub extern "win64" fn tell_action(_: u32, action: u32, _: u32, _: u32, number: u16, _: usize) {
        event(Event::Ends { part: Part::Action(action), stage: stage(number) });
    }

    pub extern "win64" fn enable_quest(quest: usize, enables: bool) {
        assert!(!enables);
        // SAFETY: the number of a form.
        let id = unsafe { GameForm { address: quest }.get(0x14) };
        event(Event::StopQuest(Link::new(f4_forms::FormId(id))));
    }
}

/// The places of virtual functions of references: the scene that they are in, and ending what they say.
const SCENE: usize = 0x2e0;
const STOP_TALKING: usize = 0x308;

/// Puts stand-ins in the place of what actors do, as long as `action` runs.
fn with_stand_ins(stage: &mut Stage, action: impl FnOnce(&mut Stage)) {
    /// What the kinds of actions do when they begin, go on and end: talking, choices, replies and radio.
    const DEEDS: [[usize; 3]; 4] = [
        [0x1_4059_8c10, 0x1_4059_97e0, 0x1_4059_94c0],
        [0x1_402c_4690, 0x1_402c_4f80, 0x1_402c_4d80],
        [0x1_402c_2af0, 0x1_402c_31a0, 0x1_402c_2fd0],
        [0x1_402c_7300, 0x1_402c_77e0, 0x1_402c_76a0],
    ];

    let mut all: Vec<(usize, *const c_void)> = Vec::new();
    for [start, update, end] in DEEDS {
        all.push((start, stand_ins::start as *const c_void));
        all.push((update, stand_ins::update as *const c_void));
        all.push((end, stand_ins::end as *const c_void));
    }
    for reference in &stage.references[..2] {
        // SAFETY: all forms begin with a pointer to the table of their functions.
        let functions = GameForm { address: unsafe { reference.get(0) } };
        // SAFETY: these are in the table.
        let (scene, stop) = unsafe { (functions.get(SCENE), functions.get(STOP_TALKING)) };
        all.push((scene, stand_ins::scene_of as *const c_void));
        all.push((stop, stand_ins::nothing as *const c_void));
    }
    all.extend([
        // `StartAction`, `UpdateAction`, `EndAction` and `CleanUpActionActor` of `BGSSceneActionPackage`.
        (0x1_4059_bd40, stand_ins::start_package as *const c_void),
        (0x1_4059_bf80, stand_ins::update_package as *const c_void),
        (0x1_4059_bf50, stand_ins::end_package as *const c_void),
        (0x1_4059_c0e0, stand_ins::leave_package as *const c_void),
        // `Actor::SetInDialoguewithPlayer` and `MenuTopicManager::SpeakerShutMenu`.
        (0x1_40df_35f0, stand_ins::nothing as *const c_void),
        (0x1_40ca_3f50, stand_ins::nothing as *const c_void),
        // `TESQuest::GetAliasedRef`, and the two functions that give the reference for it.
        (0x1_405d_cf60, stand_ins::actor_of_quest as *const c_void),
        (0x1_4000_ab60, stand_ins::reference as *const c_void),
        (0x1_4000_ac90, stand_ins::reference as *const c_void),
        // `BGSScene::CanActorsRunScene`, `AddorRemoveSceneOnActors`, and who fights or watches.
        (0x1_4058_d540, stand_ins::can_begin as *const c_void),
        (0x1_4058_fca0, stand_ins::gather as *const c_void),
        (0x1_4059_1900, stand_ins::is_fighting as *const c_void),
        (0x1_4059_1a40, stand_ins::is_watching as *const c_void),
        // `BGSScene::FindSceneCenterPoint`, `TESObjectREFR::GetDistanceFromPoint`, `Actor::StartGreetingPlayer`.
        (0x1_4058_f2f0, stand_ins::middle as *const c_void),
        (0x1_4040_f560, stand_ins::distance as *const c_void),
        (0x1_40d7_e0e0, stand_ins::greet as *const c_void),
        // `TESObjectREFR_Events::SendScene`, `SendScenePhase` and `SendSceneAction`, and `TESQuest::SetEnabled`.
        (0x1_4043_7290, stand_ins::tell_scene as *const c_void),
        (0x1_4043_7420, stand_ins::tell_phase as *const c_void),
        (0x1_4043_7350, stand_ins::tell_action as *const c_void),
        (0x1_405d_65c0, stand_ins::enable_quest as *const c_void),
    ]);
    stage.with_all_replaced(&all, action);
}

/// Both sides of a scene.
struct Both {
    form: GameForm,
    ours: Performance,
    actors: Actors,
    dice: Random,
    /// Other scenes that can follow.
    others: Vec<(Link<Scene>, GameForm)>,
}

type OnScene = unsafe extern "win64" fn(usize);
type WithFlag = unsafe extern "win64" fn(usize, bool);

/// Lets the game read a scene and its template, and links them.
fn load_scene(stage: &mut Stage, plugins: &Plugins, scene: Link<Scene>) -> GameForm {
    let raw = &plugins.records[&scene.id];
    let data = &plugins.forms.get(scene).unwrap().data;
    let form = stage.game_forms.load(&stage.game, raw, scene.id, &raw.data);
    let quest = stage.game_forms.address(&stage.game, data.quest);
    let template = data.template.filter(|template| plugins.records.contains_key(&template.id));
    let template = template.map_or(0, |template| load_scene(stage, plugins, template).address);
    // SAFETY: the places and types are those of `BGSScene`.
    unsafe {
        put(&form, QUEST, quest);
        put(&form, TEMPLATE, template);
    }
    form
}

/// The actions of a scene in the game.
fn actions(scene: &GameForm) -> Vec<GameForm> {
    // SAFETY: the place and type are those of `BGSScene`.
    unsafe { scene.array::<usize>(ACTIONS) }.into_iter().map(|address| GameForm { address }).collect()
}

impl Both {
    fn new(stage: &mut Stage, plugins: &Plugins, mut world: World, scene: Link<Scene>, script: Script) -> Self {
        /// Places of a scene, a phase, and an action that starts others.
        const CONDITIONS: usize = 0xc0;
        const COMPLETION: usize = 0x8;
        const PHASE_FLAGS: usize = 0x10;
        const NUMBER: usize = 0x18;
        const SCENES: usize = 0x20;

        let mut plan = Plan::new(&plugins.forms, scene).unwrap();
        let form = load_scene(stage, plugins, scene);
        // SAFETY: the signature is that of `BGSScene::CopyInheritedPhasesAndActions`.
        unsafe { stage.game.function::<OnScene>(0x1_4058_ca40)(form.address) };
        if plan.is_small_talk {
            // The game does this when it links quests for small talk.
            const IS_SMALL_TALK: u32 = 1 << 5;
            // SAFETY: the place and type are those of the flags of a scene.
            unsafe { put(&form, SCENE_STATE, form.get::<u32>(SCENE_STATE) | IS_SMALL_TALK) };
        }
        world.number(&plan.conditions, form.address + CONDITIONS);
        // SAFETY: as in `actions`.
        let phases = unsafe { form.array::<usize>(PHASES) };
        assert_eq!(plan.phases.len(), phases.len());
        for (place, (ours, theirs)) in (0..).zip(plan.phases.iter_mut().zip(phases)) {
            // In every second round, some are for walking away or have no scripts at their end before another scene.
            // Hardly any record has a field for this that one could change.
            if script.seed % 2 == 1 {
                let phase = GameForm { address: theirs };
                ours.flags ^= [0, 0, 2, 3][script.chance(900 + place) as usize % 4];
                // SAFETY: the place and type are those of `BGSScenePhase`.
                unsafe { put(&phase, PHASE_FLAGS, ours.flags) };
            }
            world.number(&ours.start, theirs);
            world.number(&ours.completion, theirs + COMPLETION);
        }
        let theirs = actions(&form);
        assert_eq!(plan.actions.len(), theirs.len());
        let mut others = Vec::new();
        for (ours, theirs) in plan.actions.iter().zip(&theirs) {
            // SAFETY: the places and types are those of `BGSSceneAction`.
            let [actor, phases, flags] = unsafe { theirs.get::<[u32; 3]>(0x8) };
            let own_phases = u32::from(ours.first_phase) | u32::from(ours.last_phase) << 16;
            assert_eq!((ours.actor, own_phases, ours.flags), (actor, phases, flags));
            // SAFETY: as above. The two highest bits are something else.
            assert_eq!(ours.number, unsafe { theirs.get::<u32>(NUMBER) } & 0x3fff_ffff);
            let ActionKind::StartScenes { scenes, .. } = &ours.kind else { continue };
            // SAFETY: a list of pointers to the scenes that can follow.
            let data = unsafe { theirs.array::<usize>(SCENES) };
            assert_eq!(scenes.len(), data.len());
            for (next, data) in scenes.iter().zip(data) {
                let data = GameForm { address: data };
                let Some(next_form) = plugins.forms.get(next.scene) else { continue };
                let address = if next.scene == scene {
                    form.address
                } else {
                    let other = load_scene(stage, plugins, next.scene).address;
                    others.push((next.scene, GameForm { address: other }));
                    other
                };
                world.number(&next.conditions.list, data.address + 0x18);
                let quest = stage.game_forms.address(&stage.game, next_form.data.quest);
                // SAFETY: the places and types are those of `STARTSCENEACTIONDATA`.
                unsafe {
                    put(&data, 0, address);
                    put(&data, 0x10, quest);
                }
            }
        }
        stage.know_form(scene.id, &form);
        let pool: Vec<u32> =
            plan.actors.iter().map(|actor| actor.alias).chain(plan.actions.iter().map(|action| action.actor)).collect();
        ACTORS.with_borrow_mut(|actors| {
            actors.places = theirs.iter().enumerate().map(|(place, action)| (action.address, place)).collect();
            actors.player = stage.player.address;
            for actor in pool {
                actors.pool.entry(actor).or_insert_with(|| {
                    [*b"ACHR", *b"REFR"].map(|tag| {
                        let form = stage.game.create_form(Tag(tag)).unwrap();
                        // SAFETY: references count there how often they are used.
                        unsafe { put(&form, 0x28, 0x100_u32) };
                        form.address
                    })
                });
            }
        });
        let actors = Actors { script, world, calls: Vec::new() };
        Self { form, ours: Performance::new(plan), actors, dice: Random::new(script.seed), others }
    }

    /// Tells both sides which frame it is.
    fn begin_frame(&mut self, stage: &Stage, frame: u32) {
        self.actors.script.frame = frame;
        let script = self.actors.script;
        ACTORS.with_borrow_mut(|actors| actors.script = script);
        stage.set_menu(script.is_disturbed(Disturbance::Dialogue));
        stage.set_cell(script.is_out_of_reach());
        ACTORS.with_borrow(|actors| {
            for &address in actors.pool.values().flatten().chain([&actors.player]) {
                // SAFETY: references have their cell there.
                unsafe { put(&GameForm { address }, CELL, stage.cell.address) };
            }
        });
    }

    /// Does the same on both sides.
    #[track_caller]
    fn do_both<R>(
        &mut self,
        stage: &Stage,
        plugins: &Plugins,
        ours: impl FnOnce(&mut Performance, &mut Director<'_, Actors>) -> R,
        theirs: impl FnOnce(&Game, &GameForm),
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut director = Director {
            forms: &plugins.forms,
            dice: &mut self.dice,
            cast: &mut self.actors,
            settings: &SceneSettings::default(),
            events: &mut events,
        };
        ours(&mut self.ours, &mut director);
        theirs(&stage.game, &self.form);
        self.compare(&events);
        events
    }

    /// Both must have done the same, and be in the same state.
    #[track_caller]
    fn compare(&mut self, ours: &[Event]) {
        let (calls, mut events) =
            ACTORS.with_borrow_mut(|actors| (std::mem::take(&mut actors.calls), std::mem::take(&mut actors.events)));
        for (scene, form) in &self.others {
            // SAFETY: the places and types are those of `BGSScene`.
            unsafe {
                if form.get::<u32>(SCENE_STATE) & 1 != 0 {
                    events.push(Event::StartScene { scene: *scene, phase: form.get::<u32>(NEXT_PHASE) as u16 });
                    put(form, SCENE_STATE, form.get::<u32>(SCENE_STATE) & !1);
                }
            }
        }
        assert_eq!(std::mem::take(&mut self.actors.calls), calls, "{}", self.ours.plan().scene.id);
        // The game does not tell others that they begin, so their place among the events is not known.
        let in_order = |events: &[Event]| -> Vec<Event> {
            let is_start = |event: &&Event| matches!(event, Event::StartScene { .. });
            let (starts, rest): (Vec<&Event>, Vec<&Event>) = events.iter().partition(is_start);
            rest.into_iter().chain(starts).copied().collect()
        };
        assert_eq!(in_order(ours), in_order(&events));
        self.actors.world.check_asked();
        // SAFETY: as above.
        let (phase, state) = unsafe { (self.form.get::<u32>(PHASE), self.form.get::<u32>(SCENE_STATE)) };
        let ours = (self.ours.phase().map_or(u32::MAX, |phase| phase as u32), self.ours.is_active());
        assert_eq!((ours, self.ours.is_paused()), ((phase, state & 1 != 0), state & 4 != 0), "{state:x}");
    }
}

/// How a scene begins.
fn start(both: &mut Both, stage: &Stage, plugins: &Plugins) {
    /// The functions of `BGSScene` of the same names.
    const SET_ACTIVE: usize = 0x1_4058_da70;
    const COMPLETE_ACTIONS: usize = 0x1_4058_efa0;
    const RESET_ACTIONS: usize = 0x1_4058_ef40;

    let script = both.actors.script;
    let phase = script.chance(1) as usize % both.ours.plan().phases.len().max(1);
    // The game does this in `TESTopicInfo::StartScene` and `BGSSceneActionStartScene::StartAction`.
    match script.chance(2) % 4 {
        0 => both.do_both(
            stage,
            plugins,
            |ours, _| ours.start_in(phase),
            // SAFETY: the places and signatures are those of `BGSScene`.
            |game, form| unsafe {
                game.function::<OnScene>(RESET_ACTIONS)(form.address);
                game.function::<WithFlag>(SET_ACTIVE)(form.address, true);
                put(form, NEXT_PHASE, phase as u32);
            },
        ),
        1 => both.do_both(
            stage,
            plugins,
            |ours, _| ours.go_to(phase),
            // SAFETY: the places and signatures are those of `BGSScene`.
            |game, form| unsafe {
                game.function::<unsafe extern "win64" fn(usize, u32)>(COMPLETE_ACTIONS)(form.address, phase as u32);
                game.function::<WithFlag>(SET_ACTIVE)(form.address, true);
                put(form, NEXT_PHASE, phase as u32);
            },
        ),
        _ => both.do_both(
            stage,
            plugins,
            |ours, _| ours.start(),
            // SAFETY: as above.
            |game, form| unsafe { game.function::<WithFlag>(SET_ACTIVE)(form.address, true) },
        ),
    };
}

/// Lets something happen from outside, now and then.
fn interfere(both: &mut Both, stage: &Stage, plugins: &Plugins) {
    const WALK_AWAY: [usize; 2] = [0x1_4058_ed90, 0x1_4058_ee80];
    const REACTION: usize = 0x1_4058_c6c0;
    const EVALUATE: usize = 0x1_4058_d8f0;

    let script = both.actors.script;
    let set = |form: &GameForm, bit: u32| {
        // SAFETY: the flags of a scene.
        unsafe { put(form, SCENE_STATE, form.get::<u32>(SCENE_STATE) | bit) };
    };
    match script.changing(700, 1) % 64 {
        0 => {
            both.do_both(
                stage,
                plugins,
                |ours, _| ours.player_walks_away(),
                // SAFETY: the signatures are those of `SetPlayerWalkAway` and `StartWalkAway` of `BGSScene`.
                |game, form| unsafe {
                    game.function::<WithFlag>(WALK_AWAY[0])(form.address, true);
                    game.function::<OnScene>(WALK_AWAY[1])(form.address);
                },
            );
        }
        1 => {
            both.do_both(stage, plugins, |ours, _| ours.request_end(), |_, form| set(form, 0x10_0000));
        }
        2 => {
            both.do_both(stage, plugins, |ours, _| ours.ask_actors_again(), |_, form| set(form, 0x40_0000));
        }
        number @ 3..12 => {
            let number = number as usize;
            let all = [Disturbance::Death, Disturbance::Combat, Disturbance::Dialogue, Disturbance::WatchedCombat];
            let by = all[script.changing(701, 1) as usize % 4];
            let is_over = number >= 8;
            let actors = &both.ours.plan().actors;
            let Some(actor) = actors.get(script.changing(702, 1) as usize % actors.len().max(1)) else { return };
            let actor = actor.alias;
            both.do_both(
                stage,
                plugins,
                |ours, director| {
                    if is_over {
                        ours.calm(director, actor, by);
                    } else {
                        ours.disturb(actor, by);
                    }
                },
                // SAFETY: those of `GetSceneProgressionType` and `EvaluateProgressionFlag`.
                |game, form| unsafe {
                    let reaction = game.function::<unsafe extern "win64" fn(usize, u32, u32) -> u32>(REACTION);
                    let reaction = reaction(form.address, actor, by as u32);
                    let evaluate = game.function::<unsafe extern "win64" fn(usize, u32, bool, u32)>(EVALUATE);
                    evaluate(form.address, reaction, is_over, by as u32);
                },
            );
        }
        _ => {}
    }
}

/// Tells both sides that scripts are over.
fn end_scripts(both: &mut Both, stage: &Stage, plugins: &Plugins, scene: u32, part: Part) {
    // SAFETY: the signatures are those of the functions `ScriptCallback` of `BGSScene`, `BGSScenePhase` and
    // `BGSSceneActionTimer`.
    let theirs = |game: &Game, _: &GameForm| unsafe {
        match part {
            Part::Scene => game.function::<unsafe extern "win64" fn(u32)>(0x1_4058_e530)(scene),
            Part::Phase(phase) => {
                game.function::<unsafe extern "win64" fn(u32, u32)>(0x1_4059_f6e0)(scene, phase as u32);
            }
            Part::Action(action) => game.function::<unsafe extern "win64" fn(u32, u32)>(0x1_4059_d570)(scene, action),
        }
    };
    both.do_both(stage, plugins, |ours, _| ours.scripts_are_over(part), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scenes_go_on_in_the_same_way() {
    const FRAMES: u32 = 70;
    /// The functions `StartOrEndScene` and `RunScene` of `BGSScene`, and the seconds of a frame.
    const PREPARE: usize = 0x1_4058_ce60;
    const PLAY: usize = 0x1_4058_d1b0;
    const SECONDS: usize = 0x1_45b5_b6d0;

    // In the second round, scenes have other flags, as the owner's plugins do not have all of them.
    let both_plugins = [plugins(), changed_plugins()];
    let [plugins, _] = &both_plugins;
    let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
    let (mut ended, mut skipped) = (0, 0);
    with_stage(|stage| {
        with_stand_ins(stage, |stage| {
            // SAFETY: the type of a form, and a function in the table of the player, who is an actor here.
            unsafe {
                put(&stage.player, 0x1a, 0x41_u8);
                let functions = GameForm { address: stage.player.get(0) };
                put(&functions, SCENE, stand_ins::scene_of_player as *const c_void);
            }
            let mut quests = World::new();
            for quest in &plugins.forms.quests {
                stage.load_quest(plugins, &mut quests, quest);
            }
            for (place, scene) in plugins.forms.scenes.iter().enumerate() {
                let link = Link::<Scene>::new(scene.id);
                let Some(quest) = scene.data.quest else { continue };
                let plan = Plan::new(&plugins.forms, link).unwrap();
                // What is said again and again is not among what actors do here.
                let is_looping =
                    |action: &Action| matches!(action.kind, ActionKind::Speech(_)) && action.flags & 0x1_0000 != 0;
                if plan.actions.iter().any(is_looping) {
                    skipped += 1;
                    continue;
                }
                for (round, plugins) in (0_u32..).zip(&both_plugins) {
                    let seed = place as u32 * 2 + round;
                    let first_actor = plan.actors.first().map_or(0, |actor| actor.alias);
                    let script = Script { seed, frame: 0, first_actor };
                    let mut world = World::new();
                    world.begin(seed);
                    let quest_form = stage.game_forms.get(Some(quest)).unwrap();
                    let flags = u16::from(is_running(seed, quest.id)) | u16::from(script.quest_waits()) << 15;
                    // SAFETY: the place and type are those of `TESQuest`.
                    unsafe { put(&quest_form, 0xf4, flags) };
                    stage.set_menu_count(u32::from(script.has_menu()));
                    let mut both = Both::new(stage, plugins, world, link, script);
                    // New forms throw dice as well.
                    stage.seed(seed);
                    both.begin_frame(stage, 0);
                    start(&mut both, stage, plugins);
                    let mut waiting: Vec<(u32, Part)> = Vec::new();
                    for frame in 1..FRAMES {
                        both.begin_frame(stage, frame);
                        let (over, later) = waiting.into_iter().partition(|&(at, _)| at <= frame);
                        waiting = later;
                        let over: Vec<(u32, Part)> = over;
                        for (_, part) in over {
                            end_scripts(&mut both, stage, plugins, scene.id.0, part);
                        }
                        interfere(&mut both, stage, plugins);
                        let seconds = [0.016, 0.5, 3.0][script.chance(frame) as usize % 3];
                        // SAFETY: the place and type are those of the original, and so are the signatures.
                        let prepare = |game: &Game, form: &GameForm| unsafe {
                            *game.global::<f32>(SECONDS) = seconds;
                            game.function::<OnScene>(PREPARE)(form.address);
                        };
                        // SAFETY: as above.
                        let play = |game: &Game, form: &GameForm| unsafe {
                            game.function::<OnScene>(PLAY)(form.address);
                        };
                        let mut events = both.do_both(stage, plugins, |ours, director| ours.prepare(director), prepare);
                        events.extend(both.do_both(
                            stage,
                            plugins,
                            |ours, director| ours.play(director, seconds),
                            play,
                        ));
                        for event in events {
                            *seen.entry(name(event)).or_insert(0) += 1;
                            if let Event::Begins { part, .. } | Event::Ends { part, .. } = event {
                                waiting.push((frame + 1 + script.changing(800, 1) % 3, part));
                            }
                        }
                        if !both.ours.is_active() {
                            ended += 1;
                            break;
                        }
                    }
                    stage.check_dice(&mut both.dice);
                }
            }
        });
    });
    println!("{ended} scenes ended, {skipped} were left out: {seen:?}");
    assert!(ended > 7_000 && skipped < 100 && seen.len() == 7);
}

/// What kind of event it is, for the count of them.
fn name(event: Event) -> &'static str {
    match event {
        Event::Begins { part: Part::Scene, .. } => "scene begins",
        Event::Begins { part: Part::Phase(_), .. } => "phase begins",
        Event::Begins { part: Part::Action(_), .. } => "action begins",
        Event::Ends { part: Part::Scene, .. } => "scene ends",
        Event::Ends { part: Part::Phase(_), .. } => "phase ends",
        Event::Ends { part: Part::Action(_), .. } => "timer ends",
        Event::StartScene { .. } => "other scene",
        Event::StopQuest(_) => "quest ends",
    }
}
