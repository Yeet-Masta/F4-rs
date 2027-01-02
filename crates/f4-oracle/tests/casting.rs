//! Casting magic, and what it then does to people, against the game.

mod casting {
    pub mod casters;
    mod made;
    pub mod original;
    pub mod stage;
}
#[path = "actor_values/buffer.rs"]
mod buffer;
#[path = "magic/made_up.rs"]
mod made_up;
#[path = "magic/world.rs"]
#[expect(dead_code, reason = "this test needs no texts")]
mod world;

use std::{collections::HashMap, iter, mem, ops::Range, sync::MutexGuard};

use casting::{
    casters::{self, State, Step},
    original::{self, Ask, Seen},
    stage::{self, Did, Stage},
};
use f4_ai::values;
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_forms::{
    FormId, Forms, Link,
    combat::DamageType,
    magic::{Archetype, SpellKind},
};
use f4_gameplay::{
    conditions::people::magic::Hand,
    magic::{
        Costs, Effect, MagicItem, Traits,
        active::{
            ActiveEffects, Cast, Chosen, Condition, FirstOf, Hit, Rules, SavedEffect, Tuning, ValueKind, ValueWork,
            Work,
        },
        cast::{Channel, Choice, Landing, QuickRelease, Release, Start, Who},
    },
};
use f4_oracle::{game::Game, numbers::same};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ReferenceKey, References};
use glam::Vec3;
use world::World;

/// The layout of the saves of today.
const LATEST: u8 = 68;

/// All magic of some plugins.
fn magic(world: &World) -> Vec<(FormId, MagicItem<'_>)> {
    let forms = &world.forms;
    let spells = forms.spells.iter().map(|form| (form.id, MagicItem::new(&form.data, forms)));
    let enchantments = forms.enchantments.iter().map(|form| (form.id, MagicItem::new(&form.data, forms)));
    let ingestibles = forms.ingestibles.iter().map(|form| (form.id, MagicItem::new(&form.data, forms)));
    spells.chain(enchantments).chain(ingestibles).collect()
}

/// Where the game has some magic.
fn address(world: &World, id: FormId) -> usize {
    let forms = &world.forms;
    let spell = forms.spells.get(id).map(|form| world.theirs(form));
    let enchantment = || forms.enchantments.get(id).map(|form| world.theirs(form));
    let ingestible = || forms.ingestibles.get(id).map(|form| world.theirs(form));
    spell.or_else(enchantment).or_else(ingestible).expect("magic")
}

/// A random number below `count`.
fn below(random: &mut Random, count: usize) -> usize {
    random.number() as usize % count
}

fn one_in(random: &mut Random, count: usize) -> bool {
    below(random, count) == 0
}

fn pick<T: Copy>(random: &mut Random, list: &[T]) -> T {
    list[below(random, list.len())]
}

/// The game and ours, with the same people who have the same effects.
struct Scene<'a> {
    plugins: &'static World,
    game: &'a Game,
    rules: &'static Rules<'static>,
    magic: &'a [(FormId, MagicItem<'a>)],
    people: &'a [usize],
    stage: Stage,
    effects: Vec<ActiveEffects>,
    /// The numbers of forms that saves name.
    numbers: FormNumbers,
    /// What was done so far, to find out what went wrong.
    story: Vec<String>,
    /// Whether the scene ends as soon as the strength of something is no number. Random settings can lead to that, and
    /// then the two sort effects in different ways.
    needs_numbers: bool,
    is_over: bool,
}

