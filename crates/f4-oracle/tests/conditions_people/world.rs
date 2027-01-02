//! Our side of the made-up world. Each answer is looked up under the same key as in the stand-ins for the game.

use f4_ai::{
    conditions::{Question, Scope, Signature, Surroundings},
    packages::{inputs::Inputs, rules::kind::Kind},
};
use f4_forms::{
    Any, FormId, Link,
    activator::Marker,
    actor_value::ActorValue,
    class::Class,
    combat::EquipSlot,
    condition::Condition,
    equipment::WeaponKind,
    faction::Faction,
    global::Global,
    idle::Idle,
    keyword::{Keyword, LocationRefType},
    location::Location,
    magic::{Casting, MagicEffect, SpellKind},
    perk::Perk,
    quest::Quest,
    race::Race,
    region::Region,
};
use f4_gameplay::conditions::people::{
    Player,
    combat::{AttackStage, Combat, CombatGroup, CombatState},
    crime::{Bounty, Crime, CrimeKind, StolenWorth},
    detection::{BusyActors, Detection, Noticed},
    dialogue::{Conversation, Dialogue, PlayersAnswer},
    equipment::{DrawState, Equipment, EquippedWeapon, GunState, WeaponNow},
    factions::{Factions, Grudges},
    function,
    furniture::{FurnitureUse, RestState},
    identity::{Identity, Sex},
    idles::Idles,
    life::{FallState, Life, LifeState, Stagger},
    magic::{Hand, Magic, MagicInWorld},
    movement::{FlightState, InteractionState, Movement, MovementChange, Path, Stance},
    packages::{PackageNow, Packages},
    player::{CameraAfterVats, PlayerState},
    relationships::{Bond, Relationships},
    things::{QuestState, Things},
    values::Values,
    vats::{Shot, Vats},
};
use f4_world::{ActorKey, Reference, ReferenceKey, References};
use glam::Vec3;

use super::{
    facts::{self, PLAYER, below, bits, form, kind, kind_of, real, whether},
    keys as key, stage,
};

/// The made-up world, as our functions see it.
pub struct World {
    references: References,
}

impl World {
    pub fn new() -> Self {
        let mut references = References::default();
        for number in facts::references() {
            let id = FormId(number);
            let reference = if facts::is_actor(number) { Reference::actor(id) } else { Reference::object(id) };
            references.add(reference).unwrap();
        }
        Self { references }
    }

    /// The key of somebody or something. There is none for 0.
    pub fn key(&self, number: u32) -> Option<ReferenceKey> {
        self.references.key(FormId(number))
    }

    /// The key of somebody, if they are an actor.
    pub fn actor_key(&self, number: u32) -> Option<ActorKey> {
        self.references.actor(self.key(number)?)
    }

    fn number(&self, key: impl Into<ReferenceKey>) -> u32 {
        self.references.get(key.into()).unwrap().id().0
    }

    fn optional(&self, key: Option<ReferenceKey>) -> u32 {
        key.map_or(0, |key| self.number(key))
    }

    fn whether(&self, key: usize, actor: ActorKey) -> bool {
        whether(key, self.number(actor), 0)
    }

    fn between(&self, key: usize, actor: ActorKey, other: ActorKey) -> bool {
        whether(key, self.number(actor), self.number(other))
    }

    /// Something that is only true for who does something now.
    fn whether_busy(&self, key: usize, actor: ActorKey) -> bool {
        self.busy(actor).is_some_and(|number| whether(key, number, 0))
    }

    /// The number of somebody, if they do something now.
    fn busy(&self, actor: ActorKey) -> Option<u32> {
        Some(self.number(actor)).filter(|&number| stage::has_process(number))
    }

    fn has_bit(&self, place: usize, whose: impl Into<ReferenceKey>, bit: u32) -> bool {
        bits(place, self.number(whose), 0) >> bit & 1 != 0
    }

    fn furniture(&self, key: usize, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(facts::reference(key, self.busy(actor)?, 0))
    }

    fn marker(&self, furniture: usize, marker: usize, actor: ActorKey) -> Option<Marker> {
        let base = stage::base_of(self.number(self.furniture(furniture, actor)?));
        let place = below(marker, self.number(actor), 0, 3);
        let has_place = matches!(kind_of(base), kind::FURNITURE | kind::TERMINAL) && whether(key::MARKER, base, place);
        has_place.then(|| Marker { entries: stage::entries(base, place), ..Marker::default() })
    }

    fn weapon(&self, actor: ActorKey, place: u32) -> Option<WeaponNow> {
        let number = self.number(actor);
        let weapon = form(key::CURRENT_WEAPON, number, place, kind::WEAPON);
        (weapon != 0).then(|| weapon_now(weapon, key::CURRENT_WEAPON, number))
    }

    fn bond(&self, key: usize, one: ActorKey, other: u32) -> Option<Bond> {
        let one = stage::base_of(self.number(one));
        let (number, parent) = stage::relationship_data(key, one, other)?;
        Some(Bond {
            level: stage::relationship_level(number),
            is_family: whether(key::IS_FAMILY, number, 0),
            parent: link(parent),
        })
    }
}

/// A weapon whose mods are found under a key.
fn weapon_now(weapon: u32, key: usize, whose: u32) -> WeaponNow {
    let has_mods = whether(key, whose, 1);
    WeaponNow {
        kind: Some(weapon_kind(weapon)),
        flags: if has_mods { bits(key, whose, 2) } else { bits(key::WEAPON_FLAGS, weapon, 0) },
        skill: link(if has_mods {
            form(key, whose, 3, kind::ACTOR_VALUE)
        } else {
            form(key::WEAPON_SKILL, weapon, 0, kind::ACTOR_VALUE)
        }),
    }
}

fn weapon_kind(weapon: u32) -> WeaponKind {
    use WeaponKind as K;
    let kinds = [
        K::HandToHand,
        K::OneHandSword,
        K::Dagger,
        K::OneHandAxe,
        K::Mace,
        K::TwoHandSword,
        K::TwoHandAxe,
        K::Bow,
        K::Staff,
        K::Gun,
        K::Grenade,
        K::Mine,
    ];
    kinds[usize::from(stage::weapon_kind(weapon))]
}

