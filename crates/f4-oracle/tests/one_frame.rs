//! What the game does in a frame and in which order, compared with the stages of ours. Also what becomes of work that it
//! puts off, and of things that it deletes.
//!
//! The game's own functions build the lists of jobs and go through them, and through what the main thread does. What
//! they call is replaced: it only notes down that it was called. Jobs come one after the other here, in the order of
//! their list. The original lets some of them run at once, and [`jobs_wait_only_for_what_is_before_the_signal`] shows
//! which.

use std::{cell::RefCell, collections::HashSet, ffi::c_void, iter, mem};

use f4_game::stage::{Pace, Stage};
use f4_oracle::game::{Game, game, text};
use proptest::prelude::*;

/// Something that the game calls in a frame.
struct Call {
    address: usize,
    name: &'static str,
    /// Which stage of ours has it. Nothing if it is only about threads, memory, or something that is not ported.
    stage: Option<Stage>,
    stand_in: *const c_void,
}

/// Rows with the address of a function, what it does, and the stage of ours.
macro_rules! calls {
    ($($address:expr => $name:literal $(, $stage:ident)?;)*) => {
        &[$(Call {
            address: $address,
            name: $name,
            stage: calls!(@ $($stage)?),
            stand_in: called::<{ $address }> as *const c_void,
        }),*]
    };
    (@) => { None };
    (@ $stage:ident) => { Some(Stage::$stage) };
}

/// Jobs that the game makes for each thing that there is. The stand-ins put one of each kind into the same lists. None
/// of these numbers is the address of a function.
const ACTOR: usize = 1;
const ACTOR_NODES: usize = 2;
const FIGHTER: usize = 3;
const PROJECTILE: usize = 4;
const THING: usize = 5;
const THING_NODES: usize = 6;
const CELL: usize = 7;
const RAGDOLL: usize = 8;
const SCRIPT: usize = 9;
const QUEST: usize = 10;
const PATH: usize = 11;
const MODEL: usize = 12;
const CASTER: usize = 13;
const PARTICLES: usize = 14;
const CLOTH: usize = 15;
/// What the game reaches through a table: the steps of a world of physics, and time for the root of the scene.
const STEPS: usize = 16;
const ROOT: usize = 17;
/// Addresses below this are none.
const MADE_UP: usize = 100;

/// The function with which the game's main thread lets the other thread go through the lists of jobs.
const START_JOBS: usize = 0x1_40cb_cf70;
/// The function with which it waits for them.
const END_JOBS: usize = 0x1_40cb_cfa0;
/// Where the game has the thread for jobs.
const MANAGER: usize = 0x1_45a6_bd88;

/// What the lists of jobs do, in the order in which the game goes through them while time goes on.
const JOBS: &[Call] = calls! {
    // DuringMainRenderJobList
    0x1_40cb_d640 => "the picture may begin";
    0x1_40cb_dd50 => "forget faces";
    0x1_40cb_ddc0 => "forget models";
    0x1_40cb_dce0 => "forget land";
    0x1_40cb_dea0 => "forget effects";
    0x1_40cb_dc60 => "forget movies";
    0x1_40cb_dc70 => "forget lips";
    0x1_40cb_dd20 => "forget visibility";
    0x1_40cb_ddf0 => "forget animations";
    0x1_40cb_de60 => "forget materials";
    0x1_40cb_dde0 => "forget textures";
    0x1_40d5_4180 => "look whether memory is short";
    0x1_401e_ef60 => "settlements", Begin;
    // ActorUpdateJobList, which was filled at the end of the frame before
    0x1_40cb_d2e0 => "menus", Menus;
    PROJECTILE => "a projectile flies", Actors;
    THING => "a thing plays its animation", Actors;
    ACTOR => "an actor moves", Actors;
    FIGHTER => "a fighter decides", Actors;
    CELL => "a cell moves its grass and trees", Actors;
    // AfterActorUpdateJobList
    0x1_40cb_d370 => "groups that fight", Minds;
    0x1_40cb_d9e0 => "actors near the player decide", Minds;
    0x1_40cb_da00 => "actors far away decide", Minds;
    0x1_40cb_da40 => "a helper for those far away", Minds;
    0x1_40cb_da40 => "a helper for those far away", Minds;
    0x1_40cb_d2d0 => "textures";
    0x1_4137_2150 => "scripts hear what happened", Minds;
    0x1_40cb_e650 => "the app for phones";
    0x1_40cb_d7b0 => "boxes to keep away from", Senses;
    0x1_40c7_7900 => "things that cast", Senses;
    0x1_40cb_d3e0 => "hazards", Senses;
    0x1_40f0_c580 => "poses pull at ragdolls", Senses;
    0x1_40cb_d2b0 => "the sound of water", Senses;
    0x1_40cb_d6d0 => "who sees whom", Senses;
    0x1_40cb_d710 => "what the player aims at", Senses;
    0x1_40cb_d3b0 => "copies of models";
    0x1_40cb_d700 => "what breaks", Senses;
    0x1_40cb_daa0 => "those far away say where they go", Plans;
    0x1_407f_8de0 => "quests start for what happened", Plans;
    0x1_40cb_deb0 => "forget what scripts looked up";
    0x1_424d_7cf0 => "the navigation mesh changes", Plans;
    0x1_4075_7d30 => "obstacles", Plans;
    0x1_424a_5040 => "paths are searched", Plans;
    0x1_4253_1fc0 => "where one may walk", Plans;
    0x1_40cb_dc10 => "who walks avoids others", Plans;
    0x1_40cb_d090 => "timers of the player", Plans;
    0x1_40cb_d0e0 => "marks on the map near the player", Plans;
    // RagdollVelocityJobList
    RAGDOLL => "a ragdoll gets its velocity", Physics;
    0x1_40f9_bdb0 => "what ragdolls touch", Physics;
    0x1_407d_77f0 => "what touches water", Physics;
    0x1_41d6_c840 => "changes that were collected", Physics;
    STEPS => "the steps", Physics;
    // AfterPhysicsJobList, and beside it PostPhysicsUpdateJobList
    SCRIPT => "a script runs", Scripts;
    QUEST => "scenes of a quest", Scripts;
    PATH => "a path that needs physics is searched", Scripts;
    // Composite/AlphaRenderJobList
    0x1_40cb_d9c0 => "feet on the ground", Placement;
    0x1_40cb_e290 => "music and sounds", Placement;
    0x1_40cb_e2b0 => "who was noticed is told", Placement;
    0x1_40cb_df20 => "the HUD learns what is new", Placement;
    0x1_40d6_3810 => "cells that wait";
    0x1_403a_c3c0 => "particles are divided";
    0x1_40cb_dff0 => "cloth is divided";
    0x1_403e_11b0 => "models that wait are divided";
    0x1_40cb_d9a0 => "cards of the Pip-Boy", Placement;
    0x1_40d3_9910 => "actors come nearer or go away", Streaming;
    // PostMainRenderJobList
    0x1_40cb_e1b0 => "distant land", Streaming;
    0x1_40cb_d830 => "files", Streaming;
    0x1_40cb_db10 => "what nobody needs is deleted", Streaming;
    0x1_40cb_d8e0 => "spells that scripts cast", Streaming;
    0x1_40cb_ded0 => "eyes, heads and faces", Streaming;
    0x1_400f_8cd0 => "things that change their cell", Streaming;
    0x1_40d5_7fa0 => "work that was put off", Streaming;
    0x1_407e_d610 => "stories hear what happened", Streaming;
    0x1_40fa_a140 => "explosions", Streaming;
    0x1_4081_1490 => "animations of two", Streaming;
    0x1_403e_1400 => "lists of things in cells", Streaming;
    0x1_4019_1c10 => "grass", Streaming;
    0x1_4108_4740 => "fights, on the main thread", Streaming;
    0x1_40cb_d3d0 => "particles that break", Streaming;
    0x1_4137_24f0 => "what scripts put off", Streaming;
    // CellAttachJobList
    MODEL => "a model goes into its cell", Streaming;
    0x1_403e_1150 => "the cells get them", Streaming;
    // DynamicJobList
    0x1_40cb_d4b0 => "answers to rays", Surroundings;
    THING_NODES => "nodes of a thing", Surroundings;
    THING_NODES => "nodes of a thing", Surroundings;
    0x1_40cb_d670 => "sky", Surroundings;
    ACTOR_NODES => "nodes of an actor", Surroundings;
    CASTER => "a thing casts", Surroundings;
    PARTICLES => "particles", Surroundings;
    CLOTH => "cloth", Surroundings;
    SCRIPT => "a script runs once more", Surroundings;
    0x1_404e_4d40 => "what old scripts put off", Streaming;
    0x1_40d5_7fa0 => "work that was put off", Streaming;
    0x1_40d3_9c70 => "time goes on", Begin;
    // PostAllRenderJobList
    0x1_40cb_d820 => "changes that were collected", Physics;
    0x1_40cb_d5d0 => "limbs come off", Effects;
    0x1_40fc_9330 => "projectiles begin and end", Effects;
    0x1_400f_8e70 => "which things play animations";
    0x1_40cb_d430 => "trees", Effects;
    0x1_40cb_d390 => "things of animations", Effects;
    0x1_40cb_e170 => "effects for a time", Effects;
    0x1_40cb_e190 => "looks of magic", Effects;
    0x1_40cb_d5b0 => "lightning", Effects;
    0x1_40d3_bf50 => "the beginning of a frame", Begin;
    0x1_40f0_c0d0 => "actors before they move", Begin;
    0x1_4002_a090 => "people for scenes", Begin;
    0x1_4001_9f20 => "formations", Begin;
    0x1_416a_6c20 => "files of animations";
    0x1_4080_7ba0 => "forget where feet were";
    0x1_40f0_c260 => "which actors move";
    0x1_4108_4b70 => "who fights";
    0x1_400f_67c0 => "which cells move";
    0x1_40d3_9d50 => "input", Controls;
    0x1_40d3_9e40 => "the player moves", Controls;
    0x1_40d3_c120 => "what will be seen in the next picture";
};

