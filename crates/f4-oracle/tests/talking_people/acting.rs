//! What people do in scenes: the owner's scenes are played on both sides by the same made-up people, frame by frame.
//!
//! All functions of scenes and their actions are those of the game. What they ask of people, and tell them, goes to a
//! [`Troupe`], of which each side has its own.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::save::Kind;
use f4_forms::{
    FormId, Link,
    answer::Answer,
    quest::Quest,
    scene::{Action, ActionKind, Scene},
};
use f4_gameplay::{
    dialogue::{Labels, Memory, Topics},
    scenes::{
        Cast, Company, CompanySettings, Direction, Director, Event, Part, Performance, Persuading, Plan, SceneSettings,
        Scenes, SmallTalk,
    },
};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{ChangedForm, Reader, Writer, scene::ChangedScene};
use f4_world::ReferenceKey;

use crate::{
    actors::{Actors, FIRST_PERSON, LATEST, LAYER, stand_ins},
    stage::{Plugins, Stage, World, chance, change_fields, is_running, put, read_plugins, with_stage},
    troupe::{Fact, Note, THE_PLAYER, Troupe, choice},
};

/// Places of a scene, its phases, and an action.
const SCENE_STATE: usize = 0x28;
const PHASES: usize = 0x30;
const ACTIONS: usize = 0x90;
const QUEST: usize = 0xa8;
const TEMPLATE: usize = 0xb0;
const RECORD_FLAGS: usize = 0xb8;
const CONDITIONS: usize = 0xc0;
const SPEAKER: usize = 0xc8;
const PHASE: usize = 0xcc;
const NEXT_PHASE: usize = 0xd0;
const LISTENER: usize = 0xdc;
const KEEPS_BODY: usize = 0xe0;

/// Functions of `BGSScene`.
const PREPARE: usize = 0x1_4058_ce60;
const PLAY: usize = 0x1_4058_d1b0;
const SET_ACTIVE: usize = 0x1_4058_da70;
/// The seconds of a frame, and what the game knows of talks that begin on their own.
const SECONDS: usize = 0x1_45b5_b6d0;
pub const SMALL_TALK: [usize; 2] = [0x1_459d_a8b0, 0x1_459d_a8b4];

type OnScene = unsafe extern "win64" fn(usize);
type WithFlag = unsafe extern "win64" fn(usize, bool);

