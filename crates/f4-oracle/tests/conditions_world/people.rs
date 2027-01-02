//! What the made-up world of `conditions_people` already knows, for the world of this test.

use f4_ai::conditions::Question;
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    faction::Faction,
    keyword::{Keyword, LocationRefType},
    location::Location,
    magic::{Casting, MagicEffect, SpellKind},
    perk::Perk,
    quest::Quest,
};
use f4_gameplay::conditions::people::{
    combat::{AttackStage, Combat, CombatGroup, CombatState},
    crime::{Bounty, Crime, CrimeKind, StolenWorth},
    dialogue::{Conversation, Dialogue, PlayersAnswer},
    equipment::{DrawState, Equipment, EquippedWeapon, GunState, WeaponNow},
    factions::{Factions, Grudges},
    life::{FallState, Life, LifeState, Stagger},
    magic::{Hand, Magic, MagicInWorld},
    movement::{FlightState, InteractionState, Movement, Path, Stance},
    things::{QuestState, Things},
};
use f4_world::{ActorKey, ReferenceKey};

use super::{kinds, place::Place};
use crate::conditions_people::world::World;

/// Lets the other world answer.
macro_rules! as_people {
    ($($subject:ident { $(fn $name:ident($($argument:ident: $type:ty),*) -> $answer:ty;)* })*) => {
        $(impl $subject for Place {
            $(fn $name(&self, $($argument: $type),*) -> $answer {
                <World as $subject>::$name(&self.people, $($argument),*)
            })*
        })*
    };
}

