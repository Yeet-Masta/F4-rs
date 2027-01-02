//! How a person does what depends on the inputs of their package: to use things, to spend time, to cast and to fight.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Link,
    cell::Cell,
    faction::Faction,
    furnishing::IdleMarker,
    idle::Idle,
    keyword::{Action as ActionRecord, Keyword},
    package::{PackageTarget, Procedure},
    quest::Quest,
    world::World as Land,
};
use f4_navigation::{Path, PathPoint};
use f4_world::{ReferenceKey, furniture::Place};
use glam::Vec3;

use super::{
    Usage,
    deeds::{Approach, Deed, Warp},
    journey::{Journey, Leads},
    limbs::{Limbs, pass, surroundings},
    person::{Errand, Somebody, World},
};
use crate::{
    detection::{Awareness, BodyPart},
    life::{Flight, Gun, Movement, Weapon},
    packages::{
        choose::Closeness,
        inputs::{Inputs, Value},
        places::{Area, Finder, Kind, Presence, Space, Spot, Surroundings},
        rules::{
            flags::{Flags, Manner},
            objects::ObjectKind,
        },
        targets::found::{Access, Found, FoundObjects},
        tree::{
            Outcome,
            behavior::{Person, Request},
            live::{
                self, Animation, Answer, PathKind, Posture, Purpose, Resident, Stroll, UseOrder, idle_marker::AtMarker,
                loading::Loaded, rest::Rest,
            },
            use_object::{
                Given, Target, User,
                activation::{self, Activation, Goal, Handler, Thing, WayIn},
                aiming::{Aimer, Step},
                attention::Onlooker,
                doors::{Doorkeeper, Guest, Notice, Room},
                idles::{CannotAct, Player},
                magic::{CastProblem, Caster, Grip, Hand, Progress},
                search::{Candidate, Item, Seeker},
                taking::Taker,
                weapon::{self, Action, AttackStep, Blow, Fighter, Held, Slot},
            },
            walk::{
                order::{OnWay, Order, Walker, WayKey},
                patrol::{Patroller, Post, Sentry},
                route::Posts,
                travel::Travel,
                wander::{self, Wander},
            },
        },
    },
};

/// Nobody asks a place of a package for the other inputs here, as [`Inputs`] does that itself.
pub(super) const NO_INPUTS: &dyn Fn(u8) -> Option<ReferenceKey> = &|_| None;

/// A person who does a procedure with its inputs.
pub(super) struct Doing<'a, W, P> {
    /// The person without that.
    pub limbs: Limbs<'a, W, P>,
    /// The inputs of the package.
    pub inputs: &'a mut Inputs,
    /// The procedure.
    pub procedure: &'a Procedure,
    /// The quest whose aliases are meant.
    pub quest: Option<Link<Quest>>,
    /// How many seconds the frame took.
    pub seconds: f32,
}

surroundings!(Doing, limbs.world);

impl<'a, W: World, P: Somebody> Doing<'a, W, P> {
    /// Finds what places and targets of the package mean for the person.
    pub fn finder(&self) -> Finder<'a, W> {
        Finder {
            person: self.limbs.me,
            quest: self.quest,
            inputs: NO_INPUTS,
            world: self.limbs.world,
            nearness: &self.limbs.settings.nearness,
        }
    }

    /// The inputs of the procedure, by their places.
    pub fn given(&self) -> Given<'_> {
        Given { places: &self.procedure.inputs, inputs: self.inputs }
    }

    /// The number of an input of the procedure.
    pub fn number(&self, place: usize) -> Option<u8> {
        self.procedure.inputs.get(place).copied().flatten()
    }

    /// The area that an input of the procedure stands for, with its number.
    pub fn area_of(&self, place: usize) -> Option<(u8, Area)> {
        let number = self.number(place)?;
        Some((number, self.inputs.area(number, &self.finder())?))
    }

    fn act(&mut self, deed: impl Into<Deed>) {
        self.limbs.act(deed);
    }

    /// What an input stands for, by its number.
    fn target_of(&self, number: u8) -> Option<ReferenceKey> {
        self.inputs.target(number, &self.finder()).map(|found| found.reference)
    }

    fn objects(&self, place: usize) -> Option<&FoundObjects> {
        match self.inputs.get(self.number(place)?)? {
            Value::Objects(objects) => Some(objects),
            _ => None,
        }
    }

    /// Lets an input stand for the next of several objects. Returns whether there is one.
    fn drop_first(&mut self, number: u8) -> bool {
        let Some(objects) = self.inputs.objects_mut(number) else { return false };
        objects.drop_first();
        !objects.objects().is_empty()
    }
}

impl<W: World, P: Somebody> Person for Doing<'_, W, P> {
    pass! { limbs =>
        fn manner(&mut self) -> &mut Manner;
        fn reconsider_combat(&mut self);
        fn is_fighting(&mut self) -> bool;
        fn has_weapon_drawn(&self) -> bool;
        fn follows_player(&mut self) -> bool;
        fn request(&mut self, request: Request);
    }
}

