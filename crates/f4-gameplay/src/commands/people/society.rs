//! What the running game knows and can do for commands about people.

use f4_ai::values::Known as KnownValue;
use f4_core::{name::Name, random::Random};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    class::Class,
    effect::ReferenceEffect,
    faction::Faction,
    global::Global,
    idle::Idle,
    magic::{MagicEffect, SpellKind},
    person::Person,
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
    commands::{Running, answers::Knowledge},
    crime::law::{Consequence, Law},
    factions::{
        Factions, LEFT,
        relationships::{Level, Relationships},
    },
    quests::{
        ObjectiveState, Quests, State, Surroundings, World,
        event::{Event, EventKind, Told},
        flags::QuestFlags,
    },
};

/// Parts of the game that commands about people change, and that are not in [`Engine`] yet. Whoever keeps one lends it
/// here. Without it, its commands say that they are not there yet.
#[derive(Default)]
pub struct Parts<'g> {
    /// The factions of people of whom there is only one.
    pub factions: Option<&'g mut Factions>,
    /// What people are to each other.
    pub relationships: Option<&'g mut Relationships>,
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
        self.parts.quests.as_ref().ok_or(NotThereYet)
    }

    fn thing_in_world(&self, reference: ReferenceKey) -> Known<&Reference> {
        self.engine.references.get(reference).ok_or(NotThereYet)
    }

    /// The record of somebody who is not one of a list of people.
    fn record(&self, who: ActorKey) -> Known<&Form<Person>> {
        let base = self.thing_in_world(who.into())?.base.ok_or(NotThereYet)?;
        self.engine.forms.people.get(base.id).ok_or(NotThereYet)
    }

    /// The record of a person who has nothing from templates, whose parts would be those of somebody else.
    fn own_record(&self, person: Link<Person>) -> Known<&Person> {
        let record = self.engine.forms.get(person).map(|record| &record.data);
        record.filter(|record| record.stats.from_templates == 0).ok_or(NotThereYet)
    }

    /// Changes the factions of somebody, and notes that they have to be saved.
    fn change_factions(
        &mut self,
        who: ActorKey,
        change: impl FnOnce(&mut Factions, &Form<Person>, &mut Actor, &Forms),
    ) -> Known<bool> {
        let Engine { forms, references, .. } = &mut *self.engine;
        let base = references.get(who.into()).and_then(|thing| thing.base).ok_or(NotThereYet)?;
        let person = forms.people.get(base.id).ok_or(NotThereYet)?;
        let factions = self.parts.factions.as_deref_mut().ok_or(NotThereYet)?;
        let mut actor = references.extra.actors.get(who).cloned().unwrap_or_default();
        change(factions, person, &mut actor, forms);
        references.extra.actors.insert(who, actor);
        Ok(true)
    }

    /// Does something to the quests. Nothing happens to one that no plugin has.
    fn change_quests(&mut self, change: impl FnOnce(&mut Quests, &mut Surroundings<'_>)) -> Known<bool> {
        let quests = self.parts.quests.as_mut().ok_or(NotThereYet)?;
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
                match (self.parts.quests.as_mut(), variable) {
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
                let relationships = self.parts.relationships.as_mut().ok_or(NotThereYet)?;
                relationships.set_level(people.map(|person| person.id), level);
            }
            // Nobody keeps what they think of others.
            Deed::ForgetAttitudeTo { .. } => {}
            Deed::TellRelationship { people, before, now } => {
                let people = people.map(|who| Told::Form(references.get(who.into()).map(Reference::id)));
                let ranks = [before, now].map(|level| Told::Number(level.rank()));
                let quests = self.parts.quests.as_mut().ok_or(NotThereYet)?;
                let kind = EventKind::named(*b"CHRR").ok_or(NotThereYet)?;
                quests.quests.tell(Event { kind, told: [people, ranks].concat() });
            }
            Deed::SetBounty { faction, caps } => {
                let law = self.parts.law.as_mut().ok_or(NotThereYet)?;
                let change = law.bounties.set(faction, false, caps);
                law.consequences.push(Consequence::Bounty(change));
            }
            Deed::ChangeBounty { faction, is_violent, caps } => {
                let law = self.parts.law.as_mut().ok_or(NotThereYet)?;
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
        self.own_record(person).map(|person| person.class)
    }

    fn level_of_base(&self, person: Link<Person>) -> Known<u16> {
        self.own_record(person).map(|person| person.stats.level)
    }

    fn race(&self, who: ActorKey) -> Known<Option<Link<Race>>> {
        self.own_record(self.person(who)?).map(|person| person.race)
    }

    fn rule(&self, value: Link<ActorValue>) -> Known<ValueRule> {
        /// The value stands for one of several things, and is a whole number.
        const IS_CHOICE: u32 = 1 << 2;
        /// Neither scripts nor the console may change it.
        const IS_LOCKED: u32 = 1 << 3;
        /// Damage that is less than 0 raises it. For all others, damage of any sign takes from them.
        const CAN_DAMAGE_RAISE: u32 = 1 << 26;

        let record = &self.engine.forms.get(value).ok_or(NotThereYet)?.data;
        if record.flags & IS_CHOICE != 0 {
            // How many choices there are is nowhere in the plugins.
            return Err(NotThereYet);
        }
        Ok(ValueRule {
            choices: None,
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
        let factions = self.parts.factions.as_deref().ok_or(NotThereYet)?;
        let member = factions.member(self.record(who)?, self.engine.references.extra.actors.get(who));
        Ok(member.crime_faction())
    }

    fn bounty(&self, faction: Link<Faction>) -> Known<u32> {
        let law = self.parts.law.as_deref().ok_or(NotThereYet)?;
        Ok(law.bounties.bounty(faction).total())
    }

    fn relationship(&self, people: [Link<Person>; 2]) -> Known<Level> {
        let relationships = self.parts.relationships.as_deref().ok_or(NotThereYet)?;
        Ok(relationships.level(people.map(|person| person.id)))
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
