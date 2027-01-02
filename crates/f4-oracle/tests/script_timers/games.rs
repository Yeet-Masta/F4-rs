//! Plays made-up games with the original's handlers and with the port, and compares after each step.

use std::{cell::RefCell, collections::BTreeMap, env, mem};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_oracle::game::game;
use f4_script::{
    Carried, Event, Handle, Related, Request, StackId, Waiting,
    registrations::{
        Hit, HitFilter, ItemEvent, ItemHappening, Listener, MagicEffectFilter, Nodes, PlayerEvent, QuestOutcome,
        Registrations, Side, Sight, Wanted, quest_shutdown,
    },
    timers::Moment,
};
use proptest::{
    prelude::*,
    test_runner::{TestCaseError, TestError, TestRunner},
};

use super::{
    asking,
    steps::{self, Step},
    theirs::{Theirs, Told, listeners, plain},
    world::{ALIASES, FACTS, Facts, QUESTS, World, facts},
};

/// The port, with what the test has to remember.
pub struct Ours {
    pub registrations: Registrations,
    pub requests: Vec<Request>,
    pub now: Moment,
    pub listeners: Vec<Listener>,
    /// The number of the next stack that waits.
    next_stack: u32,
    /// Who waits for a stage now, as far as the test knows.
    for_stages: Vec<(FormId, u16, u32)>,
}

impl Ours {
    fn new() -> Self {
        let listeners = listeners().into_iter().map(|(handle, class)| Listener { handle, class: Name::new(class) });
        Self {
            registrations: Registrations::default(),
            requests: Vec::new(),
            // Long after the beginning, so that numbers without a sign do not hide that one is subtracted.
            now: Moment { played: 5000, with_menus: 9000, days: 3.25 },
            listeners: listeners.collect(),
            next_stack: 1,
            for_stages: Vec::new(),
        }
    }

    fn stack(&mut self) -> u32 {
        self.next_stack += 1;
        self.next_stack
    }

    /// What scripts are told since the last time.
    fn told(&mut self) -> Vec<Told> {
        let tell = |request| match request {
            Request::Event(Event { target, class, name, arguments, also }) => {
                assert!(also.is_empty());
                let listener = Listener { handle: target, class: class.unwrap() };
                let place = self.listeners.iter().position(|&other| other == listener);
                Told::Event(place.unwrap(), name.to_string(), arguments)
            }
            Request::Return { stack, value } => Told::Return(stack.0, value),
            Request::Run(run) => panic!("nobody runs {run:?}"),
        };
        self.requests.drain(..).map(tell).collect()
    }
}

fn waiting<T>(stack: u32) -> Waiting<T> {
    Waiting::new(StackId(stack))
}

/// What the original tells for events that are for all scripts on a thing.
fn told_to_all(ours: &Ours, events: Vec<ItemEvent>, base: Option<FormId>, reference: Option<FormId>) -> Vec<Told> {
    let tell = |ItemEvent { event, is_filtered }: ItemEvent| {
        let wants = |listener: &Listener| {
            let Listener { handle, class } = *listener;
            !is_filtered || ours.registrations.items.wants(class, Some(handle), base, reference, &World)
        };
        let wanted = (0..ours.listeners.len()).filter(|&place| wants(&ours.listeners[place])).collect();
        let Event { target, name, arguments, also, .. } = event;
        let name = name.to_string();
        match also[..] {
            [] => vec![Told::All { target: Some(target), name, arguments, and_related: false, wanted }],
            [Related { target: related, .. }] if related == target => {
                vec![Told::All { target: Some(target), name, arguments, and_related: true, wanted }]
            }
            [Related { target: related, .. }] => vec![
                Told::All {
                    target: Some(target),
                    name: name.clone(),
                    arguments: arguments.clone(),
                    and_related: false,
                    wanted,
                },
                Told::Related(Some(related), name, arguments),
            ],
            _ => panic!("there is one at most"),
        }
    };
    events.into_iter().flat_map(tell).collect()
}

/// Stands for all that are related to a thing.
fn related(thing: Handle) -> Vec<Related> {
    vec![Related { target: thing, names_sender: false }]
}