fn link<T>(number: u32) -> Option<Link<T>> {
    FormId(number).link()
}

/// The part of some bits that begins at `start`.
fn part(bits: u32, start: u32, count: u32) -> usize {
    (bits >> start & ((1 << count) - 1)) as usize
}

fn vector(key: usize, about: u32) -> Vec3 {
    stage::vector_of(key, about).into()
}

impl Surroundings for World {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.references.key(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.references.actor(reference)
    }

    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }

    fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(facts::actor(key::COMBAT_TARGET, self.number(actor), 0))
    }

    fn killer(&self, _: ActorKey) -> Option<ReferenceKey> {
        None
    }

    fn command_target(&self) -> Option<ReferenceKey> {
        None
    }

    fn camera_subject(&self) -> Option<ReferenceKey> {
        None
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn event_member(&self, _: &Scope<'_>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn target_of_input(
        &self,
        _: &Inputs,
        _: u8,
        _: Option<ReferenceKey>,
        _: Option<Link<Quest>>,
    ) -> Option<ReferenceKey> {
        None
    }

    fn global(&self, _: Link<Global>) -> f32 {
        0.0
    }

    fn signature(&self, condition: &Condition) -> Option<Signature> {
        function::<Self>(condition.function).map(|function| function.signature)
    }

    fn ask(&mut self, id: u16, question: &Question<'_>) -> Option<f32> {
        function(id)?.ask(self, question)
    }
}

impl Player for World {
    fn player(&self) -> ActorKey {
        self.actor_key(PLAYER).unwrap()
    }
}

impl Values for World {
    fn value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        real(key::VALUE, self.number(whose), value.id.0)
    }

    fn base_value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        real(key::BASE_VALUE, self.number(whose), value.id.0)
    }

    fn permanent_value(&self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        real(key::PERMANENT_VALUE, self.number(whose), value.id.0)
    }

    fn permanent_value_of_base(&self, actor: ActorKey, value: Link<ActorValue>) -> f32 {
        real(key::PERMANENT_VALUE, stage::base_of(self.number(actor)), value.id.0)
    }

    fn is_disabled(&self, reference: ReferenceKey) -> bool {
        bits(key::FLAGS, self.number(reference), 0) & Reference::DISABLED != 0
    }

    fn part_left(&self, actor: ActorKey, value: Link<ActorValue>) -> f32 {
        real(key::PART_LEFT, self.number(actor), value.id.0)
    }

    fn health_left(&self, actor: ActorKey) -> f32 {
        real(key::HEALTH_LEFT, self.number(actor), 0)
    }

    fn last_crippled(&self, actor: ActorKey) -> Option<Link<ActorValue>> {
        link(form(key::LAST_CRIPPLED, self.busy(actor)?, 0, kind::ACTOR_VALUE))
    }

    fn level(&self, actor: ActorKey) -> u16 {
        below(key::LEVEL, self.number(actor), 0, 60) as u16
    }

    fn level_of_object(&self, reference: ReferenceKey) -> u16 {
        below(key::LEVEL_OF_OBJECT, self.number(reference), 0, 60) as u16
    }

    fn level_of_zone(&self, reference: ReferenceKey) -> Option<u16> {
        let zone = form(key::ZONE, self.number(reference), 0, kind::ZONE);
        (zone != 0).then(|| stage::zone_level(zone) as u16)
    }

    fn perk_rank(&self, actor: ActorKey, perk: Link<Perk>) -> u8 {
        below(key::PERK_RANK, self.number(actor), perk.id.0, 3) as u8
    }
}

/// A rank, as our side has it: nothing for who never was in the faction.
fn rank(key: usize, about: u32, faction: Link<Faction>, is_player: bool) -> Option<i8> {
    Some(stage::rank(key, about, faction.id.0, is_player)).filter(|&rank| rank != -2)
}

impl Factions for World {
    fn is_in(&self, actor: ActorKey, faction: Link<Faction>) -> bool {
        whether(key::IS_IN_FACTION, self.number(actor), faction.id.0)
    }

    fn crime_faction(&self, actor: ActorKey) -> Option<Link<Faction>> {
        link(form(key::CRIME_FACTION, self.number(actor), 0, kind::FACTION))
    }

    fn rank(&self, actor: ActorKey, faction: Link<Faction>) -> Option<i8> {
        rank(key::RANK, self.number(actor), faction, actor == self.player())
    }

    fn factions_of_base(&self, actor: ActorKey) -> Vec<Link<Faction>> {
        stage::factions_of(stage::base_of(self.number(actor))).into_iter().filter_map(link).collect()
    }

    fn rank_of_base(&self, actor: ActorKey, faction: Link<Faction>) -> Option<i8> {
        rank(key::RANK_OF_BASE, stage::base_of(self.number(actor)), faction, actor == self.player())
    }

    fn fight_reaction(&self, actor: ActorKey, other: ActorKey) -> u8 {
        below(key::FIGHT_REACTION, self.number(actor), self.number(other), 4) as u8
    }

    fn fight_reaction_of(&self, faction: Link<Faction>, other: Link<Faction>) -> u8 {
        below(key::REACTION_OF_FACTION, faction.id.0, other.id.0, 4) as u8
    }

    fn grudges(&self, faction: Link<Faction>) -> Grudges {
        let has = |bit: u32| bits(key::FACTION_FLAGS, faction.id.0, 0) >> bit & 1 != 0;
        Grudges {
            is_expelled: has(2),
            has_attacked: has(4),
            has_murdered: has(5),
            is_enemy: whether(key::IS_ENEMY_OF_FACTION, faction.id.0, 0),
        }
    }
}

impl World {
    /// The base of somebody or something, if that is a person.
    fn person(&self, whose: ReferenceKey) -> Option<u32> {
        Some(stage::base_of(self.number(whose))).filter(|&base| kind_of(base) == kind::PERSON)
    }
}

impl Identity for World {
    fn race(&self, whose: ReferenceKey) -> Option<Link<Race>> {
        link(stage::race_of(self.person(whose)?))
    }

    fn sex(&self, whose: ReferenceKey) -> Option<Sex> {
        Some([Sex::Male, Sex::Female][below(key::SEX, self.person(whose)?, 0, 2) as usize])
    }

