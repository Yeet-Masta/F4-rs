//! Aims for weapons and spells that shoot: they lead the target, and miss it a little.

use std::f32::consts::TAU;

use f4_core::{maths, name::Name};
use f4_forms::{Link, projectile::Projectile};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{TimeStamp, Timer},
};
use glam::{Vec2, Vec3};

use super::{
    Aim, AimFlags, AimSettings, Manner, Moment, Rank, Stand, Surroundings, angles,
    knowledge::suspected_target_place,
    lead::{angle_to_hit, flight_time},
};
use crate::{
    combat::formulas::{Range, stretch},
    detection::BodyPart,
};

/// Where shots come from: the name of a node in the fighter's model.
pub type Node = Name;

/// What somebody shoots with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// The projectile, if there is one.
    pub projectile: Option<Link<Projectile>>,
    /// How fast it is. `f32::MAX` is for one that hits at once.
    pub speed: f32,
    /// How far around the place that it hits it does damage. See [`blast_radius`](Self::blast_radius).
    pub blast_radius: f32,
    /// How far it reaches.
    pub range: f32,
    /// The node of the fighter's model that it comes from.
    pub node: Option<Node>,
}

impl Shot {
    /// The radius of a shot with an `explosion` of this radius and a spell with this `area` in feet, if it has them.
    /// The larger one counts.
    pub fn blast_radius(explosion: Option<f32>, area: Option<u32>, settings: &AimSettings) -> f32 {
        let explosion = explosion.unwrap_or(0.0);
        let area = area.map_or(0.0, |area| area as f32 * settings.foot);
        if explosion > area { explosion } else { area }
    }
}

/// What a fighter knows of a shot that they want to do.
///
/// What is said about places is how it will be when the shot leaves the weapon, and hits.
#[derive(Clone, Debug, PartialEq)]
pub struct Shooting {
    /// The projectile, if there is one.
    pub projectile: Option<Link<Projectile>>,
    /// How fast it is. `f32::MAX` is for one that hits at once.
    pub speed: f32,
    /// How far around the place that it hits it does damage.
    pub blast_radius: f32,
    /// Seconds between the shot and the moment in which the projectile begins to fly.
    pub delay: f32,
    /// How the fighter will stand.
    pub stand: Stand,
    /// Where the projectile will leave the weapon.
    pub muzzle: Vec3,
    /// Where it should hit.
    pub target_place: Vec3,
    /// What part of that is the way from the place where the target stands to the part of its body.
    pub target_offset: Vec3,
    /// By how much the fighter misses on purpose.
    pub miss: Vec3,
    /// How many seconds the projectile will fly.
    pub flight_time: f32,
    /// Seconds until the fighter shoots.
    pub fire_time: f32,
    /// How near and how far the target can be.
    pub range: Range,
    /// How badly the fighter shoots: 0 for somebody who never misses.
    pub inaccuracy: f32,
    /// Since when something has been in the way.
    pub blocked_at: TimeStamp,
    /// The node of the fighter's model that shots come from.
    pub node: Option<Node>,
}

impl Shooting {
    /// One of nothing, until a save was read.
    pub(super) fn empty() -> Self {
        Self::new(Shot { projectile: None, speed: f32::MAX, blast_radius: 0.0, range: 0.0, node: None })
    }

    pub(super) fn new(Shot { projectile, speed, blast_radius, range, node }: Shot) -> Self {
        Self {
            projectile,
            speed: if projectile.is_some() { speed } else { f32::MAX },
            blast_radius: if projectile.is_some() { blast_radius } else { 0.0 },
            delay: 0.0,
            stand: Stand::default(),
            muzzle: Vec3::ZERO,
            target_place: Vec3::ZERO,
            target_offset: Vec3::ZERO,
            miss: Vec3::ZERO,
            flight_time: 0.0,
            fire_time: 0.0,
            range: Range { min: 0.0, max: range },
            inaccuracy: 0.0,
            blocked_at: TimeStamp::NEVER,
            node,
        }
    }

    /// Whether something is in the way.
    pub(super) fn is_blocked(&self) -> bool {
        self.blocked_at != TimeStamp::NEVER
    }

    /// Whether it takes a while until the projectile hits.
    pub(super) fn takes_time(&self) -> bool {
        self.speed < f32::MAX
    }