impl<W: World, P: Somebody> User for Doing<'_, W, P> {
    fn me(&self) -> ReferenceKey {
        self.limbs.me
    }

    fn closeness(&self) -> Option<Closeness> {
        self.limbs.person.facts().closeness
    }

    fn heading(&self) -> f32 {
        self.limbs.person.facts().body.angles.z
    }

    fn is_walking(&self) -> bool {
        self.limbs.person.on_way().walks
    }

    fn rest(&self) -> Posture {
        self.limbs.person.facts().posture
    }

    fn is_resting(&self) -> bool {
        self.limbs.person.facts().is_resting()
    }

    fn stand_up(&mut self) {
        self.act(Deed::GetUp);
    }

    fn is_sneaking(&self) -> bool {
        self.limbs.person.facts().is_sneaking
    }

    fn sneak(&mut self, sneaks: bool) {
        self.limbs.person.sneak(sneaks);
    }

    fn would_attack(&self, who: ReferenceKey) -> bool {
        self.limbs.person.would_attack(who)
    }

    fn random(&mut self) -> &mut Random {
        self.limbs.person.random()
    }

    fn is_of_kind(&self, object: Link<Any>, kind: ObjectKind) -> bool {
        kind.has(self.limbs.world.forms(), object.id)
    }

    fn kind_of(&self, object: Link<Any>) -> Option<ObjectKind> {
        ObjectKind::of(self.limbs.world.forms(), object.id)
    }

    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey> {
        self.finder().target(target)
    }

    fn area(&self, input: usize) -> Option<Area> {
        self.area_of(input).map(|(_, area)| area)
    }

    fn target(&self, input: usize) -> Option<Target> {
        let found = self.inputs.target(self.number(input)?, &self.finder())?;
        let base = || self.limbs.world.presence(found.reference)?.base;
        self.limbs.world.presence(found.reference)?;
        Some(Target {
            reference: found.reference,
            object: found.item.or_else(base),
            count: found.count,
            access: found.access,
        })
    }

    fn count(&self, input: usize) -> i32 {
        match self.objects(input) {
            Some(objects) => objects.objects().first().map_or(0, |object| object.count),
            None => 1,
        }
    }

    fn is_target(&self, input: usize, reference: ReferenceKey) -> bool {
        self.number(input).is_some_and(|number| self.inputs.is_target(number, reference, &self.finder()))
    }

    fn has_next_target(&self, input: usize) -> bool {
        self.objects(input).is_some_and(|objects| !objects.objects().is_empty())
    }

    fn next_target(&mut self, input: usize) {
        if let Some(number) = self.number(input) {
            self.drop_first(number);
        }
    }

    fn set_target(&mut self, target: Option<ReferenceKey>) {
        self.act(Deed::Target(target));
    }
}

impl<W: World, P: Somebody> Handler for Doing<'_, W, P> {
    type Way = WayKey;

    fn must_complete(&self) -> bool {
        self.limbs.record_flags.contains(Flags::MUST_COMPLETE)
    }

    fn player(&self) -> ReferenceKey {
        self.limbs.world.player()
    }

    fn flight(&self) -> Flight {
        self.limbs.person.facts().flight
    }

    fn can_fly(&self) -> bool {
        let facts = self.limbs.person.facts();
        facts.has_wings
    }

    fn is_in_combat(&self) -> bool {
        self.limbs.person.facts().is_in_combat
    }

    fn is_forced_to_run(&self) -> bool {
        self.limbs.person.facts().must_run
    }

    fn fetches(&self) -> bool {
        self.limbs.person.facts().fetches
    }

    fn wears_power_armor(&self) -> bool {
        self.limbs.person.facts().wears_power_armor
    }

    fn is_locked_in_armor(&self) -> bool {
        self.limbs.person.facts().is_locked_in_armor
    }

    fn is_portable(&self, object: Link<Any>) -> bool {
        self.limbs.world.forms().type_of(object.id).is_some_and(is_portable)
    }

    fn is_person(&self, object: Link<Any>) -> bool {
        self.limbs.world.forms().type_of(object.id) == Some(Tag(*b"NPC_"))
    }

    fn rest_of(&self, other: ReferenceKey) -> Posture {
        self.limbs.world.posture(other)
    }

    fn can_greet_player(&self) -> bool {
        self.limbs.person.can_greet_player()
    }

    fn can_wake_player(&self) -> bool {
        self.limbs.person.facts().player_sleeps > 0 && self.limbs.person.can_wake_player()
    }

    fn way(&self) -> Option<WayKey> {
        self.limbs.person.way()
    }

    fn is_landing(&self, way: &WayKey) -> bool {
        self.limbs.person.journey(*way).is_some_and(|journey| matches!(journey.leads, Leads::Landing(_)))
    }

    fn waits_for_way(&self) -> bool {
        self.limbs.person.on_way().waits
    }

    fn has_arrived(&self) -> bool {
        self.limbs.person.on_way().is_done
    }

    fn has_way_failed(&self) -> bool {
        self.limbs.person.on_way().has_failed
    }

    fn last_points(&self) -> Option<(PathPoint, PathPoint)> {
        match self.limbs.person.points() {
            [.., from, to] => Some((*from, *to)),
            _ => None,
        }
    }

    fn go(&mut self, walk: &activation::Walk, again: Option<WayKey>) -> (WayKey, bool) {
        /// Who uses something is still on the way when they set out for it, so the way begins where they will be then.
        const SECONDS_AHEAD: f32 = 1.0;

        let pace = self.limbs.person.facts().pace;
        let journey = Journey::of_use(walk, pace);
        match again {
            Some(_) => self.limbs.person.go(journey, again),
            None => self.limbs.person.go_soon(journey, SECONDS_AHEAD),
        }
    }

    fn slow_down_at_end(&mut self, way: &WayKey) {
        if let Some(journey) = self.limbs.person.journey_mut(*way) {
            journey.order.end_pace = 0.0;
        }
    }

    fn occupied_furniture(&self) -> Option<ReferenceKey> {
        self.limbs.person.facts().occupied_furniture
    }

    fn furniture(&self) -> Option<ReferenceKey> {
        self.limbs.person.facts().furniture
    }

    fn place_in_furniture(&self) -> Option<u32> {
        self.limbs.person.facts().place_in_furniture
    }

    fn is_place_used(&self, furniture: ReferenceKey, place: Option<u32>) -> bool {
        place.is_some_and(|place| self.limbs.person.user_of_place(furniture, place, false).is_some())
    }

    fn user_of_place(&self, furniture: ReferenceKey, place: Option<u32>) -> Option<ReferenceKey> {
        self.limbs.person.user_of_place(furniture, place?, true)
    }

    fn take_free_place(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.limbs.person.use_free_place(furniture)
    }

    fn last_seen(&self) -> Option<Vec3> {
        self.limbs.person.facts().remembered
    }

    fn is_entering_furniture(&self, other: ReferenceKey) -> bool {
        self.limbs.world.posture(other).is_changing()
    }

    fn act(&mut self, deed: activation::Deed) {
        self.limbs.act(deed);
    }

    pass! { limbs.world =>
        fn thing(&self, reference: ReferenceKey) -> Option<Thing>;
        fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32;
    }
    pass! { limbs.person =>
        fn has_room_to_leave_armor(&self) -> bool;
        fn could_use_without_armor(&self, furniture: Option<ReferenceKey>) -> bool;
        fn can_mount(&self, mount: ReferenceKey) -> bool;
        fn take_late_way(&mut self);
        fn go_far(&mut self, target: ReferenceKey) -> bool;
        fn choose_place(&mut self, standing: bool) -> bool;
        fn way_in(&self) -> WayIn;
        fn play_use(&mut self, target: ReferenceKey) -> bool;
        fn activate(&mut self, target: ReferenceKey, object: Option<Link<Any>>, count: i32) -> bool;
    }
}