thread_local! {
    /// What the game told scripts.
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

mod tells {
    //! What the game calls to tell the rest of it about scenes.

    use super::*;

    fn event(event: Event) {
        EVENTS.with_borrow_mut(|events| events.push(event));
    }

    fn told(part: Part, is_end: u32, stage: u16) {
        let stage = (stage != u16::MAX).then_some(stage);
        event(if is_end == 0 { Event::Begins { part, stage } } else { Event::Ends { part, stage } });
    }

    pub extern "win64" fn scene(_: u32, is_end: u32, stage: u16, _: usize) {
        told(Part::Scene, is_end, stage);
    }

    pub extern "win64" fn phase(_: u32, phase: u32, is_end: u32, stage: u16, _: usize) {
        told(Part::Phase(phase as usize), is_end, stage);
    }

    pub extern "win64" fn action(_: u32, action: u32, _: u32, _: u32, stage: u16, _: usize) {
        told(Part::Action(action), 1, stage);
    }

    pub extern "win64" fn quest(quest: usize, enables: bool) {
        assert!(!enables);
        // SAFETY: the number of a form.
        event(Event::StopQuest(Link::new(FormId(unsafe { GameForm { address: quest }.get(0x14) }))));
    }

    pub extern "win64" fn greet(actor: usize, _: usize, _: bool) -> bool {
        Actors::look(|troupe| {
            let who = (0..troupe.people.len()).find(|&who| Actors::is(troupe, who, actor)).unwrap();
            troupe.note(Note::Direct(who, Direction::GreetPlayer));
        });
        true
    }

    pub extern "win64" fn nothing(_: usize, out: usize) -> usize {
        out
    }

    pub extern "win64" fn distance(_: usize, _: usize) -> f32 {
        1.0
    }
}

/// The owner's plugins, with other flags of scenes in every round but the first.
fn plugins(round: u32) -> Plugins {
    read_plugins(move |group| {
        change_fields(group, &mut |place, value| {
            let dice = chance(place.id ^ round << 28, place.at as u32);
            match (&place.tag, &place.field) {
                _ if round == 0 => {}
                (b"SCEN", b"DNAM") if place.part == *b"HNAM" => value[0] ^= dice as u8,
                // That others can take its actors, that it is with the player and holds them, and for the camera.
                (b"SCEN", b"FNAM") if place.part == [0; 4] => {
                    value[0] ^= dice as u8 & 0x70;
                    value[1] ^= (dice >> 8) as u8 & 0x8;
                }
                // All that actors look at. Which quests are asked stays, as not all actions have a label.
                (b"SCEN", b"FNAM") if place.part == *b"ANAM" => {
                    value[0] ^= dice as u8 & 0x80;
                    value[1] ^= (dice >> 8) as u8 & 0x90;
                    value[2] ^= (dice >> 16) as u8 & 0x7b;
                }
                _ => {}
            }
        });
    })
}

/// The actions of a scene in the game.
fn actions(scene: &GameForm) -> Vec<GameForm> {
    // SAFETY: the place and type are those of `BGSScene`.
    unsafe { scene.array::<usize>(ACTIONS) }.into_iter().map(|address| GameForm { address }).collect()
}

/// Lets the game read a scene and its template, and links them.
fn load_scene(stage: &mut Stage, plugins: &Plugins, actors: &mut Actors, scene: Link<Scene>) -> GameForm {
    let raw = &plugins.records[&scene.id];
    let data = &plugins.forms.get(scene).unwrap().data;
    let form = stage.game_forms.load(&stage.game, raw, scene.id, &raw.data);
    let quest = stage.game_forms.address(&stage.game, data.quest);
    let template = data.template.filter(|template| plugins.records.contains_key(&template.id));
    let template = template.map_or(0, |template| load_scene(stage, plugins, actors, template).address);
    // SAFETY: the places and types are those of `BGSScene`.
    unsafe {
        put(&form, QUEST, quest);
        put(&form, TEMPLATE, template);
    }
    for (ours, theirs) in data.actions.iter().zip(actions(&form)) {
        link_action(actors, ours, &theirs);
    }
    if Plan::new(&plugins.forms, scene).unwrap().is_small_talk {
        make_small_talk(&form);
    }
    actors.know(scene.id, form.address);
    form
}

/// Does what the game does with scenes of quests for small talk when it links all forms.
fn make_small_talk(form: &GameForm) {
    set_state(form, 0x20);
    // SAFETY: the place and type are those of the flags of a record.
    unsafe { put(form, RECORD_FLAGS, form.get::<u32>(RECORD_FLAGS) | 0x10) };
}

/// Puts the addresses of forms into an action.
fn link_action(actors: &mut Actors, ours: &Action, theirs: &GameForm) {
    // SAFETY: the places and types are those of the classes of actions.
    unsafe {
        match &ours.kind {
            ActionKind::Speech(speech) => {
                put(theirs, 0x20, actors.address_of(speech.line.topic));
                put(theirs, 0x58, actors.address_of(speech.line.occasion));
                put(theirs, 0x60, actors.address_of(speech.output));
                assert_eq!(theirs.array::<u32>(0x30), speech.head_targets);
            }
            ActionKind::PlayerChoice { player: conversation, .. } | ActionKind::Replies(conversation) => {
                for (place, line) in conversation.lines.iter().enumerate() {
                    put(theirs, 0x20 + 8 * place, actors.address_of(line.topic));
                    put(theirs, 0x40 + 8 * place, actors.address_of(line.occasion));
                }
                put(theirs, 0x60, actors.address_of(conversation.output));
                assert_eq!(theirs.array::<u32>(0x68), conversation.head_targets);
                if let ActionKind::PlayerChoice { replies, .. } = &ours.kind {
                    for (place, line) in replies.iter().enumerate() {
                        put(theirs, 0x98 + 8 * place, actors.address_of(line.topic));
                        put(theirs, 0xb8 + 8 * place, actors.address_of(line.occasion));
                    }
                }
            }
            ActionKind::Packages(packages) => {
                let list: usize = theirs.get(0x28);
                assert_eq!(theirs.array::<usize>(0x28).len(), packages.len());
                for (place, package) in packages.iter().enumerate() {
                    put(&GameForm { address: list }, 8 * place, actors.address_of(*package));
                }
            }
            ActionKind::Timer(_) | ActionKind::StartScenes { .. } | ActionKind::Radio(_) => {}
        }
    }
}

/// The answers that begin each scene.
type Beginnings = HashMap<Link<Scene>, Vec<Link<Answer>>>;

/// A scene on both sides, with others that its people are in.
struct Both<'a> {
    plugins: &'a Plugins,
    topics: &'a Topics,
    quests: &'a [Link<Quest>],
    /// The answers that begin scenes.
    answers: &'a Beginnings,
    form: GameForm,
    ours: Performance,
    troupe: Troupe,
    memory: Memory,
    scenes: Scenes,
    others: Vec<(Link<Scene>, GameForm)>,
    small_talk: SmallTalk,
    persuading: Persuading,
    choice: Option<f4_gameplay::scenes::Choice>,
    tape: Option<Link<Scene>>,
    is_in_menu: bool,
    dice: Random,
    seconds: f32,
    /// How often people were told what.
    seen: BTreeMap<String, u32>,
}