    fn class(&self, whose: ReferenceKey) -> Option<Link<Class>> {
        link(form(key::CLASS, self.person(whose)?, 0, kind::CLASS))
    }

    fn is_playable(&self, race: Link<Race>) -> bool {
        whether(key::IS_PLAYABLE, race.id.0, 0)
    }

    fn is_child(&self, whose: ReferenceKey) -> bool {
        whether(key::IS_CHILD, self.number(whose), 0)
    }

    fn suggested_class(&self) -> Option<Link<Class>> {
        link(form(key::SUGGESTED_CLASS, PLAYER, 0, kind::CLASS))
    }

    fn is_guard(&self, actor: ActorKey) -> bool {
        self.has_bit(key::ACTOR_FLAGS, actor, 30)
    }
}

impl Idles for World {
    fn last_idle(&self, actor: ActorKey) -> Option<Link<Idle>> {
        link(form(key::LAST_IDLE, self.busy(actor)?, 0, kind::IDLE))
    }

    fn has_finished_idle(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::HAS_FINISHED_IDLE, actor)
    }

    fn is_in_paired_animation(&self, whose: ReferenceKey) -> bool {
        whether(key::IS_IN_PAIRED_ANIMATION, self.number(whose), 0)
    }
}

impl Life for World {
    fn life(&self, actor: ActorKey) -> LifeState {
        use LifeState as L;
        let states = [
            L::Alive,
            L::Dying,
            L::Dead,
            L::Unconscious,
            L::Reanimating,
            L::Recycling,
            L::Restrained,
            L::EssentialDown,
            L::BleedingOut,
        ];
        states[part(stage::state(self.number(actor)), 17, 4)]
    }

    fn is_dead(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_DEAD, actor)
    }

    fn is_bleeding_to_death(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::IS_BLEEDING_TO_DEATH, actor)
    }

    fn stays_down(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 5)
    }

    fn died_at(&self, actor: ActorKey) -> Option<f32> {
        Some(real(key::DIED_AT, self.busy(actor)?, 0)).filter(|&hours| hours > 0.0)
    }

    fn hours_passed(&self) -> f32 {
        real(key::HOURS_PASSED, 0, 0)
    }

    fn last_hit_limb(&self, actor: ActorKey) -> i32 {
        stage::signed(key::LAST_HIT_LIMB, self.number(actor), 0)
    }

    fn has_lost_limb(&self, actor: ActorKey, limb: u32) -> bool {
        whether(key::HAS_LOST_LIMB, self.number(actor), limb)
    }

    fn is_essential(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_ESSENTIAL, actor)
    }

    fn is_protected(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 19)
    }

    fn is_ghost(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_GHOST, actor)
    }

    fn is_undead(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_UNDEAD, actor)
    }

    fn fall(&self, actor: ActorKey) -> FallState {
        use FallState as F;
        let states = [
            F::Standing,
            F::Blasted,
            F::AboutToBeBlasted,
            F::Out,
            F::AboutToBeOut,
            F::Queued,
            F::GettingUp,
            F::Down,
            F::Waiting,
        ];
        states[part(stage::state(self.number(actor)), 21, 4)]
    }

    fn is_staggered(&self, actor: ActorKey) -> bool {
        part(stage::other_state(self.number(actor)), 9, 1) != 0
    }

    fn is_recoiling(&self, actor: ActorKey) -> bool {
        part(stage::other_state(self.number(actor)), 6, 2) != 0
    }

    fn stagger(&self, actor: ActorKey) -> Stagger {
        self.busy(actor).map_or_else(Stagger::default, |number| Stagger {
            direction: real(key::STAGGER_DIRECTION, number, 0),
            strength: real(key::STAGGER_STRENGTH, number, 0),
        })
    }

    fn deaths(&self, base: Link<Any>) -> u32 {
        below(key::DEATHS, base.id.0, 0, 40)
    }

    fn deaths_at(&self, location: Link<Location>, role: Link<LocationRefType>) -> u32 {
        below(key::DEATHS_AT, location.id.0, role.id.0, 40)
    }

    fn location_in_alias(&self, question: &Question<'_>, alias: u32) -> Option<Link<Location>> {
        link(form(key::LOCATION_IN_ALIAS, question.scope.quest?.id.0, alias, kind::LOCATION))
    }
}

impl Combat for World {
    fn is_in_combat(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_IN_COMBAT, actor)
    }

    fn ignores_combat(&self, actor: ActorKey) -> bool {
        self.whether(key::IGNORES_COMBAT, actor)
    }

    fn combat_state(&self, actor: ActorKey) -> CombatState {
        let states = [CombatState::Peaceful, CombatState::Fighting, CombatState::Searching];
        states[below(key::COMBAT_STATE, self.number(actor), 0, 3) as usize]
    }

    fn combat_group(&self, actor: ActorKey) -> Option<CombatGroup> {
        let number = self.number(actor);
        whether(key::COMBAT_GROUP, number, 0).then(|| CombatGroup {
            targets: stage::combat_targets(number).into_iter().map(|target| self.actor_key(target)).collect(),
            members: below(key::COMBAT_GROUP, number, 9, 9),
        })
    }

    fn fights(&self, actor: ActorKey, enemy: ActorKey) -> bool {
        self.between(key::FIGHTS, actor, enemy)
    }

    fn was_attacked(&self, actor: ActorKey) -> bool {
        self.whether(key::WAS_ATTACKED, actor)
    }

    fn is_fleeing(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_FLEEING, actor)
    }

    fn is_hostile_to(&self, actor: ActorKey, other: ActorKey) -> bool {
        self.between(key::IS_HOSTILE_TO, actor, other)
    }

    fn attacks_on_sight(&self, actor: ActorKey, other: ActorKey) -> bool {
        self.between(key::ATTACKS_ON_SIGHT, actor, other)
    }

    fn wants_to_help(&self, actor: ActorKey, fighter: ActorKey) -> bool {
        self.between(key::WANTS_TO_HELP, actor, fighter)
    }

    fn attacks_to_kill(&self, actor: ActorKey, other: ActorKey) -> bool {
        self.between(key::ATTACKS_TO_KILL, actor, other)
    }

    fn strength_against(&self, actor: ActorKey, other: ActorKey) -> f32 {
        real(key::STRENGTH, self.number(actor), self.number(other))
    }

    fn has_keyword(&self, actor: ActorKey, keyword: Link<Keyword>) -> bool {
        self.has_label(actor.into(), keyword)
    }

    fn attack_stage(&self, actor: ActorKey) -> AttackStage {
        use AttackStage as A;
        // There is none with the number 7, so any other stands there.
        let stages = [
            A::None,
            A::Draw,
            A::Swing,
            A::Hit,
            A::NextAttack,
            A::FollowThrough,
            A::Bash,
            A::Bash,
            A::BowDraw,
            A::BowAttached,
            A::BowDrawn,
            A::BowReleasing,
            A::BowReleased,
            A::BowNextAttack,
            A::BowFollowThrough,
            A::Fire,
            A::Firing,
            A::Fired,
        ];
        let number = self.number(actor);
        stages[stage::attack_stage_of(number, stage::weapon_place(number)) as usize]
    }

    fn is_attacking(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_ATTACKING, actor)
    }

    fn is_power_attacking(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_POWER_ATTACKING, actor)
    }

    fn is_melee_attacking(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_MELEE_ATTACKING, actor)
    }

    fn attack_kind(&self, actor: ActorKey) -> Option<Option<Link<Keyword>>> {
        self.whether(key::ATTACK, actor).then(|| link(form(key::ATTACK, self.number(actor), 1, kind::KEYWORD)))
    }

    fn is_blocking(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_BLOCKING, actor)
    }

    fn wants_to_block(&self, actor: ActorKey) -> bool {
        part(stage::other_state(self.number(actor)), 4, 1) != 0
    }

    fn hostiles_near_player(&self) -> Vec<ActorKey> {
        stage::hostiles().into_iter().map(|number| self.actor_key(number).unwrap()).collect()
    }
}