impl<W: World, P: Somebody> Taker for Doing<'_, W, P> {
    fn area_at(&self, reference: ReferenceKey) -> Option<Area> {
        let (finder, mut objects) = (self.finder(), FoundObjects::default());
        let found = Found { reference, item: None, count: 1, access: Access::Free, distance: 0.0, radius: 0.0 };
        objects.add(found, finder.nearness);
        finder.area_of_found(&objects)
    }

    fn factions(&self) -> Vec<Link<Faction>> {
        self.limbs.world.factions_of(self.limbs.me)
    }

    fn factions_of_owner(&self, thing: ReferenceKey) -> Option<Vec<Link<Faction>>> {
        self.limbs.world.factions_of_owner(thing)
    }

    fn are_friends(&self, faction: Link<Faction>, other: Link<Faction>) -> bool {
        self.limbs.world.are_friends(faction, other)
    }

    fn attack(&mut self, who: ReferenceKey) {
        self.act(Deed::Attack(who));
    }
}

impl<W: World, P: Somebody> Seeker for Doing<'_, W, P> {
    fn is_scene_busy(&self) -> bool {
        self.limbs.world.is_busy()
    }

    fn may_search(&self) -> bool {
        self.limbs.person.may_look_around()
    }

    fn count_search(&mut self) {
        self.limbs.person.count_look();
    }

    fn found(&mut self) -> Option<&mut FoundObjects> {
        /// The place of the input in which they note what they find.
        const FOUND: usize = 2;
        self.inputs.objects_mut(self.number(FOUND)?)
    }

    fn is_child(&self) -> bool {
        self.limbs.person.facts().is_child
    }

    fn is_member(&self, who: ReferenceKey, faction: Link<Any>) -> Option<bool> {
        let faction = faction.id.link::<Faction>()?;
        self.limbs.world.forms().get(faction)?;
        Some(self.limbs.world.faction_rank(who, faction).is_some())
    }

    fn has_free_place(&self, reference: ReferenceKey) -> bool {
        self.limbs.person.free_place(reference, true).is_some()
    }

    pass! { limbs.world =>
        fn references_in(&self, area: &Area) -> Vec<ReferenceKey>;
        fn has_keyword(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool;
        fn items(&self, reference: ReferenceKey) -> Vec<Item>;
        fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32;
    }
    pass! { limbs.person =>
        fn candidate(&self, reference: ReferenceKey) -> Candidate;
        fn can_interact(&self, reference: ReferenceKey) -> bool;
    }
}