impl Both<'_> {
    /// Does the same on both sides, and compares it.
    #[track_caller]
    fn do_both(
        &mut self,
        stage: &Stage,
        ours: impl FnOnce(&mut Performance, &mut Director<'_, Company<'_, Troupe>>),
        theirs: impl FnOnce(&Game, &GameForm),
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let forms = &self.plugins.forms;
        let mut cast = Company {
            forms,
            topics: self.topics,
            labels: &Labels::default(),
            quests: self.quests,
            memory: &mut self.memory,
            settings: &CompanySettings::default(),
            scenes: &mut self.scenes,
            small_talk: &mut self.small_talk,
            tape: self.tape,
            is_in_menu: self.is_in_menu,
            choice: &mut self.choice,
            persuading: &mut self.persuading,
            now: f4_gameplay::dialogue::Date::default(),
            seconds: self.seconds,
            people: &mut self.troupe,
        };
        let settings = &SceneSettings::default();
        let mut director = Director { forms, dice: &mut self.dice, cast: &mut cast, settings, events: &mut events };
        ours(&mut self.ours, &mut director);
        // SAFETY: the place and type are those of the original.
        unsafe { *stage.game.global::<f32>(SECONDS) = self.seconds };
        theirs(&stage.game, &self.form);
        self.compare(stage, &events);
        events
    }

    /// Both must have done the same, and be in the same state.
    #[track_caller]
    fn compare(&mut self, stage: &Stage, ours: &[Event]) {
        let id = self.ours.plan().scene.id;
        let frame = self.troupe.frame;
        let (theirs, people, menu) =
            Actors::look(|troupe| (std::mem::take(&mut troupe.notes), troupe.people.clone(), troupe.menu));
        let mut own = std::mem::take(&mut self.troupe.notes);
        for note in &own {
            let text = format!("{note:?}");
            // What is left out are numbers of people and forms.
            let is_number = |part: &str| part.bytes().all(|letter| matches!(letter, b'0'..=b'9' | b'A'..=b'F' | b'-'));
            let kind = text.split(['(', ')', ',', ' ']).filter(|part| !is_number(part)).take(2).collect::<Vec<_>>();
            *self.seen.entry(kind.join(" ")).or_insert(0) += 1;
        }
        let settled: BTreeSet<usize> = own
            .iter()
            .filter_map(|note| match note {
                Note::Direct(who, Direction::Settle) => Some(*who),
                _ => None,
            })
            .collect();
        own.retain(|note| !matches!(note, Note::Direct(_, Direction::Settle)));
        if env::var_os("F4_TRACE").is_some() {
            println!("TRACE {id} {frame} {:x} {own:?}\n  THEIRS {theirs:?}", state_of(&self.form));
        }
        if own != theirs {
            self.explain(&own, &theirs);
            panic!("{id}, frame {frame}: people were told other things");
        }
        assert!(Actors::settled().into_iter().all(|who| settled.contains(&who)), "{id}, frame {frame}");
        if self.troupe.people != people {
            self.explain(&own, &theirs);
        }
        for (place, (ours, theirs)) in self.troupe.people.iter().zip(&people).enumerate() {
            assert_eq!(ours, theirs, "{id}, frame {frame}, {place}");
        }
        assert_eq!(self.troupe.menu, menu, "{id}, frame {frame}");

        let mut events = EVENTS.take();
        // The game does not tell others that they begin, so their place among the events is not known.
        let (starts, mut ours): (Vec<Event>, Vec<Event>) =
            ours.iter().partition(|event| matches!(event, Event::StartScene { .. }));
        for start in starts {
            let Event::StartScene { scene, phase } = start else { continue };
            let form = &self.others.iter().find(|(other, _)| *other == scene).unwrap().1;
            // SAFETY: the places and types are those of `BGSScene`.
            unsafe {
                assert_eq!((form.get::<u32>(NEXT_PHASE), form.get::<u32>(SCENE_STATE) & 1), (u32::from(phase), 1))
            };
            if let Some(other) = self.scenes.get_mut(&scene) {
                other.start_in(usize::from(phase));
            }
        }
        ours.sort_by_key(|event| format!("{event:?}"));
        events.sort_by_key(|event| format!("{event:?}"));
        if ours != events {
            self.explain(&own, &theirs);
        }
        assert_eq!(ours, events, "{id}, frame {frame}, {:x?}", state_of(&self.form));
        self.troupe.world.as_ref().unwrap().check_asked();
        let others = self.others.iter().filter_map(|(scene, form)| Some((self.scenes.get(scene)?, form)));
        for (ours, form) in others.chain([(&self.ours, &self.form)]) {
            if let Some(difference) = difference(&self.troupe, ours, form) {
                self.explain(&own, &theirs);
                panic!("{id}, frame {frame}: {difference}");
            }
        }
        // Both throw once more in each step.
        let number = Actors::throw();
        if self.dice.number() != number {
            self.explain(&own, &theirs);
            panic!("{id}, frame {frame}: other dice");
        }
        self.compare_saves(stage);
        // SAFETY: as above.
        let theirs = unsafe {
            let [is_running, until_next] = SMALL_TALK;
            (*stage.game.global::<bool>(is_running), *stage.game.global::<f32>(until_next))
        };
        assert_eq!((self.small_talk.is_running, self.small_talk.until_next), theirs, "{id}, frame {frame}");
        let (results, tried, has_reward) = Actors::results();
        for (&answer, &result) in &results {
            assert_eq!(self.persuading.result(Link::new(FormId(answer))), Some(result == 1), "{id}, frame {frame}");
        }
        let reward = Some(Link::new(FormId(tried))).filter(|_| has_reward && results.get(&tried) == Some(&1));
        assert_eq!(self.persuading.clone().take_reward(), reward, "{id}, frame {frame}");
    }
}