/// What the main thread does while time goes on, before it waits for the jobs and after that.
const MAIN: &[Call] = calls! {
    0x1_4026_80c0 => "debris begins";
    0x1_4289_a9e0 => "files that changed on the disk";
    0x1_4018_c340 => "actors that need not be kept";
    0x1_40cf_14c0 => "work of saves", Begin;
    0x1_40d3_c920 => "how much there is to do";
    0x1_40ea_6590 => "the player, on the main thread", Begin;
    ROOT => "time for the scene";
    0x1_40d1_d850 => "the calendar", Begin;
    0x1_40d1_a050 => "old sounds of impacts", Begin;
    START_JOBS => "the jobs begin";
    0x1_40d3_c120 => "what can be seen", Picture;
    0x1_40d3_a330 => "effects on the whole picture", Picture;
    0x1_403d_e9e0 => "timers of shaders", Picture;
    0x1_40d3_9b30 => "how far things are seen", Picture;
    0x1_401e_4b30 => "blood on the screen", Picture;
    0x1_40f0_dd80 => "effects in menus", Picture;
    0x1_400f_57c0 => "cells around the player", Begin;
    0x1_4018_19f0 => "decals", Picture;
    0x1_4124_d1e0 => "the field of view", Picture;
    0x1_4282_01f0 => "the field of view of the scene", Picture;
    0x1_427d_70e0 => "the field of view of shaders", Picture;
    0x1_40d3_9a60 => "which rooms are seen", Picture;
    0x1_4257_28f0 => "the service for add-ons";
    0x1_40d3_a9c0 => "actors in order, for shadows", Picture;
    0x1_40d3_8700 => "the picture", Picture;
    END_JOBS => "the jobs are over";
    0x1_4125_b780 => "a command of the console", Controls;
    0x1_40d3_a5a0 => "plants that bend", Picture;
    0x1_4026_81b0 => "debris ends";
    0x1_404e_5190 => "forget what scripts looked up";
    0x1_404e_1630 => "forget variables of scripts";
    0x1_41dc_92e0 => "show physics";
    0x1_4289_e6e0 => "count pictures";
};