impl<W: World, P: Somebody> Doorkeeper for Doing<'_, W, P> {
    fn known_people(&self) -> Vec<ReferenceKey> {
        self.limbs.person.known()
    }

    fn notice(&mut self, who: ReferenceKey) -> Option<Notice> {
        let Awareness { levels, unobstructed, noticed_at, .. } = self.limbs.person.notice(who)?;
        Some(Notice {
            is_noticed: unobstructed || levels.highest() > 0,
            seconds_ago: noticed_at.elapsed(self.limbs.person.facts().clock),
        })
    }

    pass! { limbs.world =>
        fn room(&self, area: &Area) -> Option<Room>;
    }
    pass! { limbs.person =>
        fn guest(&self, who: ReferenceKey) -> Option<Guest>;
        fn would_fight_back(&self, who: ReferenceKey) -> bool;
        fn turn_locks(&mut self, area: &Area, locks: bool);
        fn warn_to_leave(&mut self, who: ReferenceKey, area: &Area);
    }
}

impl<W: World, P: Somebody> Onlooker for Doing<'_, W, P> {
    fn now(&self) -> f32 {
        self.limbs.person.facts().now
    }

    fn position(&self) -> Vec3 {
        self.limbs.person.facts().place.position
    }

    fn position_of(&self, reference: ReferenceKey) -> Vec3 {
        self.limbs.world.presence(reference).map_or(Vec3::ZERO, |presence| presence.position)
    }

    fn look_at(&mut self, reference: ReferenceKey) {
        self.act(Deed::WatchTarget(Some(reference)));
    }

    fn follow_head(&mut self) {
        self.act(Deed::FollowHead);
    }

    fn look_away(&mut self) {
        self.act(Deed::StopWatching);
    }

    fn turn_to(&mut self, position: Vec3, tolerance: f32) {
        self.act(Deed::TurnTo { position, tolerance });
    }
}

impl<W: World, P: Somebody> Player for Doing<'_, W, P> {
    fn is_paralyzed(&self) -> bool {
        self.limbs.person.facts().is_paralyzed
    }

    fn is_playing(&self) -> bool {
        self.limbs.person.facts().idle.is_some()
    }

    fn act(&mut self, action: Link<ActionRecord>) -> Result<Option<Link<Idle>>, CannotAct> {
        self.limbs.person.act_out(action)
    }

    fn stop_idle(&mut self) {
        self.limbs.act(Deed::StopIdle);
    }

    pass! { limbs.person =>
        fn turns_to(&self) -> Option<Vec3>;
        fn head(&self) -> Option<(Vec3, f32)>;
    }
}

impl<W: World, P: Somebody> Aimer for Doing<'_, W, P> {
    type Travel = Travel;

    fn travel(&mut self, area: &Area, travel: &mut Option<Travel>) -> Outcome {
        self.limbs.travel_for(travel.get_or_insert_with(|| Travel::to(*area)), false)
    }

    fn people_around(&self) -> Vec<ReferenceKey> {
        self.limbs.world.people()
    }

    fn weapon(&self) -> Weapon {
        self.limbs.person.facts().weapon
    }

    fn prepare(&mut self, step: Step) {
        self.act(step);
    }

    pass! { limbs.person =>
        fn carried(&self, kind: ObjectKind) -> Option<Link<Any>>;
        fn aim_at(&mut self, target: ReferenceKey, part: Option<BodyPart>, tolerance: f32) -> bool;
    }
}

impl<W: World, P: Somebody> Caster for Doing<'_, W, P> {
    fn is_magic(&self, object: Link<Any>) -> bool {
        self.limbs.world.is_magic(object)
    }

    pass! { limbs.person =>
        fn grip(&self, magic: Link<Any>) -> Option<Grip>;
        fn is_held(&self, magic: Link<Any>) -> bool;
        fn charge_seconds(&self, magic: Link<Any>) -> f32;
        fn choose_spell(&mut self, kind: ObjectKind, both: bool) -> (Option<Link<Any>>, CastProblem);
        fn in_hand(&self, hand: Hand) -> Option<Link<Any>>;
        fn take_into(&mut self, magic: Link<Any>, hand: Hand, both: bool);
        fn progress(&self, hand: Hand) -> Progress;
        fn is_casting(&self, hand: Hand) -> bool;
        fn join_hands(&mut self, hand: Hand, joins: bool);
        fn skip_checks(&mut self, hand: Hand);
        fn cast(&mut self, magic: Link<Any>, target: ReferenceKey, hand: Hand) -> bool;
        fn cast_with_both(&mut self, target: ReferenceKey) -> bool;
        fn release(&mut self, hand: Hand) -> bool;
        fn interrupt(&mut self, hand: Hand);
    }
}

