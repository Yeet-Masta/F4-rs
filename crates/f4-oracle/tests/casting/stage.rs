//! The people of a test, as the game's stand-ins and our [`World`] see them.

use std::collections::HashMap;

use f4_ai::values::{Known, Layer};
use f4_forms::{Any, FormId, Link, actor_value::ActorValue, condition::Conditions, magic::Archetype, perk::Perk};
use f4_gameplay::magic::{
    Caster, MagicItem,
    active::{ActiveEffect, Between, Death, EffectKey, Hit, Hurt, Notice, PerkQuestion, World},
};
use f4_world::{ActorKey, Reference, ReferenceKey, References, events::Event};

/// Something that magic did to somebody, or asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Changed {
        who: usize,
        layer: u32,
        value: FormId,
        amount: f32,
        by: Option<usize>,
    },
    Restored {
        who: usize,
        value: FormId,
        amount: f32,
    },
    Hurt {
        who: usize,
        damage: f32,
        by: Option<usize>,
    },
    /// Which conditions, for whom and by whom.
    Asked {
        conditions: usize,
        target: usize,
        caster: Option<usize>,
    },
    Perks {
        who: usize,
        place: u8,
        number: f32,
        magic: Option<FormId>,
        other: Option<usize>,
        damage: Option<FormId>,
    },
    Lent {
        who: usize,
        perk: FormId,
    },
    Taken {
        who: usize,
        perk: FormId,
    },
    Cast {
        caster: usize,
        spell: FormId,
        target: usize,
    },
    Learnt {
        who: usize,
        skill: FormId,
        amount: f32,
        magic: FormId,
    },
    Noticed {
        who: usize,
        what: &'static str,
    },
    Worked {
        what: &'static str,
        seconds: f32,
    },
    Attacked {
        who: usize,
        by: usize,
    },
    /// A hit: target, cause, source, projectile.
    Hit([u32; 4]),
    /// Target, caster and effect.
    Received([u32; 3]),
    /// Target, caster and number.
    Number([u32; 3], bool),
    Irradiated(u32, bool),
}

/// How somebody is.
#[derive(Clone, Debug)]
pub struct Person {
    pub id: FormId,
    pub base: FormId,
    pub level: u16,
    pub is_player: bool,
    pub is_dead: bool,
    pub is_down: bool,
    pub is_near: bool,
    pub is_ghost: bool,
    pub is_invulnerable: bool,
    pub has_model: bool,
    pub uses_both_hands: bool,
    pub is_fighting: bool,
    pub is_in_water: bool,
    /// Whether they may attack others.
    pub is_hostile: bool,
    pub wears: Vec<FormId>,
    pub casts: Vec<FormId>,
    pub position: [f32; 3],
    /// What perks make of the cost of magic.
    pub cost_factor: f32,
    /// What was added to values on each layer.
    values: HashMap<FormId, [f32; 3]>,
}

impl Person {
    pub fn new(index: usize) -> Self {
        Self {
            id: FormId(0xff00_0000 + index as u32),
            // The last two have the same record.
            base: FormId(0x100 + index.min(1) as u32),
            level: 10,
            is_player: false,
            is_dead: false,
            is_down: false,
            is_near: true,
            is_ghost: false,
            is_invulnerable: false,
            has_model: true,
            uses_both_hands: false,
            is_fighting: false,
            is_in_water: false,
            is_hostile: true,
            wears: Vec::new(),
            casts: Vec::new(),
            position: [100.0 * index as f32, 0.0, 0.0],
            cost_factor: 1.0,
            values: HashMap::new(),
        }
    }

    /// What a value is without any changes: a whole number, or one that is not, and sometimes 0.
    fn recorded(value: FormId) -> f32 {
        if value == Known::Health.link().id { 120.0 } else { (value.0 % 9) as f32 * 2.5 }
    }

    pub fn value(&self, value: FormId, with_all: bool) -> f32 {
        let [permanent, temporary, damage] = self.values.get(&value).copied().unwrap_or_default();
        let base = Self::recorded(value) + permanent;
        if with_all { base + temporary + damage } else { base }
    }
}

impl Caster for Person {
    fn skill(&self, skill: Link<ActorValue>) -> f32 {
        // No skill has other limits.
        self.value(skill.id, true).clamp(0.0, 100.0)
    }

    fn is_player(&self) -> bool {
        self.is_player
    }

    fn change_cost(&self, _: &MagicItem<'_>, cost: f32) -> f32 {
        cost * self.cost_factor
    }
}

/// Everybody, and what happened to them.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub people: Vec<Person>,
    pub keys: Vec<ActorKey>,
    pub player: Option<usize>,
    pub is_paused: bool,
    pub is_god: bool,
    /// Changes what conditions say.
    pub mood: u32,
    /// What perks do to numbers.
    pub perk: (f32, f32),
    /// What comes next when the dice are thrown.
    pub percent: u8,
    /// Numbers for the addresses of conditions, which are not the same in the game and here.
    pub conditions: HashMap<usize, usize>,
    pub did: Vec<Did>,
}