/// Whether the original tells several scripts in the order of a hash table, which depends on where they are in memory.
fn has_no_order(step: &Step) -> bool {
    use Step::{Animate, Effect, ForgetAnimations, Menu, Radiation, SetAnimated, SetGone, Strike, Tutorial};
    matches!(
        step,
        Animate { .. }
            | SetAnimated(..)
            | SetGone(..)
            | Effect { .. }
            | ForgetAnimations(_)
            | Strike { .. }
            | Menu { .. }
            | Radiation { .. }
            | Tutorial { .. }
    )
}

/// Does a step on both sides. Gives what the port tells besides its requests: events for all scripts on a thing.
#[expect(clippy::too_many_lines, reason = "one arm for each kind of step")]
fn act(step: &Step, ours: &mut Ours, theirs: &Theirs<'_>) -> Vec<Told> {
    use Step::*;

    let now = ours.now;
    let who = |listener: usize, ours: &Ours| ours.listeners[listener];
    let is_there = |form: FormId| facts(|facts| facts.is_there(form));
    match *step {
        Frame { length, in_menu, days, is_resting } => {
            let now = &mut ours.now;
            now.with_menus += length;
            now.played += if in_menu { 0 } else { length };
            now.days += days;
            theirs.set_time(now.played, now.with_menus, now.days, is_resting);
            theirs.update();
            let looked = FACTS.with_borrow_mut(|facts| mem::take(&mut facts.looked));
            assert!(looked < 100, "looks for {looked} in one frame");
            let Ours { registrations, requests, now, .. } = ours;
            registrations.timers.update(*now, is_resting, requests);
            registrations.sights.update(&mut World, requests);
            registrations.distances.update(&World, requests);
        }
        Wait(clock, length) => {
            let stack = ours.stack();
            theirs.wait(clock, length, stack);
            asking::wait(clock, length, stack, ours);
        }
        StartTimer { in_world, listener, number, length } => {
            theirs.start_timer(in_world, listener, number, length);
            let listener = who(listener, ours);
            let timers = &mut ours.registrations.timers;
            if in_world {
                timers.start_in_world(listener, number, length, now);
            } else {
                timers.start(listener, number, length, now);
            }
        }
        CancelTimer { in_world, listener, number } => {
            theirs.cancel_timer(in_world, listener, number);
            let listener = who(listener, ours);
            let timers = &mut ours.registrations.timers;
            if in_world { timers.cancel_in_world(listener, number) } else { timers.cancel(listener, number) }
        }
        Ask(ref question) => asking::ask(question, ours, theirs),
        Forget(listener) => {
            theirs.forget(listener);
            ours.registrations.forget(who(listener, ours));
        }
        ForgetThing(thing) => {
            theirs.forget_thing(thing);
            ours.registrations.forget_thing(thing, []);
        }
        Rename(from, to) => {
            theirs.rename(from, to);
            ours.registrations.rename(from, to);
        }

        RegisterDistance { listener, things, is_less, distance } => {
            theirs.register_distance(listener, things, is_less, distance);
            let side = if is_less { Side::Nearer } else { Side::Farther };
            ours.registrations.distances.register(who(listener, ours), things, side, distance);
        }
        UnregisterDistance { listener, things } => {
            theirs.unregister_distance(listener, things);
            ours.registrations.distances.unregister(who(listener, ours), things);
        }
        RegisterSight { listener, things: [viewer, target], is_gain, nodes } => {
            theirs.register_sight(listener, [viewer, target], is_gain, nodes);
            let sight = if is_gain { Sight::Gained } else { Sight::Lost };
            let nodes = nodes.map(|nodes| {
                let [viewer, target] = nodes.map(Name::new);
                Nodes { viewer, target }
            });
            ours.registrations.sights.register(who(listener, ours), viewer, target, sight, nodes);
        }
        UnregisterSight { listener, things: [viewer, target] } => {
            theirs.unregister_sight(listener, [viewer, target]);
            ours.registrations.sights.unregister(who(listener, ours), viewer, target);
        }

        RegisterPlayer { what, listener, is_wanted } => {
            theirs.register_player(what, listener, is_wanted);
            let listener = who(listener, ours);
            let player = &mut ours.registrations.player;
            let crowd = match what {
                0 => &mut player.sleep,
                1 => &mut player.wait,
                _ => &mut player.teleport,
            };
            if is_wanted { crowd.register(listener) } else { crowd.unregister(listener) }
        }
        Sleep { begin, end, bed } => {
            theirs.tell_sleep(begin, end, bed);
            let what = PlayerEvent::SleepBegan { begin, end, bed: bed.map(Handle::Form) };
            ours.registrations.player.tell(what, &mut ours.requests);
        }
        WakeUp { was_interrupted, bed } => {
            theirs.tell_sleep_end(was_interrupted, bed);
            let what = PlayerEvent::SleepEnded { was_interrupted, bed: bed.map(Handle::Form) };
            ours.registrations.player.tell(what, &mut ours.requests);
        }
        WaitBegins { begin, end } => {
            theirs.tell_wait(begin, end);
            ours.registrations.player.tell(PlayerEvent::WaitBegan { begin, end }, &mut ours.requests);
        }
        WaitEnds(was_interrupted) => {
            theirs.tell_wait_end(was_interrupted);
            ours.registrations.player.tell(PlayerEvent::WaitEnded { was_interrupted }, &mut ours.requests);
        }
        Teleport => {
            theirs.tell_teleport();
            ours.registrations.player.tell(PlayerEvent::Teleported, &mut ours.requests);
        }

        RegisterHit { is_wanted, listener, target, filter } => {
            let steps::HitFilter { aggressor, source, projectile, numbers, is_match } = filter;
            // What the function for scripts makes of them.
            let theirs_of = |number: i32| match number {
                ..0 => 0,
                0 => 2,
                1.. => 1,
            };
            let (handler, numbers_of) = (listener, numbers.map(theirs_of));
            theirs.register_hit(is_wanted, handler, target, aggressor, source, projectile, numbers_of, is_match);
            let [power, sneak, bash, block] = numbers.map(Wanted::from_number);
            let filter =
                HitFilter { aggressor, source, projectile, power, sneak, bash, block, is_match_wanted: is_match };
            let listener = who(listener, ours);
            let hits = &mut ours.registrations.hits;
            if is_wanted {
                hits.register(listener, target, filter);
            } else {
                hits.unregister(listener, target, &filter);
            }
        }
        UnregisterHits(listener, target) => {
            theirs.unregister_hits(listener, target);
            ours.registrations.hits.unregister_all(who(listener, ours), target);
        }
        Strike { target, aggressor, source, projectile, flags } => {
            // The original would crash for one who is gone, and a filter for an alias of many.
            let aggressor = aggressor.filter(|&form| is_there(form));
            theirs.tell_hit(target, aggressor, source, projectile, flags, "MaterialMetal");
            let has = |bits: u32| flags.is_some_and(|flags| flags & bits != 0);
            let hit = Hit {
                target: Handle::Form(target),
                aggressor,
                source,
                projectile,
                is_power: has(1 << 17),
                is_sneak: has(1 << 11),
                is_bash: has(0x18000),
                is_blocked: has(3),
                material: "MaterialMetal",
            };
            let aliases = facts(|facts| facts.aliases_of(target));
            ours.registrations.hits.tell(&hit, &aliases, &World, &mut ours.requests);
        }
        RegisterEffect { is_wanted, listener, target, caster, effect, is_match } => {
            theirs.register_effect(is_wanted, listener, target, caster, effect, is_match);
            let (listener, effects) = (who(listener, ours), &mut ours.registrations.magic_effects);
            let filter = MagicEffectFilter { caster, effect, is_match_wanted: is_match };
            if is_wanted {
                effects.register(listener, target, filter);
            } else {
                effects.unregister(listener, target, &filter);
            }
        }
        Effect { target, caster, effect } => {
            let caster = caster.filter(|&form| is_there(form));
            theirs.tell_effect(target, caster, effect);
            let aliases = facts(|facts| facts.aliases_of(target));
            let effects = &mut ours.registrations.magic_effects;
            effects.tell(Handle::Form(target), caster, effect, &aliases, &World, &mut ours.requests);
        }
        RegisterRadiation { is_wanted, listener, target } => {
            theirs.register_radiation(is_wanted, listener, target);
            let (listener, radiation) = (who(listener, ours), &mut ours.registrations.radiation);
            if is_wanted { radiation.register(listener, target) } else { radiation.unregister(listener, target) }
        }
        Radiation { target, is_ingested } => {
            theirs.tell_radiation(target, is_ingested);
            let aliases = facts(|facts| facts.aliases_of(target));
            ours.registrations.radiation.tell(Handle::Form(target), is_ingested, &aliases, &mut ours.requests);
        }

        RegisterMenu { is_wanted, listener, menu } => {
            theirs.register_menu(is_wanted, listener, menu);
            let (listener, menus) = (who(listener, ours), &mut ours.registrations.menus);
            if is_wanted {
                menus.register(listener, Name::new(menu));
            } else {
                menus.unregister(listener, Name::new(menu));
            }
        }
        Menu { menu, is_opening } => {
            theirs.tell_menu(menu, is_opening);
            ours.registrations.menus.tell(Name::new(menu), is_opening, &mut ours.requests);
        }
        RegisterLooks { is_wanted, listener } => {
            theirs.register_looks(is_wanted, listener);
            let (listener, menus) = (who(listener, ours), &mut ours.registrations.menus);
            if is_wanted { menus.register_for_looks(listener) } else { menus.unregister_for_looks(listener) }
        }
        Looks(flavor) => {
            theirs.tell_looks(flavor);
            ours.registrations.menus.tell_looks(flavor as i32, &mut ours.requests);
        }
        RegisterTutorial { is_wanted, listener, what } => {
            theirs.register_tutorial(is_wanted, listener, what);
            let (listener, tutorials) = (who(listener, ours), &mut ours.registrations.tutorials);
            if is_wanted {
                tutorials.register(listener, Name::new(what));
            } else {
                tutorials.unregister(listener, Name::new(what));
            }
        }
        Tutorial { what, message } => {
            theirs.tell_tutorial(what, message);
            ours.registrations.tutorials.tell(Name::new(what), message.map(Handle::Form), &mut ours.requests);
        }

        FilterItems { is_wanted, listener, filter } => {
            theirs.filter_items(is_wanted, listener, filter);
            let (listener, items) = (who(listener, ours), &mut ours.registrations.items);
            if is_wanted { items.add(listener, filter) } else { items.remove(listener, filter) }
        }
        ClearItemFilters(listener) => {
            theirs.clear_item_filters(listener);
            ours.registrations.items.remove_all(who(listener, ours));
        }
        MoveItems { base, count, reference, number, from, to } => {
            // Who sends the event knows the things that it names.
            let [reference, from, to] = [reference, from, to].map(|form| form.filter(|&form| is_there(form)));
            let bits = |form: Option<FormId>| form.map_or(0, |form| form.0);
            theirs.move_items(base, count, bits(reference), number, bits(from), bits(to));
            let number = Some(number).filter(|&number| number != 0);
            let what = ItemHappening::Moved { base: Some(base), count, reference, number, from, to };
            return told_to_all(ours, what.events(related), Some(base), reference);
        }
        Equip { actor, base, reference, number, is_equipped } => {
            let reference = reference.filter(|&form| is_there(form));
            theirs.equip(actor, base, reference.map_or(0, |form| form.0), number, is_equipped);
            let number = Some(number).filter(|&number| number != 0);
            let what = ItemHappening::Equipped { actor, base: Some(base), reference, number, is_equipped };
            return told_to_all(ours, what.events(related), Some(base), reference);
        }
        Play { reference, player, number } => {
            const OWNER: FormId = FormId(0x14);
            theirs.play(reference, player, OWNER.0, number);
            let item = (number != 0).then_some(Carried { owner: OWNER, item: number });
            let what = ItemHappening::HolotapePlayed { reference, item, player };
            return told_to_all(ours, what.events(related), None, None);
        }
        Speak { player, reference, number, value } => {
            const OWNER: FormId = FormId(0x14);
            theirs.speak(player, reference, OWNER.0, number, "Won", value);
            let item = (number != 0).then_some(Carried { owner: OWNER, item: number });
            let what = ItemHappening::HolotapeSpoke { player, reference, item, text: "Won", number: value };
            return told_to_all(ours, what.events(related), None, None);
        }

        RegisterAnimation { is_wanted, listener, sender, what, is_hidden } => {
            let _shown = is_hidden.then(|| Hidden::new(sender, ours));
            let has_begun = theirs.register_animation(is_wanted, listener, sender, what);
            let (listener, animations) = (who(listener, ours), &mut ours.registrations.animations);
            if is_wanted {
                let has_animations = has_animations(sender);
                assert_eq!(animations.register(listener, sender, Name::new(what), has_animations), has_begun);
            } else {
                animations.unregister(listener, sender, Name::new(what));
            }
        }
        WaitForAnimations(ref events, is_hidden) => {
            let _shown = is_hidden.then(|| Hidden::new(events[0].0, ours));
            let stack = ours.stack();
            let has_begun = theirs.wait_for_animations(stack, events);
            let events: Vec<_> = events.iter().map(|&(sender, what)| (sender, Name::new(what))).collect();
            let wait = ours.registrations.animations.wait(waiting(stack), &events, has_animations);
            assert_eq!(wait.is_some(), has_begun, "waiting for {events:?}");
        }
        // What is gone says nothing.
        Animate { sender, .. } if !is_there(sender) => {}
        Animate { sender, what } => {
            theirs.animate(sender, what);
            ours.registrations.animations.tell(sender, Name::new(what), &mut ours.requests);
        }
        ForgetAnimations(sender) => forget_animations(sender, ours, theirs),

        WaitForWalk(walk) => {
            let stack = ours.stack();
            theirs.wait_for_walk(walk, stack);
            ours.registrations.waits.wait_for_walk(waiting(stack), walk);
        }
        EndWalk(walk, has_arrived) => {
            theirs.end_walk(walk, has_arrived);
            ours.registrations.waits.end_walk(walk, has_arrived, &mut ours.requests);
        }
        WaitForSound(sound) => {
            let stack = ours.stack();
            theirs.wait_for_sound(sound, stack);
            ours.registrations.waits.wait_for_sound(waiting(stack), sound);
        }
        EndSound(sound, was_played) => {
            theirs.end_sound(sound, was_played);
            ours.registrations.waits.end_sound(sound, was_played, &mut ours.requests);
        }
        WaitForStory(event) => {
            let stack = ours.stack();
            theirs.wait_for_story(event, stack);
            ours.registrations.waits.wait_for_story(waiting(stack), event);
        }
        EndStory(event, has_begun) => {
            theirs.end_story(event, has_begun);
            ours.registrations.waits.end_story(event, has_begun, &mut ours.requests);
        }
        WaitForQuest(quest, stage) => {
            let stack = ours.stack();
            theirs.wait_for_quest(quest, stage, stack);
            ours.registrations.waits.wait_for_quest(waiting(stack), quest, stage);
        }
        EndQuestWait { quest, outcome, is_stage_set } => {
            let (has_started, has_failed) = [(true, false), (false, false), (false, true)][outcome];
            theirs.end_quest_wait(quest, has_started, has_failed, is_stage_set);
            let outcome = [QuestOutcome::Started, QuestOutcome::Stopped, QuestOutcome::Failed][outcome];
            ours.registrations.waits.end_quest_wait(
                quest,
                outcome,
                parts_of,
                |waits, stage, requests| {
                    if is_stage_set && let Some(&part) = parts_of(stage).first() {
                        waits.end_stage_part(quest, stage, part, requests);
                    }
                    is_stage_set
                },
                &mut ours.requests,
            );
            if !has_started {
                let aliases = if quest == QUESTS[0] { &ALIASES[..2] } else { &ALIASES[2..] };
                let things = [&[Handle::Form(quest)], aliases].concat();
                let events = quest_shutdown(things[0], aliases, related).into_iter();
                let events = events.map(|event| ItemEvent { event, is_filtered: false }).collect();
                let forgotten = things.into_iter().map(|thing| Told::Forgotten(Some(thing)));
                return told_to_all(ours, events, None, None).into_iter().chain(forgotten).collect();
            }
        }
        WaitForStage(quest, stage) => {
            let stack = ours.stack();
            theirs.wait_for_stage(quest, stage, stack);
            ours.registrations.waits.wait_for_stage(waiting(stack), quest, stage, &parts_of(stage));
            ours.for_stages.push((quest, stage, stack));
        }
        StopWaitingForStage => {
            if let Some((quest, stage, stack)) = ours.for_stages.pop() {
                theirs.stop_waiting_for_stage(quest, stage, stack);
                ours.registrations.waits.stop_waiting_for_stage(waiting(stack), quest, stage);
            }
        }
        EndStagePart(quest, stage, part) => {
            theirs.end_stage_part(quest, stage, part);
            ours.registrations.waits.end_stage_part(quest, stage, part, &mut ours.requests);
        }

        SetDistance(..)
        | SetLook { .. }
        | SetGone(..)
        | SetKeyword(..)
        | SetMember(..)
        | SetBases(..)
        | Fill(..)
        | SetAnimated(..)
        | SetComponent(_) => {
            if let SetBases(reference, [base, _]) = *step {
                theirs.set_base(reference, base);
            }
            let changed = match *step {
                SetGone(form, _) | SetAnimated(form, _) => Some(form),
                _ => None,
            };
            let animated = changed.filter(|&form| has_animations(form));
            FACTS.with_borrow_mut(|facts| change(step, facts));
            if let Some(form) = animated.filter(|&form| !has_animations(form)) {
                forget_animations(form, ours, theirs);
            }
        }
    }
    Vec::new()
}

