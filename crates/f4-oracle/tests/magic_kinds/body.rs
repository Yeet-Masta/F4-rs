//! What only some kinds of effects ask about people and everything around them, and how they answer here.

use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    explosion::Explosion,
    magic::{Archetype, SpellKind},
};
use f4_gameplay::magic::{
    active::{EffectKey, Hit, World as _},
    effects::{Arrival, Deeds, Footing, Goal, Held, Hold, Message, Motion, MotionState, Room, Spill, Summons, Way},
};
use f4_world::{ActorKey, ReferenceKey, lock::Lock};
use glam::Vec3;

use crate::stage::{Did, Stage};

/// What is special about the body and the mind of somebody.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub is_undead: bool,
    pub is_human: bool,
    pub staggers: bool,
    pub can_be_disarmed: bool,
    pub can_fall: bool,
    pub has_soul: bool,
    pub is_essential: bool,
    pub can_rise: bool,
    pub has_risen: bool,
    pub commander: Option<usize>,
    pub is_fleeing: bool,
    pub fights_player: bool,
    pub ward_limit: f32,
    pub is_lit: bool,
    pub is_flying: bool,
    pub enemy: Option<usize>,
    /// The slots of weapons, each with its enchantment.
    pub weapons: Vec<(u32, Option<FormId>)>,
    pub has_weapon_out: bool,
    pub motion: Option<Motion>,
    pub has_power_armor: bool,
    pub is_whole: bool,
    pub is_ridden: bool,
    pub is_removed: bool,
    pub has_process_near: bool,
    pub can_be_moved: bool,
    pub facing: f32,
    pub jumps: bool,
    /// How long they count as having fallen, and from where.
    pub fall: (f32, f32),
    pub lock: Option<Lock>,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            is_undead: false,
            is_human: true,
            staggers: false,
            can_be_disarmed: true,
            can_fall: true,
            has_soul: true,
            is_essential: false,
            can_rise: false,
            has_risen: false,
            commander: None,
            is_fleeing: false,
            fights_player: false,
            ward_limit: 0.0,
            is_lit: false,
            is_flying: false,
            enemy: None,
            weapons: Vec::new(),
            has_weapon_out: false,
            motion: None,
            has_power_armor: false,
            is_whole: true,
            is_ridden: false,
            is_removed: false,
            has_process_near: true,
            can_be_moved: true,
            facing: 0.0,
            jumps: false,
            fall: (1.0, 1.0),
            lock: None,
        }
    }
}

/// What kinds of effects ask about everything but people.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    /// The hazards that can appear, and how many have.
    pub hazards: Vec<ReferenceKey>,
    pub hazard_count: usize,
    pub light_target: Option<usize>,
    pub clock: u64,
    pub speed: f32,
    pub slowdown: f32,
    /// Whether somebody sees the player. Nothing if the answer comes later.
    pub sight: Option<bool>,
    pub disguise: Option<usize>,
    pub marker: Option<usize>,
    pub goal: Option<usize>,
    pub has_way: bool,
    pub arrival: Arrival,
    pub creature: Option<usize>,
    pub has_ground: bool,
    pub drain_rate: Option<FormId>,
    /// What the player looks at and can move.
    pub looked_at: Option<usize>,
    /// What the player holds, how far away, and how far that can be.
    pub held: Option<usize>,
    pub hold: Hold,
    pub can_grab: bool,
    /// What came out of an explosion.
    pub came_out: Option<usize>,
}

impl Default for Around {
    fn default() -> Self {
        Self {
            hazards: Vec::new(),
            hazard_count: 0,
            light_target: None,
            clock: 1000,
            speed: 1.0,
            slowdown: 0.0,
            sight: Some(false),
            disguise: None,
            marker: None,
            goal: None,
            has_way: true,
            arrival: Arrival::Shows,
            creature: None,
            has_ground: true,
            drain_rate: None,
            looked_at: None,
            held: None,
            hold: Hold { distance: 300.0, reach: 500.0 },
            can_grab: true,
            came_out: None,
        }
    }
}