impl Both<'_> {
    /// The bytes that a save has of the scene have to be the same.
    #[track_caller]
    fn compare_saves(&mut self, stage: &Stage) {
        let theirs = Actors::save(&stage.game, &self.form);
        let form = |who| FormId(FIRST_PERSON + self.troupe.place(who) as u32);
        let progress = self.ours.save(form, |_| Some(LAYER));
        let changed = ChangedForm::Scene(Box::new(ChangedScene { form_flags: None, progress }));
        let ours = Actors::with_form_numbers(|numbers| {
            let mut writer = Writer::new(numbers);
            changed.write(&mut writer);
            writer.finish()
        });
        if ours != theirs {
            self.explain(&[], &[]);
            let [ours, theirs] = [changed, read(&theirs)].map(|changed| format!("{changed:#?}"));
            for (place, (ours, theirs)) in ours.lines().zip(theirs.lines()).enumerate() {
                if ours != theirs {
                    println!("line {place}: {}, but {}", ours.trim(), theirs.trim());
                }
            }
            panic!("{}, frame {}: a save has something else", self.ours.plan().scene.id, self.troupe.frame);
        }
    }

    /// Lets both sides load what was saved.
    fn load(&mut self, stage: &Stage) {
        let saved = Actors::save(&stage.game, &self.form);
        let ChangedForm::Scene(scene) = read(&saved) else { unreachable!() };
        let keys = self.troupe.keys.clone();
        let find = |id: FormId| id.0.checked_sub(FIRST_PERSON).and_then(|who| keys.get(who as usize).copied());
        self.do_both(
            stage,
            |ours, director| {
                for place in 0..ours.plan().actions.len() {
                    director.cast.forget(ours, place);
                }
                ours.load(&scene.progress, find);
            },
            |game, form| Actors::load(game, form, &saved),
        );
    }

    /// Shows what both sides did, and for whom.
    fn explain(&self, ours: &[Note], theirs: &[Note]) {
        use f4_gameplay::scenes::People;

        for action in &self.ours.plan().actions {
            let phases = (action.first_phase, action.last_phase);
            println!("action {} {phases:?} {:#x} {:?}", action.number, action.flags, action.kind);
        }
        if env::var_os("F4_TRACE").is_some() {
            println!("{:#?}", self.ours);
        }
        println!("phase {:?}, with the player: {}", self.ours.phase(), self.ours.plan().is_with_player);
        for (number, &who) in &self.troupe.numbers {
            println!("{number} is {who}: {:?}", self.troupe.person(self.troupe.keys[who]));
        }
        println!("{:?}", self.troupe.menu);
        println!("{:?}", difference(&self.troupe, &self.ours, &self.form));
        for place in 0..ours.len().max(theirs.len()) {
            let [ours, theirs] = [ours, theirs].map(|notes| notes.get(place));
            println!("{} {ours:?}\n  {theirs:?}", if ours == theirs { ' ' } else { '!' });
        }
    }
}

/// Reads what a save has of a scene.
fn read(saved: &[u8]) -> ChangedForm {
    Actors::with_form_numbers(|numbers| {
        /// The number that saves have for scenes.
        const SCENE: u8 = 36;
        let kind = Kind::from_number(SCENE).unwrap();
        ChangedForm::read(kind, FormId(0x800), 0, Reader::new(saved, numbers, LATEST)).unwrap()
    })
}