/// Lets a reference lose its animations, or get others.
fn forget_animations(sender: FormId, ours: &mut Ours, theirs: &Theirs<'_>) {
    theirs.animate(sender, "GraphDeleting");
    theirs.renew_animations(sender);
    let is_there = facts(|facts| facts.is_there(sender));
    ours.registrations.animations.forget_animations(sender, is_there, &mut ours.requests);
}

/// Hides the animations of a reference if somebody listens to them, and shows them again at the end.
///
/// The original can know a reference that nobody listens to: a wait for two references that fails as the second one has
/// no animations leaves the first one behind, until it next cleans up. The port does not.
struct Hidden(Option<FormId>);

impl Hidden {
    fn new(sender: FormId, ours: &Ours) -> Self {
        let mut animations = ours.registrations.animations.clone();
        if !animations.register(ours.listeners[0], sender, Name::new(""), false) {
            return Self(None);
        }
        Self(FACTS.with_borrow_mut(|facts| facts.animated.remove(&sender)).then_some(sender))
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        FACTS.with_borrow_mut(|facts| facts.animated.extend(self.0));
    }
}

pub fn has_animations(sender: FormId) -> bool {
    facts(|facts| facts.is_there(sender) && facts.animated.contains(&sender))
}

fn parts_of(stage: u16) -> Vec<u8> {
    steps::stages().into_iter().find(|(other, _)| *other == stage).map(|(_, parts)| parts).unwrap_or_default()
}