impl Crime for World {
    fn suffered_crime(&self, victim: ActorKey, criminal: ActorKey, kind: Option<CrimeKind>) -> bool {
        let kind = kind.map_or(-1, |kind| kind as i32);
        whether(key::SUFFERED_CRIME, self.number(victim), self.number(criminal) << 8 ^ kind as u32)
    }

    fn cares_about_crimes(&self, actor: ActorKey, against: Link<Faction>) -> bool {
        whether(key::CARES_ABOUT_CRIMES, self.number(actor), against.id.0)
    }

    fn bounty(&self, faction: Link<Faction>) -> Bounty {
        let [total, violent, nonviolent] = [key::BOUNTY, key::VIOLENT_BOUNTY, key::NONVIOLENT_BOUNTY]
            .map(|key| stage::signed(key, PLAYER, faction.id.0) as u32);
        Bounty { total, violent, nonviolent }
    }

    fn players_caps(&self) -> u32 {
        below(key::GOLD, PLAYER, 0, 40)
    }

    fn stolen_worth(&self, faction: Link<Faction>) -> StolenWorth {
        let [noticed, unnoticed] =
            [key::NOTICED_THEFT, key::UNNOTICED_THEFT].map(|key| stage::signed(key, PLAYER, faction.id.0) as u32);
        StolenWorth { noticed, unnoticed }
    }

    fn is_player_murderer(&self) -> bool {
        whether(key::IS_MURDERER, PLAYER, 0)
    }

    fn is_enemy_by_crime(&self, actor: ActorKey) -> bool {
        let has = |part| whether(key::CRIMES_OF_PLAYER, self.number(actor), part);
        has(0) && (has(1) || has(2))
    }

    fn victim(&self) -> Option<Link<Any>> {
        link(form(key::VICTIM, 0, 0, kind::PERSON))
    }

    fn base(&self, reference: ReferenceKey) -> Option<Link<Any>> {
        link(stage::base_of(self.number(reference)))
    }

    fn is_arrested(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::IS_ARRESTED, actor)
    }

    fn is_arresting(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_ARRESTING, actor)
    }

    fn is_bribed(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_BRIBED, actor)
    }

    fn is_intimidated(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_INTIMIDATED, actor)
    }

    fn can_be_bribed(&self, actor: ActorKey) -> bool {
        self.whether(key::CAN_BE_BRIBED, actor)
    }

    fn can_be_intimidated(&self, actor: ActorKey) -> bool {
        self.whether(key::CAN_BE_INTIMIDATED, actor)
    }
}

impl World {
    fn levels(&self, key: usize, observer: ActorKey, target: ActorKey) -> Noticed {
        let [sight, sound] = stage::levels(key, self.number(observer), self.number(target));
        Noticed { sight, sound }
    }
}

impl Detection for World {
    fn look_at(&mut self, observer: ActorKey, target: ActorKey) -> Option<Noticed> {
        self.busy(observer).and(self.busy(target))?;
        Some(self.levels(key::LOOK, observer, target))
    }

    fn noticed(&self, observer: ActorKey, target: ActorKey) -> Option<Noticed> {
        self.between(key::NOTICED, observer, target).then(|| self.levels(key::NOTICED, observer, target))
    }

    fn light_on(&self, actor: ActorKey) -> f32 {
        real(key::LIGHT, self.number(actor), 0)
    }

    fn busy_actors(&self) -> BusyActors {
        let [all, fully_there] = [1, 2].map(|index| below(key::ACTOR_LISTS, index, 0, 50));
        BusyActors { all, fully_there }
    }
}

impl Dialogue for World {
    fn conversation(&self, whose: ReferenceKey) -> Option<Conversation> {
        let scene = form(key::SCENE, self.number(whose), 0, kind::SCENE);
        let somebody = |key| self.key(facts::reference(key, scene, 0));
        (scene != 0).then(|| Conversation {
            speaker: somebody(key::SPEAKER),
            listener: somebody(key::LISTENER),
            has_player_left: bits(key::SCENE_FLAGS, scene, 0) >> 9 & 1 != 0,
        })
    }

    fn has_talked_to_player(&self, actor: ActorKey) -> bool {
        self.has_bit(key::FLAGS, actor, 6)
    }

    fn talks_to_player(&self, actor: ActorKey) -> bool {
        self.has_bit(key::LAST_FLAGS, actor, 3)
    }

