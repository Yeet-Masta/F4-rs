//! What attacks and magic ask of a fighter, and what of it the fighter knows without the world.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_forms::{
    Any, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatStyle, EquipSlot},
    equipment::{Ammo, WeaponStats},
    magic::MagicEffect,
    person::Attack,
    projectile::Projectile,
};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;

use super::{
    Acting, Body, Sorcery, Tools, World,
    mind::{Steps, Thinker},
    of_combatant, of_mage,
};
use crate::{
    combat::{
        aim::{Aim, Aimer, Goal, Shot, motion::Act},
        attacks::{self, AttackState, Combatant, CoverCall, EquipIndex, GunState, Shuffle, StrikeClip},
        board::{Board, SuppressionKey},
        controller::{AimKey, Group, KeptKey, Line, Parts, PathKey, PlaceChecks, Stance, StraightPath},
        events::PathState,
        formulas::{
            Range, Temper,
            guns::{Gun, Shooter},
            melee::{Attacker, BashTarget, Guard, MeleeTarget, Striker},
        },
        group::Squad,
        magic::{self, KnownMagic, Mage, Moment, Progress, Source, Turn, With},
        state::{State, ThreatId},
        tree::NodeId,
        weapons::{Item, Object, Purse, Ranges, Weapons, Wielder, slots::Slots},
    },
    life::LifeState,
};

/// Passes questions of attacks on to the world.
macro_rules! ask_body {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(fn $ask(&self, $($arg: $type),*) $(-> $answer)? { Body::$ask(&self.tools.lent.world, $($arg),*) })*
        $(fn $deed(&mut self, $($with: $kind),*) $(-> $result)? {
            Body::$deed(&mut self.tools.lent.world, $($with),*)
        })*
    };
}

/// Passes questions of magic on to the world.
macro_rules! ask_sorcery {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(fn $ask(&self, $($arg: $type),*) $(-> $answer)? { Sorcery::$ask(&self.lent.world, $($arg),*) })*
        $(fn $deed(&mut self, $($with: $kind),*) $(-> $result)? {
            Sorcery::$deed(&mut self.lent.world, $($with),*)
        })*
    };
}

impl<W: World, S: Steps<Self>> Acting<W, S> {
    fn squad(&self) -> Option<&Squad> {
        self.tools.lent.field.fights.group(self.fighter.group)
    }
}

impl<W: World, S: Steps<Self>> Combatant for Acting<W, S> {
    of_combatant!(ask_body);

    fn target(&self) -> Option<ActorKey> {
        self.fighter.target()
    }
    fn last_target(&self) -> Option<ActorKey> {
        self.fighter.last_target
    }
    fn state(&self) -> &State {
        &self.fighter.state
    }
    fn board(&self) -> &Board {
        &self.fighter.board
    }
    fn board_mut(&mut self) -> &mut Board {
        &mut self.fighter.board
    }
    fn group_board(&mut self) -> &mut Board {
        let fights = &mut self.tools.lent.field.fights;
        // Every fighter has a group. Whoever lost it shares what everybody knows.
        if fights.group(self.fighter.group).is_none() {
            return &mut fights.board;
        }
        match fights.group_mut(self.fighter.group) {
            Some(group) => &mut group.board,
            None => &mut self.fighter.board,
        }
    }
    fn target_count(&self) -> usize {
        self.squad().map_or(0, |squad| squad.known_targets().len())
    }
    fn targets(&self) -> Vec<ActorKey> {
        let is_there = |&target: &ActorKey| crate::combat::group::Scene::is_there(&self.tools.lent.world, target);
        self.squad().map(|squad| squad.targets().filter(is_there).collect()).unwrap_or_default()
    }
    fn knows(&self, target: ActorKey) -> bool {
        self.squad().and_then(|squad| squad.target(target)).is_some_and(|target| target.is_known())
    }
    fn seconds_since_target_attacked(&self, clock: Clock) -> f32 {
        let target = self.squad().zip(self.fighter.target()).and_then(|(squad, target)| squad.target(target));
        target.map_or(f32::MAX, |target| target.traces().attacked.at.elapsed(clock))
    }
    fn set_target(&mut self, target: ActorKey) {
        self.with_fighter(|fighter, this, settings, clock| fighter.set_target(Some(target), this, settings, clock));
    }
    fn begin_shooting(&mut self) {
        self.with_fighter(|fighter, this, settings, clock| fighter.begin_shooting(this, settings, clock));
    }
    fn say(&mut self, line: Line) {
        self.with_fighter(|fighter, this, _, _| Parts::say(this, fighter, line, false, None));
    }

