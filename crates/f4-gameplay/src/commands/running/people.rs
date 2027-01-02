//! What the running game knows about people, for conditions and commands.
//!
//! What is in a list behind `unknown!` has a place in no part of the game yet. Whoever builds that part takes the line out
//! of the list and writes the method.

use f4_ai::{
    conditions::{Question, Surroundings},
    packages::{inputs::Inputs, rules::kind::Kind},
};
use f4_forms::{
    Any, Link,
    activator::Marker,
    actor_value::ActorValue,
    class::Class,
    combat::EquipSlot,
    faction::Faction,
    idle::Idle,
    keyword::{Keyword, LocationRefType},
    location::Location,
    magic::{Casting, MagicEffect, SpellKind},
    perk::Perk,
    person::PersonStats,
    quest::Quest,
    race::Race,
    region::Region,
};
use f4_world::{ActorKey, Reference, ReferenceKey, lock::Lock};
use glam::Vec3;

use super::{Running, unknown};
use crate::conditions::{
    people::{
        combat::{AttackStage, Combat, CombatGroup, CombatState},
        crime::{Bounty, Crime, CrimeKind, StolenWorth},
        detection::{BusyActors, Detection, Noticed},
        dialogue::{Conversation, Dialogue, PlayersAnswer},
        equipment::{DrawState, Equipment, EquippedWeapon, GunState, WeaponNow},
        factions::{Factions, Grudges},
        furniture::{FurnitureUse, RestState},
        identity::{Identity, Sex},
        idles::Idles,
        life::{FallState, Life, LifeState, Stagger},
        magic::{Hand, Magic, MagicInWorld},
        movement::{FlightState, InteractionState, Movement, Path, Stance},
        packages::{PackageNow, Packages},
        player::{CameraAfterVats, PlayerState},
        relationships::{Bond, Relationships},
        things::{QuestState, Things},
        values::Values,
        vats::{Shot, Vats},
    },
    world::objects::Objects,
};

impl Combat for Running<'_> {
    unknown! {
        is_in_combat(ActorKey) -> bool;
        ignores_combat(ActorKey) -> bool;
        combat_state(ActorKey) -> CombatState;
        combat_group(ActorKey) -> Option<CombatGroup>;
        fights(ActorKey, ActorKey) -> bool;
        was_attacked(ActorKey) -> bool;
        is_fleeing(ActorKey) -> bool;
        is_hostile_to(ActorKey, ActorKey) -> bool;
        attacks_on_sight(ActorKey, ActorKey) -> bool;
        wants_to_help(ActorKey, ActorKey) -> bool;
        attacks_to_kill(ActorKey, ActorKey) -> bool;
        strength_against(ActorKey, ActorKey) -> f32;
        has_keyword(ActorKey, Link<Keyword>) -> bool;
        attack_stage(ActorKey) -> AttackStage;
        is_attacking(ActorKey) -> bool;
        is_power_attacking(ActorKey) -> bool;
        is_melee_attacking(ActorKey) -> bool;
        attack_kind(ActorKey) -> Option<Option<Link<Keyword>>>;
        is_blocking(ActorKey) -> bool;
        wants_to_block(ActorKey) -> bool;
        hostiles_near_player() -> Vec<ActorKey>;
    }
}

impl Crime for Running<'_> {
    fn base(&self, reference: ReferenceKey) -> Option<Link<Any>> {
        self.thing(reference)?.base
    }

    unknown! {
        suffered_crime(ActorKey, ActorKey, Option<CrimeKind>) -> bool;
        cares_about_crimes(ActorKey, Link<Faction>) -> bool;
        bounty(Link<Faction>) -> Bounty;
        players_caps() -> u32;
        stolen_worth(Link<Faction>) -> StolenWorth;
        is_player_murderer() -> bool;
        is_enemy_by_crime(ActorKey) -> bool;
        victim() -> Option<Link<Any>>;
        is_arrested(ActorKey) -> bool;
        is_arresting(ActorKey) -> bool;
        is_bribed(ActorKey) -> bool;
        is_intimidated(ActorKey) -> bool;
        can_be_bribed(ActorKey) -> bool;
        can_be_intimidated(ActorKey) -> bool;
    }
}