/// How two sides of a scene differ, if they do.
fn difference(troupe: &Troupe, ours: &Performance, theirs: &GameForm) -> Option<String> {
    let state = state_of(theirs);
    let bits = [(ours.is_active(), 0), (ours.is_paused(), 2), (ours.is_ending(), 4), (ours.is_about_to_end(), 20)];
    let own = (
        bits.map(|(is_set, _)| is_set),
        ours.phase().map_or(u32::MAX, |phase| phase as u32),
        ours.turns_to_targets,
        ours.speaker.unwrap_or(u32::MAX),
        ours.listener.map(|who| troupe.place(who)),
    );
    // SAFETY: the places and types are those of `BGSScene`.
    let theirs = unsafe {
        (
            bits.map(|(_, bit)| state >> bit & 1 != 0),
            theirs.get::<u32>(PHASE),
            theirs.get::<bool>(KEEPS_BODY),
            theirs.get::<u32>(SPEAKER),
            Actors::who_has(theirs.get(LISTENER)),
        )
    };
    (own != theirs).then(|| format!("{}: {own:?}, but {theirs:?} {state:x}", ours.plan().scene.id))
}

/// Puts stand-ins in the place of all that scenes tell others.
fn all_stand_ins() -> Vec<(usize, *const c_void)> {
    let mut all = stand_ins();
    all.extend([
        // `MenuTopicManager::ComputeCenterPoint`.
        (0x1_40ca_41c0, tells::nothing as *const c_void),
        // `BGSScene::FindSceneCenterPoint`, `TESObjectREFR::GetDistanceFromPoint`, `Actor::StartGreetingPlayer`.
        (0x1_4058_f2f0, tells::nothing as *const c_void),
        (0x1_4040_f560, tells::distance as *const c_void),
        (0x1_40d7_e0e0, tells::greet as *const c_void),
        // `TESObjectREFR_Events::SendScene`, `SendScenePhase` and `SendSceneAction`, and `TESQuest::SetEnabled`.
        (0x1_4043_7290, tells::scene as *const c_void),
        (0x1_4043_7420, tells::phase as *const c_void),
        (0x1_4043_7350, tells::action as *const c_void),
        (0x1_405d_65c0, tells::quest as *const c_void),
    ]);
    all
}

/// The numbers of all who can be in a scene.
fn numbers(plan: &Plan) -> Vec<u32> {
    let mut all: Vec<u32> = plan.actors.iter().map(|actor| actor.alias).collect();
    for action in &plan.actions {
        all.push(action.actor);
        match &action.kind {
            ActionKind::Speech(speech) => all.extend(&speech.head_targets),
            ActionKind::PlayerChoice { player, target, .. } => {
                all.extend(&player.head_targets);
                all.push(*target);
            }
            ActionKind::Replies(conversation) => all.extend(&conversation.head_targets),
            ActionKind::Packages(_) | ActionKind::Timer(_) | ActionKind::StartScenes { .. } | ActionKind::Radio(_) => {}
        }
    }
    all
}