/// What the main thread does while a menu stops the game.
const MENU: &[Call] = calls! {
    0x1_40d3_9c70 => "time goes on", Begin;
    0x1_4289_a9e0 => "files that changed on the disk";
    0x1_40d3_bf50 => "the beginning of a frame", Begin;
    0x1_4018_c340 => "actors that need not be kept";
    0x1_40cf_14c0 => "work of saves", Begin;
    0x1_40d3_c920 => "how much there is to do";
    0x1_40ea_6590 => "the player, on the main thread", Begin;
    0x1_40d3_c120 => "what can be seen", Picture;
    0x1_40d3_a330 => "effects on the whole picture", Picture;
    0x1_403d_e9e0 => "timers of shaders", Picture;
    0x1_407e_d610 => "stories hear what happened", Streaming;
    0x1_407f_8de0 => "quests start for what happened", Plans;
    0x1_4137_2150 => "scripts hear what happened", Minds;
    0x1_4137_23b0 => "scripts run", Scripts;
    0x1_4108_4740 => "fights, on the main thread", Streaming;
    0x1_40e1_47e0 => "magic of the player", Controls;
    0x1_40d3_97e0 => "files", Streaming;
    0x1_41b2_be30 => "keys are read", Controls;
    0x1_4125_bf90 => "keys for the console", Controls;
    0x1_40a5_1170 => "keys for the HUD", Controls;
    0x1_41b2_d300 => "who gets the keys", Controls;
    0x1_41b2_d300 => "who gets the keys", Controls;
    0x1_40a5_1200 => "the HUD learns what is new", Placement;
    0x1_40d3_9b30 => "how far things are seen", Picture;
    0x1_40f0_dd80 => "effects in menus", Picture;
    0x1_40d2_4480 => "what nobody needs is deleted", Streaming;
    0x1_41ba_5950 => "nodes are deleted", Streaming;
    0x1_4018_19f0 => "decals", Picture;
    0x1_4124_d1e0 => "the field of view", Picture;
    0x1_4282_01f0 => "the field of view of the scene", Picture;
    0x1_427d_70e0 => "the field of view of shaders", Picture;
    0x1_40d3_9a60 => "which rooms are seen", Picture;
    0x1_4257_28f0 => "the service for add-ons";
    0x1_40d3_a9c0 => "actors in order, for shadows", Picture;
    0x1_40d3_8700 => "the picture", Picture;
    END_JOBS => "the jobs are over";
    0x1_41b2_d300 => "who gets the keys", Controls;
    0x1_41b2_d300 => "who gets the keys", Controls;
    0x1_41b2_d300 => "who gets the keys", Controls;
    0x1_40c2_0420 => "the Pip-Boy", Menus;
    0x1_409f_d170 => "the app for phones";
    0x1_4204_2430 => "messages for menus", Menus;
    0x1_4204_3530 => "menus go on", Menus;
    0x1_4125_b780 => "a command of the console", Controls;
    0x1_40d3_a5a0 => "plants that bend", Picture;
    0x1_4248_6f30 => "music", Placement;
    0x1_40c8_c570 => "sounds", Placement;
    0x1_4083_23b0 => "rumble", Placement;
    0x1_424a_5040 => "paths are searched", Plans;
    0x1_4137_24f0 => "what scripts put off", Streaming;
    0x1_404e_4d40 => "what old scripts put off", Streaming;
    0x1_40d5_7fa0 => "work that was put off", Streaming;
    0x1_404e_5190 => "forget what scripts looked up";
    0x1_404e_1630 => "forget variables of scripts";
    0x1_41dc_92e0 => "show physics";
    0x1_4289_e6e0 => "count pictures";
};

/// What only matters to threads, memory and the program itself. It is left out.
const LEFT_OUT: [usize; 30] = [
    0x1_41b6_2fc0, // BSThreadStagesManager::Reset
    0x1_41b6_3170, // BSThreadStagesManager::SetThreadStage
    0x1_41b6_3210, // BSThreadStagesManager::WaitOnThreadStage
    0x1_41b6_2f40, // BSThreadStagesManager::InitStages
    0x1_41b6_3250, // BSThreadStagesManager::SetLocalStageIndex
    0x1_41b1_4720, // ScrapHeap::SetKeepPages
    0x1_41b1_4730, // ScrapHeap::ClearKeepPages
    0x1_403a_c480, // CELLJobs::Clear
    0x1_40f0_c4b0, // ProcessLists::ResetJobs
    0x1_403c_95c0, // ResetParticleUpdates
    0x1_400f_08f0, // MemoryLevelManager::QInstance
    0x1_4038_ad70, // BGSStoryEventManager::QInstance
    0x1_424a_4830, // BSPathManager::BSPathManager
    0x1_41b5_0580, // BSJobs::JobList::IsSubmitted
    // Questions. The answer is no.
    0x1_4204_2160, // UI::GetMenuOpen
    0x1_4124_e7f0, // PlayerCamera::QCameraEquals
    0x1_401e_f270, // Workshop::QEnabled
    0x1_40db_4f80, // Actor::IsOnFlyingMount
    0x1_40d4_14f0, // UpdateCurrentGridCell_PlayerOnFlyingMount
    0x1_40d4_0db0, // PositionPlayerJob::Run
    0x1_427a_e2d0, // MultiCellVisibilityData::GetQueryLaunched
    0x1_40e9_c1d0, // PlayerCharacter, about queries for visibility
    0x1_40e0_0bc0, // Actor::IsPowerAttacking
    // InterfaceStrings, the names of menus that it asks about.
    0x1_4204_b9d0,
    0x1_4204_b7f0,
    0x1_4204_c0f0,
    0x1_4204_c450,
    0x1_4204_b970,
    0x1_4204_b6d0,
    0x1_4204_af50,
];

thread_local! {
    /// What was called, in this order.
    static CALLED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static LISTS: RefCell<Vec<List>> = const { RefCell::new(Vec::new()) };
}

/// A list of jobs of the game.
#[derive(Clone, Debug)]
struct List {
    address: usize,
    name: String,
    /// Whether its jobs stay in it after they have run.
    is_kept: bool,
    steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Job {
        function: usize,
        name: String,
    },
    /// 1 is a signal and 2 waits for the last one.
    Point(u32),
}