    fn item(&self, item: KeptKey) -> Option<&Item> {
        self.tools.weapons.item(item)
    }
    fn item_for(&self, place: usize) -> Option<KeptKey> {
        let weapons = &self.tools.weapons;
        weapons.in_slots(weapons.current(), Slots::at(place))
    }
    fn ranges(&self) -> &Ranges {
        self.tools.weapons.ranges()
    }
    fn slot_of_place(&self, place: usize) -> Option<Link<EquipSlot>> {
        Weapons::slot_at(place, &self.tools.lent.world)
    }
    fn forms(&self) -> &Forms {
        Wielder::forms(&self.tools.lent.world)
    }
    fn can_equip(&self, item: Option<KeptKey>, place: usize, clock: Clock) -> bool {
        self.tools.weapons.can_equip(item, place, &self.tools.lent.world, &self.guide.rules.weapons, clock)
    }
    fn note_equipped(&mut self, item: Option<KeptKey>, place: usize, clock: Clock) {
        self.tools.weapons.equip(item, place, &mut self.tools.lent.world, clock);
    }
    fn is_noted(&self, item: KeptKey) -> bool {
        self.tools.weapons.is_equipped(item)
    }
    fn notes_object(&self, object: Object) -> bool {
        self.tools.weapons.holds(object)
    }
    fn stance(&self) -> Stance {
        self.fighter.stances.current
    }

    fn add_aim(&mut self, aim: Aim) -> AimKey {
        let key = self.tools.aims.insert(aim);
        self.fighter.aims.add(key);
        key
    }
    fn remove_aim(&mut self, aim: AimKey) {
        self.tools.aims.remove(aim, &mut self.tools.lent.world);
        self.forget_magic_aim(aim, self.tools.lent.tick.clock);
    }
    fn aim(&self, aim: AimKey) -> Option<&Aim> {
        self.tools.aims.get(aim)
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.tools.aims.get_mut(aim)
    }
    fn update_aim(&mut self, aim: AimKey, random: &mut Random, _: Clock) {
        self.check_aim(aim, random, |aim, moment| aim.update_if_due(moment));
    }
    fn can_hit(&mut self, aim: AimKey, degrees: f32, random: &mut Random, _: Clock) -> bool {
        self.check_aim(aim, random, |aim, moment| aim.can_hit(degrees, moment)).unwrap_or(false)
    }
    fn can_hit_other(&mut self, aim: AimKey, other: ReferenceKey, random: &mut Random, _: Clock) -> bool {
        let place = Body::place(&self.tools.lent.world);
        self.check_aim(aim, random, |aim, moment| aim.can_hit_from(place, None, Goal::Reference(other), moment))
            .unwrap_or(false)
    }
    fn is_in_range(&mut self, aim: AimKey, random: &mut Random, _: Clock) -> bool {
        self.check_aim(aim, random, |aim, moment| aim.is_in_range(moment)).unwrap_or(false)
    }
    fn is_in_arc(&mut self, aim: AimKey, degrees: f32, random: &mut Random, _: Clock) -> bool {
        self.check_aim(aim, random, |aim, moment| aim.is_in_arc(degrees, moment)).unwrap_or(false)
    }

    fn believed_place(&self) -> Vec3 {
        let target = self.fighter.target();
        let traces = self.squad().zip(target).and_then(|(squad, target)| squad.target(target)).map(|it| it.traces());
        let place = target.map_or(Vec3::ZERO, |target| Body::place_of(&self.tools.lent.world, target));
        self.fighter.state.target.place(place, traces.as_ref())
    }
    fn may_be_at(&self, place: Vec3) -> bool {
        self.tools.lent.field.areas.allows_position(&self.fighter, place, 0.0)
    }
}

impl<W: World, S: Steps<Self>> Acting<W, S> {
    /// Asks an aim something with the dice of the trees.
    fn check_aim<R>(
        &mut self,
        aim: AimKey,
        random: &mut Random,
        check: impl FnOnce(&mut Aim, &mut crate::combat::aim::Moment<'_, W>) -> R,
    ) -> Option<R> {
        std::mem::swap(random, &mut self.tools.lent.random);
        let result = self.tools.with_aim(aim, Aimer::from(&self.fighter), check);
        std::mem::swap(random, &mut self.tools.lent.random);
        result
    }
}

impl<W: World, S: Steps<Self>> Thinker for Acting<W, S> {
    type Body = Self;
    type Mage = Tools<W>;
    type Steps = S;