impl Stage {
    pub fn new(count: usize, references: &mut References) -> Self {
        let people: Vec<_> = (0..count).map(Person::new).collect();
        let key = |person: &Person| {
            let key = references.add(Reference::actor(person.id)).unwrap();
            references.actor(key).unwrap()
        };
        let keys = people.iter().map(key).collect();
        Self { people, keys, perk: (1.0, 0.0), ..Self::default() }
    }

    pub fn index(&self, who: ReferenceKey) -> usize {
        self.keys.iter().position(|&key| ReferenceKey::from(key) == who).expect("one of the people")
    }

    fn index_of(&self, who: Option<ActorKey>) -> Option<usize> {
        who.map(|who| self.index(who.into()))
    }

    pub fn number(&self, who: Option<usize>) -> u32 {
        who.map_or(0, |who| self.people[who].id.0)
    }

    pub fn change(&mut self, who: usize, layer: u32, value: FormId, amount: f32, by: Option<usize>) {
        self.did.push(Did::Changed { who, layer, value, amount, by });
        self.people[who].values.entry(value).or_default()[layer as usize] += amount;
    }

    pub fn restore(&mut self, who: usize, value: FormId, amount: f32) {
        self.did.push(Did::Restored { who, value, amount });
        self.people[who].values.entry(value).or_default()[2] += amount;
    }

    pub fn take_health(&mut self, who: usize, damage: f32, by: Option<usize>) {
        self.did.push(Did::Hurt { who, damage, by });
        let person = &mut self.people[who];
        let health = Known::Health.link().id;
        person.values.entry(health).or_default()[2] -= damage;
        person.is_dead |= person.value(health, true) <= 0.0;
        person.is_down &= !person.is_dead;
    }

    pub fn is_true(&mut self, conditions: usize, target: usize, caster: Option<usize>) -> bool {
        let number = *self.conditions.get(&conditions).expect("conditions of an effect");
        self.did.push(Did::Asked { conditions: number, target, caster });
        // True in three of four cases.
        !(number * 31 + self.mood as usize * 7 + target).is_multiple_of(4)
    }

    pub fn change_by_perks(&mut self, asked: Did) -> f32 {
        let Did::Perks { place, number, .. } = asked else { panic!("a question to perks") };
        self.did.push(asked);
        number * self.perk.0 + self.perk.1 * f32::from(place % 3)
    }
}

/// How the log names what one sees and hears. What ends is left out, as the game also says it for effects that it
/// deletes.
fn name(notice: Notice) -> Option<&'static str> {
    match notice {
        Notice::Added => Some("added"),
        Notice::Removed => Some("removed"),
        Notice::Turned => Some("turned"),
        Notice::Sounds => Some("sounds"),
        Notice::Shows => Some("shows"),
        Notice::Vanishes | Notice::FallsSilent | Notice::RanOut | Notice::ComesDown => None,
    }
}

impl World for Stage {
    fn actor(&self, who: ReferenceKey) -> Option<ActorKey> {
        self.keys.iter().copied().find(|&key| ReferenceKey::from(key) == who)
    }

    fn player(&self) -> Option<ActorKey> {
        self.player.map(|player| self.keys[player])
    }

    fn id(&self, who: ReferenceKey) -> FormId {
        self.people[self.index(who)].id
    }

    fn base(&self, who: ActorKey) -> Option<FormId> {
        Some(self.people[self.index(who.into())].base)
    }

    fn is_paused(&self) -> bool {
        self.is_paused
    }

    fn has_model(&self, who: ReferenceKey) -> bool {
        self.people[self.index(who)].has_model
    }

    fn can_have_effects(&self, who: ReferenceKey) -> bool {
        self.people[self.index(who)].is_near
    }

    fn is_invulnerable(&self, who: ReferenceKey) -> bool {
        self.people[self.index(who)].is_invulnerable
    }

    fn is_ghost(&self, who: ActorKey) -> bool {
        self.people[self.index(who.into())].is_ghost
    }

    fn is_dead(&self, who: ActorKey, which: Death) -> bool {
        let person = &self.people[self.index(who.into())];
        person.is_dead || which == Death::OrDown && person.is_down
    }

    fn level(&self, who: ActorKey) -> u16 {
        self.people[self.index(who.into())].level
    }

    fn skills(&self, who: ActorKey) -> Option<&dyn Caster> {
        Some(&self.people[self.index(who.into())])
    }

    fn wears(&self, who: ActorKey, object: FormId) -> bool {
        self.people[self.index(who.into())].wears.contains(&object)
    }

    fn can_attack(&self, who: ActorKey, _: ReferenceKey) -> bool {
        self.people[self.index(who.into())].is_hostile
    }

    fn is_casting(&self, who: ActorKey, magic: FormId) -> bool {
        self.people[self.index(who.into())].casts.contains(&magic)
    }

    fn casts_with_both_hands(&self, who: ActorKey) -> bool {
        self.people[self.index(who.into())].uses_both_hands
    }

    fn is_fighting(&self, who: ActorKey) -> bool {
        self.people[self.index(who.into())].is_fighting
    }

    fn is_in_water(&self, who: ActorKey) -> bool {
        self.people[self.index(who.into())].is_in_water
    }