extern "win64" fn called<const ADDRESS: usize>() -> usize {
    CALLED.with_borrow_mut(|called| called.push(ADDRESS));
    0
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands for the constructor of `BSJobs::JobList`.
extern "win64" fn new_list(list: usize, name: usize, _priority: u8, _: u32, _: u32, _: u32, is_kept: bool) -> usize {
    // SAFETY: `BSFixedString::QString` has this signature, and the caller passes one.
    let name = unsafe { text(mem::transmute::<usize, extern "win64" fn(usize) -> *const u8>(0x1_41b4_1fe0)(name)) };
    LISTS.with_borrow_mut(|lists| lists.push(List { address: list, name, is_kept, steps: Vec::new() }));
    list
}

fn push(list: usize, step: Step) {
    LISTS.with_borrow_mut(|lists| {
        lists.iter_mut().find(|known| known.address == list).expect("a list of the game").steps.push(step);
    });
}

/// Stands for `BSJobs::JobList::AddJob`.
extern "win64" fn add_job(list: usize, function: usize, _argument: usize, name: *const u8) {
    // SAFETY: the game passes a text or nothing.
    let name = if name.is_null() { String::new() } else { unsafe { text(name) } };
    push(list, Step::Job { function, name });
}

/// Stands for `BSJobs::JobList::InsertSyncPoint`.
extern "win64" fn add_point(list: usize, kind: u32) {
    push(list, Step::Point(kind));
}

/// Lets a stand-in put a job of its own into a list of the game. While a menu stops the game, there is none.
fn add<const MADE: usize>(list: usize) {
    if list == 0 {
        return;
    }
    push(list, Step::Job { function: called::<MADE> as *const () as usize, name: String::new() });
}

/// Runs the jobs of a list, one after the other.
fn run_list(address: usize) {
    let steps = LISTS.with_borrow_mut(|lists| {
        let list = lists.iter_mut().find(|list| list.address == address).expect("a list of the game");
        if list.is_kept { list.steps.clone() } else { mem::take(&mut list.steps) }
    });
    for step in steps {
        if let Step::Job { function, .. } = step {
            // SAFETY: a job takes one argument, which the jobs that are not replaced do not look at.
            unsafe { mem::transmute::<usize, extern "win64" fn(usize)>(function)(0) };
        }
    }
}

/// Stands for `BSJobs::JobList::Submit`. What searches paths with physics runs beside scripts, and is waited for after
/// them, so it runs then.
extern "win64" fn submit(list: usize) {
    if name_of(list) != "PostPhysicsUpdateJobList" {
        run_list(list);
    }
}

/// Stands for `BSJobs::JobList::Wait`.
extern "win64" fn wait(list: usize) {
    if name_of(list) == "PostPhysicsUpdateJobList" {
        run_list(list);
    }
}

fn name_of(address: usize) -> String {
    LISTS
        .with_borrow(|lists| lists.iter().find(|list| list.address == address).map(|list| list.name.clone()))
        .expect("a list of the game")
}

/// Stands for a function that makes a job for each thing. The list is its first argument.
extern "win64" fn fill<const ADDRESS: usize, const JOB: usize>(list: usize) {
    called::<ADDRESS>();
    add::<JOB>(list);
}

/// The same, where the list is the second argument.
extern "win64" fn fill_second<const ADDRESS: usize, const JOB: usize>(_: usize, list: usize) {
    called::<ADDRESS>();
    add::<JOB>(list);
}

/// The same, where there is a list for now and one for after the picture. They are the second and third argument.
extern "win64" fn fill_both<const ADDRESS: usize, const JOB: usize, const AFTER: usize>(
    _: usize,
    now: usize,
    after: usize,
) {
    called::<ADDRESS>();
    add::<JOB>(now);
    add::<AFTER>(after);
}

/// The same, where `RunAnimationsParams` has both lists.
extern "win64" fn fill_from<const ADDRESS: usize, const JOB: usize, const AFTER: usize>(_: usize, lists: &[usize; 3]) {
    fill_both::<ADDRESS, JOB, AFTER>(0, lists[1], lists[2]);
}

/// The stand-ins that do more than to say that they were called.
const FILLING: [(usize, *const c_void); 14] = [
    (0x1_40f0_c260, fill_both::<0x1_40f0_c260, ACTOR, ACTOR_NODES> as *const c_void),
    (0x1_4108_4b70, fill_second::<0x1_4108_4b70, FIGHTER> as *const c_void),
    (0x1_400f_67c0, fill_second::<0x1_400f_67c0, CELL> as *const c_void),
    (0x1_40fc_9330, fill_from::<0x1_40fc_9330, PROJECTILE, THING_NODES> as *const c_void),
    (0x1_400f_8e70, fill_from::<0x1_400f_8e70, THING, THING_NODES> as *const c_void),
    (0x1_40f0_c580, fill_second::<0x1_40f0_c580, RAGDOLL> as *const c_void),
    (0x1_407f_8de0, fill_second::<0x1_407f_8de0, QUEST> as *const c_void),
    (0x1_424a_5040, fill_second::<0x1_424a_5040, PATH> as *const c_void),
    (0x1_403e_11b0, fill::<0x1_403e_11b0, MODEL> as *const c_void),
    (0x1_40c7_7900, cast as *const c_void),
    (0x1_403a_c3c0, fill::<0x1_403a_c3c0, PARTICLES> as *const c_void),
    (0x1_40cb_dff0, fill::<0x1_40cb_dff0, CLOTH> as *const c_void),
    (0x1_41b5_0500, submit as *const c_void),
    (0x1_41b5_0520, wait as *const c_void),
];

/// Stands for `NonActorMagicCaster::Manager::Update`.
extern "win64" fn cast(_: usize, _seconds: f32, list: usize) {
    fill::<0x1_40c7_7900, CASTER>(list);
}

/// Stands for `BSScript::IVirtualMachine::TasksToJobs`.
extern "win64" fn scripts_to_jobs(_: usize, list: usize) {
    add::<SCRIPT>(list);
}

/// Lets the game call other functions, and puts its own back, also after a panic.
struct Replaced(Vec<(usize, [u8; 12])>);

impl Replaced {
    fn new(game: &mut Game, functions: impl IntoIterator<Item = (usize, *const c_void)>) -> Self {
        let mut replaced = Self(Vec::new());
        for (address, function) in functions {
            // SAFETY: the start of a function of the game. The stand-ins take what it is given, or look at nothing.
            unsafe {
                replaced.0.push((address, *game.global(address)));
                game.replace(address, function);
            }
        }
        replaced
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for &(address, start) in self.0.iter().rev() {
            // SAFETY: the image is writable, and no other thread runs its code.
            unsafe { (address as *mut [u8; 12]).write(start) };
        }
    }
}

/// An object of the game. Everything in it is 0 but for what a test writes.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Object(usize);

impl Object {
    const SIZE: usize = 0x2000;

    /// It is never freed, as the game keeps its address.
    fn new() -> Self {
        Self(Box::leak(Box::new([0_usize; Self::SIZE / 8])).as_ptr() as usize)
    }

    fn set<T>(self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= Self::SIZE && offset.is_multiple_of(align_of::<T>()));
        // SAFETY: that is inside of the object, which nobody refers to.
        unsafe { ((self.0 + offset) as *mut T).write(value) };
    }

    /// Makes it as it was when it was new.
    fn clear(self) {
        // SAFETY: as above.
        unsafe { (self.0 as *mut u8).write_bytes(0, Self::SIZE) };
    }

    /// Makes `function` a method, at this place in the table of the object.
    fn with_method(self, place: usize, function: *const c_void) -> Self {
        let table = Self::new();
        table.set(place, function);
        self.set(0, table);
        self
    }
}