impl Scene<'_> {
    fn archetype_of(&self, magic: FormId, place: usize) -> Archetype {
        self.rules.item(magic).unwrap().effects[place].base.data.archetype.unwrap()
    }

    /// Our effects of one of the people, as [`original::effects`] gives those of the game.
    fn ours(&self, who: usize) -> Vec<Seen> {
        let effects = &self.effects[who];
        let keys: Vec<_> = effects.iter().map(|(key, _)| key).collect();
        let see = |(_, active): (_, &f4_gameplay::magic::active::ActiveEffect)| {
            let work = if let Work::Values(work) = &active.work { Some(work) } else { None };
            let next = match work.map(|work| work.kind) {
                Some(ValueKind::Strongest { next }) => next,
                _ => None,
            };
            Seen {
                magic: active.magic,
                place: active.place,
                caster: active.caster.map(|caster| self.stage.index(caster.into())),
                target: self.stage.index(active.target),
                object: active.object.unwrap_or_default(),
                displaced_by: active.displaced_by.unwrap_or_default(),
                numbers: [active.elapsed, active.duration, active.magnitude],
                marks: active.marks.bits(),
                condition: match active.condition {
                    Condition::None => -1,
                    Condition::Fails => 0,
                    Condition::Holds => 1,
                },
                number: active.number,
                hand: active.hand.map_or(4, |hand| hand as u32),
                value: work.map(|work| (work.value.map(|value| value.id).unwrap_or_default(), work.last_change)),
                next: next.and_then(|next| keys.iter().position(|&key| key == next)),
            }
        };
        effects.iter().map(see).collect()
    }

    /// Requires that everything is the same after something was done.
    fn compare(&mut self, what: String) {
        self.story.push(what);
        let ours = std::mem::take(&mut self.stage.did);
        let theirs = original::take_log(|_| {});
        let told = || {
            let last: Vec<_> = self.story.iter().rev().take(12).map(String::as_str).collect();
            last.join("\n")
        };
        if let Some(at) = (0..ours.len().max(theirs.len())).find(|&at| match (ours.get(at), theirs.get(at)) {
            (Some(ours), Some(theirs)) => !same_did(ours, theirs),
            _ => true,
        }) {
            let around = |list: &[Did]| {
                let list = list.iter().skip(at.saturating_sub(4)).take(10);
                list.map(|did| format!("{did:?}")).collect::<Vec<_>>().join("\n")
            };
            for who in 0..self.people.len() {
                let theirs = original::effects(self.people, who, |magic, place| self.archetype_of(magic, place));
                for (at, seen) in self.ours(who).iter().enumerate() {
                    println!("{who} {at} ours   {seen:?}");
                }
                for (at, seen) in theirs.iter().enumerate() {
                    println!("{who} {at} theirs {seen:?}");
                }
            }
            panic!("number {at}: ours\n{}\ntheirs\n{}\nafter {}", around(&ours), around(&theirs), told());
        }
        let has_odd_number = |effects: &ActiveEffects| {
            effects.iter().any(|(_, active)| active.magnitude.is_nan() || active.duration.is_nan())
        };
        self.is_over |= self.needs_numbers && self.effects.iter().any(has_odd_number);
        if self.is_over {
            return;
        }
        for who in 0..self.people.len() {
            let ours = self.ours(who);
            let theirs = original::effects(self.people, who, |magic, place| self.archetype_of(magic, place));
            for (at, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
                assert!(same_seen(ours, theirs), "{who}, {at}:\nours {ours:?}\ntheirs {theirs:?}\nafter {}", told());
            }
            assert_eq!(ours.len(), theirs.len(), "ours {ours:?}\ntheirs {theirs:?}\nafter {}", told());
        }
    }

    /// Changes something about the people, in both.
    fn change(&mut self, change: impl Fn(&mut Stage)) {
        change(&mut self.stage);
        original::take_log(change);
    }

    /// Whether effects of which only the strongest counts stand in a circle. The game would go round for good then, so the
    /// scene ends before it takes its turn.
    fn is_over_for_game(&mut self) -> bool {
        let next = |effects: &ActiveEffects, key| match &effects.get(key)?.work {
            Work::Values(ValueWork { kind: ValueKind::Strongest { next }, .. }) => *next,
            _ => None,
        };
        self.is_over |= self.effects.iter().any(|effects| {
            let row = |(key, _)| iter::successors(Some(key), |&key| next(effects, key)).nth(effects.len());
            effects.iter().filter_map(row).next().is_some()
        });
        self.is_over
    }

    fn hit(&mut self, who: usize, hit: &Hit, caster: Option<usize>) {
        let whose = self.stage.keys[who].into();
        let attempt = self.rules.on(&mut self.effects[who], whose, &mut self.stage).hit(hit);
        if self.is_over_for_game() {
            return;
        }
        let theirs = original::hit(self.plugins, self.people, who, hit, caster);
        let item = self.rules.item(hit.magic).unwrap();
        let archetype = item.effects[hit.place].base.data.archetype;
        self.compare(format!("{who} hit by {hit:?}, {archetype:?}"));
        assert_eq!((attempt.succeeded(), attempt.is_immune), theirs, "{attempt:?} {:?}", self.story.last());
    }

    /// Lets both do the same, which must give the same answer.
    fn ask(&mut self, who: usize, caster: Option<usize>, ask: Ask) {
        let ours = self.answer(who, ask);
        if self.is_over_for_game() {
            return;
        }
        let theirs = original::ask(self.plugins, self.people, who, caster, ask);
        self.compare(format!("{ask:?} of {who}"));
        assert_eq!(ours, theirs, "{:?}", self.story.last());
    }

    fn answer(&mut self, who: usize, ask: Ask) -> u32 {
        let rules = self.rules;
        let key = |who: Option<usize>| who.map(|who| self.stage.keys[who]);
        let effects = &self.effects[who];
        let like = |like: usize| {
            let (_, active) = effects.iter().nth(like).unwrap();
            FirstOf { object: active.object, place: active.place }
        };
        // What is only asked.
        match ask {
            Ask::HasMagic(magic) => return effects.has_magic(magic, rules).into(),
            Ask::HasKind(kind) => return effects.has_kind(kind, rules).into(),
            Ask::HasEffect(effect) => return effects.has_effect(Link::new(effect), rules).into(),
            Ask::WithKeyword(keyword) => {
                return effects.magic_with_keyword(Link::new(keyword), rules).unwrap_or_default().0;
            }
            Ask::Uses(drug) => return effects.uses_of(drug, rules).to_bits(),
            Ask::OfArchetype { archetype, also_inactive } => {
                let found = effects.of_archetype(archetype, also_inactive, rules);
                let place = found.and_then(|found| effects.iter().position(|(key, _)| key == found));
                return place.map_or(0, |place| place as u32 + 1);
            }
            _ => {}
        }
        let caster = match ask {
            Ask::EndFirst { caster, .. }
            | Ask::EndPlace { caster, .. }
            | Ask::EndEffect { caster, .. }
            | Ask::EndArchetype { caster, .. } => key(caster),
            _ => None,
        };
        let like = if let Ask::EndFirst { like: at, .. } = ask { Some(like(at)) } else { None };
        let whose = self.stage.keys[who].into();
        let mut affected = rules.on(&mut self.effects[who], whose, &mut self.stage);
        match ask {
            Ask::EndObject { object, now } => affected.dispel_object(object, now),
            Ask::EndChosen(chosen) => {
                affected.dispel(&chosen, None);
            }
            Ask::EndFirst { magic, .. } => {
                return affected.dispel(&Chosen { caster, ..Chosen::magic(magic) }, like).into();
            }
            Ask::EndPlace { magic, place, only_first, .. } => affected.dispel_place(magic, place, caster, only_first),
            Ask::EndKind(kind) => affected.dispel_kind(kind),
            Ask::EndEffect { effect, .. } => affected.dispel_effect(Link::new(effect), caster),
            Ask::EndArchetype { archetype, .. } => affected.dispel_archetype(archetype, caster),
            Ask::EndAll { is_gone } => affected.end_all(is_gone),
            Ask::EndSpells { now } => affected.dispel_spells(now),
            Ask::IsLosingHealth => return affected.is_losing_health().into(),
            Ask::IsGettingRadiation => return affected.is_getting_radiation().into(),
            Ask::IsAddicted(drug) => return affected.is_addicted_to(drug).into(),
            Ask::Conditions => affected.ask_all_conditions(),
            Ask::Displace { magic, by } => affected.displace(magic, by),
            Ask::Resist { value } => affected.resist_anew(Link::new(value)),
            Ask::StartNow(magic) => affected.start_now(magic),
            Ask::Risk(drug) => return affected.risk_addiction(drug).into(),
            _ => unreachable!("answered above"),
        }
        0
    }

    /// Saves the effects of somebody, which must give the same bytes, and loads them again.
    ///
    /// The stand-ins for some effects save less than the game's own do.
    fn save_and_load(&mut self, who: usize) {
        let saves_less = |archetype| matches!(archetype, Archetype::EnhanceWeapon | Archetype::AccumulatingMagnitude);
        if self.effects[who].iter().any(|(_, active)| saves_less(self.archetype_of(active.magic, active.place))) {
            return;
        }
        let whose = self.stage.keys[who].into();
        let id = |who| self.stage.people[self.stage.index(who)].id;
        let mut writer = Writer::new(&mut self.numbers);
        SavedEffect::write_all(&self.effects[who].saved(self.rules, id), &mut writer);
        let ours = writer.finish();
        let theirs = original::save(self.game, who);
        assert_eq!(ours, theirs, "{:?}", self.story.last());
        let saved = SavedEffect::read_all(&mut Reader::new(&theirs, &self.numbers, LATEST)).unwrap();
        let find = |id| Some(self.stage.keys[self.stage.people.iter().position(|person| person.id == id)?]);
        let whom = |id| find(id).map(ReferenceKey::from);
        self.effects[who] = ActiveEffects::from_saved(&saved, self.rules, whose, whom, find);
        self.rules.on(&mut self.effects[who], whose, &mut self.stage).finish_loading();
        if self.is_over_for_game() {
            return;
        }
        original::load(self.game, who, &theirs);
        self.compare(format!("{who} saved and loaded"));
    }

    fn update(&mut self, who: usize, seconds: f32) {
        let whose = self.stage.keys[who].into();
        self.rules.on(&mut self.effects[who], whose, &mut self.stage).update(seconds);
        if self.is_over_for_game() {
            return;
        }
        original::update(self.people, who, seconds);
        self.compare(format!("{seconds} s for {who}"));
    }
}