impl Detection for Running<'_> {
    fn look_at(&mut self, _: ActorKey, _: ActorKey) -> Option<Noticed> {
        self.unknown()
    }

    unknown! {
        noticed(ActorKey, ActorKey) -> Option<Noticed>;
        light_on(ActorKey) -> f32;
        busy_actors() -> BusyActors;
    }
}

impl Dialogue for Running<'_> {
    fn distance(&self, one: ReferenceKey, other: ReferenceKey) -> f32 {
        let place = |key| self.thing(key).map_or(Vec3::ZERO, |thing| thing.position);
        place(one).distance(place(other))
    }

    unknown! {
        conversation(ReferenceKey) -> Option<Conversation>;
        has_talked_to_player(ActorKey) -> bool;
        talks_to_player(ActorKey) -> bool;
        speaker_in_menu() -> Option<ReferenceKey>;
        is_talking_activator(ReferenceKey) -> bool;
        voice_of_activator(ReferenceKey) -> Option<ReferenceKey>;
        is_greeting(ActorKey) -> bool;
        speaks_to(ActorKey) -> Option<ReferenceKey>;
        players_answer() -> Option<PlayersAnswer>;
    }
}

impl Equipment for Running<'_> {
    fn is_in_list(&self, form: Link<Any>, list: Link<Any>) -> bool {
        Objects::forms_in(self, list).contains(&form)
    }

    unknown! {
        has_equipped(ReferenceKey, Link<Any>) -> bool;
        weapons(ActorKey) -> Option<Vec<EquippedWeapon>>;
        current_weapon(ActorKey) -> Option<WeaponNow>;
        main_weapon(ActorKey) -> Option<WeaponNow>;
        weapon_place(ActorKey) -> Option<u32>;
        weapon_in_world(ReferenceKey) -> Option<WeaponNow>;
        main_item(ActorKey) -> Option<Link<Any>>;
        equipment_kind(Link<Any>) -> i16;
        is_bound_weapon(Link<Any>) -> bool;
        has_spell_in_hands(ActorKey) -> bool;
        holds_light(ActorKey) -> bool;
        holds_shield(ActorKey) -> bool;
        draw(ActorKey) -> DrawState;
        gun(ActorKey) -> GunState;
        condition(ReferenceKey) -> f32;
        slot(ReferenceKey) -> Option<Link<EquipSlot>>;
        level_of_template(&Question<'_>) -> Option<u8>;
    }
}

impl Factions for Running<'_> {
    unknown! {
        is_in(ActorKey, Link<Faction>) -> bool;
        crime_faction(ActorKey) -> Option<Link<Faction>>;
        rank(ActorKey, Link<Faction>) -> Option<i8>;
        factions_of_base(ActorKey) -> Vec<Link<Faction>>;
        rank_of_base(ActorKey, Link<Faction>) -> Option<i8>;
        fight_reaction(ActorKey, ActorKey) -> u8;
        fight_reaction_of(Link<Faction>, Link<Faction>) -> u8;
        grudges(Link<Faction>) -> Grudges;
    }
}

impl FurnitureUse for Running<'_> {
    unknown! {
        rest(ActorKey) -> RestState;
        chosen_furniture(ActorKey) -> Option<ReferenceKey>;
        occupied_furniture(ActorKey) -> Option<ReferenceKey>;
        chosen_marker(ActorKey) -> Option<Marker>;
        occupied_marker(ActorKey) -> Option<Marker>;
        is_interacting(ActorKey) -> bool;
        is_one_of(ReferenceKey, Link<Any>) -> bool;
        has_label(ReferenceKey, Link<Keyword>) -> bool;
    }
}

impl Identity for Running<'_> {
    fn race(&self, whose: ReferenceKey) -> Option<Link<Race>> {
        self.of_person(whose, |person| person.race)
    }

    fn sex(&self, whose: ReferenceKey) -> Option<Sex> {
        self.of_person(whose, |person| {
            let is_female = person.stats.flags & PersonStats::IS_FEMALE != 0;
            Some(if is_female { Sex::Female } else { Sex::Male })
        })
    }

    fn class(&self, whose: ReferenceKey) -> Option<Link<Class>> {
        self.of_person(whose, |person| person.class)
    }

    unknown! {
        is_playable(Link<Race>) -> bool;
        is_child(ReferenceKey) -> bool;
        suggested_class() -> Option<Link<Class>>;
        is_guard(ActorKey) -> bool;
    }
}

