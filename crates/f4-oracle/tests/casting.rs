//! Casting magic, and what it then does to people, against the game.

mod casting {
    pub mod casters;
    pub mod original;
    pub mod stage;
}
#[path = "actor_values/buffer.rs"]
mod buffer;
#[path = "magic/made_up.rs"]
mod made_up;
#[path = "magic/world.rs"]
mod world;

use std::ops::Range;

use casting::{
    casters,
    original::{self, Ask, Seen},
    stage::{self, Did, Stage},
};
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_forms::{
    FormId, Forms, Link,
    combat::DamageType,
    magic::{Archetype, SpellKind},
};
use f4_gameplay::{
    conditions::people::magic::Hand,
    magic::{
        Costs, Effect, MagicItem,
        active::{ActiveEffects, Cast, Chosen, Condition, FirstOf, Hit, Rules, SavedEffect, Tuning, ValueKind, Work},
        made::MadeMagic,
    },
};
use f4_oracle::{game::Game, numbers::same};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ReferenceKey, References};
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
    plugins: &'a World,
    game: &'a Game,
    rules: &'a Rules<'a>,
    magic: &'a [(FormId, MagicItem<'a>)],
    people: &'a [usize],
    stage: Stage,
    effects: Vec<ActiveEffects>,
    /// The numbers of forms that saves name.
    numbers: FormNumbers,
    /// What was done so far, to find out what went wrong.
    story: Vec<String>,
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

    fn hit(&mut self, who: usize, hit: &Hit, caster: Option<usize>) {
        let whose = self.stage.keys[who].into();
        let attempt = self.rules.on(&mut self.effects[who], whose, &mut self.stage).hit(hit);
        let theirs = original::hit(self.plugins, self.people, who, hit, caster);
        let item = self.rules.item(hit.magic).unwrap();
        let archetype = item.effects[hit.place].base.data.archetype;
        self.compare(format!("{who} hit by {hit:?}, {archetype:?}"));
        assert_eq!((attempt.succeeded(), attempt.is_immune), theirs, "{attempt:?} {:?}", self.story.last());
    }

    /// Lets both do the same, which must give the same answer.
    fn ask(&mut self, who: usize, caster: Option<usize>, ask: Ask) {
        let ours = self.answer(who, ask);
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
        original::load(self.game, who, &theirs);
        self.compare(format!("{who} saved and loaded"));
    }

    fn update(&mut self, who: usize, seconds: f32) {
        let whose = self.stage.keys[who].into();
        self.rules.on(&mut self.effects[who], whose, &mut self.stage).update(seconds);
        original::update(self.people, who, seconds);
        self.compare(format!("{seconds} s for {who}"));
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

/// The numbers of the scenes: 40, or those from `F4_FIRST` on, as many as `F4_CASES` says.
fn seeds() -> Range<u32> {
    let number = |name| std::env::var(name).ok().and_then(|number| number.parse().ok());
    let first = number("F4_FIRST").unwrap_or(0);
    first..first + number("F4_CASES").unwrap_or(40)
}

/// Random people, whom random magic hits, for many frames.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_under_magic_feel_the_same() {
    for world in [World::real(), World::made_up()] {
        let everything = magic(world);
        let mut game = world.game();
        original::prepare(&mut game);
        original::finish_effects(world, &game);
        original::set_names(world);
        original::set_conditions(world, &game);
        let conditions = original::number_conditions(world, &game);
        let people: Vec<_> = (0..3).map(|index| original::actor(&game, stage::Person::new(index).id)).collect();
        let bases = [0x100, 0x101].map(|id| original::base(&game, FormId(id)));
        let made = MadeMagic::default();
        let mut added = 0;
        for seed in seeds() {
            let mut random = Random::new(seed);
            let tuning = Tuning {
                costs: Costs::default(),
                resistances: game.settings(seed),
                difficulty_factors: game.settings(seed),
                difficulty: Difficulty::Normal,
                dual_casting: game.settings(seed),
                ingredients: game.settings(seed),
                limits: game.settings(0),
            };
            let rules = Rules::new(&world.forms, &made, tuning);
            let mut references = References::default();
            let mut stage = Stage::new(people.len(), &mut references);
            stage.player = pick(&mut random, &[None, Some(0), Some(2)]);
            stage.perk = pick(&mut random, &[(1.0, 0.0), (1.5, 0.0), (0.5, 1.0)]);
            for (index, person) in stage.people.iter_mut().enumerate() {
                person.is_player = stage.player == Some(index);
                person.is_in_water = one_in(&mut random, 2);
                person.cost_factor = pick(&mut random, &[1.0, 0.5, 3.0]);
            }
            stage.conditions = conditions[1].clone();
            original::begin(&game, &stage, &people, &[bases[0], bases[1], bases[1]]);
            stage.conditions = conditions[0].clone();
            // Few kinds of magic, so that the same one comes again.
            let magic: Vec<_> = (0..12).map(|_| everything[below(&mut random, everything.len())].clone()).collect();
            let mut scene = Scene {
                plugins: world,
                game: &game,
                rules: &rules,
                magic: &magic,
                people: &people,
                stage,
                effects: vec![ActiveEffects::default(); people.len()],
                numbers: FormNumbers::default(),
                story: vec![format!("seed {seed}")],
            };
            for _ in 0..200 {
                act(&mut scene, &mut random);
            }
            added += scene.effects.iter().map(ActiveEffects::len).sum::<usize>();
        }
        println!("{added} effects at the end");
        assert_ne!(added, 0);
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
        .filter(|(id, _)| scene.plugins.forms.ingestibles.get(*id).is_some_and(|drug| drug.data.addiction.is_some()))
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
        3 if scene.effects[who].len() != 0 => {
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
                        magnitude: pick(random, &[None, None, None, Some(3.5)]),
                        with_both_hands: one_in(random, 5),
                        both_hands_strength: None,
                        is_loaded: one_in(random, 8),
                    },
                    is_from_afar: one_in(random, 2),
                };
                scene.hit(who, &hit, caster);
            }
        }
        6..16 => {
            let seconds = pick(random, &[1.0 / 60.0, 0.25, 1.0, 1.5, 7.0]);
            scene.update(who, seconds);
        }
        _ => {
            let mood = random.number() % 50;
            let (percent, paused, god) = (below(random, 100) as u8, one_in(random, 6), one_in(random, 6));
            let (dead, down, level) = (one_in(random, 10), one_in(random, 8), pick(random, &[1, 3, 10, 50]));
            original::pause(scene.game, paused);
            let (near, model, hostile, casts) =
                (!one_in(random, 8), !one_in(random, 4), !one_in(random, 4), one_in(random, 2));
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
    }
}