/// Builds the lists of jobs as the game does when it starts, and gives them in the order in which it goes through them.
/// Also says which function ends each of them.
fn build_lists(game: &Game) -> Vec<(List, usize)> {
    const LISTS_OF_GAME: usize = 0x1_45a6_bd40;
    const COUNT: usize = 0x1_45a6_bd50;
    const OWNED: [usize; 2] = [0x1_45a6_bd30, 0x1_45a6_bd38];

    LISTS.take();
    CALLED.take();
    // SAFETY: what the function fills, as it is before it has run. It takes no arguments.
    unsafe {
        *game.global::<u32>(COUNT) = 0;
        for place in OWNED {
            *game.global::<usize>(place) = 0;
        }
        // The thread for jobs is not made. Who asks it for work finds this.
        *game.global::<Object>(MANAGER) = Object::new();
        game.function::<unsafe extern "win64" fn()>(0x1_40cb_c250)();
        let count = *game.global::<u32>(COUNT) as usize;
        let all = std::slice::from_raw_parts(*game.global::<*const *const [usize; 3]>(LISTS_OF_GAME), count);
        LISTS.with_borrow(|lists| {
            all.iter()
                .map(|&list| {
                    let known = lists.iter().find(|known| known.address == list as usize).expect("a new list");
                    let end = (*list)[2] as *const usize;
                    (known.clone(), if end.is_null() { 0 } else { *end })
                })
                .collect()
        })
    }
}

/// What the game called in a frame.
#[derive(Default)]
struct Frame {
    main: Vec<usize>,
    jobs: Vec<usize>,
}