/// How hard a lock is where it is, which depends on the place as well.
pub fn level_here(lock: &Lock) -> i32 {
    i32::from(lock.level) + 10 * i32::from(lock.flags & Lock::IS_LEVELED != 0)
}

/// The bits of a number, which are the same for all that are none.
pub fn bits(number: f32) -> u32 {
    if number.is_nan() { f32::NAN.to_bits() } else { number.to_bits() }
}

pub fn bits_of(place: Vec3) -> [u32; 3] {
    place.to_array().map(bits)
}

/// Where somebody gets who goes straight to a place.
pub fn walked(to: Vec3, is_large: bool) -> Vec3 {
    to * if is_large { 0.5 } else { 0.75 } + Vec3::new(3.0, 1.0, 2.0)
}

/// The ground that is found around a place.
pub fn ground(near: Vec3) -> Vec3 {
    near * 1.25 + Vec3::Z * 7.0
}

/// How wide whoever is summoned is, which depends on their record.
pub fn width(base: FormId) -> f32 {
    (base.0 % 7) as f32 * 20.0 + 10.0
}

/// How much room somebody takes.
pub fn radius(who: usize) -> f32 {
    20.0 + 5.0 * who as f32
}

/// The ground under somebody.
pub fn ground_under(position: [f32; 3]) -> Vec3 {
    Vec3::from(position) + Vec3::new(1.0, 2.0, -3.0)
}

/// Where a way of the test is after one went along it so many times, and where it leads to there.
pub fn waypoint(count: u32) -> (Vec3, Vec3) {
    // Every third one is so close to the one before that it is left out.
    let along = [0.0, 510.0, 900.0][count as usize % 3] + 1500.0 * (count / 3) as f32;
    (Vec3::new(along, 20.0, 5.0), Vec3::new(1.0, count as f32, 0.5))
}

struct Road(u32);

impl Way for Road {
    fn advance(&mut self, _: f32) -> (Vec3, Vec3) {
        let here = waypoint(self.0);
        self.0 += 1;
        here
    }
}

/// Where the eyes of the player are, where they look, and where things are held.
pub const EYES: [Vec3; 3] = [Vec3::new(10.0, 20.0, 120.0), Vec3::new(0.6, 0.75, -0.25), Vec3::new(210.0, 330.0, 40.0)];

impl Stage {
    fn index_from(&self, who: Option<ActorKey>) -> u32 {
        who.map_or(u32::MAX, |who| self.index(who.into()) as u32)
    }

    pub fn deed(&mut self, what: &'static str, who: usize, data: &[u32]) {
        self.did.push(Did::Deed { what, who, data: data.to_vec() });
    }

    fn did_to(&mut self, what: &'static str, who: ActorKey, data: &[u32]) {
        self.deed(what, self.index(who.into()), data);
    }

    fn body(&self, who: ActorKey) -> &Body {
        &self.people[self.index(who.into())].body
    }

    fn body_mut(&mut self, who: ActorKey) -> &mut Body {
        let who = self.index(who.into());
        &mut self.people[who].body
    }

    /// Changes the enchantment of a weapon in some slot.
    pub fn enchant_slot(&mut self, who: usize, slot: u32, enchantment: Option<FormId>) {
        self.deed("enchanted", who, &[slot, enchantment.unwrap_or_default().0]);
        for weapon in &mut self.people[who].body.weapons {
            if weapon.0 == slot {
                weapon.1 = enchantment;
            }
        }
    }

    pub fn lights(&self) -> i32 {
        self.people.iter().filter(|person| person.body.is_lit).count() as i32
    }

    /// Puts a hazard somewhere. Gives its number.
    pub fn spill(&mut self, who: usize, data: &[u32]) -> Option<usize> {
        self.deed("spilled", who, data);
        let number = self.around.hazard_count;
        // Some do not come.
        self.around.hazard_count += 1;
        (number % 5 != 3).then_some(number)
    }

