//! What the running game knows and can do for commands about people.

use std::mem;

use f4_ai::{
    life::LifeState,
    values::{ActorValues, Known as KnownValue},
};
use f4_core::{name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    added::can_be_in,
    class::Class,
    effect::ReferenceEffect,
    faction::Faction,
    global::Global,
    idle::Idle,
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    magic::{MagicEffect, SpellKind},
    perk::Perk,
    person::{Person, PersonStats},
    quest::Quest,
    race::Race,
};
use f4_world::{
    ActorKey, Reference, ReferenceKey,
    actor::{Actor, CrimeFaction},
    ownership::Owner,
};

use super::{
    Deed, Known, NotThereYet, Society,
    deeds::{Hanging, Look, ObjectiveNow, QuestNow, StageNow, ValueKind, ValueRule},
};
use crate::{
    Engine,
    commands::{
        Running,
        answers::{Knowledge, is_item},
    },
    crime::law::{Consequence, Law},
    factions::{Factions, LEFT, relationships::Level},
    inventory::{Held, Inventory, Stack},
    people::{Somebody, Unknown},
    quests::{
        ObjectiveState, Quests, State, Surroundings, World,
        event::{Event, EventKind, Told},
        flags::QuestFlags,
    },
    scripts::reference::values::choices,
};

/// Parts of the game that commands about people change, and that are not in [`Engine`] yet. Whoever keeps one lends it
/// here. Without it, its commands say that they are not there yet.
#[derive(Default)]
pub struct Parts<'g> {
    /// What the game remembers about crimes.
    pub law: Option<&'g mut Law>,
    /// The quests.
    pub quests: Option<QuestsNow<'g>>,
}

/// The quests, with what they need to go on.
pub struct QuestsNow<'g> {
    /// The quests.
    pub quests: &'g mut Quests,
    /// What they ask the rest of the game.
    pub world: &'g mut dyn World,
    /// Dice.
    pub random: &'g mut Random,
}

impl QuestsNow<'_> {
    /// A quest with its record.
    fn both<'f>(&self, quest: Link<Quest>, forms: &'f Forms) -> Known<(&State, &'f Quest)> {
        let found = self.quests.get(quest.id).zip(forms.get(quest));
        found.map(|(state, record)| (state, &record.data)).ok_or(NotThereYet)
    }

    /// Does something to the quests, with what they need.
    fn change<T>(&mut self, forms: &Forms, change: impl FnOnce(&mut Quests, &mut Surroundings<'_>) -> T) -> T {
        change(self.quests, &mut Surroundings { forms, world: self.world, random: self.random })
    }
}

