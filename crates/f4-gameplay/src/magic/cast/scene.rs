//! What casting needs of everything around it.

use f4_forms::{FormId, magic::Archetype};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{Obstacle, Who};
use crate::{
    conditions::people::magic::Hand,
    magic::active::{Attempt, Hit, World},
};

/// What casting needs beyond the [`World`] of effects: bodies, animations, and the lists of effects of everybody.
pub trait Scene: World {
    /// Lets one effect hit somebody: see [`Affected::hit`](crate::magic::active::Affected::hit). Nothing if magic does
    /// not work on such an object.
    fn hit(&mut self, target: ReferenceKey, hit: &Hit) -> Option<Attempt>;

    /// Whether magic [works on them](crate::magic::active::ActiveEffects::has_magic) already. Nothing as for
    /// [`hit`](Self::hit).
    fn has_magic(&self, target: ReferenceKey, magic: FormId) -> Option<bool>;

    /// Somebody took a drug: see [`Affected::risk_addiction`](crate::magic::active::Affected::risk_addiction).
    fn risk_addiction(&mut self, who: ActorKey, drug: FormId);

    /// Whether the effects of some magic on somebody kill them: see
    /// [`Affected::will_die_of`](crate::magic::active::Affected::will_die_of).
    fn will_die_of(&mut self, target: ReferenceKey, magic: FormId, caster: Option<ActorKey>) -> bool;

    /// Somebody who casts is seen again. `except` is what the magic itself hides them with: see
    /// [`Affected::dispel_hiding`](crate::magic::active::Affected::dispel_hiding).
    fn reveal(&mut self, who: ActorKey, except: Option<Archetype>);

    /// Where magic comes out of somebody or something: the node for it in their model, or else where they are.
    fn origin(&self, who: Who) -> Vec3;

    /// Where somebody stands.
    fn position(&self, who: ReferenceKey) -> Vec3;

    /// How tall somebody is.
    fn height(&self, who: ActorKey) -> f32;

    /// Whom they reach with their hand: who stands closest to straight ahead of them.
    fn in_reach(&mut self, who: Who) -> Option<ActorKey>;

    /// What they aim at. The player aims with the camera, and others at whom they fight. An object aims as the person
    /// who is to blame for it.
    fn aim(&mut self, who: ActorKey, magic: FormId) -> Option<Aim>;

    /// Everybody near a place who has a model and is no ghost, apart from `caster`. With `in_sight`, no wall may stand
    /// between.
    fn people_near(&mut self, place: Vec3, radius: f32, caster: Option<ActorKey>, in_sight: bool) -> Vec<ActorKey>;

    /// The closest place to this one on the ground where there is room for somebody with this radius.
    fn find_room(&mut self, caster: ActorKey, place: Vec3, radius: f32) -> Option<Vec3>;

    /// Lets something fly that carries the magic. Gives whether it could be put where it has to be.
    fn launch(&mut self, shot: &Shot) -> bool;

    /// Lets something explode, which pushes what lies around. Gives what comes out of it that magic works on.
    fn explode(&mut self, blast: &Blast) -> Vec<ReferenceKey>;

    /// Pushes somebody over whom magic killed.
    fn push(&mut self, who: ActorKey, from: Vec3, force: f32);

    /// Begins an animation. Gives whether there is one.
    fn act(&mut self, who: ActorKey, hand: Hand, action: Action) -> bool;

    /// Somebody wants to cast, or does not any more, and then uses both hands for it no longer. Gives whether they can.
    fn want_to_cast(&mut self, who: ActorKey, hand: Hand, wants: bool) -> bool;

    /// Whether a power was [used](super::Powers) and has to rest.
    fn is_power_used(&self, who: ActorKey, power: FormId) -> bool;

    /// A power was [used](super::Powers::add).
    fn use_power(&mut self, who: ActorKey, power: FormId);

    /// Takes the scroll out of their hand that they cast.
    fn use_up_scroll(&mut self, who: ActorKey, hand: Hand, scroll: FormId);

    /// Whether something keeps somebody from casting an effect, which only its archetype knows: see
    /// [`keeps_from_casting`](crate::magic::effects::keeps_from_casting). `goes_on` is held magic that hits already.
    fn obstacle(&mut self, _who: ActorKey, _magic: FormId, _place: usize, _goes_on: bool) -> Option<Obstacle> {
        None
    }

    /// With what somebody casts something at the moment.
    fn hands_at_work(&self, who: ActorKey) -> Vec<Hand>;

    /// Something that one sees, hears, or reads on the screen.
    fn sign(&mut self, _who: Who, _magic: FormId, _sign: Sign) {}
}

/// What somebody aims at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// Who is there, if anybody is.
    pub target: Option<ActorKey>,
    /// Where it is.
    pub place: Vec3,
}

/// Something that flies with magic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Who casts it.
    pub who: Who,
    /// The magic.
    pub magic: FormId,
    /// Which of its effects says what flies.
    pub place: usize,
    /// At whom, if somebody was chosen.
    pub target: Option<ReferenceKey>,
    /// Where it begins. Otherwise it comes from the caster.
    pub from: Option<Vec3>,
    /// How far it reaches around where it lands, in the unit of effects.
    pub area: i32,
    /// Whether it is cast with both hands.
    pub with_both_hands: bool,
}

/// An explosion that magic makes around a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Who casts it.
    pub who: Who,
    /// The magic.
    pub magic: FormId,
    /// Which of its effects says what explodes, and how far that reaches.
    pub place: usize,
    /// The middle.
    pub middle: Vec3,
    /// At whom, if somebody was chosen.
    pub target: Option<ReferenceKey>,
    /// Whether it is cast with both hands, which makes it larger.
    pub with_both_hands: bool,
}

/// What the body of somebody does who casts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The magic charges.
    Charge,
    /// It is ready.
    BeReady,
    /// It is released.
    Release,
    /// It is broken off, or does not work.
    BreakOff,
}

/// What one sees, hears or reads of casting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// It begins to charge.
    Charges,
    /// It is ready now.
    IsReady,
    /// It was released. Who is near may hear it.
    IsReleased,
    /// It is over, and is not heard any more.
    IsOver,
    /// Somebody begins to cast. Outside of combat, this can start stories.
    Begins,
    /// It did not work. The player reads why, as far as that is known.
    Fails(Option<Obstacle>),
    /// The target is immune to all of it, which the player reads.
    DoesNothing,
}