/// Loads a scene for a life, with the scenes that can follow, and two others that some of its people are in.
fn begin<'a>(
    stage: &mut Stage,
    plugins: &'static Plugins,
    actors: &mut Actors,
    (topics, quests, answers): (&'static Topics, &'a [Link<Quest>], &'a Beginnings),
    scenes: [Link<Scene>; 3],
    seed: u32,
) -> Both<'a> {
    const COMPLETION: usize = 0x8;
    const SCENES: usize = 0x20;

    let forms = &plugins.forms;
    let scene = scenes[0];
    let mut plan = Plan::new(forms, scene).unwrap();
    let form = load_scene(stage, plugins, actors, scene);
    if chance(seed, 5) % 4 == 0 {
        (plan.is_small_talk, plan.is_interruptible) = (true, true);
        make_small_talk(&form);
    }
    // SAFETY: the signature is that of `BGSScene::CopyInheritedPhasesAndActions`.
    unsafe { stage.game.function::<OnScene>(0x1_4058_ca40)(form.address) };
    let mut world = World::new();
    world.begin(seed);
    world.number(&plan.conditions, form.address + CONDITIONS);
    // SAFETY: the place and type are those of `BGSScene`.
    for (ours, theirs) in plan.phases.iter().zip(unsafe { form.array::<usize>(PHASES) }) {
        world.number(&ours.start, theirs);
        world.number(&ours.completion, theirs + COMPLETION);
    }
    let mut others: Vec<(Link<Scene>, GameForm)> = Vec::new();
    for other in &scenes[1..] {
        if *other != scene && !others.iter().any(|(known, _)| known == other) {
            others.push((*other, load_scene(stage, plugins, actors, *other)));
        }
    }
    for (ours, theirs) in plan.actions.iter().zip(actions(&form)) {
        let ActionKind::StartScenes { scenes, .. } = &ours.kind else { continue };
        // SAFETY: a list of pointers to the scenes that can follow.
        for (next, data) in scenes.iter().zip(unsafe { theirs.array::<usize>(SCENES) }) {
            let data = GameForm { address: data };
            let Some(next_form) = forms.get(next.scene) else { continue };
            let known = others.iter().find(|(known, _)| *known == next.scene).map(|(_, form)| form.address);
            let address = if next.scene == scene {
                form.address
            } else {
                known.unwrap_or_else(|| {
                    let other = load_scene(stage, plugins, actors, next.scene);
                    others.push((next.scene, GameForm { address: other.address }));
                    other.address
                })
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
    // Some were read more than once, as others have them as a template.
    for (scene, form) in others.iter().map(|(scene, form)| (*scene, form)).chain([(scene, &form)]) {
        actors.know(scene.id, form.address);
    }
    let is_said = |action: &Action| !matches!(action.kind, ActionKind::Packages(_));
    let has_talk = plan.actions.iter().any(is_said);
    let troupes = [Some(world), None].map(|world| {
        let mut troupe = Troupe::new(seed, forms, world, &numbers(&plan));
        troupe.has_talk = has_talk;
        for who in 0..troupe.people.len() {
            let other = others.get(chance(seed ^ 0x0aaa_0000, who as u32) as usize % 8).map(|(scene, _)| *scene);
            troupe.people[who].scene = other;
            let is_with_player =
                other.and_then(|other| Plan::new(forms, other)).is_some_and(|plan| plan.is_with_player);
            troupe.people[who].is_in_small_talk = troupe.people[who].is_actor && chance(seed, who as u32) % 3 == 0;
            troupe.people[who].is_with_player = is_with_player && troupe.people[who].is_actor;
        }
        troupe
    });
    let [troupe, of_game] = troupes;
    let tape = others.first().map(|(scene, _)| *scene).filter(|_| chance(seed, 77) % 4 == 0);
    actors.begin(stage, of_game, tape, seed);
    let mut all = Scenes::new();
    for (other, form) in &others {
        let mut performance = Performance::new(Plan::new(forms, *other).unwrap());
        if chance(seed ^ 0x0bbb_0000, other.id.0) % 4 != 0 {
            performance.start();
            // SAFETY: the signature is that of `BGSScene::SetSceneActive`.
            unsafe { stage.game.function::<WithFlag>(SET_ACTIVE)(form.address, true) };
        }
        all.insert(*other, performance);
    }
    stage.know_form(scene.id, &form);
    Both {
        plugins,
        topics,
        quests,
        answers,
        form,
        ours: Performance::new(plan),
        troupe,
        memory: Memory::default(),
        scenes: all,
        others,
        small_talk: SmallTalk::default(),
        persuading: Persuading::default(),
        choice: None,
        tape,
        is_in_menu: false,
        dice: Random::new(seed),
        seconds: 0.016,
        seen: BTreeMap::new(),
    }
}

/// Tells both sides that scripts are over.
fn end_scripts(both: &mut Both<'_>, stage: &Stage, part: Part) {
    let scene = both.ours.plan().scene.id.0;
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
    both.do_both(stage, |ours, _| ours.scripts_are_over(part), theirs);
}

/// Lets something happen from outside, now and then.
fn interfere(both: &mut Both<'_>, stage: &Stage, seed: u32, frame: u32) {
    const CHOOSE: usize = 0x1_4058_f910;
    const COMPLETE: usize = 0x1_4058_e450;
    const RESTART: usize = 0x1_4058_e330;

    if let Some(choice) = choice(seed, frame) {
        both.choice = Some(choice);
        Actors::choose(Some(choice));
        both.do_both(
            stage,
            |ours, _| ours.choose(Some(choice)),
            // SAFETY: the signature is that of `BGSScene::SetInputActionsScene`.
            |game, form| unsafe { game.function::<OnScene>(CHOOSE)(form.address) },
        );
    }
    let dice = chance(seed ^ 0x0ccc_0000, frame);
    let who = dice as usize / 64 % both.troupe.people.len();
    let key = both.troupe.keys[who];
    match dice % 64 {
        0..8 => {
            let address = Actors::form(who);
            both.do_both(
                stage,
                |ours, director| director.cast.finish_speech(ours, key, director.dice),
                // SAFETY: the signature is that of `BGSScene::SetCurrentActionComplete`. The numbers are those of
                // talking, replies, the radio, and choices.
                |game, form| unsafe {
                    for kind in [0, 5, 6, 3] {
                        let complete = game.function::<unsafe extern "win64" fn(usize, usize, u32)>(COMPLETE);
                        complete(form.address, address, kind);
                    }
                },
            );
        }
        8 if both.ours.is_active() && both.ours.phase().is_some() => {
            let actors = &both.ours.plan().actors;
            let Some(actor) = actors.get(who % actors.len().max(1)) else { return };
            let (number, seconds) = (actor.alias, both.seconds);
            both.do_both(
                stage,
                |ours, director| ours.restart_actor(director, number, seconds),
                // SAFETY: the signature is that of `BGSScene::RestartActiveActionForAlias`.
                |game, form| unsafe {
                    game.function::<unsafe extern "win64" fn(usize, u32)>(RESTART)(form.address, number)
                },
            );
        }
        9 => {
            both.do_both(stage, |ours, _| ours.request_end(), |_, form| set_state(form, 0x10_0000));
        }
        18..24 => begin_another(both, stage, dice / 64, key),
        24..26 => both.load(stage),
        // The two people of a small talk have met.
        10..18 if both.ours.plan().is_small_talk => {
            let theirs = |_: &Game, form: &GameForm| {
                let state = state_of(form) & !0x4;
                // SAFETY: the flags of a scene.
                unsafe { put(form, SCENE_STATE, state) };
            };
            both.do_both(stage, |ours, _| ours.set_paused(false), theirs);
        }
        _ => {}
    }
}

/// Lets somebody say a line that begins one of the scenes, if there is any.
fn begin_another(both: &mut Both<'_>, stage: &Stage, dice: u32, who: ReferenceKey) {
    const START: usize = 0x1_4062_3680;
    type Start = unsafe extern "win64" fn(usize, usize);

    let own = both.ours.plan().scene;
    let scenes: Vec<Link<Scene>> = both.others.iter().map(|(scene, _)| *scene).chain([own]).collect();
    let scene = scenes[dice as usize % scenes.len()];
    let answers = both.answers.get(&scene).map_or(&[][..], |answers| answers);
    let Some(&answer) = answers.get(dice as usize / 8 % answers.len().max(1)) else { return };
    if env::var_os("F4_TRACE").is_some() {
        let listener = both.ours.listener.map(|who| both.troupe.place(who));
        println!("BEGINS {answer:?} {scene:?} {who:?} {listener:?} {:?}", both.troupe.people[both.troupe.place(who)]);
    }
    let (address, form) = (Actors::answer(answer), Actors::form(both.troupe.place(who)));
    both.do_both(
        stage,
        |ours, director| {
            // All scenes are where the others are.
            let plan = ours.plan().clone();
            director.cast.scenes.insert(own, std::mem::replace(ours, Performance::new(plan)));
            director.events.extend(director.cast.begin_scene(answer, who).map(|(_, event)| event));
            *ours = director.cast.scenes.remove(&own).unwrap();
        },
        // SAFETY: the signature is that of `TESTopicInfo::StartScene`.
        |game, _| unsafe { game.function::<Start>(START)(address, form) },
    );
}

/// The flags of a scene in the game.
fn state_of(form: &GameForm) -> u32 {
    // SAFETY: the place and type are those of `BGSScene`.
    unsafe { form.get(SCENE_STATE) }
}

/// Sets flags of a scene in the game.
fn set_state(form: &GameForm, bits: u32) {
    // SAFETY: the flags of a scene.
    unsafe { put(form, SCENE_STATE, form.get::<u32>(SCENE_STATE) | bits) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_do_the_same_in_scenes() {
    /// One of this many scenes is played, unless the variable `F4_ALL_SCENES` is set.
    const SAMPLE: usize = 5;
    const FRAMES: u32 = 80;
    const ROUNDS: u32 = 2;
    /// At most so many can be in a scene.
    const PEOPLE: usize = 160;

    let sample = if env::var_os("F4_ALL_SCENES").is_some() { 1 } else { SAMPLE };
    let world: u32 = env::var("F4_LIVES").map_or(0, |world| world.parse().unwrap());
    let from: usize = env::var("F4_FROM").map_or(0, |from| from.parse().unwrap());
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut occasions = BTreeSet::new();
    with_stage(|stage| {
        let mut actors = Actors::new(stage, PEOPLE);
        stage.with_all_replaced(&all_stand_ins(), |stage| {
            for round in 0..ROUNDS {
                let plugins: &'static Plugins = Box::leak(Box::new(plugins(round)));
                let topics: &'static Topics = Box::leak(Box::new(Topics::new(&plugins.forms)));
                let quests: Vec<Link<Quest>> = plugins.forms.quests.iter().map(|quest| Link::new(quest.id)).collect();
                actors.learn(&plugins.forms, topics);
                let mut answers = Beginnings::new();
                for answer in &plugins.forms.answers {
                    if let Some(scene) = answer.data.scene {
                        answers.entry(scene).or_default().push(Link::new(answer.id));
                    }
                }
                let with_quest = |scene: &&f4_forms::Form<Scene>| scene.data.quest.is_some();
                let scenes: Vec<_> =
                    plugins.forms.scenes.iter().filter(with_quest).map(|scene| Link::new(scene.id)).collect();
                for quest in &plugins.forms.quests {
                    stage.load_quest(plugins, &mut World::new(), quest);
                }
                for place in (from + round as usize..scenes.len()).step_by(sample) {
                    let seed = place as u32 * ROUNDS + round + world * 1_000_003;
                    let three = [0, 1, 2].map(|next| scenes[(place + next) % scenes.len()]);
                    play(stage, plugins, &mut actors, (topics, &quests, &answers), three, seed, FRAMES, &mut seen);
                    occasions.extend(actors.end());
                }
            }
        });
    });
    println!("{seen:#?} {occasions:?}");
    assert!(seen.len() >= 55, "{}", seen.len());
}

/// Plays a scene to its end, or for some time.
#[expect(clippy::too_many_arguments, reason = "all of them differ in each life")]
fn play(
    stage: &mut Stage,
    plugins: &'static Plugins,
    actors: &mut Actors,
    chooses: (&'static Topics, &[Link<Quest>], &Beginnings),
    scenes: [Link<Scene>; 3],
    seed: u32,
    frames: u32,
    seen: &mut BTreeMap<String, u32>,
) {
    let quest = plugins.forms.get(scenes[0]).and_then(|scene| scene.data.quest).unwrap();
    let quest_form = stage.game_forms.get(Some(quest)).unwrap();
    // SAFETY: the place and type are those of `TESQuest`. Scenes wait for scripts at their end.
    unsafe { put(&quest_form, 0xf4, u16::from(is_running(seed, quest.id)) | 1 << 15) };
    let mut both = begin(stage, plugins, actors, chooses, scenes, seed);
    both.is_in_menu = chance(seed, 606) % 8 == 0;
    stage.set_menu_count(u32::from(both.is_in_menu));
    // SAFETY: the places and types are those of the original.
    unsafe {
        let [is_running, until_next] = SMALL_TALK;
        *stage.game.global::<bool>(is_running) = false;
        *stage.game.global::<f32>(until_next) = 0.0;
    }
    begin_frame(&mut both, stage, 0);
    // SAFETY: the signature is that of the original.
    let start = |game: &Game, form: &GameForm| unsafe { game.function::<WithFlag>(SET_ACTIVE)(form.address, true) };
    both.do_both(stage, |ours, _| ours.start(), start);
    let mut waiting: Vec<(u32, Part)> = Vec::new();
    for frame in 1..frames {
        begin_frame(&mut both, stage, frame);
        both.seconds = [0.016, 0.5, 3.0][chance(seed, frame) as usize % 3];
        let (over, later): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|&(at, _)| at <= frame);
        waiting = later;
        for (_, part) in over {
            end_scripts(&mut both, stage, part);
        }
        interfere(&mut both, stage, seed, frame);
        // SAFETY: the signatures are those of the originals.
        let prepare = |game: &Game, form: &GameForm| unsafe { game.function::<OnScene>(PREPARE)(form.address) };
        // SAFETY: as above.
        let go_on = |game: &Game, form: &GameForm| unsafe { game.function::<OnScene>(PLAY)(form.address) };
        let mut events = both.do_both(stage, |ours, director| ours.prepare(director), prepare);
        let seconds = both.seconds;
        events.extend(both.do_both(stage, |ours, director| ours.play(director, seconds), go_on));
        for event in events {
            if let Event::Begins { part, .. } | Event::Ends { part, .. } = event {
                waiting.push((frame + 1 + chance(seed ^ frame, 800) % 3, part));
            }
        }
        if !both.ours.is_active() {
            *both.seen.entry("ended".to_owned()).or_insert(0) += 1;
            break;
        }
    }
    for (kind, count) in both.seen {
        *seen.entry(kind).or_insert(0) += count;
    }
}

fn begin_frame(both: &mut Both<'_>, stage: &Stage, frame: u32) {
    both.troupe.begin_frame(frame);
    Actors::begin_frame(frame);
    stage.set_cell(both.troupe.is(THE_PLAYER, Fact::OutOfReach));
}