    pub fn place_creature(&mut self, data: &[u32]) -> Option<usize> {
        self.deed("summoned", 0, data);
        self.around.creature
    }
}

impl Deeds for Stage {
    fn damage(&self, who: ActorKey, value: Link<ActorValue>) -> f32 {
        self.people[self.index(who.into())].modifier(value.id, 2)
    }

    fn ward_limit(&self, who: ActorKey) -> f32 {
        self.body(who).ward_limit
    }

    fn set_ward_limit(&mut self, who: ActorKey, limit: f32) {
        self.did_to("ward limit", who, &[bits(limit)]);
        self.body_mut(who).ward_limit = limit;
    }

    fn stop_fighting(&mut self, who: ActorKey) {
        self.did_to("stops fighting", who, &[]);
    }

    fn make_peace_with(&mut self, who: ActorKey) {
        self.did_to("gets peace", who, &[]);
    }

    fn is_fleeing(&self, who: ActorKey) -> bool {
        self.body(who).is_fleeing
    }

    fn stop_fleeing(&mut self, who: ActorKey) {
        self.did_to("stops fleeing", who, &[]);
    }

    fn forget_fear_of(&mut self, who: ActorKey) {
        let who = self.index(who.into());
        for other in (0..self.people.len()).filter(|&other| other != who) {
            self.deed("forgets fear", other, &[who as u32]);
        }
    }

    fn thinks(&self, _: ActorKey) -> bool {
        true
    }

    fn is_fighting_with(&self, who: ActorKey, _: ActorKey) -> bool {
        self.body(who).fights_player
    }

    fn is_human(&self, who: ActorKey) -> bool {
        self.body(who).is_human
    }

    fn is_undead(&self, who: ActorKey) -> bool {
        self.body(who).is_undead
    }

    fn set_ghost(&mut self, who: ActorKey, is_ghost: bool) {
        self.did_to("ghost", who, &[is_ghost.into()]);
    }

    fn stagger(&mut self, who: ActorKey, by: Option<ActorKey>, strength: i32) {
        let by = self.index_from(by);
        self.did_to("staggers", who, &[by, strength as u32]);
    }

    fn is_staggering(&self, who: ActorKey) -> bool {
        self.body(who).staggers
    }

    fn can_be_disarmed(&self, who: ActorKey) -> bool {
        self.body(who).can_be_disarmed
    }

    fn disarm(&mut self, who: ActorKey, by: Option<ActorKey>) {
        let by = self.index_from(by);
        self.did_to("is disarmed", who, &[by]);
    }

    fn can_be_paralyzed(&self, who: ActorKey) -> bool {
        self.body(who).can_fall
    }

    fn paralyze(&mut self, who: ActorKey) {
        self.did_to("falls", who, &[]);
    }

    fn stop_talking(&mut self, who: ActorKey) {
        self.did_to("stops talking", who, &[]);
    }

    fn forget_fall(&mut self, who: ActorKey) {
        let body = self.body_mut(who);
        if body.motion.is_some() {
            body.fall = (0.0, 0.0);
        }
    }

    fn has_soul(&self, who: ActorKey) -> bool {
        self.body(who).has_soul
    }

    fn is_essential(&self, who: ActorKey, by_player: bool) -> bool {
        self.body(who).is_essential && !by_player
    }

    fn set_opacity(&mut self, who: ActorKey, opacity: f32) {
        self.did_to("opacity", who, &[bits(opacity)]);
    }

    fn set_refraction(&mut self, who: ActorKey, strength: f32) {
        self.did_to("refraction", who, &[bits(strength)]);
    }

    fn end_refraction(&mut self, who: ActorKey) {
        self.did_to("no refraction", who, &[]);
    }

    fn set_darkness(&mut self, who: ActorKey, light: f32) {
        if self.has_model(who.into()) {
            self.did_to("darkness", who, &[bits(light)]);
        }
    }