    /// How fast the projectile falls: speed gained in each second. What hits at once does not.
    pub(super) fn fall<W: Surroundings>(&self, world: &W) -> f32 {
        self.projectile.filter(|_| self.takes_time()).map_or(0.0, |projectile| world.fall(projectile))
    }

    /// Works out how the fighter will stand when they shoot, and where the projectile leaves the weapon then.
    fn prepare<W: Surroundings>(&mut self, slot: u8, moment: &Moment<'_, W>) {
        self.stand = moment.world.anticipate_stand(self.fire_time);
        self.muzzle = self.find_muzzle(slot, moment) + self.stand.place;
    }

    /// Where the projectile will leave the weapon, as seen from the fighter.
    fn find_muzzle<W: Surroundings>(&self, slot: u8, moment: &Moment<'_, W>) -> Vec3 {
        let world = &*moment.world;
        let Stand { rotation, aim, .. } = self.stand;
        let node = self.node.and_then(|node| world.node(node, slot));
        let own_place = world.place(moment.aimer.actor.into());
        let Some((node, own_place)) = node.zip(own_place) else {
            return angles::with_body(rotation, muzzle_offset(world, world.stance(), slot, aim));
        };
        // The model shows it as it is now, so it only has to be turned.
        let now = world.direction(moment.aimer.actor);
        let front = Vec3 { x: now.x.sin(), y: now.x.cos(), z: 0.0 };
        let mut offset = node - own_place;
        let excess = offset.dot(front) - world.depth();
        if excess >= 0.0 {
            // What reaches beyond the body could be behind a wall.
            offset -= front * excess;
            offset.z += now.y.tan() * excess;
        }
        angles::turned_right(offset, angles::heading_of(rotation, aim) - now.x)
    }

    /// Works out where to aim so that the projectile hits [`target_place`](Self::target_place), which is where `target`
    /// stands now. With `anticipates`, that changes to where it will stand. `wait` is how many seconds pass before the
    /// shot beside those that are known here.
    fn lead<W: Surroundings>(
        &mut self,
        target: ReferenceKey,
        anticipates: bool,
        wait: f32,
        moment: &Moment<'_, W>,
    ) -> Vec3 {
        /// The original makes some billion of them if the setting is negative, and the game stands still if the guesses do
        /// not get better.
        const MOST_GUESSES: u32 = 1000;

        let settings = moment.settings;
        self.target_place += self.target_offset;
        let wait = self.fire_time + self.delay + wait;
        let fall = self.fall(&*moment.world);
        let mut way = self.target_place - self.muzzle;
        let angle = if anticipates && (self.takes_time() || wait > settings.guess_tolerance) {
            // How long it takes depends on where the target will be by then, and the other way around.
            let (mut angle, mut previous) = (None, 0.0);
            for _ in 0..settings.guesses.cast_unsigned().min(MOST_GUESSES) {
                let (next_angle, seconds) = self.fly(way, fall);
                angle = next_angle;
                let seconds = seconds + wait;
                if (seconds - previous).abs() < settings.guess_tolerance {
                    break;
                }
                self.target_place = moment.world.anticipate(target, seconds) + self.target_offset;
                way = self.target_place - self.muzzle;
                previous = seconds;
            }
            self.flight_time = previous - self.delay;
            angle
        } else {
            let (angle, seconds) = self.fly(way, fall);
            self.flight_time = seconds;
            angle
        };
        match angle {
            Some(angle) => self.target_place.with_z(self.muzzle.z + angles::ground_length(way) * angle.tan()),
            None => self.target_place,
        }
    }

    /// How far up one has to shoot if the projectile falls, and how many seconds it flies then.
    fn fly(&self, way: Vec3, fall: f32) -> (Option<f32>, f32) {
        if fall > 0.0 {
            let distance = angles::ground_length(way);
            let angle = angle_to_hit(distance, way.z, self.speed, fall);
            (Some(angle), flight_time(distance, angle, self.speed))
        } else {
            (None, if self.takes_time() { way.length() / self.speed } else { 0.0 })
        }
    }