impl Scene<'_> {
    /// Lets a caster do a step in both, which must give the same answer.
    fn step(&mut self, channels: &mut [[Channel; 5]], (who, source): (usize, usize), step: Step) {
        let hands = |channels: &[Channel; 5]| {
            (0..4).filter(|&hand: &usize| channels[hand].magic().is_some()).fold(0, |hands, hand| hands | 1 << hand)
        };
        self.stage.hands_at_work = channels.iter().map(hands).collect();
        self.stage.effects = mem::take(&mut self.effects);
        self.stage.rules = Some(self.rules);
        let ours = self.do_step(&mut channels[who], source, step);
        self.effects = mem::take(&mut self.stage.effects);
        if self.is_over_for_game() {
            return;
        }
        let theirs = casters::step(self.game, self.plugins, self.people, (who, source), step);
        self.compare(format!("{step:?} by {who} with {source}"));
        assert_eq!(ours, theirs, "{:#?}", self.story.iter().rev().take(5).collect::<Vec<_>>());
        for (who, channels) in channels.iter().enumerate() {
            for (source, channel) in channels.iter().enumerate() {
                let (ours, theirs) = (self.state(channel), casters::state(self.people, (who, source)));
                let same_numbers = ours.numbers.iter().zip(theirs.numbers).all(|(&ours, theirs)| same(ours, theirs));
                let same_rest =
                    State { numbers: [0.0; 4], ..ours.clone() } == State { numbers: [0.0; 4], ..theirs.clone() };
                let last: Vec<_> = self.story.iter().rev().take(12).collect();
                assert!(same_numbers && same_rest, "{who} {source}\n{ours:?}\n{theirs:?}\n{last:#?}");
            }
        }
    }

    fn state(&self, channel: &Channel) -> State {
        let saved = channel.saved(|who| FormId(self.stage.index(who) as u32 + 1));
        State {
            magic: saved.spell,
            target: saved.target.0,
            state: saved.state,
            flags: channel.saved_flags(),
            numbers: [saved.timer, saved.cost, saved.projectile_timer, channel.charged()],
        }
    }

    fn do_step(&mut self, channels: &mut [Channel; 5], source: usize, step: Step) -> u32 {
        const AT_ONCE: usize = Hand::Instant as usize;
        let keys = self.stage.keys.clone();
        let key = |who: Option<usize>| who.map(|who| ReferenceKey::from(keys[who]));
        let mut at_work = channels[source].on(self.rules, &mut self.stage);
        match step {
            Step::Cast { magic, target, is_loaded } => {
                let target = key(target);
                let start = at_work.cast(magic, target);
                if start == Start::AtOnce {
                    let quick = QuickRelease { target, object: None, is_loaded };
                    channels[AT_ONCE].on(self.rules, &mut self.stage).quick_release(magic, &quick);
                }
                return (start != Start::Refused).into();
            }
            Step::AtOnce { magic, target, magnitude, release, blamed } => {
                channels[source].blame(blamed.map(|blamed| keys[blamed]));
                let mut at_work = channels[source].on(self.rules, &mut self.stage);
                at_work.cast_at_once(magic, key(target), magnitude, release);
            }
            Step::Worn { enchantment, object, is_loaded } => at_work.cast_worn(enchantment, object, is_loaded),
            Step::Quick { magic, target, quick } => {
                return at_work.quick_release(magic, &QuickRelease { target: key(target), ..quick }).into();
            }
            Step::Charge => at_work.charge(),
            Step::Start => at_work.start(),
            Step::Release { object } => return at_work.release(object, true).into(),
            Step::Update(seconds) => at_work.update(seconds),
            Step::Interrupt { gives_back } => at_work.interrupt(gives_back),
            Step::Finish => at_work.finish(),
            Step::SkipChecks => channels[source].skip_checks(),
            Step::Land(landing, shooter, struck) => {
                let shooter = shooter.map(|shooter| keys[shooter]);
                at_work.land(&Landing { shooter, struck: key(struck), ..landing });
            }
        }
        0
    }
}