    fn is_lit_by_magic(&self, who: ActorKey) -> bool {
        self.body(who).is_lit
    }

    fn count_magic_lights(&self) -> i32 {
        self.lights()
    }

    fn light_up(&mut self, who: ActorKey, light: Link<Any>) -> bool {
        let has_place = self.has_model(who.into());
        if has_place {
            self.did_to("shines", who, &[light.id.0]);
            self.body_mut(who).is_lit = true;
        }
        has_place
    }

    fn put_out(&mut self, who: ActorKey) {
        self.did_to("is put out", who, &[]);
        self.body_mut(who).is_lit = false;
    }

    fn light_target(&self) -> Option<ActorKey> {
        self.around.light_target.map(|who| self.keys[who])
    }

    fn set_light_target(&mut self, who: Option<ActorKey>) {
        let who = who.map(|who| self.index(who.into()));
        self.deed("light target", who.unwrap_or(usize::MAX), &[]);
        self.around.light_target = who;
    }

    fn people_within(&mut self, center: ReferenceKey, radius: f32) -> Vec<ActorKey> {
        self.deed("looks around", self.index(center), &[bits(radius)]);
        self.keys.clone()
    }

    fn pass_on(&mut self, target: ActorKey, hit: &Hit) -> bool {
        self.with_effects(self.index(target.into()), |affected| affected.hit(hit)).succeeded()
    }

    fn end_effects_of(&mut self, who: ActorKey, archetype: Archetype, caster: Option<ActorKey>) {
        self.with_effects(self.index(who.into()), |affected| affected.dispel_archetype(archetype, caster));
    }

    fn end_place_of(&mut self, who: ActorKey, magic: FormId, place: usize, caster: Option<ActorKey>) {
        self.with_effects(self.index(who.into()), |affected| affected.dispel_place(magic, place, caster, false));
    }

    fn milliseconds(&self) -> u64 {
        self.around.clock
    }

    fn can_be_reanimated(&self, who: ActorKey) -> bool {
        self.body(who).can_rise
    }

    fn reanimate(&mut self, who: ActorKey, by: ActorKey, magic: FormId) {
        let by = self.index(by.into()) as u32;
        self.did_to("is healed", who, &[]);
        self.did_to("is brought back", who, &[by, magic.0]);
    }

    fn has_risen(&self, who: ActorKey) -> bool {
        self.body(who).has_risen && !self.people[self.index(who.into())].is_down
    }

    fn kill_again(&mut self, who: ActorKey) {
        self.did_to("dies", who, &[]);
    }

    fn collapse(&mut self, who: ActorKey) {
        self.did_to("collapses", who, &[]);
    }

    /// Nothing shows that in the game but a mark of the person.
    fn end_reanimation(&mut self, _: ActorKey) {}

    fn commander(&self, who: ActorKey) -> Option<ActorKey> {
        self.body(who).commander.map(|who| self.keys[who])
    }

    fn command(&mut self, who: ActorKey, commander: ActorKey) {
        let commander = self.index(commander.into());
        self.did_to("obeys", who, &[commander as u32]);
        self.body_mut(who).commander = Some(commander);
    }

    fn keep_commanding(&mut self, who: ActorKey, commander: ActorKey) {
        let commander = self.index(commander.into());
        self.did_to("still obeys", who, &[commander as u32]);
    }

    fn release(&mut self, who: ActorKey) {
        self.did_to("is free", who, &[]);
        self.body_mut(who).commander = None;
    }

    fn hand_over(&mut self, who: ActorKey, commander: Option<ActorKey>) {
        let commander = self.index_from(commander);
        self.did_to("is handed over", who, &[commander]);
    }

    fn forget_command(&mut self, commander: ActorKey) {
        self.did_to("forgets command", commander, &[]);
    }

    fn keep(&mut self, who: ActorKey, owner: Option<ActorKey>) {
        let owner = self.index_from(owner);
        self.did_to("is kept", who, &[owner]);
    }