    fn speaker_in_menu(&self) -> Option<ReferenceKey> {
        self.key(facts::reference(key::TOPICS, 0, 0))
    }

    fn is_talking_activator(&self, reference: ReferenceKey) -> bool {
        kind_of(stage::base_of(self.number(reference))) == kind::TALKING_ACTIVATOR
    }

    fn voice_of_activator(&self, reference: ReferenceKey) -> Option<ReferenceKey> {
        self.key(facts::reference(key::ACTIVATOR_VOICE, stage::base_of(self.number(reference)), 0))
    }

    fn is_greeting(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::IS_GREETING, actor)
    }

    fn speaks_to(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.key(facts::reference(key::SPEAKS_TO, self.number(actor), 0))
    }

    fn players_answer(&self) -> Option<PlayersAnswer> {
        use PlayersAnswer as P;
        let answers = [P::Positive, P::Negative, P::Neutral, P::Question];
        answers.get(below(key::ANSWER, PLAYER, 0, 5) as usize).copied()
    }

    fn distance(&self, one: ReferenceKey, other: ReferenceKey) -> f32 {
        real(key::DISTANCE, self.number(one), self.number(other))
    }
}

impl Equipment for World {
    fn has_equipped(&self, whose: ReferenceKey, item: Link<Any>) -> bool {
        let whose = self.number(whose);
        let wears = |item| whether(key::CAN_BE_WORN, item, 0) && whether(key::WEARS, whose, item);
        match kind_of(item.id.0) {
            kind::LIST => stage::items_of(item.id.0).into_iter().any(wears),
            _ => wears(item.id.0),
        }
    }

    fn weapons(&self, actor: ActorKey) -> Option<Vec<EquippedWeapon>> {
        let equipped = stage::equipment(self.busy(actor)?);
        let weapons = equipped.into_iter().filter(|&item| kind_of(item) == kind::WEAPON);
        let weapon = |item| EquippedWeapon { weapon: Link::new(FormId(item)), kind: Some(weapon_kind(item)) };
        Some(weapons.map(weapon).collect())
    }

    fn current_weapon(&self, actor: ActorKey) -> Option<WeaponNow> {
        self.weapon(actor, stage::weapon_place(self.busy(actor)?))
    }

    fn main_weapon(&self, actor: ActorKey) -> Option<WeaponNow> {
        self.weapon(actor, 0)
    }

    fn weapon_place(&self, actor: ActorKey) -> Option<u32> {
        Some(stage::weapon_place(self.number(actor))).filter(|&place| place != u32::MAX)
    }

    fn weapon_in_world(&self, reference: ReferenceKey) -> Option<WeaponNow> {
        let number = self.number(reference);
        let base = stage::base_of(number);
        (kind_of(base) == kind::WEAPON).then(|| weapon_now(base, key::INSTANCE, number))
    }

    fn is_in_list(&self, form: Link<Any>, list: Link<Any>) -> bool {
        whether(key::PLACE_IN_LIST, list.id.0, form.id.0)
    }

    fn main_item(&self, actor: ActorKey) -> Option<Link<Any>> {
        link(stage::equipped_item(self.busy(actor)?))
    }

    fn equipment_kind(&self, item: Link<Any>) -> i16 {
        stage::signed(key::EQUIPMENT_KIND, item.id.0, 0) as i16
    }

    fn is_bound_weapon(&self, item: Link<Any>) -> bool {
        kind_of(item.id.0) == kind::WEAPON && bits(key::WEAPON_FLAGS, item.id.0, 0) >> 13 & 1 != 0
    }

    fn has_spell_in_hands(&self, actor: ActorKey) -> bool {
        [Hand::Left, Hand::Right].into_iter().any(|hand| self.chosen_spell(actor, hand).is_some())
    }

    fn holds_light(&self, actor: ActorKey) -> bool {
        self.busy(actor).is_some_and(stage::holds_light)
    }

    fn holds_shield(&self, actor: ActorKey) -> bool {
        [0, 1].into_iter().all(|part| whether(key::SHIELD, self.number(actor), part))
    }

    fn draw(&self, actor: ActorKey) -> DrawState {
        use DrawState as D;
        let states = [D::Sheathed, D::WantsToDraw, D::Drawing, D::Drawn, D::WantsToSheathe, D::Sheathing];
        states[part(stage::other_state(self.number(actor)), 1, 3)]
    }

    fn gun(&self, actor: ActorKey) -> GunState {
        use GunState as G;
        let states =
            [G::None, G::Relaxed, G::Down, G::Alert, G::Reloading, G::Ready, G::Sighted, G::Firing, G::FiringSighted];
        states[part(stage::other_state(self.number(actor)), 14, 4)]
    }

    fn condition(&self, reference: ReferenceKey) -> f32 {
        real(key::CONDITION, self.number(reference), 0)
    }

    fn slot(&self, reference: ReferenceKey) -> Option<Link<EquipSlot>> {
        let number = self.number(reference);
        // What has mods is known to its stand-in by the same number.
        let mods = if whether(key::INSTANCE, number, 1) { number } else { 0 };
        link(form(key::SLOT, stage::base_of(number), mods, kind::SLOT))
    }

    fn level_of_template(&self, _: &Question<'_>) -> Option<u8> {
        whether(key::TEMPLATE_LEVEL, 0, 0).then(|| below(key::TEMPLATE_LEVEL, 0, 1, 90) as u8)
    }
}

impl FurnitureUse for World {
    fn rest(&self, actor: ActorKey) -> RestState {
        use RestState as R;
        let states = [
            R::Up,
            R::WantsToSit,
            R::SittingDown,
            R::Sitting,
            R::WantsToStand,
            R::WantsToSleep,
            R::LyingDown,
            R::Sleeping,
            R::WantsToWake,
        ];
        states[below(key::REST, self.number(actor), 0, 9) as usize]
    }

    fn chosen_furniture(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.furniture(key::CHOSEN_FURNITURE, actor)
    }

    fn occupied_furniture(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.furniture(key::OCCUPIED_FURNITURE, actor)
    }

    fn chosen_marker(&self, actor: ActorKey) -> Option<Marker> {
        self.marker(key::CHOSEN_FURNITURE, key::CHOSEN_MARKER, actor)
    }