/// Something that somebody casts, or what happens to what they cast.
fn random_step(scene: &Scene<'_>, source: usize, random: &mut Random) -> Step {
    let magic = scene.magic[below(random, scene.magic.len())].0;
    let target = pick(random, &[None, None, Some(0), Some(1), Some(2)]);
    let object = pick(random, &[None, Some(scene.magic[0].0)]);
    let (flag, other) = (one_in(random, 2), one_in(random, 4));
    let strength = pick(random, &[1.0, 1.0, 0.5, 2.0]);
    if source == Hand::Instant as usize || source == casters::OF_OBJECTS && one_in(random, 3) {
        return match below(random, 4) {
            0 => {
                let release = Release { strength, only_hostile: other, object: None, is_loaded: flag };
                // In the original, the magnitude of a drug becomes that of its addiction as well.
                let is_drug = scene.rules.item(magic).unwrap().kind() == Some(SpellKind::Potion);
                let magnitude = pick(random, &[None, None, Some(7.5)]).filter(|_| !is_drug);
                let blamed = pick(random, &[None, Some(0), Some(1), Some(2)]);
                Step::AtOnce { magic, target, magnitude, release, blamed }
            }
            1 => Step::Worn { enchantment: magic, object, is_loaded: flag },
            2 => Step::Update(0.25),
            _ => Step::Quick { magic, target, quick: QuickRelease { target: None, object, is_loaded: flag } },
        };
    }
    // In the original, whoever takes a drug with a hand breaks off what they cast at once, if that makes them addicted.
    let is_drug = scene.rules.item(magic).unwrap().kind() == Some(SpellKind::Potion);
    match below(random, 16) {
        0..4 if !is_drug => Step::Cast { magic, target, is_loaded: flag },
        4 => Step::Charge,
        5 => Step::Start,
        6 | 7 => Step::Release { object },
        8..12 => Step::Update(pick(random, &[1.0 / 60.0, 0.25, 0.5, 1.5])),
        12 => Step::Interrupt { gives_back: flag },
        13 if other => Step::SkipChecks,
        14 | 15 => {
            let place = Vec3::new(random.number() as f32 % 300.0, 0.0, 0.0);
            let projectiles = scene.plugins.forms.projectiles.iter();
            let projectiles: Vec<_> = projectiles.map(|projectile| Link::new(projectile.id)).collect();
            let landing = Landing {
                projectile: Some(pick(random, &projectiles)),
                magic,
                shooter: None,
                place,
                struck: None,
                strength,
                radius: pick(random, &[None, None, Some(0.0), Some(150.0)]),
                hits_all: flag,
                // An object never lets magic fly like this.
                with_both_hands: other && source != casters::OF_OBJECTS,
            };
            let shooter = pick(random, &[None, Some(0), Some(1)]);
            // If nobody is to blame for what an object lets fly, the game stops working with magic that teaches even if
            // it hits nobody.
            let teaches = |effect: &Effect<'_>| {
                effect.nature().is_some_and(|nature| nature.traits.contains(Traits::TEACHES_WITHOUT_TARGET))
            };
            let needs_shooter =
                source == casters::OF_OBJECTS && scene.rules.item(magic).unwrap().effects.iter().any(teaches);
            Step::Land(landing, shooter.or(needs_shooter.then_some(0)), target)
        }
        _ => Step::Finish,
    }
}