impl<W: World, P: Somebody> Fighter for Doing<'_, W, P> {
    fn is_thing(&self, object: Link<Any>) -> bool {
        self.limbs.world.is_item(object)
    }

    fn act(&mut self, action: Action, target: Option<ReferenceKey>, slot: Slot) -> bool {
        self.limbs.person.attack(action, target, slot)
    }

    fn is_in_active_combat(&self) -> bool {
        self.limbs.person.facts().is_fighting
    }

    fn act_for_weapon(&mut self, deed: weapon::Deed) {
        self.limbs.act(deed);
    }

    pass! { limbs.person =>
        fn first_slot(&self) -> Slot;
        fn in_slot(&self, slot: Slot) -> Option<Held>;
        fn slots(&self) -> Vec<Slot>;
        fn has(&self, object: Option<Link<Any>>, kind: ObjectKind) -> bool;
        fn equip(&mut self, object: Link<Any>) -> bool;
        fn unequip(&mut self, slot: Slot) -> bool;
        fn attack_step(&self, who: ReferenceKey, slot: Slot) -> AttackStep;
        fn gun(&self) -> Gun;
        fn can_hold_gun(&self, gun: Gun) -> bool;
        fn can_shoot(&self, slot: Slot) -> bool;
        fn has_ammo(&self, slot: Slot) -> bool;
        fn choose_ammo(&mut self, slot: Slot);
        fn is_empty(&self, slot: Slot) -> bool;
        fn is_charged(&self, slot: Slot) -> bool;
        fn can_strike(&self) -> bool;
        fn blows(&self, slot: Slot) -> Vec<Blow>;
        fn has_action_points(&self) -> bool;
        fn blow_cost(&self, blow: usize, slot: Slot) -> f32;
        fn choice_chance(&self, blow: usize, target: ReferenceKey) -> f32;
        fn would_hit(&self, blow: usize, target: ReferenceKey, angle_factor: f32) -> bool;
        fn is_blocking(&self) -> bool;
    }
}