thread_local! {
    static JOBS_CALLED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Stands for `JobListManager::StartThreads`, which wakes the thread that goes through the lists.
extern "win64" fn start_jobs() {
    called::<START_JOBS>();
    set_state(1);
    let main = CALLED.take();
    // SAFETY: `ServingThread::RunJobLists` only takes the thread, and only changes flags of it.
    unsafe { mem::transmute::<usize, extern "win64" fn(usize)>(0x1_40cb_d190)(Object::new().0) };
    JOBS_CALLED.set(CALLED.replace(main));
}

/// The stand-ins for everything that is called in a frame.
fn stand_ins() -> impl Iterator<Item = (usize, *const c_void)> {
    let calls = [JOBS, MAIN, MENU].into_iter().flatten().map(|call| (call.address, call.stand_in));
    let of_lists = [
        (0x1_41b5_0290, new_list as *const c_void),
        (0x1_41b5_03d0, add_job as *const c_void),
        (0x1_41b5_0480, add_point as *const c_void),
        (0x1_40cb_f610, nothing as *const c_void), // JobListManager::ServingThread::ServingThread
        (START_JOBS, start_jobs as *const c_void),
        (END_JOBS, end_jobs as *const c_void),
    ];
    calls
        .filter(|(address, _)| *address >= MADE_UP)
        .chain(LEFT_OUT.map(|address| (address, nothing as *const c_void)))
        .chain(FILLING)
        .chain(of_lists)
}

/// Stands for `JobListManager::WaitForThreads`.
extern "win64" fn end_jobs() {
    called::<END_JOBS>();
    set_state(0);
}

/// Changes what the second thread is doing, which the main thread asks for. 1 are jobs, and 0 is nothing.
fn set_state(state: u32) {
    // SAFETY: `build_lists` puts an object there.
    unsafe { (*(MANAGER as *const Object)).set(0x68, state) };
}

/// Lets the game go through two frames, and gives the second one. The first one fills lists for it.
fn run_frame(pace: Pace) -> Frame {
    let mut game = game();
    let _replaced = Replaced::new(&mut game, stand_ins());
    build_lists(&game);

    let menus = Object::new();
    menus.set(0x1e0, u32::from(pace == Pace::Paused));
    let root = Object::new().with_method(0x228, called::<ROOT> as *const c_void);
    root.set(0x140, Object::new());
    let scripts = Object::new();
    let machine = Object::new().with_method(0x88, scripts_to_jobs as *const c_void);
    machine.set(8, u32::MAX >> 1); // So many hold on to it that nobody deletes it.
    scripts.set(0xb0, machine);
    let outside = Object::new();
    outside.set(0, Object::new().with_method(0x140, called::<STEPS> as *const c_void));
    let main = Object::new();
    let objects = [
        (0x1_458d_0898, menus),
        (0x1_45aa_4358, root),
        (0x1_458d_3308, scripts),
        (0x1_458d_0a90, outside),
        (0x1_45aa_4278, main),
        (0x1_45aa_4388, Object::new()), // the player
        (0x1_45aa_4288, Object::new()), // TES
        (0x1_45ff_f088, Object::new()), // IOManager
        (0x1_458e_2a30, Object::new()), // VATS
        (0x1_458d_4660, Object::new()), // BGSDecalManager
        (0x1_458c_f080, Object::new()), // TESDataHandler
        (0x1_4672_1b70, Object::new()), // BSShaderManager::State
        (0x1_459d_b6a8, Object::new()), // AnimationFileManagerSingleton
    ];
    const HAS_DATA: usize = 0x1_45aa_425d;
    const IS_RUNNING: usize = 0x1_45aa_425c;
    const IS_KEY_DOWN: usize = 0x1_42c1_8160;
    // SAFETY: places in the image for pointers, flags, and the address of a function of Windows.
    unsafe {
        for (place, object) in objects {
            *game.global(place) = object;
        }
        *game.global(HAS_DATA) = true;
        *game.global(IS_RUNNING) = true;
        *game.global(IS_KEY_DOWN) = nothing as *const c_void;
    }
    let mut frame = Frame::default();
    for _ in 0..2 {
        // SAFETY: `Main::OnIdle` only takes the program's main object.
        unsafe { game.function::<unsafe extern "win64" fn(Object)>(0x1_40d3_8e60)(main) };
        frame = Frame { main: CALLED.take(), jobs: JOBS_CALLED.take() };
    }
    frame
}

/// Names of calls, for messages that one can read.
fn names(calls: &[usize], known: &[Call]) -> Vec<String> {
    let name = |address| {
        let call = known.iter().find(|call| call.address == address);
        call.map_or_else(|| format!("unknown: {address:#x}"), |call| call.name.to_owned())
    };
    calls.iter().map(|&address| name(address)).collect()
}

fn assert_calls(calls: &[usize], known: &[Call]) {
    let wanted: Vec<_> = known.iter().map(|call| call.address).collect();
    assert_eq!(names(calls, known), names(&wanted, known));
}

#[test]
#[ignore = "needs the game"]
fn a_frame_goes_through_the_stages() {
    let frame = run_frame(Pace::Running);
    assert_calls(&frame.main, MAIN);
    assert_calls(&frame.jobs, JOBS);

    // The original does the beginning of the next frame at the end of this one.
    let beginning = JOBS.iter().position(|call| call.name == "the beginning of a frame").expect("there is one");
    let (rest, next) = JOBS.split_at(beginning);
    let mut latest = Stage::Begin;
    let mut late = Vec::new();
    // Nothing in the list makes menus and actors wait for each other.
    for call in next.iter().chain(rest).filter(|call| call.stage != Some(Stage::Menus)) {
        let Some(stage) = call.stage else { continue };
        if stage < latest {
            late.push(call.name);
        }
        latest = latest.max(stage);
    }
    // What `Stage` says of settlements, of the clock and of work that is put off.
    let known = [
        "settlements",
        "what old scripts put off",
        "work that was put off",
        "time goes on",
        "changes that were collected",
    ];
    assert_eq!(late, known);
    for stage in Stage::ORDER {
        let calls = if stage == Stage::Picture { MAIN } else { JOBS };
        assert!(calls.iter().any(|call| call.stage == Some(stage)), "nothing runs in {stage:?}");
    }
}

#[test]
#[ignore = "needs the game"]
fn a_menu_stops_the_same_stages() {
    let frame = run_frame(Pace::Paused);
    assert_calls(&frame.main, MENU);
    assert!(frame.jobs.is_empty(), "no list of jobs runs");
    for stage in Stage::ORDER {
        let runs = MENU.iter().any(|call| call.stage == Some(stage));
        assert_eq!(runs, stage.runs(Pace::Paused), "{stage:?}");
    }
}

/// Which jobs are in which part of a list. Signals and waiting are between the parts.
#[test]
#[ignore = "needs the game"]
fn jobs_are_divided_by_signals() {
    let mut game = game();
    let _replaced = Replaced::new(&mut game, stand_ins());
    let lists = build_lists(&game);
    let names: Vec<_> = lists.iter().map(|(list, _)| list.name.as_str()).collect();
    let wanted = [
        "DuringMainRenderJobList",
        "ActorUpdateJobList",
        "AfterActorUpdateJobList",
        "RagdollVelocityJobList",
        "AfterPhysicsJobList",
        "Composite/AlphaRenderJobList",
        "PostMainRenderJobList",
        "CellAttachJobList",
        "DynamicJobList",
        "PostAllRenderJobList",
    ];
    assert_eq!(names, wanted);

    let parts = |list: &List| {
        let parts = list.steps.split(|step| matches!(step, Step::Point(_)));
        parts.map(|part| part.iter().filter(|step| matches!(step, Step::Job { .. })).count()).collect::<Vec<_>>()
    };
    let kept = lists.iter().filter(|(list, _)| list.is_kept).map(|(list, _)| parts(list));
    let wanted: [&[usize]; 5] = [&[5, 5, 1], &[7, 10, 7], &[7], &[3, 2, 2], &[2, 3, 3]];
    assert!(kept.eq(wanted), "other jobs wait for each other");

    // A job after the last one of its list is never reached: `ProcessLists::RemoveStaleHandles` only runs when the
    // player was moved.
    let all = lists.iter().flat_map(|(list, _)| &list.steps);
    let is_stale = |step: &Step| matches!(step, Step::Job { name, .. } if name == "ProcessListsRemoveStaleHandles");
    assert!(!all.into_iter().any(is_stale));
    let ends = lists.iter().filter(|(_, end)| *end != 0).count();
    assert_eq!(ends, 8);
}

/// What `BSJobs::JobListLocal::RunJobsInternal` remembers of a thread that goes through a list.
#[repr(C)]
#[derive(Default)]
struct Walker {
    list: usize,
    version: u32,
    next: u32,
    last: u32,
    signal: u32,
    single: [u8; 8],
}

thread_local! {
    /// The list that is tested, and the job in which a second thread begins to go through it.
    static SHARED: RefCell<(usize, usize)> = const { RefCell::new((0, 0)) };
}

/// Lets another thread go through a list of the game until there is nothing that it can do.
fn walk(list: usize) {
    // SAFETY: the list is the game's own, and was submitted. The signature is that of `RunJobsInternal`.
    unsafe {
        let version = *((list + 0xa0) as *const u32);
        let mut walker = Walker { version, ..Walker::default() };
        let walk: extern "win64" fn(usize, u32, &mut Walker, bool) -> i32 = mem::transmute(0x1_41b5_0e60_usize);
        walk(list, 1, &mut walker, false);
    }
}

/// A job that notes down when it begins and ends. A second thread can come by meanwhile.
extern "win64" fn job<const NUMBER: usize>(_: usize) {
    const ENDS: usize = 10;

    CALLED.with_borrow_mut(|called| called.push(NUMBER));
    let (list, meets) = SHARED.with_borrow(|shared| *shared);
    if meets == NUMBER {
        walk(list);
        CALLED.with_borrow_mut(|called| called.push(NUMBER + ENDS));
    }
}

/// Goes through the game's own list `1 2 signal 3 4 wait 5 6`. A second thread comes by while the job `meets` runs.
/// Gives the jobs until both stop, and those that are left.
fn walk_with_two(game: &Game, meets: usize) -> (Vec<usize>, Vec<usize>) {
    const SIGNAL: u32 = 1;
    const WAIT: u32 = 2;

    type New = unsafe extern "win64" fn(*mut usize, *const usize, u8, u32, u32, u32, bool, *const usize, bool);
    type Add = unsafe extern "win64" fn(*const usize, extern "win64" fn(usize), usize, *const u8);
    let (mut list, name, event) = (0_usize, 0_usize, 0_usize);
    // SAFETY: the signatures of the constructor, `AddJob`, `InsertSyncPoint` and `Submit` of `BSJobs::JobList`. The
    // name is an empty one.
    unsafe {
        game.function::<New>(0x1_41b5_0290)(&mut list, &name, 0x23, 1, 16, 4, false, &event, false);
        SHARED.set((list, meets));
        let add = game.function::<Add>(0x1_41b5_03d0);
        let point = game.function::<unsafe extern "win64" fn(*const usize, u32)>(0x1_41b5_0480);
        let add_all = |jobs: [extern "win64" fn(usize); 2]| {
            for job in jobs {
                add(&list, job, 0, std::ptr::null());
            }
        };
        add_all([job::<1>, job::<2>]);
        point(&list, SIGNAL);
        add_all([job::<3>, job::<4>]);
        point(&list, WAIT);
        add_all([job::<5>, job::<6>]);
        CALLED.take();
        game.function::<unsafe extern "win64" fn(*const usize, usize, bool)>(0x1_41b5_0500)(&list, 0, true);
    }
    let called = CALLED.take();
    // The threads of the game go on when what somebody has waited for is done.
    walk(list);
    (called, CALLED.take())
}

#[test]
#[ignore = "needs the game"]
fn jobs_wait_only_for_what_is_before_the_signal() {
    let game = game();
    // While the first job runs, another thread does all before the wait.
    assert_eq!(walk_with_two(&game, 1), (vec![1, 2, 3, 4, 11], vec![5, 6]));
    // While a job after the signal runs, another thread does what comes after the wait.
    assert_eq!(walk_with_two(&game, 3), (vec![1, 2, 3, 4, 5, 6, 13], vec![]));
}

/// How many of the kinds of work that the game puts off are tried here.
const COUNT: usize = 120;

/// Functions of `TaskQueueInterface` that put work off, one for each kind of work. Left out are 16 that look at more
/// of what they get than an empty object has, or that have no function of their own.
const PUT_OFF: [usize; COUNT] = [
    0x1_40d5_8300,
    0x1_40d5_85d0,
    0x1_40d5_89f0,
    0x1_40d5_8ae0,
    0x1_40d5_8bb0,
    0x1_40d5_8c80,
    0x1_40d5_8d70,
    0x1_40d5_8e50,
    0x1_40d5_8fd0,
    0x1_40d5_9100,
    0x1_40d5_91d0,
    0x1_40d5_92a0,
    0x1_40d5_93a0,
    0x1_40d5_9480,
    0x1_40d5_9600,
    0x1_40d5_96c0,
    0x1_40d5_97d0,
    0x1_40d5_98b0,
    0x1_40d5_99c0,
    0x1_40d5_9aa0,
    0x1_40d5_9b70,
    0x1_40d5_9c60,
    0x1_40d5_9d60,
    0x1_40d5_9e30,
    0x1_40d5_9f00,
    0x1_40d5_9fc0,
    0x1_40d5_a090,
    0x1_40d5_a190,
    0x1_40d5_a260,
    0x1_40d5_a350,
    0x1_40d5_a430,
    0x1_40d5_a510,
    0x1_40d5_a600,
    0x1_40d5_a6e0,
    0x1_40d5_a8c0,
    0x1_40d5_ab40,
    0x1_40d5_ac10,
    0x1_40d5_acd0,
    0x1_40d5_adb0,
    0x1_40d5_ae70,
    0x1_40d5_af30,
    0x1_40d5_b030,
    0x1_40d5_b120,
    0x1_40d5_b220,
    0x1_40d5_b320,
    0x1_40d5_b420,
    0x1_40d5_b6e0,
    0x1_40d5_b7b0,
    0x1_40d5_b8a0,
    0x1_40d5_b990,
    0x1_40d5_bac0,
    0x1_40d5_bbb0,
    0x1_40d5_bca0,
    0x1_40d5_bd90,
    0x1_40d5_be80,
    0x1_40d5_bf40,
    0x1_40d5_c020,
    0x1_40d5_c1d0,
    0x1_40d5_c2a0,
    0x1_40d5_c6e0,
    0x1_40d5_c8c0,
    0x1_40d5_c990,
    0x1_40d5_ca80,
    0x1_40d5_cb70,
    0x1_40d5_cc60,
    0x1_40d5_cd70,
    0x1_40d5_ce60,
    0x1_40d5_cf30,
    0x1_40d5_d000,
    0x1_40d5_d0c0,
    0x1_40d5_d180,
    0x1_40d5_d250,
    0x1_40d5_d330,
    0x1_40d5_d3f0,
    0x1_40d5_d4b0,
    0x1_40d5_d570,
    0x1_40d5_d630,
    0x1_40d5_d6f0,
    0x1_40d5_d7b0,
    0x1_40d5_d8a0,
    0x1_40d5_d960,
    0x1_40d5_da50,
    0x1_40d5_db60,
    0x1_40d5_dc20,
    0x1_40d5_dcf0,
    0x1_40d5_ddc0,
    0x1_40d5_df60,
    0x1_40d5_e030,
    0x1_40d5_e100,
    0x1_40d5_e1f0,
    0x1_40d5_e2c0,
    0x1_40d5_e380,
    0x1_40d5_e480,
    0x1_40d5_e550,
    0x1_40d5_e610,
    0x1_40d5_e6d0,
    0x1_40d5_e790,
    0x1_40d5_e870,
    0x1_40d5_e930,
    0x1_40d5_ea30,
    0x1_40d5_eb10,
    0x1_40d5_ebd0,
    0x1_40d5_ecb0,
    0x1_40d5_ed80,
    0x1_40d5_ee70,
    0x1_40d5_ef70,
    0x1_40d5_f040,
    0x1_40d5_f560,
    0x1_40d5_f620,
    0x1_40d5_f700,
    0x1_40d5_f820,
    0x1_40d5_f8f0,
    0x1_40d5_f9e0,
    0x1_40d5_fac0,
    0x1_40d5_fcf0,
    0x1_40d5_fdd0,
    0x1_40d5_fe90,
    0x1_40d5_ff50,
    0x1_40d6_0040,
    0x1_40d6_0120,
];

/// Whether work is put off at all.
const PUTS_OFF: usize = 0x1_4379_05d8;
/// The thread that does such work now, or 0.
const WORKER: usize = 0x1_45ac_64e8;

/// Who wants something else done while a kind of work is done.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    /// The work itself, such as somebody who dies and drops a weapon.
    Itself,
    /// A job on another thread.
    Another,
}