fn same_did(ours: &Did, theirs: &Did) -> bool {
    match (ours, theirs) {
        (
            Did::Changed { who, layer, value, amount, by },
            Did::Changed { who: who2, layer: layer2, value: value2, amount: amount2, by: by2 },
        ) => (who, layer, value, by) == (who2, layer2, value2, by2) && same(*amount, *amount2),
        (
            Did::Learnt { who, skill, amount, magic },
            Did::Learnt { who: who2, skill: skill2, amount: amount2, magic: magic2 },
        ) => (who, skill, magic) == (who2, skill2, magic2) && same(*amount, *amount2),
        (Did::Restored { who, value, amount }, Did::Restored { who: who2, value: value2, amount: amount2 }) => {
            (who, value) == (who2, value2) && same(*amount, *amount2)
        }
        (Did::Hurt { who, damage, by }, Did::Hurt { who: who2, damage: damage2, by: by2 }) => {
            (who, by) == (who2, by2) && same(*damage, *damage2)
        }
        _ => ours == theirs,
    }
}

fn same_seen(ours: &Seen, theirs: &Seen) -> bool {
    let numbers = |seen: &Seen| [0, 1, 2].map(|at| seen.numbers[at].to_bits());
    let value = |seen: &Seen| seen.value.map(|(value, change)| (value, change.to_bits()));
    let rest = |seen: &Seen| Seen { numbers: [0.0; 3], value: None, ..seen.clone() };
    let both_same = ours.numbers.iter().zip(theirs.numbers).all(|(&ours, theirs)| same(ours, theirs));
    (numbers(ours) == numbers(theirs) || both_same) && value(ours) == value(theirs) && rest(ours) == rest(theirs)
}

/// The numbers of the scenes: 200, or those from `F4_FIRST` on, as many as `F4_CASES` says.
fn seeds() -> Range<u32> {
    let number = |name| std::env::var(name).ok().and_then(|number| number.parse().ok());
    let first = number("F4_FIRST").unwrap_or(0);
    first..first + number("F4_CASES").unwrap_or(200)
}