impl<W: World, P: Somebody> Resident for Doing<'_, W, P> {
    type Path = WayKey;
    type Use = Usage;
    type Stroll = Wander;

    fn me(&self) -> ReferenceKey {
        self.limbs.me
    }

    fn player(&self) -> ReferenceKey {
        self.limbs.world.player()
    }

    fn closeness(&self) -> Option<Closeness> {
        self.limbs.person.facts().closeness
    }

    fn now(&self) -> f32 {
        self.limbs.person.facts().now
    }

    fn hour(&self) -> f32 {
        self.limbs.person.facts().hour
    }

    fn day(&self) -> u32 {
        self.limbs.person.facts().day
    }

    fn is_time_skipped(&self) -> bool {
        self.limbs.person.facts().player_sleeps > 0
    }

    fn random(&mut self) -> &mut Random {
        self.limbs.person.random()
    }

    fn rest(&self) -> Posture {
        self.limbs.person.facts().posture
    }

    fn is_resting(&self) -> bool {
        self.limbs.person.facts().is_resting()
    }

    fn does_rest(&self, other: ReferenceKey) -> bool {
        self.limbs.world.posture(other).is_done()
    }

    fn is_entering_furniture(&self) -> bool {
        self.limbs.person.facts().posture.is_changing()
    }

    fn flight(&self) -> Flight {
        self.limbs.person.facts().flight
    }

    fn can_fly(&self) -> bool {
        self.limbs.person.facts().can_fly
    }

    fn always_flies(&self) -> bool {
        let facts = self.limbs.person.facts();
        facts.has_wings
    }

    fn float_height(&self) -> f32 {
        self.limbs.person.facts().float_height
    }

    fn is_talking(&self) -> bool {
        self.limbs.person.facts().is_talking
    }

    fn is_paralyzed(&self) -> bool {
        self.limbs.person.facts().is_paralyzed
    }

    fn wears_power_armor(&self) -> bool {
        self.limbs.person.facts().wears_power_armor
    }

    fn path(&self) -> Option<WayKey> {
        self.limbs.person.way()
    }

    fn path_kind(&self, path: &WayKey) -> PathKind {
        if self.limbs.person.is_only_turning(Some(*path)) {
            PathKind::Stop
        } else if self.limbs.person.is_place_search(*path) {
            PathKind::ClosePoint
        } else {
            PathKind::Ordinary
        }
    }

    fn path_goal(&self, path: &WayKey) -> (Vec3, Option<Space>) {
        let goal = self.limbs.person.journey(*path).map(|journey| journey.order.goal);
        goal.map_or((Vec3::ZERO, None), |goal| (goal.position, goal.space))
    }

    fn destination(&self) -> Option<Vec3> {
        self.limbs.person.destination()
    }

    fn is_walking(&self) -> bool {
        self.limbs.person.on_way().walks
    }

    fn waits_for_path(&self) -> bool {
        self.limbs.person.on_way().waits
    }

    fn has_arrived(&self) -> bool {
        self.limbs.person.on_way().is_done
    }

    fn has_path_failed(&self) -> bool {
        self.limbs.person.on_way().has_failed
    }

    fn allows_path(&mut self, counts: bool) -> bool {
        if counts { self.limbs.person.may_search() } else { self.limbs.person.has_time_to_search() }
    }

    fn count_path(&mut self) {
        self.limbs.person.count_search();
    }

    fn go(&mut self, walk: &live::Walk) -> WayKey {
        let pace = self.limbs.person.facts().pace;
        self.limbs.person.go(Journey::of_walk(walk, pace), None).0
    }

    fn search(&mut self, walk: &live::Walk) -> WayKey {
        let pace = self.limbs.person.facts().pace;
        self.limbs.person.look_for(Journey::of_walk(walk, pace))
    }

    fn next_answer(&mut self) -> Option<Answer<WayKey>> {
        let (path, found) = self.limbs.person.answer(None)?;
        Some(Answer { path, found: found.map(Into::into) })
    }

    fn furniture(&self) -> Option<ReferenceKey> {
        self.limbs.person.facts().furniture
    }

    fn occupied_furniture(&self) -> Option<ReferenceKey> {
        self.limbs.person.facts().occupied_furniture
    }

    fn place_in_furniture(&self) -> Option<u32> {
        self.limbs.person.facts().place_in_furniture
    }

    fn choose_place(&mut self) -> bool {
        self.limbs.person.choose_place(false)
    }

    fn way_in(&self) -> (Vec3, f32) {
        let way_in = self.limbs.person.way_in();
        (way_in.position, way_in.heading)
    }

    fn user(&self, furniture: ReferenceKey, place: u32, counts_reserved: bool) -> Option<ReferenceKey> {
        self.limbs.person.user_of_place(furniture, place, counts_reserved)
    }

    fn is_disabled(&self, object: ReferenceKey) -> bool {
        self.limbs.world.thing(object).is_some_and(|thing| thing.is_disabled)
    }

    fn is_perch(&self, furniture: ReferenceKey) -> bool {
        self.limbs.world.thing(furniture).is_some_and(|thing| thing.is_perch)
    }

    fn is_power_armor(&self, furniture: ReferenceKey) -> bool {
        self.limbs.world.thing(furniture).is_some_and(|thing| thing.is_power_armor)
    }

    fn has_area(&self) -> bool {
        self.limbs.person.facts().has_area
    }

    fn patrol_pause(&self, marker: ReferenceKey) -> Option<f32> {
        self.limbs.world.post(marker)?.seconds
    }

    fn target(&self, input: u8) -> Option<ReferenceKey> {
        self.target_of(input)
    }

    fn stands_for(&self, target: &PackageTarget) -> Option<ReferenceKey> {
        self.finder().target(target)
    }

    fn is_target(&self, input: u8, reference: ReferenceKey) -> bool {
        self.inputs.is_target(input, reference, &self.finder())
    }

    fn next_target(&mut self, input: u8) -> bool {
        self.drop_first(input)
    }

    fn idle(&self) -> Option<Link<Idle>> {
        self.limbs.person.facts().idle
    }

    fn wants_new_idle(&self) -> bool {
        self.limbs.person.facts().wants_new_idle
    }

    fn is_eating(&self) -> bool {
        self.limbs.person.facts().is_eating
    }

    fn begin_use(&mut self, order: UseOrder<WayKey>) -> Usage {
        let mut usage = Activation::with(None, None, 1, Some(order.area));
        (usage.is_exact, usage.way) = (order.is_exact, order.path);
        self.aim_use(&mut usage, order.target);
        usage.object = usage.goal.object(self);
        usage
    }

    fn go_on_use(&mut self, usage: &mut Usage) {
        let (habits, seconds) = (self.limbs.settings.using, self.seconds);
        usage.go_on_as_ordered(&habits, seconds, self);
    }

    fn path_of_use(&self, usage: &Usage) -> Option<WayKey> {
        usage.way
    }

    fn follow_in_use(&mut self, usage: &mut Usage, path: WayKey) {
        usage.way = Some(path);
    }

    fn aim_use(&mut self, usage: &mut Usage, target: live::Target) {
        usage.goal = match target {
            live::Target::Input(number) => {
                Goal::Input(self.procedure.inputs.iter().position(|&input| input == Some(number)).unwrap_or(0))
            }
            live::Target::Chosen(reference) => Goal::Only(reference),
        };
    }

    fn begin_stroll(&mut self, stroll: Stroll) -> Wander {
        Wander {
            area: Some(stroll.area),
            prefers_roads: stroll.only_preferred,
            least_distance: stroll.least_distance,
            ..Wander::default()
        }
    }

    fn go_on_stroll(&mut self, stroll: &mut Wander) -> Outcome {
        let inputs = wander::Inputs {
            prefers_roads: stroll.prefers_roads,
            rides: false,
            least_distance: Some(stroll.least_distance),
        };
        self.wander(stroll, inputs, || None);
        Outcome::Continues
    }

    fn end_pause(&mut self, stroll: &mut Wander) {
        stroll.end_pause_in(0.0, self.limbs.person.facts().now);
    }

    fn act(&mut self, deed: live::Deed<WayKey>) {
        match Deed::of_resident(deed) {
            Ok(deed) => self.limbs.act(deed),
            Err(Approach { distance_squared, radius }) => self.limbs.approach(distance_squared, radius),
        }
    }

    pass! { limbs.world =>
        fn purpose(&self, furniture: ReferenceKey) -> Option<Purpose>;
        fn idle_marker(&self, object: ReferenceKey) -> Option<&IdleMarker>;
        fn objects_near(&self, position: Vec3, radius: f32, kind: Kind) -> Vec<ReferenceKey>;
        fn is_locked(&self, object: ReferenceKey) -> bool;
        fn has_keyword(&self, object: ReferenceKey, keyword: Link<Keyword>) -> bool;
    }
    pass! { limbs.person =>
        fn turn(&mut self, heading: f32, tolerance: f32) -> bool;
        fn ways_in(&self, furniture: ReferenceKey) -> Vec<Place<Animation>>;
        fn free_place(&self, furniture: ReferenceKey, counts_reserved: bool) -> Option<u32>;
        fn reserve(&mut self, furniture: ReferenceKey, place: u32, is_reserved: bool) -> bool;
        fn reserve_free(&mut self, furniture: ReferenceKey) -> Option<u32>;
        fn completes_group(&self, furniture: ReferenceKey) -> bool;
        fn may_use(&self, object: ReferenceKey, needs_owner: bool) -> bool;
        fn possible_idles(&self, marker: ReferenceKey) -> Vec<Link<Idle>>;
        fn has_idle_for(&self, marker: ReferenceKey) -> bool;
        fn may_look_around(&mut self) -> bool;
        fn count_look(&mut self);
        fn is_offered(&self, object: ReferenceKey) -> bool;
        fn can_use(&self, furniture: ReferenceKey) -> bool;
        fn play(&mut self, idle: Option<Link<Idle>>) -> bool;
        fn play_eating(&mut self, food: Link<Any>) -> bool;
    }
}

