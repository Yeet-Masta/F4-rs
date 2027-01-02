//! To cast spells at a target.

use f4_forms::{
    Any, Link,
    package::{PackageTarget, TargetChoice},
};
use f4_world::ReferenceKey;

use super::{
    Given, User,
    aiming::{Aim, Aimer, Step, in_the_way},
    is_in_space_of, keep_area, together,
};
use crate::{
    detection::BodyPart,
    life::Weapon,
    packages::{
        choose::Closeness,
        places::{Area, Kind},
        rules::objects::ObjectKind,
        tree::Outcome,
    },
};

mod saves;

/// Somebody who casts.
pub trait Caster: Aimer {
    /// Whether an object is magic.
    fn is_magic(&self, object: Link<Any>) -> bool;
    /// The kind of an object, as [`ObjectKind::of`] has it.
    fn kind_of(&self, object: Link<Any>) -> Option<ObjectKind>;
    /// How a spell or a scroll is held. Nothing for magic that is not cast from a hand.
    fn grip(&self, magic: Link<Any>) -> Option<Grip>;
    /// Whether magic works for as long as they hold it.
    fn is_held(&self, magic: Link<Any>) -> bool;
    /// How many seconds they need before they can release magic.
    fn charge_seconds(&self, magic: Link<Any>) -> f32;
    /// Chooses a spell of a kind that they know and can cast now, with both hands if `both` is set. If they cannot, there
    /// is a reason, which can come with a spell.
    fn choose_spell(&mut self, kind: ObjectKind, both: bool) -> (Option<Link<Any>>, CastProblem);

    /// What they have in a hand.
    fn in_hand(&self, hand: Hand) -> Option<Link<Any>>;
    /// Takes magic into one hand, or into both.
    fn take_into(&mut self, magic: Link<Any>, hand: Hand, both: bool);
    /// How far a hand is with casting.
    fn progress(&self, hand: Hand) -> Progress;
    /// Whether a hand casts anything.
    fn is_casting(&self, hand: Hand) -> bool;
    /// Lets a hand cast together with the other one, or not.
    fn join_hands(&mut self, hand: Hand, joins: bool);
    /// Lets a hand cast this time even if something speaks against it, such as its cost.
    fn skip_checks(&mut self, hand: Hand);
    /// Begins to cast magic at a target. Returns whether they can.
    fn cast(&mut self, magic: Link<Any>, target: ReferenceKey, hand: Hand) -> bool;
    /// Begins to cast what is in both hands. Returns whether they can.
    fn cast_with_both(&mut self, target: ReferenceKey) -> bool;
    /// Plays the animation that releases what a hand casts. Returns whether there is one.
    fn release(&mut self, hand: Hand) -> bool;
    /// Breaks off what a hand casts.
    fn interrupt(&mut self, hand: Hand);
}

/// A hand that casts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Hand {
    /// The left one.
    Left = 0,
    /// The right one, and everything that is not a hand.
    #[default]
    Right = 1,
}

/// How a spell or a scroll is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grip {
    /// Whether it only fits into the left hand.
    pub is_left: bool,
    /// Whether it is a spell that fits into either hand, so that both can cast it together.
    pub fits_both: bool,
}

/// How far a hand is with casting, as far as it matters here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    /// It does not cast, or that failed.
    #[default]
    Idle,
    /// It takes time before it can be released.
    Charging,
    /// It can be released.
    Ready,
    /// The animation that releases it has begun.
    Starting,
    /// It leaves the hand.
    Releasing,
    /// It hits, or goes on hitting while it is held.
    Hitting,
}

/// Why somebody cannot cast, by its number in the original. 0 means that they can.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CastProblem(pub u32);

/// What somebody is to cast, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Order {
    /// The magic, or its kind.
    pub magic: Option<PackageTarget>,
    /// Whether they wait while somebody is in the way.
    pub waits_if_blocked: bool,
    /// How long they hold it at least and at most, in seconds.
    pub hold: [f32; 2],
    /// How long they wait afterwards at least and at most, in seconds.
    pub pause: [f32; 2],
    /// How often they cast at least and at most.
    pub casts: [i32; 2],
    /// Whether they cast with both hands, if that is possible.
    pub with_both: bool,
}

impl From<Given<'_>> for Order {
    fn from(given: Given<'_>) -> Self {
        let float = |place| given.float(place).unwrap_or_default();
        let int = |place| given.int(place).unwrap_or_default();
        Self {
            magic: given.number(1).and_then(|number| given.inputs.wanted(number)),
            waits_if_blocked: given.is_on(3),
            hold: [float(4), float(5)],
            pause: [float(6), float(7)],
            casts: [int(8), int(9)],
            with_both: given.is_on(10),
        }
    }
}