impl Idles for Running<'_> {
    unknown! {
        last_idle(ActorKey) -> Option<Link<Idle>>;
        has_finished_idle(ActorKey) -> bool;
        is_in_paired_animation(ReferenceKey) -> bool;
    }
}

impl Life for Running<'_> {
    unknown! {
        life(ActorKey) -> LifeState;
        is_dead(ActorKey) -> bool;
        is_bleeding_to_death(ActorKey) -> bool;
        stays_down(ActorKey) -> bool;
        died_at(ActorKey) -> Option<f32>;
        hours_passed() -> f32;
        last_hit_limb(ActorKey) -> i32;
        has_lost_limb(ActorKey, u32) -> bool;
        is_essential(ActorKey) -> bool;
        is_protected(ActorKey) -> bool;
        is_ghost(ActorKey) -> bool;
        is_undead(ActorKey) -> bool;
        fall(ActorKey) -> FallState;
        is_staggered(ActorKey) -> bool;
        is_recoiling(ActorKey) -> bool;
        stagger(ActorKey) -> Stagger;
        deaths(Link<Any>) -> u32;
        deaths_at(Link<Location>, Link<LocationRefType>) -> u32;
        location_in_alias(&Question<'_>, u32) -> Option<Link<Location>>;
    }
}

impl Magic for Running<'_> {
    unknown! {
        chosen_spell(ActorKey, Hand) -> Option<Link<Any>>;
        cast_spell(ActorKey, Hand) -> Option<Link<Any>>;
        kind_of_spell(Link<Any>) -> Option<SpellKind>;
        casting(Link<Any>) -> Option<Casting>;
        spell_has_keyword(Link<Any>, Link<Keyword>) -> bool;
        skill_of_spell(Link<Any>) -> Option<Link<ActorValue>>;
        perk_of_spell(Link<Any>) -> Option<Link<Perk>>;
        magic_in_world(ReferenceKey) -> Option<MagicInWorld>;
        has_spell(ActorKey, Link<Any>) -> bool;
        has_effect(ActorKey, Link<MagicEffect>) -> bool;
        has_effect_with(ReferenceKey, Link<Keyword>) -> bool;
        is_target_of(ActorKey, Link<Any>) -> bool;
        has_disease(ReferenceKey) -> bool;
        uses_of_spell(ActorKey, Link<Any>) -> f32;
        is_casting(ActorKey) -> bool;
        is_dual_casting(ActorKey) -> bool;
        was_dual_cast(ActorKey) -> bool;
        is_commanded(ActorKey) -> bool;
    }
}

impl Movement for Running<'_> {
    unknown! {
        stance(ActorKey) -> Stance;
        is_swimming(ActorKey) -> bool;
        is_running(ActorKey) -> bool;
        is_in_power_armor(ActorKey) -> bool;
        flight(ActorKey) -> FlightState;
        can_fly(ActorKey) -> bool;
        can_fly_here(ActorKey) -> bool;
        speed(ActorKey) -> f32;
        turning(ActorKey) -> f32;
        direction(ActorKey) -> Option<f32>;
        path(ActorKey) -> Option<Path>;
        turns_quickly(ActorKey) -> bool;
        interacts_with_world(ActorKey) -> bool;
        is_mount(ActorKey) -> bool;
        interaction(ActorKey) -> InteractionState;
        has_mount_or_rider(ActorKey) -> bool;
        mount(ActorKey) -> Option<ActorKey>;
        carries_player(ActorKey) -> bool;
        players_last_mount() -> Option<ReferenceKey>;
    }
}

impl Packages for Running<'_> {
    unknown! {
        current_kind(ActorKey) -> Option<Kind>;
        current_package(ActorKey) -> Option<PackageNow>;
        package_before(ActorKey) -> Option<PackageNow>;
        warnings_as_trespasser(ActorKey) -> Option<i32>;
        warnings_as_guard(ActorKey) -> Option<i32>;
        continues_for_player(ActorKey) -> bool;
        has_scene_package(ActorKey) -> bool;
        wants_blocked_idles(ActorKey) -> bool;
        noticed_action(ActorKey) -> i32;
        has_value(&Inputs, u8, ReferenceKey, Option<Link<Quest>>) -> bool;
        is_at(Option<ReferenceKey>, &Inputs, u8, ReferenceKey, Option<Link<Quest>>) -> bool;
    }
}