    fn let_go(&mut self, who: ActorKey, owner: Option<ActorKey>) {
        let owner = self.index_from(owner);
        self.did_to("is let go", who, &[owner]);
    }

    fn send_back(&mut self, who: ActorKey) -> bool {
        self.did_to("is sent back", who, &[]);
        self.body(who).commander.is_some()
    }

    fn stance(&self, who: ActorKey) -> (Vec3, Vec3) {
        let person = &self.people[self.index(who.into())];
        (person.position.into(), Vec3::new(0.0, 0.0, person.body.facing))
    }

    fn is_flying(&self, who: ActorKey) -> bool {
        self.body(who).is_flying
    }

    fn enemy(&self, who: ActorKey) -> Option<ActorKey> {
        self.body(who).enemy.map(|who| self.keys[who])
    }

    fn footing(&mut self, who: ActorKey) -> Footing {
        let who = self.index(who.into());
        let person = &self.people[who];
        Footing { ground: ground_under(person.position), radius: radius(who), facing: person.body.facing }
    }

    fn width(&self, base: Link<Any>) -> Option<f32> {
        Some(width(base.id))
    }

    fn walk_straight(&mut self, from: ActorKey, to: Vec3, is_large: bool) -> Vec3 {
        let [x, y, z] = bits_of(to);
        self.did_to("walks", from, &[x, y, z, is_large.into()]);
        walked(to, is_large)
    }

    fn find_ground(&mut self, room: &Room) -> Option<Vec3> {
        let [x, y, z] = bits_of(room.near);
        let taken = bits_of(room.taken);
        let data = [x, y, z, bits(room.search_radius), bits(room.radius), bits(room.taken_radius)];
        self.did_to("looks for room", room.summoner, &[&data[..], &taken].concat());
        self.around.has_ground.then(|| ground(room.near))
    }

    fn begin_arrival(&mut self, (of, _): (ReferenceKey, EffectKey), at: Vec3) {
        self.deed("arrives", self.index(of), &bits_of(at));
    }

    fn arrival(&self, _: (ReferenceKey, EffectKey)) -> Arrival {
        self.around.arrival
    }

    fn show_arrival(&mut self, _: (ReferenceKey, EffectKey), _: ActorKey) {
        self.deed("arrival shows", 0, &[]);
    }

    fn end_arrival(&mut self, _: (ReferenceKey, EffectKey)) {
        self.deed("arrival ends", 0, &[]);
    }

    fn resume_arrival(&mut self, _: (ReferenceKey, EffectKey)) {
        panic!("the test does not save arrivals");
    }

    fn summon(&mut self, summons: &Summons) -> Option<ActorKey> {
        let data = [[summons.base.id.0].as_slice(), &bits_of(summons.place), &bits_of(summons.rotation)].concat();
        self.place_creature(&data).map(|who| self.keys[who])
    }

    fn is_whole(&self, who: ActorKey) -> bool {
        self.body(who).is_whole
    }

    fn appear(&mut self, who: ActorKey) {
        self.did_to("appears", who, &[]);
    }

    fn set_commander(&mut self, who: ActorKey, commander: ActorKey) {
        let commander = self.index(commander.into());
        self.did_to("knows commander", who, &[commander as u32]);
        self.body_mut(who).commander = Some(commander);
    }

    fn is_ridden(&self, who: ActorKey) -> bool {
        self.body(who).is_ridden
    }

    fn is_removed(&self, who: ActorKey) -> bool {
        self.body(who).is_removed
    }

    fn is_near(&self, who: ActorKey) -> bool {
        self.body(who).has_process_near
    }

    fn kill(&mut self, who: ActorKey) {
        self.did_to("dies", who, &[]);
    }

    fn fade_away(&mut self, who: ActorKey) {
        self.did_to("fades away", who, &[]);
    }

    fn remove(&mut self, who: ActorKey) {
        self.did_to("is removed", who, &[]);
    }