    fn distance_squared(&self, from: ReferenceKey, to: ReferenceKey) -> f32 {
        let [from, to] = [from, to].map(|who| self.people[self.index(who)].position);
        let [x, y, z] = [0, 1, 2].map(|axis| (from[axis] - to[axis]) * (from[axis] - to[axis]));
        x + y + z
    }

    fn value(&mut self, who: ActorKey, value: Link<ActorValue>) -> f32 {
        self.people[self.index(who.into())].value(value.id, true)
    }

    fn permanent_value(&mut self, who: ActorKey, value: Link<ActorValue>) -> f32 {
        self.people[self.index(who.into())].value(value.id, false)
    }

    fn change_value(
        &mut self,
        who: ActorKey,
        layer: Layer,
        value: Link<ActorValue>,
        amount: f32,
        by: Option<ActorKey>,
    ) {
        let by = self.index_of(by);
        self.change(self.index(who.into()), layer as u32, value.id, amount, by);
    }

    fn restore_value(&mut self, who: ActorKey, value: Link<ActorValue>, amount: f32) {
        self.restore(self.index(who.into()), value.id, amount);
    }

    fn help_up(&mut self, _: ActorKey) -> bool {
        false
    }

    fn hurt(&mut self, who: ActorKey, damage: f32, by: Option<Hurt>) {
        let by = self.index_of(by.map(|by| by.caster));
        self.take_health(self.index(who.into()), damage, by);
    }

    fn is_god(&self) -> bool {
        self.is_god
    }

    fn holds(&mut self, conditions: &Conditions, between: Between) -> bool {
        let caster = self.index_of(between.caster);
        // The game's stand-in does not write these down either.
        conditions.0.is_empty()
            || self.is_true((&raw const *conditions).expose_provenance(), self.index(between.target), caster)
    }

    fn ask_perks(&mut self, who: ActorKey, question: PerkQuestion, number: f32) -> f32 {
        self.change_by_perks(Did::Perks {
            who: self.index(who.into()),
            place: question.place.0,
            number,
            magic: question.magic,
            other: question.other.map(|other| self.index(other)),
            damage: question.damage.map(|damage| damage.id),
        })
    }

    fn lend_perk(&mut self, who: ActorKey, perk: Link<Perk>) {
        self.did.push(Did::Lent { who: self.index(who.into()), perk: perk.id });
    }

    fn take_perk(&mut self, who: ActorKey, perk: Link<Perk>) {
        self.did.push(Did::Taken { who: self.index(who.into()), perk: perk.id });
    }

    fn percent(&mut self) -> u8 {
        self.percent
    }

    fn cast(&mut self, caster: ActorKey, spell: Link<Any>, target: ReferenceKey) {
        let (caster, target) = (self.index(caster.into()), self.index(target));
        self.did.push(Did::Cast { caster, spell: spell.id, target });
    }

    fn learn(&mut self, who: ActorKey, skill: Link<ActorValue>, amount: f32, magic: FormId) {
        self.did.push(Did::Learnt { who: self.index(who.into()), skill: skill.id, amount, magic });
    }

    fn attacked(&mut self, who: ActorKey, by: ActorKey, _: &Hit) {
        self.did.push(Did::Attacked { who: self.index(who.into()), by: self.index(by.into()) });
    }

    fn tell(&mut self, event: Event) {
        let number = |id: Option<FormId>| id.map_or(0, |id| id.0);
        self.did.push(match event {
            Event::Hit(hit) => Did::Hit([
                number(hit.target),
                number(hit.cause),
                number(hit.source.map(|source| source.id)),
                number(hit.projectile.map(|projectile| projectile.id)),
            ]),
            Event::EffectReceived { target, caster, effect } => {
                Did::Received([target.0, number(caster), number(effect.map(|effect| effect.id))])
            }
            Event::EffectChanged { caster, target, number: effect, is_active } => {
                Did::Number([number(target), number(caster), effect.into()], is_active)
            }
            Event::Irradiated { person, is_ingested } => Did::Irradiated(person.0, is_ingested),
            other => panic!("{other:?}"),
        });
    }

    fn notice(&mut self, whose: ReferenceKey, (_, active): (EffectKey, &ActiveEffect), notice: Notice) {
        // Some effects are seen on their caster, although they are in the list of somebody else.
        let who = if matches!(notice, Notice::Sounds | Notice::Shows | Notice::Turned) { active.target } else { whose };
        if let Some(what) = name(notice) {
            self.did.push(Did::Noticed { who: self.index(who), what });
        }
    }

    fn accepts(&mut self, _: Archetype, _: ReferenceKey, _: &Hit) -> bool {
        true
    }

    fn start(&mut self, _: &mut ActiveEffect) {
        self.did.push(Did::Worked { what: "start", seconds: 0.0 });
    }

    fn go_on(&mut self, _: &mut ActiveEffect, seconds: f32) {
        self.did.push(Did::Worked { what: "go on", seconds });
    }

    fn finish(&mut self, _: &mut ActiveEffect) {
        self.did.push(Did::Worked { what: "finish", seconds: 0.0 });
    }
}