impl PlayerState for Running<'_> {
    unknown! {
        is_asleep() -> bool;
        feeds_as_vampire() -> bool;
        is_changing_place() -> bool;
        are_controls_enabled(u32) -> bool;
        statistic(u32) -> Option<i32>;
        last_action() -> i32;
        is_action_recent(i32) -> bool;
        carried() -> Option<ReferenceKey>;
        knows(Link<Any>) -> bool;
        regions() -> Vec<Link<Region>>;
        companions() -> u32;
        is_seen_from_behind() -> bool;
        is_in_vats() -> bool;
        camera_after_vats() -> Option<CameraAfterVats>;
    }
}

impl Relationships for Running<'_> {
    unknown! {
        relationship(ActorKey, ReferenceKey) -> Option<Bond>;
        best_relationship(ActorKey) -> Option<Bond>;
        worst_relationship(ActorKey) -> Option<Bond>;
        has_family(ActorKey) -> bool;
        identity(ActorKey) -> Option<Link<Any>>;
    }
}

impl Things for Running<'_> {
    fn lock_level(&self, reference: ReferenceKey) -> Option<i32> {
        let lock = self.engine.references.lock(reference)?;
        // How much harder others get depends on the level of their place, which nobody knows yet.
        if lock.flags & Lock::IS_LEVELED == 0 { Some(lock.level.into()) } else { self.unknown() }
    }

    fn owner(&self, reference: ReferenceKey) -> Option<ActorKey> {
        let owner = self.single_owner(reference)?;
        self.actor(self.reference(owner)?)
    }

    fn has_owner(&self, reference: ReferenceKey) -> bool {
        self.single_owner(reference).is_some()
    }

    unknown! {
        is_radio_on() -> bool;
        chosen_frequency() -> Option<f32>;
        current_frequency() -> f32;
        hears_frequency(f32) -> bool;
        is_powered(ReferenceKey) -> bool;
        share_power(ReferenceKey, ReferenceKey) -> bool;
        location(ReferenceKey) -> Option<Link<Location>>;
        workshops() -> Vec<ReferenceKey>;
        is_owned_by_player(ReferenceKey) -> bool;
        quest_state(Link<Quest>) -> QuestState;
        is_companion(ActorKey) -> bool;
        awaits_command(ActorKey) -> bool;
        was_used_by_player(ActorKey) -> bool;
        is_angry_with_player(ActorKey) -> bool;
    }
}

impl Values for Running<'_> {
    fn is_disabled(&self, reference: ReferenceKey) -> bool {
        self.thing(reference).is_some_and(Reference::is_disabled)
    }

    unknown! {
        value(ReferenceKey, Link<ActorValue>) -> f32;
        base_value(ReferenceKey, Link<ActorValue>) -> f32;
        permanent_value(ReferenceKey, Link<ActorValue>) -> f32;
        permanent_value_of_base(ActorKey, Link<ActorValue>) -> f32;
        part_left(ActorKey, Link<ActorValue>) -> f32;
        health_left(ActorKey) -> f32;
        last_crippled(ActorKey) -> Option<Link<ActorValue>>;
        level(ActorKey) -> u16;
        level_of_object(ReferenceKey) -> u16;
        level_of_zone(ReferenceKey) -> Option<u16>;
        perk_rank(ActorKey, Link<Perk>) -> u8;
    }
}

impl Vats for Running<'_> {
    fn height_of_seen_point(&mut self, _: ActorKey) -> f32 {
        self.unknown()
    }

    fn height(&self, reference: ReferenceKey) -> f32 {
        self.thing(reference).map_or(0.0, |thing| thing.position.z)
    }

    unknown! {
        vats_mode() -> u32;
        queued_targets() -> u32;
        shot() -> Option<Shot>;
        height_of_middle(ReferenceKey) -> Option<f32>;
        free_area(ActorKey, Option<ReferenceKey>, f32) -> f32;
        visible_part(ActorKey, Option<ReferenceKey>, f32) -> f32;
        is_limb_visible(ActorKey, Option<ReferenceKey>) -> bool;
    }
}
