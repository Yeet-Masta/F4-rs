//! What the made-up world answers to our commands.

use f4_ai::packages::rules::kind::Kind;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link,
    actor_value::ActorValue,
    class::Class,
    effect::ReferenceEffect,
    faction::Faction,
    global::Global,
    idle::Idle,
    magic::{MagicEffect, SpellKind},
    package::Package,
    perk::Perk,
    person::Person,
    quest::Quest,
    race::Race,
};
use f4_gameplay::{
    commands::people::{
        Deed, Society,
        deeds::{Hanging, Known, Look, ObjectiveNow, QuestNow, StageNow, ValueKind, ValueRule},
    },
    factions::relationships::Level,
    quests::ObjectiveState,
};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    memory::{self, ACTOR_FLAGS, MOST_FOLLOWERS, STATES, more},
    notes::{self, WORLD, actor, link, name, some, works},
    stand_ins::{self as facts_of, HEALTH, IGNORES_CRIPPLED, INVISIBILITY, hash, key},
};
use crate::facts::{self, kind};

/// The world for our side. It notes what commands want, and changes only what they look at again.
#[derive(Default)]
pub struct Ours {
    /// Who was told to do things by themselves, or not to.
    active: Option<(u32, bool)>,
}

fn id(what: ReferenceKey) -> u32 {
    WORLD.get(what).unwrap().id().0
}

fn who(who: ActorKey) -> u32 {
    id(who.into())
}

/// The types that commands look at, by their numbers in the game. All others count as keywords.
pub const TAGS: [(u8, Tag); 7] = [
    (kind::WEAPON, Tag(*b"WEAP")),
    (more::AMMO, Tag(*b"AMMO")),
    (kind::SPELL, Tag(*b"SPEL")),
    (more::LEVELED_ITEMS, Tag(*b"LVLI")),
    (more::LEVELED_PEOPLE, Tag(*b"LVLN")),
    (more::LEVELED_SPELLS, Tag(*b"LVSP")),
    (kind::FACTION, Tag(*b"FACT")),
];

fn about(key: usize, actor: ActorKey) -> Known<bool> {
    Ok(facts::whether(key, who(actor), 0))
}

impl Society for Ours {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        WORLD.key(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        WORLD.actor(reference)
    }