/// How far somebody is with one spell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Phase {
    /// They take it into their hands.
    Equipping = 1,
    /// They can begin.
    #[default]
    Ready = 2,
    /// They cast.
    Casting = 3,
    /// They wait for some time.
    Pausing = 4,
    /// They have just cast it.
    Done = 5,
    /// They wait until the spell is released.
    Releasing = 6,
}

/// Whether somebody is where they can cast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Stand {
    /// They are on the way to the area.
    OnTheWay = 0,
    /// They are there, but they look in another direction, or somebody is in the way.
    Turning = 2,
    /// They can cast.
    #[default]
    Good = 3,
}

/// What is remembered of somebody who casts.
#[derive(Clone, Debug, PartialEq)]
pub struct Casting<T> {
    /// From where they cast.
    pub area: Option<Area>,
    /// How far they are on the way there.
    pub travel: Option<T>,
    /// What they cast. Nothing if it is not chosen yet.
    pub magic: Option<Link<Any>>,
    /// The kind of what they cast.
    pub kind: Option<ObjectKind>,
    /// Why they could not cast.
    pub problem: CastProblem,
    /// Who casts, once they have a target.
    pub caster: Option<ReferenceKey>,
    /// At whom or what.
    pub target: Option<ReferenceKey>,
    /// How often they still cast.
    pub casts_left: i16,
    /// For how many seconds they still hold the spell or wait.
    pub seconds_left: f32,
    /// Whether they are where they can cast.
    pub stand: Stand,
    /// How far they are with this spell.
    pub phase: Phase,
    /// The hand that casts.
    pub hand: Hand,
}

impl<T> Default for Casting<T> {
    fn default() -> Self {
        Self {
            area: None,
            travel: None,
            magic: None,
            kind: None,
            problem: CastProblem::default(),
            caster: None,
            target: None,
            casts_left: 0,
            seconds_left: 0.0,
            stand: Stand::default(),
            phase: Phase::default(),
            hand: Hand::default(),
        }
    }
}

/// How long something takes that was chosen by chance between two bounds, in seconds.
fn some_seconds([one, other]: [f32; 2], person: &mut impl User) -> f32 {
    const LEAST: f32 = 0.5;
    person.random().between(one.min(other), one.max(other)).max(LEAST)
}

impl<T> Casting<T> {
    /// Goes on for a frame, which took `seconds`.
    pub fn go_on(&mut self, order: &Order, aim: &Aim, seconds: f32, person: &mut impl Caster<Travel = T>) -> Outcome {
        match person.closeness() {
            Some(Closeness::High) => self.go_on_near(order, aim, seconds, person),
            Some(Closeness::MiddleHigh | Closeness::MiddleLow | Closeness::Low) => self.go_on_far(order, person),
            None => Outcome::Continues,
        }
    }

    /// Nobody casts where nobody sees it. They only go there.
    fn go_on_far(&mut self, order: &Order, person: &mut impl Caster<Travel = T>) -> Outcome {
        match self.area(order, person) {
            Some(area) if is_in_space_of(&area, person.me(), person) => Outcome::Continues,
            Some(area) => person.travel(&area, &mut self.travel),
            None => Outcome::Failed,
        }
    }

    /// The area from which they cast. If it is gone, they begin once more.
    fn area(&mut self, order: &Order, person: &mut impl Caster<Travel = T>) -> Option<Area> {
        if !self.area.as_ref().is_some_and(|area| area.is_valid(person)) {
            self.stand = Stand::default();
            self.phase = Phase::default();
            self.magic = None;
            let [one, other] = order.casts.map(|casts| casts.max(1));
            // The highest number never comes, as the original leaves it out too.
            self.casts_left = person.random().integer_between(one.min(other), one.max(other)).max(1) as i16;
            keep_area(&mut self.area, person);
        }
        self.area.filter(|area| area.is_valid(person))
    }