/// Plugins in the game and here, with three people.
struct Theatre {
    plugins: &'static World,
    game: MutexGuard<'static, Game>,
    everything: Vec<(FormId, MagicItem<'static>)>,
    /// The drugs among them that count how often somebody takes them, and can make addicted.
    counted: Vec<(FormId, MagicItem<'static>)>,
    conditions: [HashMap<usize, usize>; 2],
    people: Vec<usize>,
    bases: [usize; 2],
}

impl Theatre {
    fn new(plugins: &'static World) -> Self {
        let everything = magic(plugins);
        let mut game = plugins.game();
        original::let_forms_be_made(&game);
        original::prepare(&mut game);
        original::finish_effects(plugins, &game);
        original::set_names(plugins);
        original::set_conditions(plugins, &game);
        let conditions = original::number_conditions(plugins);
        let people = (0..3).map(|index| original::actor(&game, stage::Person::new(index).id)).collect();
        let bases = [0x100, 0x101].map(|id| original::base(&game, FormId(id)));
        let counts = |(id, item): &&(FormId, MagicItem<'_>)| {
            let drug = plugins.forms.ingestibles.get(*id).is_some_and(|drug| drug.data.addiction.is_some());
            drug && item.effects.iter().any(Effect::is_usage_monitor)
        };
        let counted = everything.iter().filter(counts).cloned().collect::<Vec<_>>();
        Self { plugins, game, everything, counted, conditions, people, bases }
    }

    /// Lets both play a scene with everything random, which is the same for each seed.
    fn play(&self, seed: u32, act: impl FnOnce(&mut Scene<'_>, &mut Random)) {
        let mut random = Random::new(seed);
        let game = &*self.game;
        // A scene of casters needs them for longer than one can say here, and there are not many scenes.
        let rules = Box::leak(Box::new(Rules::new(&self.plugins.forms, Box::leak(Box::default()), tuning(game, seed))));
        let mut references = References::default();
        let mut stage = Stage::new(self.people.len(), &mut references);
        stage.player = pick(&mut random, &[None, Some(0), Some(2)]);
        stage.perk = pick(&mut random, &[(1.0, 0.0), (1.5, 0.0), (0.5, 1.0)]);
        for (index, person) in stage.people.iter_mut().enumerate() {
            person.is_player = stage.player == Some(index);
            person.is_in_water = one_in(&mut random, 2);
            person.cost_factor = pick(&mut random, &[1.0, 0.5, 3.0]);
        }
        stage.conditions = self.conditions[1].clone();
        original::begin(game, &stage, &self.people, &[self.bases[0], self.bases[1], self.bases[1]]);
        stage.conditions = self.conditions[0].clone();
        // Few kinds of magic, so that the same one comes again.
        let everything = &self.everything;
        let mut magic: Vec<_> = (0..12).map(|_| everything[below(&mut random, everything.len())].clone()).collect();
        // Few drugs count how often somebody takes them.
        if !self.counted.is_empty() && one_in(&mut random, 2) {
            magic[2] = self.counted[below(&mut random, self.counted.len())].clone();
        }
        let mut scene = Scene {
            plugins: self.plugins,
            game,
            rules,
            magic: &magic,
            people: &self.people,
            stage,
            effects: vec![ActiveEffects::default(); self.people.len()],
            numbers: FormNumbers::default(),
            story: vec![format!("seed {seed}")],
            needs_numbers: false,
            is_over: false,
        };
        act(&mut scene, &mut random);
    }
}

/// Random people, whom random magic hits, for many frames.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_under_magic_feel_the_same() {
    for world in [World::real(), World::made_up()] {
        let theatre = Theatre::new(world);
        let (mut added, mut events) = (0, 0);
        for seed in seeds() {
            theatre.play(seed, |scene, random| {
                for _ in 0..200 {
                    if !scene.is_over {
                        act(scene, random);
                        events += 1;
                    }
                }
                added += scene.effects.iter().map(ActiveEffects::len).sum::<usize>();
            });
        }
        assert_ne!(added, 0);
        println!("{events} events");
        assert!(events > 190 * seeds().len());
    }
}

/// Random people, who cast random magic at themselves and each other, for many frames.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_cast_the_same() {
    for world in [World::real(), World::made_up()] {
        let theatre = Theatre::new(world);
        let (mut added, mut frames) = (0, 0);
        for seed in seeds() {
            theatre.play(seed, |scene, random| {
                let hands = [Hand::Left, Hand::Right, Hand::Voice, Hand::Instant];
                let keys = scene.stage.keys.iter();
                let mut channels: Vec<_> = keys
                    .map(|&key| {
                        let [left, right, voice, at_once] = hands.map(|hand| Who::Person(key, hand));
                        let object = Who::Object { object: key.into(), blamed: None };
                        [left, right, voice, at_once, object].map(Channel::new)
                    })
                    .collect();
                casters::begin(scene.game, scene.people);
                scene.needs_numbers = true;
                for _ in 0..200 {
                    if !scene.is_over {
                        cast(scene, &mut channels, random);
                        frames += 1;
                    }
                }
                added += scene.effects.iter().map(ActiveEffects::len).sum::<usize>();
            });
        }
        assert_ne!(added, 0);
        println!("{frames} things happened");
        assert!(frames > 190 * seeds().len());
    }
}

/// The settings of a scene, which the game gets as well.
fn tuning(game: &Game, seed: u32) -> Tuning {
    Tuning {
        costs: Costs::default(),
        resistances: game.settings(seed),
        difficulty_factors: game.settings(seed),
        difficulty: Difficulty::Normal,
        dual_casting: game.settings(seed),
        ingredients: game.settings(seed),
        limits: game.settings(0),
    }
}

/// Which effects decide how far all magic reaches.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_effects_decide() {
    for plugins in [World::real(), World::made_up()] {
        let game = plugins.game();
        let rules = Rules::new(&plugins.forms, Box::leak(Box::default()), tuning(&game, 0));
        for (id, item) in magic(plugins) {
            let Choice { main, widest, placed, summons_giant } = Choice::of(&item, &rules);
            let theirs = casters::choose(&game, plugins, id);
            assert_eq!(([main, widest], placed, summons_giant), theirs, "{id}");
        }
    }
}