impl<W: World, P: Somebody> Doing<'_, W, P> {
    /// Wanders for a frame.
    pub fn wander(&mut self, wander: &mut Wander, inputs: wander::Inputs, area: impl FnOnce() -> Option<Area>) {
        let facts = self.limbs.person.facts();
        let (world, settings) = (self.limbs.world, self.limbs.settings);
        let scene = wander::Scene {
            person: self.limbs.me,
            inputs,
            world,
            is_near_player: facts.closeness == Some(Closeness::High),
            now: facts.now,
            settings: &settings.wander,
            pauses: &settings.pauses,
        };
        // Chance is a part of the person, who is asked for other things at the same time.
        let mut random = self.limbs.person.random().clone();
        wander.go_on(&scene, area, &mut self.limbs, &mut random);
        *self.limbs.person.random() = random;
    }
}

impl<W: World, P: Somebody> Loaded for Doing<'_, W, P> {
    fn is_drawn(&self) -> bool {
        self.limbs.person.facts().has_model
    }

    fn is_set_up(&self, object: ReferenceKey) -> bool {
        self.limbs.world.thing(object).is_some_and(|thing| thing.is_loaded)
            || self.limbs.world.presence(object).is_some_and(|presence| presence.is_cell_loaded)
    }

    fn places_to_be_in(&self, furniture: ReferenceKey) -> Vec<u32> {
        self.limbs.person.ways_out(furniture)
    }

    fn use_free(&mut self, furniture: ReferenceKey) -> Option<u32> {
        self.limbs.person.use_free_place(furniture)
    }

    fn fights(&self) -> bool {
        self.limbs.person.facts().is_in_combat
    }

    fn is_for_fights(&self, furniture: ReferenceKey) -> bool {
        self.limbs.person.is_for_fights(furniture)
    }

    fn is_stopped(&self) -> bool {
        self.limbs.world.is_stopped()
    }
}

/// What is remembered of somebody who does something at a point of a patrol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stay {
    /// At an idle marker.
    pub marker: Option<AtMarker<WayKey>>,
    /// On furniture.
    pub seat: Option<Rest<WayKey, Usage>>,
}

/// Somebody on patrol, with what they remember of their point.
pub(super) struct Patrolling<'a, 'b, W, P> {
    /// The person.
    pub doing: &'a mut Doing<'b, W, P>,
    /// What they do there.
    pub stay: &'a mut Stay,
}

impl<W: World, P: Somebody> Walker for Patrolling<'_, '_, W, P> {
    pass! { doing.limbs =>
        fn way(&self) -> Option<WayKey>;
        fn on_way(&self) -> OnWay;
        fn may_search(&mut self) -> bool;
        fn go(&mut self, order: &Order) -> Option<WayKey>;
        fn stop(&mut self);
        fn get_up(&mut self);
        fn mount(&mut self, rides: bool) -> bool;
        fn set_movement(&mut self, movement: Movement, as_package_says: bool);
    }
}

impl<W: World, P: Somebody> Posts for Patrolling<'_, '_, W, P> {
    pass! { doing.limbs =>
        fn is_there(&self, point: ReferenceKey) -> bool;
        fn next(&self, point: ReferenceKey) -> Option<ReferenceKey>;
        fn keep(&mut self, point: ReferenceKey);
        fn is_free(&mut self, point: ReferenceKey) -> bool;
        fn take(&mut self, point: ReferenceKey) -> bool;
        fn give_back(&mut self, point: ReferenceKey);
    }

    fn space(&self, point: ReferenceKey) -> Option<Space> {
        Posts::space(&self.doing.limbs, point)
    }
}

impl<W: World, P: Somebody> Patroller for Patrolling<'_, '_, W, P> {
    fn sentry(&self) -> Sentry {
        let facts = self.doing.limbs.person.facts();
        Sentry {
            place: facts.place,
            heading: facts.body.angles.z,
            can_move: facts.can_move,
            is_on_furniture: facts.is_resting(),
            is_busy_with_furniture: facts.posture != Posture::Up,
            is_seated: matches!(
                facts.posture,
                Posture::WaitsToSit | Posture::Sitting | Posture::WaitsToSleep | Posture::Sleeping
            ),
            furniture: facts.occupied_furniture,
            chosen_furniture: facts.furniture,
            flight: facts.flight,
            is_flier: facts.has_wings,
            can_take_off: facts.can_fly,
            has_model: facts.has_model,
            is_deleted: facts.is_deleted,
            floats: facts.floats,
            looks_at_something: facts.looks_at_something,
            has_idles: facts.has_idles,
            package_has_speed: self.doing.limbs.package_speed().is_some(),
        }
    }