as_people! {
    Things {
        fn lock_level(reference: ReferenceKey) -> Option<i32>;
        fn owner(reference: ReferenceKey) -> Option<ActorKey>;
        fn has_owner(reference: ReferenceKey) -> bool;
        fn is_radio_on() -> bool;
        fn chosen_frequency() -> Option<f32>;
        fn current_frequency() -> f32;
        fn hears_frequency(frequency: f32) -> bool;
        fn is_powered(reference: ReferenceKey) -> bool;
        fn share_power(one: ReferenceKey, other: ReferenceKey) -> bool;
        fn location(reference: ReferenceKey) -> Option<Link<Location>>;
        fn workshops() -> Vec<ReferenceKey>;
        fn is_owned_by_player(workshop: ReferenceKey) -> bool;
        fn quest_state(quest: Link<Quest>) -> QuestState;
        fn is_companion(actor: ActorKey) -> bool;
        fn awaits_command(actor: ActorKey) -> bool;
        fn was_used_by_player(actor: ActorKey) -> bool;
        fn is_angry_with_player(actor: ActorKey) -> bool;
    }
    Life {
        fn life(actor: ActorKey) -> LifeState;
        fn is_dead(actor: ActorKey) -> bool;
        fn is_bleeding_to_death(actor: ActorKey) -> bool;
        fn stays_down(actor: ActorKey) -> bool;
        fn died_at(actor: ActorKey) -> Option<f32>;
        fn hours_passed() -> f32;
        fn last_hit_limb(actor: ActorKey) -> i32;
        fn has_lost_limb(actor: ActorKey, limb: u32) -> bool;
        fn is_essential(actor: ActorKey) -> bool;
        fn is_protected(actor: ActorKey) -> bool;
        fn is_ghost(actor: ActorKey) -> bool;
        fn is_undead(actor: ActorKey) -> bool;
        fn fall(actor: ActorKey) -> FallState;
        fn is_staggered(actor: ActorKey) -> bool;
        fn is_recoiling(actor: ActorKey) -> bool;
        fn stagger(actor: ActorKey) -> Stagger;
        fn deaths(base: Link<Any>) -> u32;
        fn deaths_at(location: Link<Location>, role: Link<LocationRefType>) -> u32;
        fn location_in_alias(question: &Question<'_>, alias: u32) -> Option<Link<Location>>;
    }
    Movement {
        fn stance(actor: ActorKey) -> Stance;
        fn is_swimming(actor: ActorKey) -> bool;
        fn is_running(actor: ActorKey) -> bool;
        fn is_in_power_armor(actor: ActorKey) -> bool;
        fn flight(actor: ActorKey) -> FlightState;
        fn can_fly(actor: ActorKey) -> bool;
        fn can_fly_here(actor: ActorKey) -> bool;
        fn speed(actor: ActorKey) -> f32;
        fn turning(actor: ActorKey) -> f32;
        fn direction(actor: ActorKey) -> Option<f32>;
        fn path(actor: ActorKey) -> Option<Path>;
        fn turns_quickly(actor: ActorKey) -> bool;
        fn interacts_with_world(actor: ActorKey) -> bool;
        fn is_mount(actor: ActorKey) -> bool;
        fn interaction(actor: ActorKey) -> InteractionState;
        fn has_mount_or_rider(actor: ActorKey) -> bool;
        fn mount(actor: ActorKey) -> Option<ActorKey>;
        fn carries_player(actor: ActorKey) -> bool;
        fn players_last_mount() -> Option<ReferenceKey>;
    }
    Combat {
        fn is_in_combat(actor: ActorKey) -> bool;
        fn ignores_combat(actor: ActorKey) -> bool;
        fn combat_state(actor: ActorKey) -> CombatState;
        fn combat_group(actor: ActorKey) -> Option<CombatGroup>;
        fn fights(actor: ActorKey, enemy: ActorKey) -> bool;
        fn was_attacked(actor: ActorKey) -> bool;
        fn is_fleeing(actor: ActorKey) -> bool;
        fn is_hostile_to(actor: ActorKey, other: ActorKey) -> bool;
        fn attacks_on_sight(actor: ActorKey, other: ActorKey) -> bool;
        fn wants_to_help(actor: ActorKey, fighter: ActorKey) -> bool;
        fn attacks_to_kill(actor: ActorKey, other: ActorKey) -> bool;
        fn strength_against(actor: ActorKey, other: ActorKey) -> f32;
        fn has_keyword(actor: ActorKey, keyword: Link<Keyword>) -> bool;
        fn attack_stage(actor: ActorKey) -> AttackStage;
        fn is_attacking(actor: ActorKey) -> bool;
        fn is_power_attacking(actor: ActorKey) -> bool;
        fn is_melee_attacking(actor: ActorKey) -> bool;
        fn attack_kind(actor: ActorKey) -> Option<Option<Link<Keyword>>>;
        fn is_blocking(actor: ActorKey) -> bool;
        fn wants_to_block(actor: ActorKey) -> bool;
        fn hostiles_near_player() -> Vec<ActorKey>;
    }
    Magic {
        fn chosen_spell(actor: ActorKey, source: Hand) -> Option<Link<Any>>;
        fn cast_spell(actor: ActorKey, source: Hand) -> Option<Link<Any>>;
        fn kind_of_spell(spell: Link<Any>) -> Option<SpellKind>;
        fn casting(spell: Link<Any>) -> Option<Casting>;
        fn spell_has_keyword(spell: Link<Any>, keyword: Link<Keyword>) -> bool;
        fn skill_of_spell(spell: Link<Any>) -> Option<Link<ActorValue>>;
        fn perk_of_spell(spell: Link<Any>) -> Option<Link<Perk>>;
        fn magic_in_world(reference: ReferenceKey) -> Option<MagicInWorld>;
        fn has_spell(actor: ActorKey, spell: Link<Any>) -> bool;
        fn has_effect(actor: ActorKey, effect: Link<MagicEffect>) -> bool;
        fn has_effect_with(whose: ReferenceKey, keyword: Link<Keyword>) -> bool;
        fn is_target_of(actor: ActorKey, spell: Link<Any>) -> bool;
        fn has_disease(whose: ReferenceKey) -> bool;
        fn uses_of_spell(actor: ActorKey, spell: Link<Any>) -> f32;
        fn is_casting(actor: ActorKey) -> bool;
        fn is_dual_casting(actor: ActorKey) -> bool;
        fn was_dual_cast(actor: ActorKey) -> bool;
        fn is_commanded(actor: ActorKey) -> bool;
    }
    Factions {
        fn is_in(actor: ActorKey, faction: Link<Faction>) -> bool;
        fn crime_faction(actor: ActorKey) -> Option<Link<Faction>>;
        fn rank(actor: ActorKey, faction: Link<Faction>) -> Option<i8>;
        fn factions_of_base(actor: ActorKey) -> Vec<Link<Faction>>;
        fn rank_of_base(actor: ActorKey, faction: Link<Faction>) -> Option<i8>;
        fn fight_reaction(actor: ActorKey, other: ActorKey) -> u8;
        fn fight_reaction_of(faction: Link<Faction>, other: Link<Faction>) -> u8;
        fn grudges(faction: Link<Faction>) -> Grudges;
    }
    Crime {
        fn suffered_crime(victim: ActorKey, criminal: ActorKey, kind: Option<CrimeKind>) -> bool;
        fn cares_about_crimes(actor: ActorKey, against: Link<Faction>) -> bool;
        fn bounty(faction: Link<Faction>) -> Bounty;
        fn players_caps() -> u32;
        fn stolen_worth(faction: Link<Faction>) -> StolenWorth;
        fn is_player_murderer() -> bool;
        fn is_enemy_by_crime(actor: ActorKey) -> bool;
        fn victim() -> Option<Link<Any>>;
        fn base(reference: ReferenceKey) -> Option<Link<Any>>;
        fn is_arrested(actor: ActorKey) -> bool;
        fn is_arresting(actor: ActorKey) -> bool;
        fn is_bribed(actor: ActorKey) -> bool;
        fn is_intimidated(actor: ActorKey) -> bool;
        fn can_be_bribed(actor: ActorKey) -> bool;
        fn can_be_intimidated(actor: ActorKey) -> bool;
    }
    Dialogue {
        fn conversation(whose: ReferenceKey) -> Option<Conversation>;
        fn has_talked_to_player(actor: ActorKey) -> bool;
        fn talks_to_player(actor: ActorKey) -> bool;
        fn speaker_in_menu() -> Option<ReferenceKey>;
        fn is_talking_activator(reference: ReferenceKey) -> bool;
        fn voice_of_activator(reference: ReferenceKey) -> Option<ReferenceKey>;
        fn is_greeting(actor: ActorKey) -> bool;
        fn speaks_to(actor: ActorKey) -> Option<ReferenceKey>;
        fn players_answer() -> Option<PlayersAnswer>;
        fn distance(one: ReferenceKey, other: ReferenceKey) -> f32;
    }
}

impl Equipment for Place {
    /// Lists have the same in them here, however one looks at them.
    fn is_in_list(&self, form: Link<Any>, list: Link<Any>) -> bool {
        kinds::listed(list.id.0).contains(&form.id.0)
    }

    fn has_equipped(&self, whose: ReferenceKey, item: Link<Any>) -> bool {
        self.people.has_equipped(whose, item)
    }

    fn weapons(&self, actor: ActorKey) -> Option<Vec<EquippedWeapon>> {
        self.people.weapons(actor)
    }

    fn current_weapon(&self, actor: ActorKey) -> Option<WeaponNow> {
        self.people.current_weapon(actor)
    }

    fn main_weapon(&self, actor: ActorKey) -> Option<WeaponNow> {
        self.people.main_weapon(actor)
    }

    fn weapon_place(&self, actor: ActorKey) -> Option<u32> {
        self.people.weapon_place(actor)
    }

    fn weapon_in_world(&self, reference: ReferenceKey) -> Option<WeaponNow> {
        self.people.weapon_in_world(reference)
    }

    fn main_item(&self, actor: ActorKey) -> Option<Link<Any>> {
        self.people.main_item(actor)
    }

    fn equipment_kind(&self, item: Link<Any>) -> i16 {
        self.people.equipment_kind(item)
    }

    fn is_bound_weapon(&self, item: Link<Any>) -> bool {
        self.people.is_bound_weapon(item)
    }

    fn has_spell_in_hands(&self, actor: ActorKey) -> bool {
        self.people.has_spell_in_hands(actor)
    }

    fn holds_light(&self, actor: ActorKey) -> bool {
        self.people.holds_light(actor)
    }

    fn holds_shield(&self, actor: ActorKey) -> bool {
        self.people.holds_shield(actor)
    }

    fn draw(&self, actor: ActorKey) -> DrawState {
        self.people.draw(actor)
    }

    fn gun(&self, actor: ActorKey) -> GunState {
        self.people.gun(actor)
    }

    fn condition(&self, reference: ReferenceKey) -> f32 {
        self.people.condition(reference)
    }

    fn slot(&self, reference: ReferenceKey) -> Option<Link<EquipSlot>> {
        self.people.slot(reference)
    }

    fn level_of_template(&self, question: &Question<'_>) -> Option<u8> {
        self.people.level_of_template(question)
    }
}