    fn occupied_marker(&self, actor: ActorKey) -> Option<Marker> {
        self.marker(key::OCCUPIED_FURNITURE, key::OCCUPIED_MARKER, actor)
    }

    fn is_interacting(&self, actor: ActorKey) -> bool {
        self.interaction(actor) != InteractionState::None
    }

    fn is_one_of(&self, reference: ReferenceKey, furniture: Link<Any>) -> bool {
        let base = stage::base_of(self.number(reference));
        match kind_of(furniture.id.0) {
            kind::LIST => whether(key::PLACE_IN_LIST, furniture.id.0, base),
            _ => base == furniture.id.0,
        }
    }

    fn has_label(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool {
        whether(key::HAS_KEYWORD, self.number(reference), keyword.id.0)
    }
}

impl Magic for World {
    fn chosen_spell(&self, actor: ActorKey, source: Hand) -> Option<Link<Any>> {
        link(form(key::CHOSEN_SPELLS, self.number(actor), source as u32, kind::SPELL))
    }

    fn cast_spell(&self, actor: ActorKey, source: Hand) -> Option<Link<Any>> {
        link(form(key::CASTER, self.number(actor), source as u32, kind::SPELL))
    }

    fn kind_of_spell(&self, spell: Link<Any>) -> Option<SpellKind> {
        use SpellKind as S;
        let kinds = [S::Spell, S::Disease, S::Power, S::LesserPower, S::Ability, S::Poison, S::Enchantment, S::Potion];
        Some(kinds[below(key::SPELL_KIND, spell.id.0, 0, 8) as usize])
    }

    fn casting(&self, spell: Link<Any>) -> Option<Casting> {
        let kinds = [Casting::AsLongAsWorn, Casting::OnceStarted, Casting::WhileHeld];
        Some(kinds[below(key::CASTING, spell.id.0, 0, 3) as usize])
    }

    fn spell_has_keyword(&self, spell: Link<Any>, keyword: Link<Keyword>) -> bool {
        whether(key::HAS_KEYWORD, spell.id.0, keyword.id.0)
    }

    fn skill_of_spell(&self, spell: Link<Any>) -> Option<Link<ActorValue>> {
        link(form(key::SKILL_EFFECT, spell.id.0, 0, kind::ACTOR_VALUE))
    }

    fn perk_of_spell(&self, spell: Link<Any>) -> Option<Link<Perk>> {
        link(form(key::SPELL_PERK, spell.id.0, 0, kind::PERK))
    }

    fn magic_in_world(&self, reference: ReferenceKey) -> Option<MagicInWorld> {
        let base = stage::base_of(self.number(reference));
        let kind = kind_of(base);
        matches!(kind, kind::SPELL | kind::ENCHANTMENT)
            .then(|| MagicInWorld { magic: Link::new(FormId(base)), is_spell: kind == kind::SPELL })
    }

    fn has_spell(&self, actor: ActorKey, spell: Link<Any>) -> bool {
        whether(key::HAS_SPELL, self.number(actor), spell.id.0)
    }

    fn has_effect(&self, actor: ActorKey, effect: Link<MagicEffect>) -> bool {
        whether(key::HAS_EFFECT, self.number(actor), effect.id.0)
    }

    fn has_effect_with(&self, whose: ReferenceKey, keyword: Link<Keyword>) -> bool {
        whether(key::HAS_EFFECT_WITH, self.number(whose), keyword.id.0)
    }

    fn is_target_of(&self, actor: ActorKey, spell: Link<Any>) -> bool {
        whether(key::IS_TARGET_OF, self.number(actor), spell.id.0)
    }

    fn has_disease(&self, whose: ReferenceKey) -> bool {
        let whose = self.number(whose);
        facts::is_actor(whose) && whether(key::HAS_DISEASE, whose, 0)
    }

    fn uses_of_spell(&self, actor: ActorKey, spell: Link<Any>) -> f32 {
        real(key::USES_OF_SPELL, self.number(actor), spell.id.0)
    }

    fn is_casting(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_CASTING, actor)
    }

    fn is_dual_casting(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_DUAL_CASTING, actor)
    }

    fn was_dual_cast(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 30)
    }

    fn is_commanded(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 16)
    }
}

impl Movement for World {
    fn stance(&self, actor: ActorKey) -> Stance {
        use Stance as S;
        let stances = [S::Normal, S::Sneaking, S::CoverVeryLow, S::CoverLow, S::CoverMiddle, S::CoverHigh];
        stances[part(stage::other_state(self.number(actor)), 11, 3)]
    }

    fn is_swimming(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_SWIMMING, actor)
    }

    fn is_running(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_RUNNING, actor)
    }

    fn is_in_power_armor(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_IN_POWER_ARMOR, actor)
    }

    fn flight(&self, actor: ActorKey) -> FlightState {
        use FlightState as F;
        let states = [F::None, F::TakingOff, F::Cruising, F::Hovering, F::Landing, F::Perching, F::Acting];
        states[part(stage::state(self.number(actor)), 14, 3)]
    }

    fn can_fly(&self, actor: ActorKey) -> bool {
        self.whether(key::CAN_FLY, actor)
    }

    fn can_fly_here(&self, actor: ActorKey) -> bool {
        self.whether(key::CAN_FLY_HERE, actor)
    }

    fn speed(&self, actor: ActorKey) -> f32 {
        real(key::SPEED, self.number(actor), 0)
    }

    fn turning(&self, actor: ActorKey) -> f32 {
        stage::turning(self.number(actor))
    }

    fn direction(&self, actor: ActorKey) -> Option<f32> {
        self.whether(key::IS_MOVING, actor).then(|| real(key::DIRECTION, self.number(actor), 0))
    }

    fn path(&self, actor: ActorKey) -> Option<Path> {
        let number = self.busy(actor).filter(|&number| !stage::is_far(number))?;
        let [from_speed, from_direction, to_speed, to_direction] = stage::movement_change(number);
        Some(Path {
            offset: vector(key::PATH_OFFSET, number),
            turn: vector(key::PATH_TURN, number),
            velocity: vector(key::VELOCITY, number),
            wanted_velocity: vector(key::WANTED_VELOCITY, number),
            change: MovementChange { from: [from_speed, from_direction], to: [to_speed, to_direction] },
        })
    }

    fn turns_quickly(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::TURNS_QUICKLY, actor)
    }

    fn interacts_with_world(&self, actor: ActorKey) -> bool {
        !self.whether(key::SKIPS_BEHAVIOR, actor)
    }

    fn is_mount(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 1)
    }

    fn interaction(&self, actor: ActorKey) -> InteractionState {
        use InteractionState as I;
        let states = [I::None, I::Beginning, I::Using, I::Ending];
        states[part(stage::other_state(self.number(actor)), 18, 2)]
    }

    fn has_mount_or_rider(&self, actor: ActorKey) -> bool {
        self.whether(key::HAS_INTERACTION, actor)
    }

    fn mount(&self, actor: ActorKey) -> Option<ActorKey> {
        self.actor_key(facts::actor(key::MOUNT, self.number(actor), 0))
    }

    fn carries_player(&self, actor: ActorKey) -> bool {
        self.between(key::CARRIES_PLAYER, actor, self.player())
    }

    fn players_last_mount(&self) -> Option<ReferenceKey> {
        self.key(facts::reference(key::LAST_MOUNT, PLAYER, 0))
    }
}