    fn go_on_near(&mut self, order: &Order, aim: &Aim, seconds: f32, person: &mut impl Caster<Travel = T>) -> Outcome {
        if self.phase != Phase::Pausing && self.stand != Stand::OnTheWay {
            person.prepare(Step::KeepIdle);
        }
        person.prepare(Step::BeAlert(true));
        person.prepare(Step::ChooseEquipment(true));
        if person.rest().is_done() {
            person.stand_up();
            look_at(None, aim, person);
            return Outcome::Continues;
        }
        let mut watched = None;
        let outcome = match self.area(order, person) {
            Some(_) if self.casts_left <= 0 && (self.phase != Phase::Pausing || self.seconds_left <= 0.0) => {
                Outcome::Succeeded
            }
            Some(area) if self.choose_magic(order, person) => match self.choose_target(person) {
                Some(target) => {
                    person.set_target(Some(target));
                    watched = Some(target).filter(|&target| {
                        [person.me(), target].iter().all(|&reference| is_in_space_of(&area, reference, person))
                    });
                    self.work(order, aim, seconds, &area, (target, watched), person)
                }
                None => Outcome::Failed,
            },
            _ => Outcome::Failed,
        };
        look_at(watched, aim, person);
        outcome
    }

    /// Finds out what they cast, if it is not known yet. Returns whether at least its kind is known.
    fn choose_magic(&mut self, order: &Order, person: &impl Caster<Travel = T>) -> bool {
        if self.magic.is_none() && self.kind.is_none() {
            match order.magic.map(|wanted| wanted.who) {
                Some(TargetChoice::Object(Some(object))) if person.is_magic(object) => {
                    self.magic = Some(object);
                    self.kind = person.kind_of(object);
                }
                Some(TargetChoice::Kind(kind)) => self.kind = ObjectKind::from_number(kind),
                // A reference could be meant as well, but none is magic.
                _ => {}
            }
        }
        self.magic.is_some() || self.kind.is_some()
    }

    /// The target, or the next one that the package has if it is gone.
    fn choose_target(&mut self, person: &mut impl Caster<Travel = T>) -> Option<ReferenceKey> {
        /// The input that says who or what it is.
        const TARGET: usize = 2;
        if let Some(target) = self.target.filter(|&target| person.presence(target).is_some()) {
            return Some(target);
        }
        self.caster = Some(person.me());
        let mut target = person.target(TARGET);
        while target.is_none() && person.has_next_target(TARGET) {
            person.next_target(TARGET);
            target = person.target(TARGET);
        }
        self.target = target.map(|target| target.reference);
        self.target
    }

    /// Goes to the area and casts there. What they watch is only there if both are in the same space as the area.
    fn work(
        &mut self,
        order: &Order,
        aim: &Aim,
        seconds: f32,
        area: &Area,
        (target, watched): (ReferenceKey, Option<ReferenceKey>),
        person: &mut impl Caster<Travel = T>,
    ) -> Outcome {
        let outcome = if area.contains(person.me(), person) {
            self.stand = Stand::Good;
            Outcome::Continues
        } else {
            self.stand = Stand::OnTheWay;
            person.travel(area, &mut self.travel)
        };
        if self.magic.is_none() && !self.find_magic(order, person) {
            return together(outcome, Outcome::Failed);
        }
        let Some(magic) = self.magic else {
            self.phase = Phase::Equipping;
            return outcome;
        };

        let grip = person.grip(magic);
        let both = order.with_both && grip.is_some_and(|grip| grip.fits_both);
        let hand = if both || grip.is_some_and(|grip| grip.is_left) { Hand::Left } else { Hand::Right };
        self.hand = hand;
        person.join_hands(hand, both);
        let has_it = |hand| person.in_hand(hand) == Some(magic);
        // With both, one of them is enough, and the other one only looks as if.
        let releasing = if has_it(hand) {
            hand
        } else if both && has_it(Hand::Right) {
            Hand::Right
        } else {
            person.take_into(magic, hand, both);
            self.phase = Phase::Equipping;
            return outcome;
        };
        if !is_drawn(person.weapon()) {
            person.prepare(Step::DrawWeapon(true));
            return outcome;
        }

        if watched.is_some_and(|watched| watched != person.me())
            && !person.aim_at(target, Some(BodyPart::Torso), aim.casting.to_radians())
        {
            self.stand = Stand::Turning;
        }
        if order.waits_if_blocked && in_the_way(target, aim, None, person).is_some() {
            self.stand = Stand::Turning;
        }
        self.cast(order, seconds, (magic, target), (both, releasing), person);
        outcome
    }

    /// Looks for magic of the kind that they cast. Returns whether there is such a kind.
    fn find_magic(&mut self, order: &Order, person: &mut impl Caster<Travel = T>) -> bool {
        use ObjectKind::{RangedSpell, SelfSpell, Spell, TouchSpell};
        let Some(kind @ (Spell | RangedSpell | TouchSpell | SelfSpell)) = self.kind else { return false };
        self.magic = person.carried(kind).filter(|&object| person.is_magic(object));
        if self.magic.is_none() {
            let (magic, problem) = person.choose_spell(kind, order.with_both);
            self.magic = magic;
            if magic.is_none() || problem != CastProblem::default() {
                self.problem = problem;
            }
        }
        true
    }