    fn body(&mut self) -> &mut Self {
        self
    }
    fn attack_rules(&self) -> Arc<attacks::Rules> {
        Arc::clone(&self.guide.rules.attacks)
    }
    fn place_count(&self) -> u32 {
        // Nobody has that many hands.
        u32::try_from(Weapons::place_count(Some(&self.tools.lent.world))).unwrap_or(u32::MAX)
    }
    fn own_root(&self, tree: Name) -> Option<NodeId> {
        self.guide.trees.root(self.fighter.own_tree(tree)?)
    }

    fn casting<'a>(&'a mut self, random: &'a mut Random, clock: Clock) -> Option<Turn<'a, Tools<W>>> {
        let Self { fighter, tools, plans, guide, .. } = self;
        tools.aimer = Some((fighter.actor, fighter.target(), fighter.state.target));
        let arms = tools.weapons.arms(&tools.lent.world);
        let moment = Moment { fighter, arms, mage: tools, rules: &guide.rules.magic, random, clock };
        Some(Turn { plans, moment, aim_settings: &guide.rules.attacks.aims })
    }
    fn add_magic_aim(&mut self, aim: AimKey) {
        self.fighter.aims.add(aim);
    }
    fn forget_magic_aim(&mut self, aim: AimKey, _: Clock) {
        self.with_fighter(|fighter, this, settings, clock| fighter.remove_aim(aim, this, &settings.turning, clock));
    }

    fn save_attack(&self, memory: &attacks::Memory, clock: Clock, writer: &mut Writer<'_>) {
        self.write_attack(memory, clock, writer);
    }
    fn load_attack(
        &mut self,
        task: attacks::Task,
        context: Option<&attacks::Memory>,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<attacks::Memory> {
        self.read_attack(task, context, clock, reader)
    }
    fn save_magic(&self, memory: &magic::Memory, clock: Clock, writer: &mut Writer<'_>) {
        memory.save(&mut self.saved.borrow_mut(), self, clock, writer);
    }
    fn load_magic(&mut self, task: magic::Task, clock: Clock, reader: &mut Reader<'_>) -> Result<magic::Memory> {
        self.with_loaded(|this, loaded| task.load(loaded, this, clock, reader))
    }
}

/// What magic asks. Its aims have dice of their own, as the others are in use meanwhile.
impl<W: World> Mage for Tools<W> {
    of_mage!(ask_sorcery);

    fn new_key(&mut self) -> KeptKey {
        Wielder::new_key(&mut self.lent.world)
    }
    fn drop_key(&mut self, key: KeptKey) {
        Wielder::drop_key(&mut self.lent.world, key);
    }
    fn item(&self, key: KeptKey) -> Option<Item> {
        self.weapons.item(key).copied()
    }
    fn add_aim(&mut self, aim: Aim) -> AimKey {
        self.aims.insert(aim)
    }
    fn update_aim(&mut self, aim: AimKey) {
        self.check_magic_aim(aim, |aim, moment| aim.update_if_due(moment));
    }
    fn remove_aim(&mut self, aim: AimKey) {
        self.aims.remove(aim, &mut self.lent.world);
    }
    fn aim_mut(&mut self, aim: AimKey) -> Option<&mut Aim> {
        self.aims.get_mut(aim)
    }
    fn is_aim_in_range(&mut self, aim: AimKey) -> bool {
        self.check_magic_aim(aim, |aim, moment| aim.is_in_range(moment)).unwrap_or(false)
    }
    fn can_aim_hit(&mut self, aim: AimKey, arc: f32) -> bool {
        self.check_magic_aim(aim, |aim, moment| aim.can_hit(arc, moment)).unwrap_or(false)
    }
}

impl<W: World> Tools<W> {
    fn check_magic_aim<R>(
        &mut self,
        aim: AimKey,
        check: impl FnOnce(&mut Aim, &mut crate::combat::aim::Moment<'_, W>) -> R,
    ) -> Option<R> {
        let (actor, target, sight) = self.aimer?;
        self.with_aim(aim, Aimer { actor, target, sight: &sight }, check)
    }
}