/// Something else that is asked for during a work. Both are indices into [`PUT_OFF`].
#[derive(Clone, Copy, Debug)]
struct Meanwhile {
    during: usize,
    asks_for: usize,
    who: Who,
}

struct Work {
    /// `TaskQueueInterface`.
    interface: Object,
    /// What all work is about.
    object: Object,
    /// What each function of [`PUT_OFF`] asks for.
    kinds: Vec<u32>,
    meanwhile: Vec<Meanwhile>,
    /// The kinds that were done.
    done: Vec<u32>,
}

impl Work {
    fn new(interface: Object) -> Self {
        Self { interface, object: Object::new(), kinds: Vec::new(), meanwhile: Vec::new(), done: Vec::new() }
    }
}

thread_local! {
    static WORK: RefCell<Work> = RefCell::new(Work::new(Object::new()));
}

/// Calls a function of the game that puts work off, or does it at once.
fn ask_for(function: usize) {
    type Ask = unsafe extern "win64" fn(Object, Object, Object, Object, Object, Object, usize, usize, usize, usize);
    let (interface, object) = WORK.with_borrow(|work| (work.interface, work.object));
    // The last one has counted a use somewhere in it, which the next one could take for something else.
    object.clear();
    // SAFETY: these functions take the interface and up to nine numbers or objects. They only count the uses of an
    // object, and copy what is in it.
    unsafe {
        let ask: Ask = mem::transmute(PUT_OFF[function]);
        ask(interface, object, object, object, object, object, 0, 0, 0, 0);
    }
}

