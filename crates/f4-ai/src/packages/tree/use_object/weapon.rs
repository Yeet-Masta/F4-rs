//! To use a weapon against a target: to shoot, to strike or to throw.

use f4_core::settings;
use f4_forms::{
    Any, Link,
    equipment::WeaponKind,
    package::{PackageTarget, TargetChoice},
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Given, User,
    aiming::{Aim, Aimer, Step},
};
use crate::{
    detection::BodyPart,
    life::Gun,
    packages::{choose::Closeness, places::Area, rules::objects::ObjectKind, tree::Outcome},
};

mod near;
mod saves;
mod shooting;
mod striking;

settings! {
    /// How long somebody takes for what belongs to using a weapon, and how exactly they strike.
    pub struct Handling {
        /// How many seconds they wait at most for the animation of an attack.
        animation: f32 = Game("fAIUseWeaponAnimationTimeoutSeconds", 10.0),
        /// How many seconds pass after they put their torch away for a weapon until they think of it again.
        torch: f32 = Game("fTorchEvaluationTimer", 5.0),
        /// What part of the angle in which a blow hits is good enough to begin it.
        strike_angle: f32 = Game("fCombatAttackStrikeAngleMult", 0.67),
    }
}

/// Somebody who uses a weapon.
pub trait Fighter: Aimer {
    /// Whether they fight by themselves now, and not only because of a package.
    fn is_in_active_combat(&self) -> bool;
    /// Whether an object is something that one can have, such as a weapon.
    fn is_thing(&self, object: Link<Any>) -> bool;

    /// Where they have the weapon that they use first.
    fn first_slot(&self) -> Slot;
    /// The weapon in a slot.
    fn in_slot(&self, slot: Slot) -> Option<Held>;
    /// All slots with a weapon.
    fn slots(&self) -> Vec<Slot>;
    /// Whether they have a weapon or ammunition with them: this object, or any of a kind.
    fn has(&self, object: Option<Link<Any>>, kind: ObjectKind) -> bool;
    /// Takes an object into the hands. Returns whether they can.
    fn equip(&mut self, object: Link<Any>) -> bool;
    /// Puts away what is in a slot. Returns whether they can.
    fn unequip(&mut self, slot: Slot) -> bool;

    /// How far somebody is with an attack, by what is in this slot.
    fn attack_step(&self, who: ReferenceKey, slot: Slot) -> AttackStep;
    /// Does an action, which can begin an animation. Returns whether that was possible.
    fn act(&mut self, action: Action, target: Option<ReferenceKey>, slot: Slot) -> bool;
    /// Does one thing that needs no answer.
    fn act_for_weapon(&mut self, deed: Deed);

    /// What they do with the gun.
    fn gun(&self) -> Gun;
    /// Whether there is an animation for a gun in this state.
    fn can_hold_gun(&self, gun: Gun) -> bool;
    /// Whether nothing else keeps them from shooting.
    fn can_shoot(&self, slot: Slot) -> bool;
    /// Whether they have chosen ammunition for a weapon.
    fn has_ammo(&self, slot: Slot) -> bool;
    /// Chooses ammunition for a weapon.
    fn choose_ammo(&mut self, slot: Slot);
    /// Whether the magazine is empty.
    fn is_empty(&self, slot: Slot) -> bool;
    /// Whether a weapon that gets stronger the longer one holds the trigger is as strong as it can be.
    fn is_charged(&self, slot: Slot) -> bool;

    /// Whether nothing else keeps them from striking.
    fn can_strike(&self) -> bool;
    /// All blows that they know and that there is an animation for, if this slot is for them.
    fn blows(&self, slot: Slot) -> Vec<Blow>;
    /// Whether they have any action points.
    fn has_action_points(&self) -> bool;
    /// How many action points a blow costs.
    fn blow_cost(&self, blow: usize, slot: Slot) -> f32;
    /// How likely a blow is chosen against somebody, compared to others.
    fn choice_chance(&self, blow: usize, target: ReferenceKey) -> f32;
    /// Whether a blow would hit from here, with so much of its angle.
    fn would_hit(&self, blow: usize, target: ReferenceKey, angle_factor: f32) -> bool;
    /// Whether they block.
    fn is_blocking(&self) -> bool;
}