/// Lets somebody cast, or something else happen.
fn cast(scene: &mut Scene<'_>, channels: &mut [[Channel; 5]], random: &mut Random) {
    let who = below(random, scene.people.len());
    match below(random, 10) {
        0..7 => {
            let source = below(random, 5);
            let step = random_step(scene, source, random);
            let forms = &scene.plugins.forms;
            // The game stops working with these. What is made up can be a spell that claims to be a drug, and can have
            // addictions that are no spells.
            let is_broken = |id: FormId| {
                let item = scene.rules.item(id).unwrap();
                let drug = forms.ingestibles.get(id);
                drug.and_then(|drug| drug.data.addiction).is_some_and(|addiction| !works(scene, addiction.id))
                    || drug.is_none() && item.kind() == Some(SpellKind::Potion)
                    || item.effects.iter().any(|effect| has_no_value(effect, forms))
            };
            // Without magic the game stops working here as well.
            let has_nothing = (matches!(step, Step::Start)
                || source == casters::OF_OBJECTS && matches!(step, Step::Charge))
                && channels[who][source].magic().is_none();
            // Objects cast this with a caster of their own. Here it would be that of the person who stands for it.
            let is_permanent = |id: FormId| scene.rules.item(id).unwrap().is_permanent();
            let is_odd = source == casters::OF_OBJECTS
                && (matches!(step, Step::SkipChecks)
                    || matches!(step, Step::Cast { magic, .. } if is_permanent(magic)));
            if !is_odd && !has_nothing && !step.magic().is_some_and(is_broken) {
                // Sometimes there is just enough to pay.
                if one_in(random, 4) {
                    let cost = scene.state(&channels[who][source]).numbers[1];
                    scene.change(|stage| {
                        for charge in [values::Known::LeftItemCharge, values::Known::RightItemCharge] {
                            stage.people[who].set(charge.link().id, cost);
                        }
                    });
                }
                scene.step(channels, (who, source), step);
            }
        }
        7 if one_in(random, 2) => {
            let target = below(random, scene.people.len());
            let magic = scene.magic[below(random, scene.magic.len())].0;
            let (key, whose) = (scene.stage.keys[who], scene.stage.keys[target].into());
            let mut affected = scene.rules.on(&mut scene.effects[target], whose, &mut scene.stage);
            let ours = affected.will_die_of(magic, Some(key));
            let theirs = casters::will_kill(scene.game, scene.people, who, target, address(scene.plugins, magic));
            assert_eq!(ours, theirs, "{magic} by {who} for {target}: {:?}", scene.story.last());
        }
        7 | 8 => scene.update(who, pick(random, &[1.0 / 60.0, 0.25, 1.5])),
        _ => {
            change_person(scene, who, random);
            let place = [random.number() as f32 % 400.0, 0.0, 0.0];
            let (can_act, can_launch, has_aim) = (!one_in(random, 6), !one_in(random, 4), !one_in(random, 4));
            let found = [None, Some(0), Some(1), Some(2)];
            let (in_reach, aimed) = (pick(random, &found), pick(random, &found));
            let obstacle = one_in(random, 8).then_some(100);
            let used = scene.magic[below(random, scene.magic.len())].0;
            scene.change(|stage| {
                (stage.can_act, stage.can_launch, stage.in_reach) = (can_act, can_launch, in_reach);
                stage.obstacle = obstacle;
                stage.aim = has_aim.then_some((aimed, place));
                stage.used = vec![(who, used)];
            });
        }
    }
}

/// Whether the game takes for granted that an effect has a value, and it has none. Then the game stops working.
fn has_no_value(effect: &Effect<'_>, forms: &Forms) -> bool {
    let data = &effect.base.data;
    let damage = data.associated.and_then(|form| forms.get(Link::<DamageType>::new(form.id)));
    match (data.archetype, damage) {
        (Some(Archetype::Immunity), Some(damage)) => damage.data.resistance.is_none(),
        (archetype, _) => effect.value.is_none() && archetype.is_some_and(original::needs_value),
    }
}

/// Whether the game can let somebody have this addiction, and does it as ours does.
///
/// Ours gives its effects to them and nothing else. So it may put nothing on a place, as none of the owner's does. And
/// what works on its caster is not displaced by the drug, as they may have that in a list that ours does not look in.
fn works(scene: &Scene<'_>, addiction: FormId) -> bool {
    let forms = &scene.plugins.forms;
    let item = scene.rules.item(addiction).filter(|_| forms.spells.get(addiction).is_some());
    let works_on_caster =
        |effect: &Effect<'_>| effect.nature().is_some_and(|nature| nature.traits.contains(Traits::WORKS_ON_CASTER));
    item.is_some_and(|item| {
        let fails = |effect: &Effect<'_>| has_no_value(effect, forms) || works_on_caster(effect);
        !item.effects.iter().any(fails) && Choice::of(item, scene.rules).placed.is_empty()
    })
}

/// Something to ask or to end.
fn question(scene: &Scene<'_>, who: usize, magic: FormId, random: &mut Random) -> (Ask, Option<usize>) {
    let item = scene.rules.item(magic).unwrap();
    let caster = pick(random, &[None, Some(0), Some(1)]);
    let object = scene.magic[below(random, 2)].0;
    let place = below(random, item.effects.len());
    let base = item.effects[place].base;
    let archetype = base.data.archetype.unwrap();
    let kind = if one_in(random, 4) { SpellKind::Poison } else { item.kind().unwrap() };
    let now = one_in(random, 2);
    let drugs: Vec<_> = scene
        .magic
        .iter()
        .filter(|(id, _)| {
            let drug = scene.plugins.forms.ingestibles.get(*id);
            drug.and_then(|drug| drug.data.addiction).is_some_and(|addiction| works(scene, addiction.id))
        })
        .map(|(id, _)| *id)
        .collect();
    let drug = (!drugs.is_empty()).then(|| pick(random, &drugs));
    let ask = match below(random, 24) {
        0 => Ask::EndObject { object, now },
        1 | 2 => Ask::EndChosen(Chosen {
            caster: caster.map(|caster| scene.stage.keys[caster]),
            object: now.then_some(object),
            place: one_in(random, 2).then_some(place),
            hand: pick(random, &[None, None, Some(Hand::Left), Some(Hand::Instant)]),
            magic,
        }),
        3 if !scene.effects[who].is_empty() => {
            let like = below(random, scene.effects[who].len());
            let magic = scene.effects[who].iter().nth(like).unwrap().1.magic;
            Ask::EndFirst { magic, caster, like }
        }
        4 => Ask::EndPlace { magic, place, caster, only_first: now },
        5 => Ask::EndKind(kind),
        6 => Ask::EndEffect { effect: base.id, caster },
        7 => Ask::EndArchetype { archetype, caster },
        8 => Ask::EndAll { is_gone: now },
        9 => Ask::EndSpells { now },
        10 => Ask::HasMagic(magic),
        11 => Ask::HasKind(kind),
        12 => Ask::HasEffect(base.id),
        13 if !base.data.keywords.0.is_empty() => {
            let keywords: Vec<_> = base.data.keywords.0.iter().map(|keyword| keyword.id).collect();
            let keyword = pick(random, &keywords);
            match scene.plugins.forms.keywords.get(keyword) {
                Some(_) => Ask::WithKeyword(keyword),
                None => Ask::Conditions,
            }
        }
        14 => Ask::IsLosingHealth,
        15 => Ask::IsGettingRadiation,
        16 => Ask::OfArchetype { archetype, also_inactive: now },
        17 => Ask::Conditions,
        // What works on its caster looks for the displacing magic in their list, which ours does not.
        18 if scene.effects[who].iter().all(|(_, active)| active.target == scene.stage.keys[who].into()) => {
            Ask::Displace { magic, by: object }
        }
        19 if item.effects[place].resistance.is_some() => {
            Ask::Resist { value: item.effects[place].resistance.unwrap().id }
        }
        20 if scene.stage.people[who].has_model => Ask::StartNow(magic),
        21 | 22 if let Some(drug) = drug => Ask::Risk(drug),
        23 if let Some(drug) = drug => {
            if now {
                Ask::Uses(drug)
            } else {
                Ask::IsAddicted(drug)
            }
        }
        _ => Ask::Conditions,
    };
    (ask, caster)
}