/// Stands for `TaskQueueInterface::TaskUnpackFunc`, which does the work.
extern "win64" fn do_work(task: &[u32; 32]) {
    let kind = task[0];
    let meanwhile = WORK.with_borrow_mut(|work| {
        work.done.push(kind);
        let function = work.kinds.iter().position(|known| *known == kind);
        work.meanwhile.iter().find(|meanwhile| Some(meanwhile.during) == function).copied()
    });
    let Some(Meanwhile { asks_for, who, .. }) = meanwhile else { return };
    let worker = WORKER as *mut u32;
    // SAFETY: the number of a thread in the image.
    let this = unsafe { worker.read() };
    if who == Who::Another {
        // SAFETY: as above. No thread has this number.
        unsafe { worker.write(u32::MAX) };
    }
    ask_for(asks_for);
    // SAFETY: as above.
    unsafe { worker.write(this) };
}

/// Gives the game its queues, and says what each function asks for.
fn prepare_queues(game: &mut Game) -> (Replaced, Object) {
    const QUEUE: usize = 0x1_42d3_bc88;

    let replaced = Replaced::new(game, [(0x1_40d6_0440, do_work as *const c_void)]);
    let queues = [(); 2].map(|()| {
        let queue = Object::new();
        queue.set(0, QUEUE);
        queue.set(0x10, Object::new());
        queue.set(0x20, queue.0 + 0x18);
        queue.set(0x28, do_work as *const c_void);
        queue
    });
    let interface = Object::new();
    interface.set(0, queues[0]);
    interface.set(8, queues[1]);
    interface.set(0x10, queues[0]);
    WORK.set(Work::new(interface));
    // SAFETY: a flag in the image.
    unsafe { *game.global(PUTS_OFF) = false };
    (0..COUNT).for_each(ask_for);
    WORK.with_borrow_mut(|work| work.kinds = mem::take(&mut work.done));
    (replaced, interface)
}

/// Asks for works, and gives the kinds in the order in which they were done. With a time in milliseconds, they are put
/// off first. Without one, each is done at once.
fn work(game: &Game, interface: Object, asked: &[usize], meanwhile: &[Meanwhile], time: Option<f32>) -> Vec<u32> {
    WORK.with_borrow_mut(|work| work.meanwhile = meanwhile.to_vec());
    // SAFETY: a flag in the image.
    unsafe { *game.global(PUTS_OFF) = time.is_some() };
    asked.iter().copied().for_each(ask_for);
    if let Some(time) = time {
        WORK.with_borrow(|work| assert!(work.done.is_empty(), "all of it is put off"));
        do_what_was_put_off(game, interface, time);
    }
    WORK.with_borrow_mut(|work| mem::take(&mut work.done))
}

fn do_what_was_put_off(game: &Game, interface: Object, time: f32) {
    const ROUNDS: u32 = 8;

    // SAFETY: the signature of `TaskQueueInterface::ProcessQueues`.
    unsafe {
        game.function::<unsafe extern "win64" fn(Object, f32, u32) -> bool>(0x1_40d5_7fa0)(interface, time, ROUNDS)
    };
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// All kinds of work share one list, and what a work asks for is done inside of it. So whoever does each work as
    /// soon as it is asked for, as we do, has the same order. The game can do that itself, which is the other side here.
    #[test]
    #[ignore = "needs the game"]
    fn work_done_at_once_has_the_same_order(
        order in Just((0..COUNT).collect::<Vec<_>>()).prop_shuffle(),
        pairs in 0..COUNT / 3,
    ) {
        let mut game = game();
        let (_replaced, interface) = prepare_queues(&mut game);
        let kinds = WORK.with_borrow(|work| work.kinds.clone());
        prop_assert_eq!(kinds.iter().collect::<HashSet<_>>().len(), COUNT, "each function has a kind of its own");

        // The first ones ask for the last ones while they are done.
        let (asked, rest) = order.split_at(COUNT - pairs);
        let meanwhile: Vec<_> = iter::zip(asked, rest)
            .map(|(&during, &asks_for)| Meanwhile { during, asks_for, who: Who::Itself })
            .collect();
        let at_once = work(&game, interface, asked, &meanwhile, None);
        prop_assert_eq!(at_once.len(), COUNT);
        prop_assert_eq!(at_once, work(&game, interface, asked, &meanwhile, Some(1.0)));
    }
}

/// However little time there is, all is done that was put off before. What another thread puts off during that waits for
/// the next round, and there is none when the time is over.
#[test]
#[ignore = "needs the game"]
fn only_what_comes_during_the_work_has_to_wait() {
    let mut game = game();
    let (_replaced, interface) = prepare_queues(&mut game);
    let kinds = WORK.with_borrow(|work| work.kinds.clone());
    let asked: Vec<_> = (0..COUNT - 1).collect();
    let meanwhile = [Meanwhile { during: 0, asks_for: COUNT - 1, who: Who::Another }];

    assert_eq!(work(&game, interface, &asked, &meanwhile, Some(1000.0)), kinds, "it is the last one of all");
    assert_eq!(work(&game, interface, &asked, &meanwhile, Some(-1.0)), kinds[..COUNT - 1]);
    do_what_was_put_off(&game, interface, 1.0);
    assert_eq!(WORK.with_borrow_mut(|work| mem::take(&mut work.done)), kinds[COUNT - 1..]);
}