impl<'g> Running<'g> {
    fn quests(&self) -> Known<&QuestsNow<'g>> {
        self.people_parts.quests.as_ref().ok_or(NotThereYet)
    }

    /// Who somebody is, with what they take from others.
    fn record(&self, who: ActorKey) -> Known<&Form<Person>> {
        self.engine.person(who).ok_or(NotThereYet)
    }

    /// A person as they are for everybody who is made from them.
    fn base_person(&self, person: Link<Person>) -> Known<&Person> {
        self.engine.people.bases.get(person.id).map(|person| &person.data).ok_or(NotThereYet)
    }

    /// Changes a person for everybody who is made from them.
    fn change_person(&mut self, person: Link<Person>, change: impl Fn(&mut Person)) -> Known<bool> {
        if self.engine.change_base(person, |person| change(&mut person.data)) { Ok(true) } else { Err(NotThereYet) }
    }

    /// Changes the factions of somebody.
    fn change_factions(
        &mut self,
        who: ActorKey,
        change: impl FnOnce(&mut Factions, &Form<Person>, &mut Actor, &Forms),
    ) -> Known<bool> {
        let Engine { forms, references, people, .. } = &mut *self.engine;
        // Taken out of its place, so that the person can be looked at meanwhile.
        let mut factions = mem::take(&mut people.factions);
        let changed = people.person(who, references).cloned().ok_or(NotThereYet).and_then(|person| {
            let actor = references.extra.actors.entry(who).ok_or(NotThereYet)?.or_default();
            change(&mut factions, &person, actor, forms);
            Ok(true)
        });
        people.factions = factions;
        changed
    }

    /// Does something to the quests. Nothing happens to one that no plugin has.
    fn change_quests(&mut self, change: impl FnOnce(&mut Quests, &mut Surroundings<'_>)) -> Known<bool> {
        let quests = self.people_parts.quests.as_mut().ok_or(NotThereYet)?;
        quests.change(&self.engine.forms, change);
        Ok(true)
    }

    fn do_to_quest(&mut self, deed: &Deed) -> Option<Known<bool>> {
        Some(match *deed {
            Deed::StartQuest(quest) => self.change_quests(|quests, with| {
                quests.start_now(quest.id, with);
            }),
            Deed::StopQuest(quest) => self.change_quests(|quests, _| quests.stop(quest.id)),
            Deed::SetStage { quest, stage } => self.change_quests(|quests, with| {
                quests.set_stage(quest.id, stage, with);
            }),
            Deed::CompleteQuest(quest) => self.change_quests(|quests, with| quests.complete_quest(quest.id, with)),
            Deed::SetObjective { quest, objective, to } => {
                self.change_quests(|quests, with| quests.set_objective(quest.id, objective, to, with))
            }
            Deed::CompleteObjectives(quest) => {
                self.change_quests(|quests, with| quests.complete_objectives(quest.id, with))
            }
            Deed::FailObjectives(quest) => self.change_quests(|quests, with| quests.fail_objectives(quest.id, with)),
            Deed::UpdateQuestText { quest, variable } => {
                match (self.people_parts.quests.as_mut(), variable) {
                    (Some(quests), Some(variable)) => Ok(quests
                        .change(&self.engine.forms, |quests, with| quests.update_value(quest.id, variable.id, with))),
                    (Some(_), None) => Ok(false),
                    (None, _) => Err(NotThereYet),
                }
            }
            _ => return None,
        })
    }

    fn do_to_member(&mut self, deed: &Deed) -> Option<Known<bool>> {
        /// The rank of somebody who joins a faction because it hears of crimes against them.
        const FIRST_RANK: i8 = 1;

        Some(match *deed {
            Deed::JoinFaction { who, faction, rank } => self.change_factions(who, |factions, person, actor, forms| {
                factions.join(person, actor, faction, rank, forms);
            }),
            Deed::SetFactionRank { who, faction, rank } => {
                self.change_factions(who, |factions, person, actor, forms| {
                    factions.set_rank(person, actor, faction, rank, forms);
                })
            }
            Deed::ChangeFactionRank { who, faction, by } => {
                self.change_factions(who, |factions, person, actor, forms| {
                    factions.change_rank(person, actor, faction, by, forms);
                })
            }
            Deed::LeaveFaction { who, faction } => self.change_factions(who, |factions, person, actor, forms| {
                factions.leave(person, actor, faction, forms);
            }),
            Deed::LeaveAllFactions(who) => self.change_factions(who, |factions, person, actor, forms| {
                for faction in factions.member(person, Some(actor)).factions() {
                    factions.set_rank(person, actor, faction, LEFT, forms);
                }
            }),
            Deed::SetCrimeFaction { who, faction } => self.change_factions(who, |factions, person, actor, forms| {
                let hears = forms.get(faction).is_some_and(|faction| faction.data.flags & Faction::TRACKS_CRIME != 0);
                if hears {
                    if !factions.member(person, Some(actor)).is_in(faction) {
                        factions.join(person, actor, faction, FIRST_RANK, forms);
                    }
                    actor.crime_faction = CrimeFaction::Other(faction);
                }
            }),
            _ => return None,
        })
    }

    /// Values, levels and classes.
    fn do_to_values(&mut self, deed: &Deed) -> Option<Known<bool>> {
        let engine = &mut *self.engine;
        Some(match *deed {
            Deed::SetValue { of, value, to } => changed(engine, of, |values| values.set_base(value, to)),
            Deed::ChangeValue { of, layer, value, by } => {
                changed(engine, of, |values| values.change(layer, value, by, None))
            }
            Deed::RestoreValue { of, value, by } => changed(engine, of, |values| values.restore(value, by)),
            Deed::ForgetValues(who) => changed(engine, who.into(), |values| values.forget_bases()),
            Deed::SetPlayersLevel(level) => {
                engine.set_player_level(level);
                Ok(true)
            }
            Deed::RaisePlayerTo(level) => engine.raise_player_to(level).map(|()| true).map_err(|Unknown| NotThereYet),
            Deed::UpdatePlayersLevel => engine.update_player_level().map(|()| true).map_err(|Unknown| NotThereYet),
            Deed::SetLevel { person, level } => self.change_person(person, |person| person.stats.level = level),
            Deed::FollowPlayersLevel(person) => {
                self.change_person(person, |person| person.stats.flags |= PersonStats::DEPENDS_ON_PLAYER)
            }
            Deed::SetLeastLevel { person, level } => {
                self.change_person(person, |person| person.stats.least_level = level)
            }
            Deed::SetHighestLevel { person, level } => {
                self.change_person(person, |person| person.stats.highest_level = level)
            }
            Deed::SetClass { person, class } => self.change_person(person, |person| person.class = class),
            _ => return None,
        })
    }

    /// Life, and its end.
    fn do_to_life(&mut self, deed: &Deed) -> Option<Known<bool>> {
        let flag = |person: &mut Person, flag, is_set| {
            let others = person.stats.flags & !flag;
            person.stats.flags = if is_set { others | flag } else { others };
        };
        let engine = &mut *self.engine;
        match *deed {
            Deed::DieWithoutHealth(who) => engine.die_without_health(who, None),
            Deed::EndBleedout(who) => engine.end_bleedout(who),
            Deed::Kill { who, killer } => engine.kill(who, killer),
            // A body that is seen has to be made anew, and nobody makes bodies yet.
            Deed::Resurrect { who, is_seen: false } => engine.resurrect(who),
            Deed::SetStaysDown { who, stays_down } => engine.set_needs_help(who, stays_down),
            Deed::SetUnconscious { who, is_unconscious } => engine.set_unconscious(who, is_unconscious),
            Deed::SetRestrained { who, is_restrained } => engine.set_restrained(who, is_restrained),
            Deed::SetEssential { person, is_essential } => {
                return Some(
                    self.change_person(person, |person| flag(person, PersonStats::IS_ESSENTIAL, is_essential)),
                );
            }
            Deed::SetProtected { person, is_protected } => {
                return Some(
                    self.change_person(person, |person| flag(person, PersonStats::IS_PROTECTED, is_protected)),
                );
            }
            _ => return None,
        }
        Some(Ok(true))
    }

    /// Things that people and containers have, and leveled lists.
    fn do_to_things(&mut self, deed: &Deed) -> Option<Known<bool>> {
        let engine = &mut *self.engine;
        let can = |done: bool| if done { Ok(true) } else { Err(NotThereYet) };
        Some(match *deed {
            Deed::AddItems { to, what, count, is_silent: _ } => {
                let Ok(count) = u32::try_from(count) else { return Some(Ok(true)) };
                let listed = engine.forms.lists.get(what);
                let all = match listed {
                    Some(list) => list.data.forms.iter().copied().flatten().map(|form| form.id).collect(),
                    None => vec![what],
                };
                can(engine.can_hold_items(to) && all.into_iter().all(|what| engine.give_items(to, what, count)))
            }
            Deed::AddOne { to, what } => can(engine.give_items(to.into(), what, 1)),
            Deed::RemoveItems { from, what, count } => {
                can(engine.remove_items(from, what, u32::try_from(count).unwrap_or_default()))
            }
            Deed::ResetItems(what) => can(engine.refill_items(what, false)),
            Deed::MoveAllItems { from, to, keeps_owners } => can(engine.move_all_items(from, to, keeps_owners)),
            Deed::AddToList { list, what, level, count } => {
                let added = engine.people.added.add(&engine.forms, list, what, level, count);
                Ok(added.is_ok())
            }
            Deed::RevertList(list) => {
                engine.people.added.clear(list);
                Ok(true)
            }
            _ => return None,
        })
    }

    /// Spells and perks that people have.
    fn do_to_magic(&mut self, deed: &Deed) -> Option<Known<bool>> {
        let engine = &mut *self.engine;
        Some(match *deed {
            Deed::AddSpell { who, spell } => Ok(engine.add_spell(who, Link::new(spell))),
            Deed::RemoveSpell { who, spell } => Ok(engine.remove_spell(who, Link::new(spell))),
            Deed::AddPerk { who, perk } => {
                engine.add_perk(who, perk, None);
                Ok(true)
            }
            Deed::RemovePerk { who, perk } => {
                engine.remove_perk(who, perk);
                Ok(true)
            }
            _ => return None,
        })
    }

    fn do_to_others(&mut self, deed: &Deed) -> Known<bool> {
        let Engine { references, forms, cells, .. } = &mut *self.engine;
        match *deed {
            Deed::SetOwner { what, owner } => references.set_owner(what, owner),
            Deed::SetOwnerOfCell { cell, owner } => {
                let record = forms.get(cell).ok_or(NotThereYet)?;
                cells.states.get_or_add(record).ownership.owner = Some(Owner { who: owner, is_no_crime: false });
            }
            Deed::SetGhost { who, is_ghost } => {
                if let Some(entry) = references.extra.actors.entry(who) {
                    entry.or_default().is_ghost = is_ghost;
                }
            }
            Deed::SetRelationship { people, level } => {
                self.engine.people.relationships.set_level(people.map(|person| person.id), level);
            }
            // Nobody keeps what they think of others, or where markers of quests lead. Both are worked out when asked for.
            Deed::ForgetAttitudeTo { .. } | Deed::UpdateQuestTargets(_) => {}
            Deed::TellRelationship { people, before, now } => {
                let people = people.map(|who| Told::Form(references.get(who.into()).map(Reference::id)));
                let ranks = [before, now].map(|level| Told::Number(level.rank()));
                let quests = self.people_parts.quests.as_mut().ok_or(NotThereYet)?;
                let kind = EventKind::named(*b"CHRR").ok_or(NotThereYet)?;
                quests.quests.tell(Event { kind, told: [people, ranks].concat() });
            }
            Deed::SetBounty { faction, caps } => {
                let law = self.people_parts.law.as_mut().ok_or(NotThereYet)?;
                let change = law.bounties.set(faction, false, caps);
                law.consequences.push(Consequence::Bounty(change));
            }
            Deed::ChangeBounty { faction, is_violent, caps } => {
                let law = self.people_parts.law.as_mut().ok_or(NotThereYet)?;
                let change = law.bounties.add(faction, is_violent, caps);
                law.consequences.push(Consequence::Bounty(change));
            }
            // Whoever builds a part of the game writes a line for what it can do. Quests could be reset, but nobody
            // can begin them again after that, so this waits too.
            _ => return Err(NotThereYet),
        }
        Ok(true)
    }
}