    /// Goes on with the spell that is in their hands.
    fn cast(
        &mut self,
        order: &Order,
        seconds: f32,
        (magic, target): (Link<Any>, ReferenceKey),
        (both, releasing): (bool, Hand),
        person: &mut impl Caster<Travel = T>,
    ) {
        let hand = self.hand;
        match self.phase {
            Phase::Equipping => self.phase = Phase::Ready,
            Phase::Ready if self.stand == Stand::Good => {
                self.problem = CastProblem::default();
                let has_begun = if both {
                    person.cast_with_both(target)
                } else {
                    person.skip_checks(hand);
                    person.cast(magic, target, hand)
                };
                if has_begun {
                    self.seconds_left = some_seconds(order.hold, person) + person.charge_seconds(magic);
                    self.phase = Phase::Casting;
                }
            }
            Phase::Ready => {}
            Phase::Casting => match person.progress(hand) {
                Progress::Releasing => {}
                Progress::Idle => self.begin_again(person),
                progress @ (Progress::Charging | Progress::Ready | Progress::Starting | Progress::Hitting) => {
                    self.seconds_left -= seconds;
                    person.skip_checks(hand);
                    if self.stand != Stand::Good || self.seconds_left > 0.0 {
                    } else if person.is_held(magic) {
                        person.interrupt(hand);
                        self.note_cast();
                    } else if progress == Progress::Ready && person.release(releasing) {
                        self.phase = Phase::Releasing;
                    }
                }
            },
            Phase::Releasing => match person.progress(hand) {
                Progress::Ready | Progress::Starting | Progress::Hitting => {}
                Progress::Idle | Progress::Charging | Progress::Releasing => self.begin_again(person),
            },
            Phase::Done => {
                self.seconds_left = some_seconds(order.pause, person);
                self.phase = Phase::Pausing;
            }
            Phase::Pausing => {
                self.seconds_left -= seconds;
                if self.seconds_left <= 0.0 && !person.is_casting(hand) {
                    self.phase = Phase::Ready;
                }
            }
        }
    }

    fn begin_again(&mut self, person: &mut impl Caster<Travel = T>) {
        person.interrupt(self.hand);
        self.phase = Phase::Equipping;
    }

    fn note_cast(&mut self) {
        self.casts_left -= 1;
        self.phase = Phase::Done;
    }

    /// Notes that somebody has cast a spell.
    pub fn note_spell(&mut self, caster: ReferenceKey, spell: Link<Any>) {
        if self.caster == Some(caster) && self.magic == Some(spell) && self.phase == Phase::Releasing {
            self.note_cast();
        }
    }

    /// Ends it, as they do something else now.
    pub fn stop(self, person: &mut impl Caster<Travel = T>) {
        person.prepare(Step::FaceNothing);
        person.prepare(Step::LookLevel);
        person.sneak(false);
        if self.magic.is_some() {
            person.interrupt(self.hand);
            person.join_hands(self.hand, false);
        }
        person.prepare(Step::Watch(None));
        person.prepare(Step::AlwaysHit(false));
        person.prepare(Step::DoNoDamage(false));
        person.prepare(Step::BeAlert(false));
        person.prepare(Step::ChooseEquipment(false));
    }
}

/// Turns to what they watch. Only people are followed with the head.
fn look_at(watched: Option<ReferenceKey>, aim: &Aim, person: &mut impl Caster) {
    let presence = watched.and_then(|watched| person.presence(watched));
    match watched.zip(presence).filter(|&(watched, _)| watched != person.me()) {
        Some((watched, presence)) => {
            person.prepare(Step::Face { position: presence.position, tolerance: aim.body.to_radians() });
            person.aim_at(watched, Some(BodyPart::Torso), aim.casting.to_radians());
        }
        None => person.prepare(Step::FaceNothing),
    }
    let is_person = presence.is_some_and(|presence| presence.kind == Kind::Actor);
    person.prepare(Step::Watch(watched.filter(|_| is_person)));
}

/// Whether a weapon is out, or on the way back.
fn is_drawn(weapon: Weapon) -> bool {
    matches!(weapon, Weapon::Out | Weapon::WantsToPutAway | Weapon::PuttingAway)
}