/// Where somebody has a weapon, by its number in the game. Grenades have another one than guns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Slot(pub u32);

/// A weapon in somebody's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// The weapon.
    pub object: Link<Any>,
    /// Its kind.
    pub kind: WeaponKind,
    /// Whether it has to wind up before it fires, as a minigun. They hold the trigger until the volley is over.
    pub winds_up: bool,
    /// Whether it gets stronger the longer they hold the trigger.
    pub gains_power: bool,
}

impl Held {
    fn shoots(self) -> bool {
        matches!(self.kind, WeaponKind::Bow | WeaponKind::Gun)
    }

    fn is_thrown(self) -> bool {
        matches!(self.kind, WeaponKind::Grenade | WeaponKind::Mine)
    }

    /// Whether there is no hand left for a torch.
    fn needs_both_hands(self) -> bool {
        matches!(self.kind, WeaponKind::TwoHandSword | WeaponKind::TwoHandAxe | WeaponKind::Bow)
    }
}

/// How far somebody is with an attack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AttackStep {
    /// They do not attack.
    #[default]
    None = 0,
    /// They begin to swing.
    Draw = 1,
    /// They swing.
    Swing = 2,
    /// They hit.
    Hit = 3,
    /// The next blow can follow.
    Next = 4,
    /// They end the blow.
    FollowThrough = 5,
    /// They strike with a gun or a shield.
    Bash = 6,
    /// They begin to draw a bow.
    BowDraw = 8,
    /// The arrow is on it.
    BowAttached = 9,
    /// It is drawn.
    BowDrawn = 10,
    /// They let go.
    BowReleasing = 11,
    /// They have let go.
    BowReleased = 12,
    /// The next arrow can follow.
    BowNext = 13,
    /// They end the shot.
    BowFollowThrough = 14,
    /// They begin to fire.
    Fire = 15,
    /// They fire.
    Firing = 16,
    /// They have fired.
    Fired = 17,
}

/// Something that somebody does with a weapon, as an animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// To attack as this weapon does.
    Attack,
    /// To attack in the plain way, whatever the weapon is.
    PlainAttack,
    /// To let go of the trigger.
    Release,
    /// A power attack.
    PowerAttack,
    /// One of their [blows](Fighter::blows), which can be a power attack.
    Blow {
        /// Its number.
        number: usize,
        /// Whether it is a power attack.
        is_power: bool,
    },
    /// To reload.
    Reload,
    /// To look down the sights.
    Sight,
    /// To end that.
    EndSight,
}

/// Something that somebody does for a weapon, without an answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// All that they fire goes to this target, or that ends.
    ForceTarget(Option<ReferenceKey>),
    /// They do not begin a fight by themselves, or may do it again.
    PreventCombat(bool),
    /// They do not hold up their fists any more.
    LowerFists,
    /// They put their torch away, and do not think of it again for so many seconds.
    PutTorchAway {
        /// The seconds.
        seconds: f32,
    },
    /// They get their gun ready.
    ReadyGun,
    /// They stop blocking.
    StopBlocking,
}

/// An attack with a fist or a weapon for the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    /// Its number, by which the person knows it.
    pub number: usize,
    /// Whether it is one with a gun or a shield.
    pub is_bash: bool,
    /// Whether it is a power attack.
    pub is_power: bool,
    /// Whether they run at the target with it.
    pub is_charge: bool,
    /// How often it is chosen, compared to others.
    pub chance: f32,
    /// How far its animation moves them.
    pub motion: Vec3,
}