/// Changes what is true in the world.
fn change(step: &Step, facts: &mut Facts) {
    use Step::{Fill, SetAnimated, SetBases, SetComponent, SetDistance, SetGone, SetKeyword, SetLook, SetMember};

    fn set<T: std::hash::Hash + Eq>(all: &mut std::collections::HashSet<T>, one: T, is_in: bool) {
        if is_in {
            all.insert(one);
        } else {
            all.remove(&one);
        }
    }
    match *step {
        SetDistance(one, other, distance) => _ = facts.distances.insert((one, other), distance),
        SetLook { viewer, target, is_seen, took_ray } => {
            facts.looks.insert((viewer, target), f4_script::registrations::Look { is_seen, took_ray });
        }
        SetGone(form, is_gone) => set(&mut facts.gone, form, is_gone),
        SetKeyword(form, keyword, has_it) => set(&mut facts.keywords, (form, keyword), has_it),
        SetMember(person, is_in) => set(&mut facts.members, person, is_in),
        SetBases(reference, bases) => _ = facts.bases.insert(reference, bases),
        Fill(alias, ref all) => _ = facts.filled.insert(alias, all.clone()),
        SetAnimated(reference, is_so) => set(&mut facts.animated, reference, is_so),
        SetComponent(has_it) => facts.has_component = has_it,
        _ => panic!("{step:?} does not change the world"),
    }
}