impl World {
    fn package(&self, key: usize, actor: ActorKey) -> Option<PackageNow> {
        let package = form(key, self.number(actor), 0, kind::PACKAGE);
        let is_custom = whether(key::CUSTOM_PACKAGE, package, 0);
        (package != 0).then(|| PackageNow {
            package: Link::new(FormId(package)),
            template: is_custom.then(|| link(form(key::CUSTOM_PACKAGE, package, 1, kind::PACKAGE))).flatten(),
            is_made_by_game: whether(key::IS_MADE_BY_GAME, package, 0),
        })
    }

    /// The number of the package that somebody does.
    fn running_package(&self, actor: ActorKey) -> Option<u32> {
        Some(form(key::RUNNING_PACKAGE, self.busy(actor)?, 0, kind::PACKAGE)).filter(|&package| package != 0)
    }
}

impl Packages for World {
    fn current_kind(&self, actor: ActorKey) -> Option<Kind> {
        Kind::from_number(stage::package_kind(self.running_package(actor)?))
    }

    fn current_package(&self, actor: ActorKey) -> Option<PackageNow> {
        self.package(key::PACKAGE, actor)
    }

    fn package_before(&self, actor: ActorKey) -> Option<PackageNow> {
        self.package(key::PACKAGE_BEFORE, actor)
    }

    fn warnings_as_trespasser(&self, actor: ActorKey) -> Option<i32> {
        Some(stage::signed(key::WARNINGS, self.running_package(actor)?, 0))
    }

    fn warnings_as_guard(&self, actor: ActorKey) -> Option<i32> {
        let number = self.busy(actor)?;
        whether(key::GUARD_WARNINGS, number, 0).then(|| stage::signed(key::GUARD_WARNINGS, number, 1))
    }

    fn continues_for_player(&self, actor: ActorKey) -> bool {
        self.whether(key::CONTINUES_FOR_PLAYER, actor)
    }

    fn has_scene_package(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 0)
    }

    fn wants_blocked_idles(&self, actor: ActorKey) -> bool {
        self.busy(actor).is_some_and(|number| bits(key::IDLE_FLAGS, number, 0) >> 8 & 1 != 0)
    }

    fn noticed_action(&self, actor: ActorKey) -> i32 {
        self.busy(actor).map_or(0, |number| stage::signed(key::NOTICED_ACTION, number, 0))
    }

    fn has_value(&self, _: &Inputs, input: u8, user: ReferenceKey, quest: Option<Link<Quest>>) -> bool {
        let quest = quest.map_or(0, |quest| quest.id.0);
        whether(key::HAS_VALUE, u32::from(input) + 1, self.number(user) << 16 ^ quest)
    }

    fn is_at(
        &self,
        reference: Option<ReferenceKey>,
        _: &Inputs,
        input: u8,
        user: ReferenceKey,
        quest: Option<Link<Quest>>,
    ) -> bool {
        let quest = quest.map_or(0, |quest| quest.id.0);
        let question = stage::is_at_key(self.optional(reference), self.number(user), quest);
        whether(key::IS_AT, u32::from(input) + 1, question)
    }
}

/// Whether a bit of a field of the player with single bytes is set.
fn players_bit(place: usize, bit: u32) -> bool {
    bits(place, PLAYER, 0) >> bit & 1 != 0
}

impl PlayerState for World {
    fn is_asleep(&self) -> bool {
        players_bit(key::IS_ASLEEP, 2)
    }

    fn feeds_as_vampire(&self) -> bool {
        whether(key::FEEDS, PLAYER, 0)
    }

    fn is_changing_place(&self) -> bool {
        players_bit(key::IS_POSITIONED, 4) || players_bit(key::IS_TRANSPORTED, 3)
    }

    fn are_controls_enabled(&self, controls: u32) -> bool {
        whether(key::ARE_CONTROLS_ENABLED, controls, 0)
    }

    fn statistic(&self, checksum: u32) -> Option<i32> {
        let is_known = whether(key::VISIT_STATISTICS, checksum, 0) && whether(key::STATISTIC, checksum, 0);
        is_known.then(|| stage::signed(key::STATISTIC, checksum, 1))
    }

    fn last_action(&self) -> i32 {
        stage::signed(key::LAST_ACTION, PLAYER, 0)
    }

    fn is_action_recent(&self, action: i32) -> bool {
        whether(key::IS_ACTION_RECENT, PLAYER, action as u32)
    }

    fn carried(&self) -> Option<ReferenceKey> {
        self.key(facts::reference(key::CARRIED, PLAYER, 0))
    }

    fn knows(&self, form: Link<Any>) -> bool {
        whether(key::IS_KNOWN, form.id.0, 0)
    }

    fn regions(&self) -> Vec<Link<Region>> {
        let cell = stage::players_cell();
        let has_regions = cell != 0 && whether(key::REGIONS, cell, 10);
        if has_regions { stage::regions(cell).into_iter().filter_map(link).collect() } else { Vec::new() }
    }