    /// Chooses by chance how far the shot misses. `part` is what the fighter aims at, if they really aim at it.
    fn choose_miss(
        &mut self,
        target: Option<ActorKey>,
        part: Option<BodyPart>,
        has_failed: bool,
        moment: &mut Moment<'_, impl Surroundings>,
    ) {
        self.miss = Vec3::ZERO;
        let Some(target) = target.filter(|_| self.inaccuracy > 0.0) else { return };
        let settings = moment.settings;
        let mut factor = settings.miss_at(part);
        let far = settings.other_part_distance;
        if let Some(part) = part
            && !has_failed
            && (self.target_place - self.muzzle).length_squared() > far * far
        {
            let other = match part {
                BodyPart::Torso if moment.random.number() < u32::MAX / 2 => BodyPart::Head,
                BodyPart::Torso => BodyPart::Feet,
                BodyPart::Eyes | BodyPart::Head | BodyPart::Feet => BodyPart::Torso,
            };
            let way = moment.world.spot(target.into(), Some(other)) - self.target_offset;
            let blend = moment.random.between(0.0, settings.other_part * self.inaccuracy);
            self.miss += way * blend;
            factor = settings.miss_at(Some(other)) * blend + (1.0 - blend) * factor;
        }
        let spread = moment.world.width(target) * (factor * self.inaccuracy) * 0.5;
        let [z, y, x] = std::array::from_fn(|_| moment.random.between(-spread, spread));
        self.miss += Vec3 { x, y, z };
    }
}

/// Where shots come from while the body is not turned, as the animations of the weapon say. What reaches beyond the body
/// is drawn back along the line of the shot, as it could be behind a wall.
pub(super) fn muzzle_offset<W: Surroundings>(world: &W, stance: W::Stance, slot: u8, aim: Vec2) -> Vec3 {
    let Some(offset) = world.muzzle_in(stance, slot, aim) else { return Vec3::ZERO };
    let excess = offset.y - world.depth();
    if excess <= 0.0 {
        return offset;
    }
    let way = angles::forward(aim);
    offset - way * if way.y > 0.0 { excess / way.y } else { 0.0 }
}

impl AimSettings {
    /// How much a shot at a part of the body misses.
    fn miss_at(&self, part: Option<BodyPart>) -> f32 {
        match part {
            Some(BodyPart::Eyes | BodyPart::Head) => self.head_miss,
            Some(BodyPart::Torso) | None => self.torso_miss,
            Some(BodyPart::Feet) => self.feet_miss,
        }
    }
}

impl Aim {
    /// Looks for the target and leads it, or covers the place where it vanished.
    pub(super) fn update_shot(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        let settings = moment.settings;
        let is_firing = self.flags.contains(AimFlags::FIRING);
        if let Some(target) = self.target(moment)
            && (!is_firing || self.flags.contains(AimFlags::CONTINUOUS))
        {
            self.flags.remove(AimFlags::ACTIVE);
            let may_cover = self.flags.contains(AimFlags::COVERING_FIRE);
            let is_in_sight = self.was_unobstructed(if may_cover { 0.0 } else { settings.sight_time }, moment);
            if self.flags.contains(AimFlags::ONLY_COVERING_FIRE) || !is_in_sight && may_cover {
                self.aim_at_last_place(target, moment);
            } else {
                self.aim_at_target(target, moment);
                let counts = is_in_sight || self.is_suspected(0.0, moment) && !self.is_obstructed(moment);
                self.current_rank = if counts { self.rank } else { Rank::None };
            }
        }
        let interval = if is_firing {
            0.0
        } else {
            let distance = self.target(moment).map_or(0.0, |target| moment.world.distance_squared(target));
            let limits = [settings.near, settings.far].map(|limit| limit * limit);
            stretch(distance, limits, [settings.near_interval, settings.far_interval])
        };
        self.timer = Timer::start(interval, moment.clock);
        self.note_blocked(moment);
    }

    /// Gives up hope that whatever is in the way goes away, after a while.
    fn note_blocked(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        /// The original means a full turn here, and has it in radians where degrees belong. So whoever aims elsewhere is
        /// blocked too.
        const ARC: f32 = TAU;

        let Manner::Shoot(shooting) = &self.manner else { return };
        if !self.flags.intersects(AimFlags::BLOCKED | AimFlags::ONLY_COVERING_FIRE)
            && shooting.is_blocked()
            && shooting.blocked_at.elapsed(moment.clock) >= moment.settings.blocked_time
            && !self.can_hit(ARC, moment)
        {
            self.flags.insert(AimFlags::BLOCKED);
        }
    }