/// Changes the values of somebody. Things have some too, which nobody keeps yet.
fn changed(
    engine: &mut Engine,
    of: ReferenceKey,
    change: impl FnOnce(&mut ActorValues<'_, Somebody<'_>>),
) -> Known<bool> {
    let who = engine.references.actor(of).ok_or(NotThereYet)?;
    engine.change_values(who, change).map(|()| true).map_err(|Unknown| NotThereYet)
}

impl Society for Running<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.engine.references.key(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.engine.references.actor(reference)
    }

    fn reference_of(&self, actor: ActorKey) -> ReferenceKey {
        actor.into()
    }

    fn id(&self, reference: ReferenceKey) -> FormId {
        self.engine.references.get(reference).map(Reference::id).unwrap_or_default()
    }

    fn base(&self, reference: ReferenceKey) -> Option<FormId> {
        Knowledge::base(self, reference)
    }

    fn name(&self, form: FormId) -> String {
        Knowledge::name(self, form)
    }

    fn name_of_base(&self, reference: ReferenceKey) -> String {
        Knowledge::base(self, reference).map_or_else(String::new, |base| Knowledge::name(self, base))
    }

    fn is_disabled(&self, reference: ReferenceKey) -> bool {
        self.engine.references.get(reference).is_some_and(Reference::is_disabled)
    }

    fn is_deleted(&self, reference: ReferenceKey) -> bool {
        // What is taken out of the game is not in the world any more.
        self.engine.references.get(reference).is_none()
    }

    fn print(&mut self, line: String) {
        self.lines.push(line);
    }

    fn do_deed(&mut self, deed: Deed) -> Known<bool> {
        let done = self.do_to_quest(&deed).or_else(|| self.do_to_member(&deed));
        let done = done.or_else(|| self.do_to_values(&deed)).or_else(|| self.do_to_life(&deed));
        let done = done.or_else(|| self.do_to_things(&deed)).or_else(|| self.do_to_magic(&deed));
        done.unwrap_or_else(|| self.do_to_others(&deed))
    }

    fn player(&self) -> Known<ActorKey> {
        let player = self.engine.references.key(Self::PLAYER).ok_or(NotThereYet)?;
        self.engine.references.actor(player).ok_or(NotThereYet)
    }

    fn person(&self, who: ActorKey) -> Known<Link<Person>> {
        self.record(who).map(|record| Link::new(record.id))
    }

    fn class(&self, person: Link<Person>) -> Known<Option<Link<Class>>> {
        self.base_person(person).map(|person| person.class)
    }

    fn level_of_base(&self, person: Link<Person>) -> Known<u16> {
        self.base_person(person).map(|person| person.stats.level)
    }

    fn race(&self, who: ActorKey) -> Known<Option<Link<Race>>> {
        self.record(who).map(|person| person.data.race)
    }

    fn level(&self, who: ActorKey) -> Known<u16> {
        self.engine.level(who).ok_or(NotThereYet)
    }

    fn value(&self, of: ReferenceKey, value: Link<ActorValue>) -> Known<f32> {
        // Things have values too, and nobody keeps those yet.
        let who = self.engine.references.actor(of).ok_or(NotThereYet)?;
        self.engine.value(who, value).ok_or(NotThereYet)
    }

    fn ignores_crippled_limbs(&self, who: ActorKey) -> Known<bool> {
        Ok(Society::value(self, who.into(), KnownValue::IgnoreCrippledLimbs.link())? != 0.0)
    }

    fn is_dead(&self, who: ActorKey) -> Known<bool> {
        self.record(who).map(|_| self.engine.is_dead(who))
    }

    fn is_bleeding_out(&self, who: ActorKey) -> Known<bool> {
        self.record(who).map(|_| self.engine.life(who) == LifeState::EssentialDown)
    }

    fn is_unconscious(&self, who: ActorKey) -> Known<bool> {
        self.record(who).map(|_| self.engine.life(who) == LifeState::Unconscious)
    }

    fn is_invulnerable(&self, who: ActorKey) -> Known<bool> {
        self.engine.is_invulnerable(who).ok_or(NotThereYet)
    }

    fn bursts(&self, who: ActorKey) -> Known<Option<Link<ActorValue>>> {
        self.record(who)?;
        // Nobody can blow up a body yet, so that this has to be known before anything else happens.
        if self.engine.condition_of_bursting_torso(who).is_some() { Err(NotThereYet) } else { Ok(None) }
    }

    fn has_model(&self, _: ReferenceKey) -> Known<bool> {
        // Whoever draws people keeps their models, and nothing in the state of the game has one.
        Ok(false)
    }

    fn is_child(&self, who: ActorKey) -> Known<bool> {
        self.engine.is_child(who).ok_or(NotThereYet)
    }

    fn is_cell_loaded(&self, of: ReferenceKey) -> Known<bool> {
        Ok(self.engine.is_cell_loaded(of))
    }

    fn wears(&self, who: ActorKey, what: FormId) -> Known<bool> {
        self.record(who)?;
        let held = self.engine.inventories.get(who.into()).and_then(|inventory| inventory.get(what));
        Ok(held.is_some_and(|held| held.stacks().iter().any(Stack::is_worn)))
    }

    fn carried(&self, by: ReferenceKey, what: FormId) -> Known<u32> {
        self.engine.count_items(by, what).ok_or(NotThereYet)
    }

    fn things_meant(&self, of: ReferenceKey, form: FormId) -> Known<Vec<FormId>> {
        let forms = &self.engine.forms;
        if let Some(list) = forms.lists.get(form) {
            return Ok(list.data.forms.iter().copied().flatten().map(|form| form.id).collect());
        }
        if forms.leveled_items.get(form).is_some() {
            let held = self.engine.inventories.get(of).map_or(&[][..], Inventory::held);
            let is_from = |stack: &Stack| stack.particulars.item.leveled_list == Some(form);
            let found = held.iter().find(|held| held.stacks().iter().any(is_from));
            return Ok(found.map(Held::object).into_iter().collect());
        }
        Ok(Some(form).filter(|&form| forms.type_of(form).is_some_and(is_item)).into_iter().collect())
    }

    fn can_hold(&self, list: FormId, kind: Tag) -> Known<Option<bool>> {
        let list = self.engine.forms.type_of(list);
        let is_leveled = |list: &Tag| [LeveledItem::TAG, LeveledCharacter::TAG, LeveledSpell::TAG].contains(list);
        Ok(list.filter(is_leveled).map(|list| can_be_in(kind, list)))
    }

    fn perk_rank(&self, who: ActorKey, perk: Link<Perk>) -> Known<u8> {
        self.record(who).map(|_| self.engine.perk_rank(who, perk))
    }

    fn rule(&self, value: Link<ActorValue>) -> Known<ValueRule> {
        /// The value stands for one of several things, and is a whole number.
        const IS_CHOICE: u32 = 1 << 2;
        /// Neither scripts nor the console may change it.
        const IS_LOCKED: u32 = 1 << 3;
        /// Damage that is less than 0 raises it. For all others, damage of any sign takes from them.
        const CAN_DAMAGE_RAISE: u32 = 1 << 26;

        let record = &self.engine.forms.get(value).ok_or(NotThereYet)?.data;
        Ok(ValueRule {
            choices: (record.flags & IS_CHOICE != 0).then(|| choices(value.id)),
            is_locked: record.flags & IS_LOCKED != 0,
            can_damage_raise: record.flags & CAN_DAMAGE_RAISE != 0,
            kind: match record.kind {
                _ if KnownValue::Health.link() == value => ValueKind::Health,
                ActorValueKind::Condition => ValueKind::Condition,
                _ => ValueKind::Other,
            },
        })
    }

    fn crime_faction(&self, who: ActorKey) -> Known<Option<Link<Faction>>> {
        Ok(self.engine.member(who).ok_or(NotThereYet)?.crime_faction())
    }

    fn bounty(&self, faction: Link<Faction>) -> Known<u32> {
        let law = self.people_parts.law.as_deref().ok_or(NotThereYet)?;
        Ok(law.bounties.bounty(faction).total())
    }

    fn relationship(&self, people: [Link<Person>; 2]) -> Known<Level> {
        Ok(self.engine.people.relationships.level(people.map(|person| person.id)))
    }

    fn kind_of_magic(&self, spell: FormId) -> Known<Option<SpellKind>> {
        Ok(self.engine.forms.spells.get(spell).and_then(|spell| spell.data.kind))
    }

    fn look_of_magic(&self, effect: Link<MagicEffect>) -> Known<Look> {
        let effect = &self.engine.forms.get(effect).ok_or(NotThereYet)?.data;
        match effect.hit_visuals {
            // Where a model hangs is only looked at for a visual effect by itself.
            Some(visuals) => {
                self.look_of_effect(visuals).map(|Look { model, shader, .. }| Look { model, shader, ..Look::default() })
            }
            None => {
                Ok(Look { model: effect.hit_art, shader: effect.hit_shader.map(|shader| shader.id), ..Look::default() })
            }
        }
    }

    fn look_of_effect(&self, effect: Link<ReferenceEffect>) -> Known<Look> {
        let effect = &self.engine.forms.get(effect).ok_or(NotThereYet)?.data;
        let hangs = Hanging { is_on_camera: effect.is_on_camera, turns_with_object: effect.turns_with_object };
        let shader = effect.shader.map(|shader| shader.id);
        Ok(Look { model: effect.art, shader, faces_target: effect.faces_target, hangs })
    }

    fn idle_named(&self, name: &str) -> Known<Option<Link<Idle>>> {
        let form = self.engine.forms.named(Name::new(name));
        Ok(form.filter(|&form| self.engine.forms.type_of(form) == Some(Idle::TAG)).map(Link::new))
    }

    fn is_game_running(&self) -> Known<bool> {
        // There is no main menu yet: whoever is in the world plays.
        Ok(self.engine.references.key(Self::PLAYER).is_some())
    }

    fn quest(&self, quest: Link<Quest>) -> Known<QuestNow> {
        let (state, record) = self.quests()?.both(quest, &self.engine.forms)?;
        let stages = record.stages.iter().map(|stage| StageNow {
            number: stage.number,
            entries: stage.entries.len(),
            is_done: state.is_stage_done(record, stage.number),
        });
        Ok(QuestNow {
            is_enabled: state.flags.contains(QuestFlags::ENABLED),
            waits_for_stage: state.flags.contains(QuestFlags::WAITS_FOR_STAGE),
            starts_with_event: record.event.is_some(),
            starts_with_game: state.flags.contains(QuestFlags::STARTS_ENABLED),
            stage: state.stage(),
            stages: stages.collect(),
        })
    }

    fn is_completed(&self, quest: Link<Quest>) -> Known<bool> {
        let (state, _) = self.quests()?.both(quest, &self.engine.forms)?;
        Ok(state.flags.contains(QuestFlags::COMPLETED))
    }

    fn objective(&self, quest: Link<Quest>, number: u16) -> Known<Option<ObjectiveState>> {
        let (state, record) = self.quests()?.both(quest, &self.engine.forms)?;
        Ok(state.objective(record, number))
    }

    fn objectives(&self, quest: Link<Quest>) -> Known<Vec<ObjectiveNow>> {
        let (state, record) = self.quests()?.both(quest, &self.engine.forms)?;
        let now = record.objectives.iter().map(|objective| ObjectiveNow {
            quest,
            instance: 0,
            number: objective.number,
            text: objective.text.clone().unwrap_or_default(),
            state: state.objective(record, objective.number).unwrap_or_default(),
        });
        Ok(now.collect())
    }

    fn known_objectives(&self) -> Known<Vec<ObjectiveNow>> {
        // Their texts have names and values in them, for which one needs to ask the world, and only whoever changes the
        // quests can.
        Err(NotThereYet)
    }

    fn instance(&self, quest: Link<Quest>) -> Known<u32> {
        Ok(self.quests()?.both(quest, &self.engine.forms)?.0.texts().instance())
    }

    fn global(&self, variable: Link<Global>) -> Known<f32> {
        Ok(f4_script::console::World::global(self, variable.id))
    }
}