/// How somebody is to use a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Order {
    /// The weapon, or its kind.
    pub weapon: Option<PackageTarget>,
    /// Whether each shot hits.
    pub always_hits: bool,
    /// Whether the head follows the target.
    pub watches: bool,
    /// Whether several shots belong together as a volley.
    pub fires_volleys: bool,
    /// Whether they get down to reload.
    pub crouches: bool,
    /// Whether nothing that they hit is hurt.
    pub does_no_damage: bool,
    /// Whether they wait while somebody is in the way.
    pub waits_if_blocked: bool,
    /// How long they wait between volleys at least and at most, in seconds.
    pub pause: [f32; 2],
    /// How many volleys there are. They never end if it is not above zero.
    pub volleys: i32,
    /// How many shots a volley has at least and at most.
    pub shots: [i32; 2],
    /// Whether they may begin a fight.
    pub may_fight: bool,
    /// Whether they only aim.
    pub only_aims: bool,
    /// Whether they stay where they are, and use no blow that moves them.
    pub stays: bool,
    /// How likely they block, in percent.
    pub block_chance: f32,
    /// How many of their blows are power attacks, in percent.
    pub power_attacks: f32,
    /// At what they aim.
    pub body_part: Option<BodyPart>,
}

impl From<Given<'_>> for Order {
    fn from(given: Given<'_>) -> Self {
        let float = |place| given.float(place).unwrap_or_default();
        let int = |place| given.int(place).unwrap_or_default();
        Self {
            weapon: given.number(1).and_then(|number| given.inputs.wanted(number)),
            always_hits: given.is_on(3),
            watches: given.is_on(4),
            fires_volleys: given.is_on(5),
            crouches: given.is_on(6),
            does_no_damage: given.is_on(7),
            waits_if_blocked: given.is_on(8),
            pause: [float(9), float(10)],
            volleys: int(11),
            shots: [int(12), int(13)],
            may_fight: given.is_on(14),
            only_aims: given.is_on(15),
            stays: given.is_on(16),
            block_chance: float(17),
            power_attacks: float(18),
            body_part: match given.int(19) {
                Some(1) => Some(BodyPart::Eyes),
                Some(2) => Some(BodyPart::Head),
                Some(3) | None => Some(BodyPart::Torso),
                Some(4) => Some(BodyPart::Feet),
                Some(_) => None,
            },
        }
    }
}

/// How far somebody is with an attack that they began for the package.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attacking {
    /// Nothing is awaited.
    #[default]
    No,
    /// They have begun, and the animation has to come to the blow or the shot.
    Begun,
    /// The animation has to end.
    Ending,
}

/// What is remembered of somebody who uses a weapon.
#[derive(Clone, Debug, PartialEq)]
pub struct Armed<T> {
    /// From where they use it.
    pub area: Option<Area>,
    /// How far they are on the way there.
    pub travel: Option<T>,
    /// The weapon. Nothing if any of a kind will do.
    pub object: Option<Link<Any>>,
    /// The kind of weapon. Nothing if it is not known yet.
    pub kind: Option<ObjectKind>,
    /// Who uses it, once they have begun.
    pub attacker: Option<ReferenceKey>,
    /// Against whom or what.
    pub target: Option<ReferenceKey>,
    /// How many shots this volley has. Not above zero if it is not known yet.
    pub shots: i16,
    /// How many of them were fired.
    pub shots_fired: i16,
    /// How many volleys were fired.
    pub volleys_fired: i16,
    /// How many seconds have to pass before they go on.
    pub seconds_left: f32,
    /// How many of the next blows are power attacks, and how many are not.
    pub power_attacks: u8,
    /// How many of the next blows are not power attacks.
    pub plain_attacks: u8,
    /// How far they are with an attack.
    pub attacking: Attacking,
}

impl<T> Default for Armed<T> {
    fn default() -> Self {
        Self {
            area: None,
            travel: None,
            object: None,
            kind: None,
            attacker: None,
            target: None,
            shots: 0,
            shots_fired: 0,
            volleys_fired: 0,
            seconds_left: 0.0,
            power_attacks: 0,
            plain_attacks: 0,
            attacking: Attacking::No,
        }
    }
}