    fn place(&self, what: ReferenceKey) -> Vec3 {
        self.people[self.index(what)].position.into()
    }

    fn can_have_lock(&self, what: ReferenceKey) -> bool {
        self.people[self.index(what)].is_thing
    }

    fn lock(&self, what: ReferenceKey) -> Option<Lock> {
        self.people[self.index(what)].body.lock.clone()
    }

    fn lock_level(&self, what: ReferenceKey) -> i32 {
        self.lock(what).map_or(0, |lock| level_here(&lock))
    }

    fn set_lock(&mut self, what: ReferenceKey, lock: Lock) {
        let what = self.index(what);
        self.deed("is locked", what, &[]);
        self.people[what].body.lock = Some(lock);
    }

    fn unlock(&mut self, what: ReferenceKey) {
        self.deed("is unlocked", self.index(what), &[]);
    }

    fn place_hazard(&mut self, hazard: &Spill) -> Option<ReferenceKey> {
        let owner = self.index_from(hazard.owner);
        let numbers = [hazard.magnitude, hazard.duration, hazard.radius].map(bits);
        let direction = bits_of(hazard.direction.unwrap_or(Vec3::ZERO));
        let data = [[hazard.hazard.id.0, owner, hazard.lasts.into()], numbers, bits_of(hazard.place), direction];
        let number = self.spill(self.index(hazard.at), &data.concat())?;
        Some(self.around.hazards[number])
    }

    fn end_hazard(&mut self, hazard: ReferenceKey) {
        let number = self.around.hazards.iter().position(|&other| other == hazard).expect("a hazard");
        self.deed("hazard ends", number, &[]);
    }

    fn came_from(&self, what: ReferenceKey, _: Link<Explosion>, _: Option<ActorKey>) -> bool {
        self.around.came_out == Some(self.index(what))
    }

    fn quest_goals(&mut self) -> Vec<Goal> {
        let goal = |who: usize| Goal { reference: self.keys[who].into(), walk: 100.0 };
        self.around.goal.map(goal).into_iter().collect()
    }

    fn map_marker(&mut self) -> Option<ReferenceKey> {
        self.around.marker.map(|who| self.keys[who].into())
    }

    fn find_way(&mut self, to: ReferenceKey) -> Option<Box<dyn Way>> {
        self.deed("looks for way", self.index(to), &[]);
        self.around.has_way.then(|| Box::new(Road(0)) as Box<dyn Way>)
    }

    fn say(&mut self, message: Message) {
        self.deed("reads", message as usize, &[]);
    }

    fn time_speed(&self) -> f32 {
        self.around.speed
    }

    fn slowdown(&self) -> f32 {
        self.around.slowdown
    }

    fn slow_time(&mut self, strength: f32, for_player: f32) {
        self.deed("slows time", 0, &[bits(strength), bits(for_player)]);
        self.around.slowdown = strength;
    }

    fn sound_of_slow_time(&mut self, begins: bool) {
        self.deed("sound of time", 0, &[begins.into()]);
    }

    fn look_for_player(&mut self) -> Option<bool> {
        self.deed("looks for player", 0, &[]);
        self.around.sight
    }

    fn disguise(&self) -> Option<ActorKey> {
        self.around.disguise.map(|who| self.keys[who])
    }

    fn put_on_disguise(&mut self, who: ActorKey) {
        self.did_to("is played", who, &[]);
        self.around.disguise = Some(self.index(who.into()));
    }

    fn take_off_disguise(&mut self, who: ActorKey) {
        self.did_to("is not played", who, &[]);
        if self.around.disguise == Some(self.index(who.into())) {
            self.around.disguise = None;
        }
    }

    fn sound_of_failure(&mut self, kind: Option<SpellKind>) {
        self.deed("sound of failure", 0, &[kind.expect("a kind") as u32]);
    }

    fn motion(&self, who: ActorKey) -> Option<Motion> {
        self.body(who).motion
    }