/// How often scripts were told each event, and how often one went on.
type Counts = BTreeMap<String, usize>;

/// Plays one game on both sides, and counts what scripts are told.
fn play(steps: &[Step], theirs: &mut Theirs<'_>, counts: &mut Counts) -> Result<(), TestCaseError> {
    theirs.begin();
    theirs.set_stages(steps::stages());
    FACTS.set(Facts::default());
    let mut ours = Ours::new();
    theirs.set_time(ours.now.played, ours.now.with_menus, ours.now.days, false);
    for (number, step) in steps.iter().enumerate() {
        let besides = act(step, &mut ours, theirs);
        let mut told = plain([besides, ours.told()].concat());
        let mut expected = plain(theirs.told());
        if has_no_order(step) {
            for told in [&mut told, &mut expected] {
                told.sort_by_key(|told| format!("{told:?}"));
            }
        }
        prop_assert_eq!(&told, &expected, "left is the port, in step {}: {:?}", number, step);
        for told in told {
            let name = match told {
                Told::Event(_, name, _) | Told::Related(_, name, _) | Told::All { name, .. } => name,
                Told::Forgotten(_) => continue,
                Told::Return(_, value) => format!("goes on with {value:?}"),
            };
            *counts.entry(name).or_default() += 1;
        }
    }
    Ok(())
}