/// The input that says who or what the target is.
const TARGET: usize = 2;

impl<T> Armed<T> {
    /// Goes on for a frame, which took `seconds`.
    pub fn go_on(
        &mut self,
        order: &Order,
        (aim, handling): (&Aim, &Handling),
        seconds: f32,
        person: &mut impl Fighter<Travel = T>,
    ) -> Outcome {
        match person.closeness() {
            Some(Closeness::High | Closeness::MiddleHigh) => self.go_on_near(order, (aim, handling), seconds, person),
            Some(Closeness::MiddleLow | Closeness::Low) => {
                self.begin(order, person);
                // The original wanted to let them go there, but gives up before that as the weapon is known.
                Outcome::Failed
            }
            None => Outcome::Continues,
        }
    }

    /// Where somebody is put who begins with this while nobody sees it.
    pub fn first_area(&mut self, order: &Order, person: &mut impl Fighter<Travel = T>) -> Option<Area> {
        self.begin(order, person);
        self.area
    }

    /// Finds out what the package is about, if that did not happen yet.
    fn begin(&mut self, order: &Order, person: &mut impl Fighter<Travel = T>) {
        if self.object.is_some() || self.kind.is_some() {
            return;
        }
        self.area = person.area(0);
        self.attacker = Some(person.me());
        self.target = next_target(person);
        if let Some(weapon) = &order.weapon {
            match weapon.who {
                TargetChoice::Object(object) => self.object = object.filter(|&object| person.is_thing(object)),
                TargetChoice::Kind(kind) => self.kind = ObjectKind::from_number(kind),
                TargetChoice::Myself => {}
                _ => {
                    self.object = person.stands_for(weapon).and_then(|reference| person.presence(reference)?.base);
                }
            }
        }
        if let Some(object) = self.object {
            self.kind = person.kind_of(object);
        } else if self.kind.is_none() {
            // The original does not get far with that: no weapon is none, and nobody begins to use their fists.
            self.kind = Some(ObjectKind::NoWeapon);
        }
    }

    /// Notes that somebody has fired a weapon.
    pub fn note_shot(&mut self, shooter: ReferenceKey) {
        if self.attacker == Some(shooter) {
            self.shots_fired = self.shots_fired.wrapping_add(1);
        }
    }

    /// Ends it, as they do something else now.
    pub fn stop(self, person: &mut impl Fighter<Travel = T>) {
        person.prepare(Step::FaceNothing);
        person.prepare(Step::LookLevel);
        person.sneak(false);
        person.act_for_weapon(Deed::ForceTarget(None));
        let slot = person.first_slot();
        if person.in_slot(slot).is_some_and(Held::shoots) {
            let target = self.target.filter(|&target| person.presence(target).is_some());
            person.act(Action::Release, target, slot);
        }
        person.prepare(Step::Watch(None));
        person.prepare(Step::AlwaysHit(false));
        person.prepare(Step::BeAlert(false));
        person.act_for_weapon(Deed::LowerFists);
        person.act_for_weapon(Deed::PreventCombat(false));
        if person.attack_step(person.me(), slot) == AttackStep::None {
            person.prepare(Step::DoNoDamage(false));
        }
        if is_aimed(person.gun()) {
            person.act(Action::EndSight, None, Slot::default());
        }
    }
}

/// The target of the package, or the next one if that is gone.
fn next_target(person: &mut impl User) -> Option<ReferenceKey> {
    let mut target = person.target(TARGET);
    while target.is_none() && person.has_next_target(TARGET) {
        person.next_target(TARGET);
        target = person.target(TARGET);
    }
    target.map(|target| target.reference)
}

fn is_aimed(gun: Gun) -> bool {
    matches!(gun, Gun::Aiming | Gun::FiringAimed)
}