    fn wears_power_armor(&self, who: ActorKey) -> bool {
        self.body(who).has_power_armor
    }

    fn power_drain_rate(&self) -> Option<Link<ActorValue>> {
        self.around.drain_rate.map(Link::new)
    }

    fn start_thrust(&mut self, who: ActorKey) {
        self.did_to("starts thrust", who, &[]);
    }

    fn stop_thrust(&mut self, who: ActorKey, fall: Option<f32>) {
        if let Some(seconds) = fall {
            self.fall_from_here(who);
            self.body_mut(who).fall.1 = seconds;
            self.did_to("stops flying", who, &[]);
        }
    }

    fn push_up(&mut self, who: ActorKey, speed: f32, seconds: f32) {
        self.did_to("is pushed", who, &[bits(speed), bits(seconds)]);
    }

    fn fall_from_here(&mut self, who: ActorKey) {
        self.did_to("falls from here", who, &[]);
        self.body_mut(who).fall.0 = HEIGHT_OF_FALL;
    }

    fn telekinesis_target(&mut self) -> Option<ReferenceKey> {
        self.around.looked_at.map(|who| self.keys[who].into())
    }

    fn can_be_moved(&mut self, what: ReferenceKey) -> bool {
        self.people[self.index(what)].body.can_be_moved
    }

    /// The game finds nothing without bodies of Havok.
    fn things_near(&mut self, _: ReferenceKey) -> Vec<ReferenceKey> {
        Vec::new()
    }

    fn drop_all(&mut self) {
        self.deed("drops all", 0, &[]);
        self.around.held = None;
    }

    fn grab(&mut self, what: ReferenceKey, distance: Option<f32>) -> bool {
        let who = self.index(what);
        self.deed("grabs", who, &[bits(distance.unwrap_or(0.0))]);
        if self.around.can_grab {
            self.around.held = Some(who);
        }
        self.around.can_grab
    }

    fn disturb(&mut self, what: ReferenceKey) {
        self.deed("is disturbed", self.index(what), &[]);
    }

    fn eyes(&mut self) -> (Vec3, Vec3) {
        (EYES[0], EYES[1])
    }

    fn held_at(&self) -> Option<Vec3> {
        self.around.held.map(|_| EYES[2])
    }

    fn holds_by_telekinesis(&self, what: Option<ReferenceKey>) -> bool {
        self.around.held.is_some_and(|held| what == Some(self.keys[held].into()))
    }

    fn hold(&self) -> Hold {
        self.around.hold
    }

    fn set_hold(&mut self, distance: f32) {
        self.around.hold.distance = distance;
    }

    fn move_held(&mut self) {
        self.deed("moves held", 0, &[bits(self.around.hold.distance)]);
    }

    fn let_fly(&mut self, damage_factor: f32, speed: Option<f32>) {
        self.deed("lets fly", 0, &[bits(damage_factor), speed.is_some().into(), bits(speed.unwrap_or(0.0))]);
    }

    fn sound_of_telekinesis(&mut self) {}

    fn has_weapon_out(&self, who: ActorKey) -> bool {
        self.body(who).has_weapon_out
    }

    fn weapons(&self, who: ActorKey) -> Vec<Held> {
        let held = |&(slot, enchantment): &(u32, Option<FormId>)| Held { slot, enchantment };
        self.body(who).weapons.iter().map(held).collect()
    }

    fn enchant(&mut self, who: ActorKey, slot: u32, enchantment: Option<FormId>) {
        self.enchant_slot(self.index(who.into()), slot, enchantment);
    }
}

/// How high somebody is when they begin to fall.
pub const HEIGHT_OF_FALL: f32 = 77.0;

/// Whether somebody flies with a jetpack, as the game numbers that.
pub fn state_number(state: MotionState) -> i32 {
    match state {
        MotionState::OnGround => 0,
        MotionState::OnJetpack => 6,
        MotionState::Other => 2,
    }
}