/// Lets something happen.
fn act(scene: &mut Scene<'_>, random: &mut Random) {
    let who = below(random, scene.people.len());
    let (id, item) = &scene.magic[below(random, scene.magic.len())];
    let id = *id;
    let objects = [None, Some(scene.magic[0].0), Some(scene.magic[1].0)];
    match below(random, 27) {
        26 => scene.save_and_load(who),
        20..26 if !item.effects.is_empty() => {
            let (ask, caster) = question(scene, who, id, random);
            scene.ask(who, caster, ask);
        }
        0..6 if !item.effects.is_empty() => {
            let caster = pick(random, &[None, Some(0), Some(1), Some(2)]);
            for (place, effect) in item.effects.iter().enumerate() {
                if has_no_value(effect, &scene.plugins.forms) {
                    continue;
                }
                let hit = Hit {
                    magic: id,
                    place,
                    caster: caster.map(|caster| scene.stage.keys[caster]),
                    hand: pick(random, &[None, Some(Hand::Left), Some(Hand::Instant)]),
                    object: pick(random, &objects),
                    cast: Cast {
                        strength: pick(random, &[1.0, 1.0, 0.5, 2.0]),
                        only_hostile: one_in(random, 4),
                        magnitude: pick(random, &[None, None, None, Some(3.5), Some(40.0)]),
                        with_both_hands: one_in(random, 5),
                        both_hands_strength: None,
                        is_loaded: one_in(random, 8),
                    },
                    is_from_afar: one_in(random, 2),
                };
                scene.hit(who, &hit, caster);
            }
            let addiction = scene.plugins.forms.ingestibles.get(id).and_then(|drug| drug.data.addiction);
            if addiction.is_some_and(|addiction| works(scene, addiction.id)) && one_in(random, 2) && !scene.is_over {
                scene.ask(who, caster, Ask::Risk(id));
            }
        }
        6..16 => {
            let seconds = pick(random, &[1.0 / 60.0, 0.25, 1.0, 1.5, 7.0]);
            scene.update(who, seconds);
        }
        _ => change_person(scene, who, random),
    }
}

/// Changes what is special about somebody now.
fn change_person(scene: &mut Scene<'_>, who: usize, random: &mut Random) {
    let id = scene.magic[below(random, scene.magic.len())].0;
    let objects = [None, Some(scene.magic[0].0), Some(scene.magic[1].0)];
    let mood = random.number() % 50;
    // Many drugs make addicted with one of the round chances.
    let percent = if one_in(random, 2) { below(random, 100) as u8 } else { pick(random, &[5, 10, 15, 20, 25]) };
    let (paused, god) = (one_in(random, 6), one_in(random, 6));
    let (dead, down, level) = (one_in(random, 10), one_in(random, 8), pick(random, &[1, 3, 10, 50]));
    original::pause(scene.game, paused);
    let (near, model, hostile, casts) = (!one_in(random, 8), !one_in(random, 4), !one_in(random, 4), one_in(random, 2));
    let (ghost, safe) = (one_in(random, 12), one_in(random, 12));
    let object = pick(random, &objects);
    let both_hands = one_in(random, 3);
    let fights = one_in(random, 2);
    scene.change(|stage| {
        (stage.mood, stage.percent, stage.is_paused, stage.is_god) = (mood, percent, paused, god);
        let person = &mut stage.people[who];
        (person.is_dead, person.is_down, person.level) = (dead, down && !dead, level);
        (person.is_near, person.has_model, person.is_hostile) = (near, model, hostile);
        (person.is_ghost, person.is_invulnerable) = (ghost, safe);
        (person.uses_both_hands, person.is_fighting) = (both_hands, fights);
        person.casts = if casts { vec![id] } else { Vec::new() };
        person.wears = object.into_iter().collect();
    });
}