/// All that scripts can be told in these games, as [`Counts`] has it.
const KINDS: [&str; 32] = [
    "goes on with Bool(false)",
    "goes on with Bool(true)",
    "goes on with None",
    "onaliasshutdown",
    "onanimationevent",
    "onanimationeventunregistered",
    "oncontainerchanged",
    "ondistancegreaterthan",
    "ondistancelessthan",
    "onequipped",
    "ongainlos",
    "onhit",
    "onholotapechatter",
    "onholotapeplay",
    "onitemadded",
    "onitemequipped",
    "onitemremoved",
    "onitemunequipped",
    "onlooksmenuevent",
    "onlostlos",
    "onmagiceffectapply",
    "onmenuopencloseevent",
    "onplayersleepstart",
    "onplayersleepstop",
    "onplayerteleport",
    "onplayerwaitstart",
    "onplayerwaitstop",
    "onquestshutdown",
    "onradiationdamage",
    "ontimer",
    "ontimergametime",
    "ontutorialevent",
];

#[test]
#[ignore = "needs the game's executable and scripts"]
fn scripts_are_told_the_same() {
    const STEPS: usize = 1800;

    let games = env::var("F4_GAMES").map_or(300, |games| games.parse().unwrap());
    let mut game = game();
    let theirs = RefCell::new(Theirs::new(&mut game));
    let counts = RefCell::new(Counts::new());
    let config = ProptestConfig {
        cases: games,
        failure_persistence: None,
        max_shrink_iters: 20_000,
        ..ProptestConfig::default()
    };
    let played = TestRunner::new(config)
        .run(&steps::game(STEPS), |steps| play(&steps, &mut theirs.borrow_mut(), &mut counts.borrow_mut()));
    match played {
        Ok(()) => {}
        Err(TestError::Fail(reason, steps)) => {
            let steps: Vec<_> = steps.iter().map(|step| format!("  {step:?}")).collect();
            panic!("{reason}\n{}", steps.join("\n"));
        }
        Err(problem) => panic!("{problem}"),
    }
    let counts = counts.into_inner();
    println!("{games} games of up to {STEPS} steps: {counts:#?}");
    // So that one notices if something does not happen any more.
    for kind in KINDS {
        assert!(counts.get(kind).is_some_and(|&count| count >= 20), "{kind} is rare: {counts:#?}");
    }
}