    fn companions(&self) -> u32 {
        below(key::COMPANIONS, PLAYER, 0, 9)
    }

    fn is_seen_from_behind(&self) -> bool {
        whether(key::IS_SEEN_FROM_BEHIND, PLAYER, 0)
    }

    fn is_in_vats(&self) -> bool {
        stage::vats_mode() != 0
    }

    fn camera_after_vats(&self) -> Option<CameraAfterVats> {
        /// The numbers of two of the states that the camera can have.
        const FIRST_PERSON: u32 = 0;
        const IN_VATS: u32 = 2;
        whether(key::IS_CAMERA_IN, IN_VATS, 0).then(|| {
            if stage::states_after_vats().contains(&FIRST_PERSON) {
                CameraAfterVats::FirstPerson
            } else {
                CameraAfterVats::Other
            }
        })
    }
}

impl Relationships for World {
    fn relationship(&self, one: ActorKey, other: ReferenceKey) -> Option<Bond> {
        self.bond(key::RELATIONSHIP, one, stage::base_of(self.number(other)))
    }

    fn best_relationship(&self, actor: ActorKey) -> Option<Bond> {
        self.bond(key::BEST_RELATIONSHIP, actor, 0)
    }

    fn worst_relationship(&self, actor: ActorKey) -> Option<Bond> {
        self.bond(key::WORST_RELATIONSHIP, actor, 0)
    }

    fn has_family(&self, actor: ActorKey) -> bool {
        whether(key::HAS_FAMILY, stage::base_of(self.number(actor)), 0)
    }

    fn identity(&self, actor: ActorKey) -> Option<Link<Any>> {
        link(stage::base_of(self.number(actor)))
    }
}

impl Things for World {
    fn lock_level(&self, reference: ReferenceKey) -> Option<i32> {
        let number = self.number(reference);
        whether(key::LOCK, number, 0).then(|| stage::signed(key::LOCK_LEVEL, number, 0))
    }

    fn owner(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.actor_key(facts::actor(key::OWNER, self.number(reference), 0))
    }

    fn has_owner(&self, reference: ReferenceKey) -> bool {
        whether(key::HAS_OWNER, self.number(reference), 0)
    }

    fn is_radio_on(&self) -> bool {
        whether(key::IS_RADIO_ON, 0, 0)
    }

    fn chosen_frequency(&self) -> Option<f32> {
        stage::chosen_frequency()
    }

    fn current_frequency(&self) -> f32 {
        real(key::CURRENT_FREQUENCY, 0, 0)
    }

    fn hears_frequency(&self, frequency: f32) -> bool {
        whether(key::HEARS_FREQUENCY, frequency.to_bits(), 0)
    }

    fn is_powered(&self, reference: ReferenceKey) -> bool {
        whether(key::IS_POWERED, self.number(reference), 0)
    }

    fn share_power(&self, one: ReferenceKey, other: ReferenceKey) -> bool {
        whether(key::SHARE_POWER, self.number(one), self.number(other))
    }

    fn location(&self, reference: ReferenceKey) -> Option<Link<Location>> {
        link(form(key::LOCATION, self.number(reference), 0, kind::LOCATION))
    }

    fn workshops(&self) -> Vec<ReferenceKey> {
        stage::workshops().into_iter().filter_map(|number| self.key(number)).collect()
    }

    fn is_owned_by_player(&self, workshop: ReferenceKey) -> bool {
        self.value(workshop, Link::new(FormId(stage::OWNED))) != 0.0
    }

    fn quest_state(&self, quest: Link<Quest>) -> QuestState {
        let has = |bit: u32| bits(key::QUEST_FLAGS, quest.id.0, 0) >> bit & 1 != 0;
        let starts = below(key::QUEST_STARTS, quest.id.0, 0, 4) == 0;
        match (has(0), has(7)) {
            (false, _) => QuestState::Stopped,
            (true, true) => QuestState::Stopping,
            (true, false) if starts => QuestState::Starting,
            (true, false) => QuestState::Running,
        }
    }

    fn is_companion(&self, actor: ActorKey) -> bool {
        self.has_bit(key::ACTOR_FLAGS, actor, 26)
    }

    fn awaits_command(&self, actor: ActorKey) -> bool {
        self.whether(key::AWAITS_COMMAND, actor)
    }

    fn was_used_by_player(&self, actor: ActorKey) -> bool {
        self.whether(key::WAS_USED_BY_PLAYER, actor)
    }

    fn is_angry_with_player(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 11)
    }
}

impl Vats for World {
    fn vats_mode(&self) -> u32 {
        stage::vats_mode()
    }

    fn queued_targets(&self) -> u32 {
        below(key::QUEUED_TARGETS, 0, 0, 9)
    }

    fn shot(&self) -> Option<Shot> {
        whether(key::SHOT, 0, 0).then(|| Shot {
            target: self.key(facts::reference(key::SHOT, 1, 0)),
            has_limb: stage::signed(key::SHOT, 2, 0).clamp(-1, 5) != -1,
        })
    }

    fn height_of_seen_point(&mut self, actor: ActorKey) -> f32 {
        let number = self.number(actor);
        real(key::SEEN_POINT, number, below(key::SEEN_PLACE, PLAYER, number, 4))
    }

    fn height_of_middle(&self, reference: ReferenceKey) -> Option<f32> {
        let number = self.number(reference);
        whether(key::MODEL, number, 0).then(|| real(key::MODEL, number, 1))
    }

    fn height(&self, reference: ReferenceKey) -> f32 {
        real(key::HEIGHT, self.number(reference), 0)
    }

    fn free_area(&self, actor: ActorKey, target: Option<ReferenceKey>, direction: f32) -> f32 {
        real(key::FREE_AREA, self.number(actor), self.optional(target) ^ direction.to_bits())
    }

    fn visible_part(&self, actor: ActorKey, target: Option<ReferenceKey>, direction: f32) -> f32 {
        real(key::VISIBLE_PART, self.number(actor), self.optional(target) ^ direction.to_bits())
    }

    fn is_limb_visible(&self, actor: ActorKey, target: Option<ReferenceKey>) -> bool {
        whether(key::IS_LIMB_VISIBLE, self.number(actor), self.optional(target))
    }
}