    fn post(&self, point: ReferenceKey) -> Option<Post> {
        self.doing.limbs.world.post(point)
    }

    fn order(&self, way: WayKey) -> Option<Order> {
        self.doing.limbs.person.journey(way).map(|journey| journey.order)
    }

    fn ask(&mut self, order: &Order) -> WayKey {
        self.doing.limbs.person.go(Journey::from(*order), None).0
    }

    fn set_target(&mut self, target: ReferenceKey) {
        self.doing.act(Deed::Target(Some(target)));
    }

    fn may_set_out(&mut self) -> bool {
        let person = &mut *self.doing.limbs.person;
        person.facts().player_sleeps > 0 || person.has_time_to_search()
    }

    fn set_end_pace(&mut self, way: WayKey, pace: f32) {
        if let Some(journey) = self.doing.limbs.person.journey_mut(way) {
            journey.order.end_pace = pace;
        }
    }

    fn pace(&self) -> f32 {
        self.doing.limbs.person.facts().pace
    }

    fn movement_for(&self, distance_squared: f32, radius: f32) -> Movement {
        let limit = radius * radius;
        let errand = Errand::Approach { distance: distance_squared, limits: [limit, limit * 4.0] };
        self.doing.limbs.person.movement_for(errand)
    }

    fn prepare(&mut self, order: &Order) -> WayKey {
        self.doing.limbs.person.look_for(Journey::from(*order))
    }

    fn answer(&mut self) -> Option<(WayKey, Option<Path>)> {
        let (search, found) = self.doing.limbs.person.answer(None)?;
        Some((search, found.map(|found| found.path)))
    }

    fn cancel_searches(&mut self) {
        self.doing.act(Deed::ForgetSearches);
    }

    fn change_to(&mut self, order: Order, path: Option<Path>) -> WayKey {
        self.doing.limbs.person.change_to(Journey::from(order), path, None)
    }

    fn look_ahead(&mut self) {
        self.doing.act(Deed::LookAhead);
    }

    fn forget_pause(&mut self) {
        self.doing.act(Deed::ForgetPause);
    }

    fn keep_idle(&mut self) {
        self.doing.act(Deed::KeepIdle);
    }

    fn begin_marker(&mut self, marker: ReferenceKey) {
        self.stay.marker = Some(AtMarker::new(Some(marker)));
    }

    fn use_marker(&mut self) {
        let habits = self.doing.limbs.settings.pastimes;
        if let Some(marker) = &mut self.stay.marker {
            marker.spend_time(self.doing, &habits);
        }
    }

    fn leave_marker(&mut self) {
        if let Some(marker) = self.stay.marker.take() {
            marker.stop(self.doing);
        }
    }

    fn sit_down(&mut self, furniture: ReferenceKey) {
        self.stay.seat = Some(Rest::new(live::Target::Chosen(Some(furniture)), false));
    }

    fn sit_down_again(&mut self, furniture: ReferenceKey) {
        let target = live::Target::Chosen(Some(furniture));
        if let Some(seat) = &mut self.stay.seat {
            seat.target = target;
            if let Some(usage) = &mut seat.usage {
                self.doing.aim_use(usage, target);
            }
        }
    }

    fn go_on_sitting_down(&mut self) {
        let habits = self.doing.limbs.settings.pastimes;
        if let Some(seat) = &mut self.stay.seat {
            seat.go_on(self.doing, &habits);
        }
    }

    fn is_way_valid(&self) -> bool {
        self.doing.limbs.person.on_way().is_found()
    }

    fn take_off(&mut self) {
        self.doing.act(Deed::BeginFlight(Flight::Cruising));
    }

    fn land_at(&mut self, point: ReferenceKey) {
        self.doing.act(Deed::LandOn { target: point, searches: false });
    }

    fn stop_flying(&mut self) {
        self.doing.act(Deed::StopFlying);
    }

    fn speed(&self) -> f32 {
        self.doing.limbs.person.facts().body.motion.speed
    }

    fn distance_through_doors(&self, point: ReferenceKey) -> Option<f32> {
        self.doing.limbs.person.distance_through_doors(point)
    }

    fn warp_to(&mut self, point: ReferenceKey) -> bool {
        self.doing.limbs.person.warp_to(point, Warp::Together)
    }

    pass! { doing.limbs.person =>
        fn count_search(&mut self);
        fn go_straight(&mut self, points: &[ReferenceKey]) -> Option<WayKey>;
    }
}

/// Whether something of a kind is a container, or can be inside of one.
fn is_portable(kind: Tag) -> bool {
    matches!(
        &kind.0,
        b"CONT"
            | b"SCRL"
            | b"ARMO"
            | b"BOOK"
            | b"INGR"
            | b"LIGH"
            | b"MISC"
            | b"WEAP"
            | b"AMMO"
            | b"KEYM"
            | b"ALCH"
            | b"NOTE"
            | b"SLGM"
            | b"LVLI"
            | b"COBJ"
    )
}