    fn aim_at_target(&mut self, target: ReferenceKey, moment: &mut Moment<'_, impl Surroundings>) {
        let settings = moment.settings;
        let (slot, flags) = (self.purpose.slot(), self.flags);
        let wait = self.frame_to_wait(moment.seconds);
        let Manner::Shoot(shooting) = &mut self.manner else { return };
        shooting.prepare(slot, moment);
        let person = moment.world.person(target);
        let sight = moment.aimer.sight;
        let mut visible = Some(BodyPart::Head);
        let mut anticipates = true;
        shooting.target_place = moment.world.place(target).unwrap_or_default();
        if moment.aimer.target == person {
            if sight.is_unobstructed {
                visible = sight.visible_part;
            }
            anticipates = sight.report.is_known;
            if let Some(place) = suspected_target_place(moment) {
                shooting.target_place = place;
            }
        }
        let part = if shooting.blast_radius > settings.ground_radius && !shooting.is_blocked() {
            Some(BodyPart::Feet)
        } else if visible == Some(BodyPart::Torso)
            && shooting.is_blocked()
            && shooting.blocked_at.elapsed(moment.clock) >= settings.part_blocked_time
        {
            Some(BodyPart::Head)
        } else {
            visible
        };
        shooting.target_offset = moment.world.spot(target, part);
        let place = shooting.lead(target, anticipates, wait, moment);
        let is_firing = flags.contains(AimFlags::FIRING);
        let miss = if is_firing { shooting.miss } else { Vec3::ZERO };
        if !is_firing {
            shooting.choose_miss(person, part.filter(|_| part == visible), flags.contains(AimFlags::FAILED), moment);
        }
        self.aim_at(place + miss, moment);
    }

    /// Aims at where the target was seen last or attacked from, if the fighter remembers it.
    fn aim_at_last_place(&mut self, target: ReferenceKey, moment: &mut Moment<'_, impl Surroundings>) {
        let settings = moment.settings;
        let Some(place) = self.seen_place(moment).or_else(|| self.attack_place(moment)) else { return };
        let Manner::Shoot(shooting) = &self.manner else { return };
        let at_ground = shooting.blast_radius > settings.ground_radius && !shooting.is_blocked();
        let visible = if at_ground { None } else { self.visible_place(moment) };
        let goes_on = if self.is_seen(moment) { None } else { self.known_place(moment) };

        let world = &*moment.world;
        let offset = match visible {
            Some(visible) => {
                // Not below what the fighter can shoot over.
                let least = world.height(moment.aimer.actor) * settings.covering_height + place.z;
                let missing = least - visible.z;
                visible - place + Vec3::Z * if missing >= 0.0 { missing } else { 0.0 }
            }
            None => {
                let part = if at_ground { BodyPart::Feet } else { BodyPart::Head };
                Vec3::Z * world.spot(target, Some(part)).z
            }
        };
        // A little before the place, as seen from where the target went, so that it does not come back unharmed.
        let pullback = goes_on
            .map_or(Vec3::ZERO, |known| maths::direction((known - place).with_z(0.0)) * settings.covering_pullback);
        let (slot, is_firing) = (self.purpose.slot(), self.flags.contains(AimFlags::FIRING));
        let wait = self.frame_to_wait(moment.seconds);
        let Manner::Shoot(shooting) = &mut self.manner else { return };
        shooting.prepare(slot, moment);
        shooting.target_offset = offset;
        shooting.target_place = place - pullback;
        let place = shooting.lead(target, false, wait, moment);
        let miss = std::mem::take(&mut shooting.miss);
        self.aim_at(if is_firing { place + miss } else { place }, moment);
    }

    fn aim_at(&mut self, place: Vec3, moment: &Moment<'_, impl Surroundings>) {
        self.place = place;
        self.timer = Timer::start(0.0, moment.clock);
        self.flags.insert(AimFlags::ACTIVE);
    }

    /// The projectile flies in the next frame, unless the weapon shoots all the time.
    fn frame_to_wait(&self, seconds: f32) -> f32 {
        if self.flags.contains(AimFlags::CONTINUOUS) { 0.0 } else { seconds }
    }
}