    fn reference_of(&self, actor: ActorKey) -> ReferenceKey {
        actor.into()
    }

    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(id(reference))
    }

    fn base(&self, reference: ReferenceKey) -> Option<FormId> {
        Some(FormId(memory::base(id(reference))))
    }

    fn name(&self, form: FormId) -> String {
        name(form.0)
    }

    fn name_of_base(&self, reference: ReferenceKey) -> String {
        name(memory::base(id(reference)))
    }

    fn is_disabled(&self, reference: ReferenceKey) -> bool {
        memory::is_disabled(id(reference))
    }

    fn is_deleted(&self, reference: ReferenceKey) -> bool {
        memory::is_deleted(id(reference))
    }

    fn print(&mut self, line: String) {
        notes::print(line);
    }

    fn do_deed(&mut self, deed: Deed) -> Known<bool> {
        if let Deed::SetActive { who: actor, is_active } = deed {
            self.active = Some((who(actor), is_active));
        }
        notes::note(deed);
        Ok(works())
    }

    fn player(&self) -> Known<ActorKey> {
        Ok(actor(facts::PLAYER))
    }

    fn person(&self, actor: ActorKey) -> Known<Link<Person>> {
        Ok(link(memory::base(who(actor))))
    }

    fn class(&self, person: Link<Person>) -> Known<Option<Link<Class>>> {
        Ok(some(memory::class(person.id.0), link))
    }

    fn level_of_base(&self, person: Link<Person>) -> Known<u16> {
        Ok(facts_of::base_level(person.id.0))
    }

    fn race(&self, actor: ActorKey) -> Known<Option<Link<Race>>> {
        Ok(some(memory::race(memory::base(who(actor))), link))
    }

    fn level(&self, actor: ActorKey) -> Known<u16> {
        Ok(facts_of::level(who(actor)))
    }

    fn value(&self, of: ReferenceKey, value: Link<ActorValue>) -> Known<f32> {
        Ok(facts_of::value(id(of), value.id.0))
    }

    fn rule(&self, value: Link<ActorValue>) -> Known<ValueRule> {
        let value = value.id.0;
        let has = |bit| facts::below(0x16c, value, bit, 3) == 0;
        let kind = match memory::value_kind(value) {
            _ if value == HEALTH => ValueKind::Health,
            5 => ValueKind::Condition,
            _ => ValueKind::Other,
        };
        Ok(ValueRule {
            choices: has(0).then(|| memory::choices(value)),
            is_locked: has(1),
            can_damage_raise: has(2),
            kind,
        })
    }

    fn ignores_crippled_limbs(&self, actor: ActorKey) -> Known<bool> {
        Ok(facts_of::value(who(actor), IGNORES_CRIPPLED) != 0.0)
    }

    fn invisibility(&self, actor: ActorKey) -> Known<f32> {
        Ok(facts_of::value(who(actor), INVISIBILITY).clamp(0.0, 1.0))
    }

    fn strengths_of_invisibility(&self) -> Known<[f32; 2]> {
        Ok(facts_of::strengths())
    }

    fn is_dead(&self, actor: ActorKey) -> Known<bool> {
        Ok(facts_of::is_dead(who(actor)))
    }

    fn is_invulnerable(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_INVULNERABLE, actor)
    }

    fn is_bleeding_out(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::life(who(actor)) == 7)
    }

    fn is_unconscious(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::life(who(actor)) == 3)
    }

    fn bursts(&self, actor: ActorKey) -> Known<Option<Link<ActorValue>>> {
        Ok(facts_of::bursts(who(actor)).map(link))
    }

    fn is_knocked_down(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_KNOCKED_DOWN, actor)
    }

    fn can_move(&self, actor: ActorKey) -> Known<bool> {
        about(key::CAN_MOVE, actor)
    }

    fn is_child(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_CHILD, actor)
    }

    fn is_processed(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::has_process(who(actor)))
    }

    fn is_near(&self, actor: ActorKey) -> Known<bool> {
        Ok(facts::below(key::IS_FAR, who(actor), 0, 2) == 0)
    }

    fn near(&self) -> Known<Vec<ActorKey>> {
        Ok(memory::processed(0).into_iter().map(actor).collect())
    }

    fn all_processed(&self) -> Known<Vec<ActorKey>> {
        Ok((0..4).flat_map(memory::processed).map(actor).collect())
    }

    fn is_active(&self, actor: ActorKey) -> Known<bool> {
        let actor = who(actor);
        let was_active = memory::flag(ACTOR_FLAGS, actor, 1);
        Ok(self.active.filter(|&(changed, _)| changed == actor).map_or(was_active, |(_, is_active)| is_active))
    }

    fn is_cell_loaded(&self, of: ReferenceKey) -> Known<bool> {
        Ok(facts_of::is_cell_loaded(id(of)))
    }

    fn has_model(&self, what: ReferenceKey) -> Known<bool> {
        Ok(facts_of::has_model(id(what)))
    }

    fn has_physics(&self, what: ReferenceKey) -> Known<bool> {
        Ok(facts::whether(key::HAS_PHYSICS, id(what), 0))
    }

    fn is_player_asleep(&self) -> Known<bool> {
        Ok(facts::whether(key::IS_ASLEEP, 0, 0))
    }

    fn is_in_combat(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::fights(who(actor)))
    }

    fn fights(&self, actor: ActorKey, other: ActorKey) -> Known<bool> {
        Ok(memory::fights(who(actor)) && facts::whether(key::FIGHTS, who(actor), who(other)))
    }

    fn is_hostile_to_player(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_HOSTILE, actor)
    }

    fn is_guard(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::is_guard(who(actor)))
    }

    fn is_combatant(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_COMBATANT, actor)
    }

    fn is_talking(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_TALKING, actor)
    }

    fn has_spell_of_package(&self, actor: ActorKey) -> Known<bool> {
        const AT_ONCE: u32 = 4;
        Ok(facts::whether(key::PACKAGE_SPELL, who(actor), 0) && facts_of::can_cast(who(actor), AT_ONCE))
    }

    fn is_target_in_vats(&self, what: ReferenceKey) -> Known<bool> {
        Ok(facts_of::is_target(memory::base(id(what))))
    }

    fn can_be_target(&self, what: ReferenceKey) -> Known<bool> {
        Ok(facts::bits(memory::FLAGS, id(what), 0) >> 24 & 1 != 0)
    }

    fn member_near(&self, faction: Link<Faction>) -> Known<Option<ActorKey>> {
        Ok(some(facts_of::member_near(faction.id.0), actor))
    }

    fn crime_faction(&self, actor: ActorKey) -> Known<Option<Link<Faction>>> {
        Ok(some(facts_of::crime_faction(who(actor)), link))
    }

    fn bounty(&self, faction: Link<Faction>) -> Known<u32> {
        Ok(facts::below(key::BOUNTY, faction.id.0, notes::done(), 1000))
    }

    fn is_arrested(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_ARRESTED, actor)
    }

    fn relationship(&self, people: [Link<Person>; 2]) -> Known<Level> {
        Ok(facts_of::relationship(people.map(|person| person.id.0)))
    }

    fn wears(&self, actor: ActorKey, what: FormId) -> Known<bool> {
        Ok(facts_of::wears(who(actor), what.0))
    }

    fn has_worth(&self, base: FormId) -> Known<bool> {
        Ok(facts_of::has_worth(base.0))
    }

    fn is_teammate(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::flag(ACTOR_FLAGS, who(actor), 26))
    }

    fn carried(&self, by: ReferenceKey, what: FormId) -> Known<u32> {
        Ok(memory::carried(id(by), what.0))
    }

    fn things_meant(&self, _: ReferenceKey, form: FormId) -> Known<Vec<FormId>> {
        Ok(vec![form])
    }

    fn can_hold(&self, list: FormId, kind: Tag) -> Known<Option<bool>> {
        let is_list =
            [more::LEVELED_ITEMS, more::LEVELED_PEOPLE, more::LEVELED_SPELLS].contains(&facts::kind_of(list.0));
        let kind = TAGS.iter().find(|(_, tag)| *tag == kind).unwrap().0;
        Ok(is_list.then(|| facts_of::can_hold(list.0, kind)))
    }

    fn kind_of_magic(&self, spell: FormId) -> Known<Option<SpellKind>> {
        use SpellKind::*;
        /// By the numbers of the game.
        const KINDS: [SpellKind; 12] = [
            Spell,
            Disease,
            Power,
            LesserPower,
            Ability,
            Poison,
            Enchantment,
            Potion,
            Wortcraft,
            LeveledSpell,
            Addiction,
            VoicePower,
        ];
        Ok(Some(KINDS[facts_of::magic_kind(spell.0) as usize]))
    }

    fn can_cast_with(&self, what: ReferenceKey, source: u32) -> Known<bool> {
        Ok(facts_of::can_cast(id(what), source))
    }

    fn perk_rank(&self, actor: ActorKey, perk: Link<Perk>) -> Known<u8> {
        Ok(facts_of::perk_rank(who(actor), perk.id.0))
    }

    fn look_of_magic(&self, effect: Link<MagicEffect>) -> Known<Look> {
        let visuals = memory::visuals(effect.id.0);
        let [model, shader] = memory::look(if visuals == 0 { effect.id.0 } else { visuals });
        Ok(Look { model: some(model, link), shader: some(shader, FormId), ..Look::default() })
    }

    fn look_of_effect(&self, effect: Link<ReferenceEffect>) -> Known<Look> {
        let [model, shader] = memory::look(effect.id.0);
        let flags = memory::effect_flags(effect.id.0);
        let hangs = Hanging { is_on_camera: flags & 2 != 0, turns_with_object: flags & 4 != 0 };
        Ok(Look { model: some(model, link), shader: some(shader, FormId), faces_target: flags & 1 != 0, hangs })
    }

    fn has_package(&self, actor: ActorKey, package: Link<Package>) -> Known<bool> {
        Ok([0, 1].iter().any(|&which| facts_of::package(who(actor), which) == package.id.0))
    }

    fn kind_of_package(&self, package: Link<Package>) -> Known<Option<Kind>> {
        Ok(Some(match memory::package_kind(package.id.0) {
            1 => Kind::Follow,
            2 => Kind::Escort,
            7 => Kind::Accompany,
            _ => Kind::Sandbox,
        }))
    }

    fn is_about_player(&self, actor: ActorKey) -> Known<bool> {
        Ok(facts_of::target(who(actor)) == facts::PLAYER)
    }

    fn is_follower(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_FOLLOWER, actor)
    }

    fn followers(&self) -> Known<i32> {
        Ok(facts::below(key::FOLLOWERS, 0, 0, 4) as i32)
    }

    fn most_followers(&self) -> Known<i32> {
        Ok(MOST_FOLLOWERS)
    }

    fn can_be_mounted(&self, actor: ActorKey) -> Known<bool> {
        Ok(memory::can_be_mounted(who(actor)))
    }

    fn is_mounted(&self, actor: ActorKey) -> Known<bool> {
        about(key::IS_MOUNTED, actor)
    }

    fn idle_named(&self, name: &str) -> Known<Option<Link<Idle>>> {
        Ok(some(facts_of::idle(name), link))
    }

    fn has_behavior(&self, what: ReferenceKey) -> Known<bool> {
        Ok(facts_of::has_behavior(id(what)))
    }

    fn is_variable_driven(&self, of: ReferenceKey, name: &str) -> Known<bool> {
        Ok(facts::whether(key::IS_DRIVEN, id(of), hash(name)))
    }

    fn is_game_running(&self) -> Known<bool> {
        Ok(memory::is_game_running())
    }

    fn quest(&self, quest: Link<Quest>) -> Known<QuestNow> {
        let quest = quest.id.0;
        let has = |bit: u16| memory::quest_flags(quest) >> bit & 1 != 0;
        let stages = memory::stages(quest).into_iter();
        Ok(QuestNow {
            is_enabled: has(0),
            waits_for_stage: has(7),
            starts_with_event: memory::starts_with_event(quest),
            starts_with_game: has(4),
            stage: memory::stage(quest),
            stages: stages
                .map(|(number, entries, is_done)| StageNow { number, entries: entries as usize, is_done })
                .collect(),
        })
    }

    fn is_completed(&self, quest: Link<Quest>) -> Known<bool> {
        Ok(memory::quest_flags(quest.id.0) >> 1 & 1 != 0)
    }

    fn objective(&self, quest: Link<Quest>, number: u16) -> Known<Option<ObjectiveState>> {
        let has_it = memory::OBJECTIVES.contains(&number);
        Ok(has_it.then(|| STATES[memory::objective(quest.id.0, number) as usize]))
    }

    fn objectives(&self, quest: Link<Quest>) -> Known<Vec<ObjectiveNow>> {
        let now = |&number: &u16| ObjectiveNow {
            quest,
            instance: 0,
            number,
            text: facts_of::objective_text(quest.id.0, number, 0),
            state: STATES[memory::objective(quest.id.0, number) as usize],
        };
        Ok(memory::OBJECTIVES.iter().map(now).collect())
    }

    fn known_objectives(&self) -> Known<Vec<ObjectiveNow>> {
        let now = |(quest, number, instance, state): (u32, u16, u32, u32)| ObjectiveNow {
            quest: link(quest),
            instance,
            number,
            text: facts_of::objective_text(quest, number, instance),
            state: STATES[state as usize],
        };
        Ok(memory::known_objectives().into_iter().map(now).collect())
    }

    fn quest_title(&self, quest: Link<Quest>, instance: u32) -> Known<String> {
        Ok(facts_of::quest_title(quest.id.0, instance))
    }

    fn instance(&self, quest: Link<Quest>) -> Known<u32> {
        Ok(memory::instance(quest.id.0))
    }

    fn global(&self, variable: Link<Global>) -> Known<f32> {
        Ok(facts::real(0x30, variable.id.0, 0))
    }

    fn is_talking_activator(&self, base: FormId) -> Known<bool> {
        Ok(facts::kind_of(base.0) == kind::TALKING_ACTIVATOR)
    }
}
