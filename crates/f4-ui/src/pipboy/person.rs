//! What the Pip-Boy shows of the player: three [groups](super::data::Group) of its tree, and the pages for them.
//!
//! - [`info`]: what is always shown, such as health, caps and the date, and what weapons and armor do.
//! - [`stats`]: limbs, [`ailments`] and medicine, and with [`effects`] what works on the player.
//! - [`special`]: the seven attributes.
//! - [`figure`]: where on the body armor protects.
//! - [`strength`]: how strong an effect is for the player.
//!
//! All of them learn from a [`Person`] what the player is like, and by [`News`] what is different. Nothing is looked at
//! again without news, but for the time and for what changes by itself.

pub mod ailments;
pub mod effects;
pub mod figure;
pub mod info;
pub mod special;
pub mod stats;
pub mod strength;

use f4_forms::{Form, FormId, Forms, Link, actor_value::ActorValue, perk::Perk, sound::Sound};

use self::effects::{EffectKey, LastingEffect};
use super::data::{Entry, Tree};
use crate::{
    items::{Judge, Thing},
    movie::{Movie, Nobody, Object, Value},
};

/// The player, as far as the Pip-Boy shows them.
///
/// Whoever has the whole game implements this. What the player makes of weapons, armor and effects comes from [`Judge`].
pub trait Person: Judge {
    /// All forms.
    fn forms(&self) -> &Forms;

    /// What is different since the last frame, in the order in which it happened.
    fn news(&self) -> &[News];

    /// The player's name.
    fn name(&self) -> &str;

    /// An actor value as it is now.
    fn value(&self, value: Link<ActorValue>) -> f32;

    /// What an actor value is more or less than its base.
    fn changes(&self, value: Link<ActorValue>) -> Changes;

    /// What the player's things weigh.
    fn load(&self) -> Load;

    /// How many caps the player has.
    fn caps(&self) -> u32;

    /// How many of a thing the player has.
    fn count(&self, medicine: Medicine) -> u32;

    /// The player's level.
    fn level(&self) -> u32;

    /// How much of the way to the next level is done, from 0 to 1.
    fn level_share(&self) -> f32;

    /// How many perks the player can still choose.
    fn perk_points(&self) -> u8;

    /// What the calendar says.
    fn time(&self) -> Time;

    /// Which part of their health the player gets back each second, by all effects that they feel.
    fn health_gain(&self) -> f32;

    /// What the player wears and holds, in whatever place, in the order of their things. Stacks of the same form are
    /// beside each other.
    fn worn(&self) -> Vec<Thing<'_>>;

    /// The number of the picture that the movie has for a thing.
    fn icon(&self, thing: &Thing<'_>) -> u32;

    /// The same for food, a drug or a spell. Most spells have [none](effects::NO_ICON).
    fn magic_icon(&self, magic: FormId) -> u32;

    /// How much damage the player's fists do, as menus show it.
    fn unarmed_damage(&self) -> f32;

    /// What works on the player, in the order in which it began.
    fn effects(&self) -> Vec<LastingEffect<'_>>;

    /// The ranks of the perk that this one is a rank of.
    fn ranks(&self, perk: &Form<Perk>) -> Ranks;

    /// Whether the player has the sex that a perk is for.
    fn suits(&self, perk: &Form<Perk>) -> bool;

    /// Whether a perk only trains one of the seven attributes: it is in the first row of the chart.
    fn is_training(&self, perk: &Form<Perk>) -> bool;
}

/// What the page with the player's state does in the game.
pub trait Care {
    /// Lets the player take some medicine, if they have any.
    fn take(&mut self, medicine: Medicine);

    /// Plays the sound of a perk. The last one has [ended](Self::stop_perk_sound) already.
    fn play_perk_sound(&mut self, sound: Link<Sound>);

    /// Ends the sound of a perk.
    fn stop_perk_sound(&mut self);
}

/// Something that is different about the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// An actor value, or what is changed about it.
    Value(Link<ActorValue>),
    /// The player has more or less of a thing.
    Count(FormId),
    /// A thing of the player is not as it was: it is worn or taken off, or has another condition or other parts.
    Thing(FormId),
    /// What the player carries or can carry, for other reasons: a quest gave or took something back, the difficulty is
    /// another one, or the things are others that are in the power armor that the player uses.
    Load,
    /// The player's name.
    Name,
    /// The level.
    Level,
    /// How many perks can be chosen.
    PerkPoints,
    /// The rank of a perk.
    Rank(Link<Perk>),
    /// What perks do. This comes later than [`Self::Rank`].
    PerkEffects,
    /// Something that works on the player.
    Effect(EffectKey, EffectChange),
}

/// What happened to an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectChange {
    /// It works on the player from now on.
    Began,
    /// It does not work any more.
    Ended,
    /// Its conditions are true now and were not before, or the other way around.
    Switched,
}

/// Medicine that has a button of its own in the Pip-Boy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Medicine {
    /// `Stimpak_DO`.
    Stimpak,
    /// `RadAway_DO`.
    RadAway,
}

impl Medicine {
    /// Both.
    pub const ALL: [Self; 2] = [Self::Stimpak, Self::RadAway];
}

/// What an actor value is more or less than its base.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    /// For good.
    pub permanent: f32,
    /// For as long as something works.
    pub temporary: f32,
    /// By damage, which is negative.
    pub damage: f32,
}

impl Changes {
    /// All of them together, in the order in which the game adds them up.
    pub fn total(self) -> f32 {
        self.damage + (self.temporary + self.permanent)
    }
}

/// What somebody carries, in pounds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// What it weighs.
    pub weight: f32,
    /// How much they can carry without effort.
    pub most: f32,
}

/// What a calendar says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Time {
    /// The year, as the calendar counts it.
    pub year: u32,
    /// The month.
    pub month: u32,
    /// The day of the month.
    pub day: u32,
    /// The hour, with the minutes as parts of it.
    pub hour: f32,
}

/// The ranks of a perk, each of which is a perk of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranks {
    /// The perks, from the lowest rank on. A perk that no other follows is alone here, whatever `count` says.
    pub perks: Vec<Link<Perk>>,
    /// How many ranks there are.
    pub count: u32,
    /// The highest rank that the player has, or 0.
    pub held: u32,
}

/// Actor values that the Pip-Boy shows, or that change something that it shows.
mod value {
    use f4_forms::FormId;

    pub const STRENGTH: FormId = FormId(0x2c2);
    pub const EXPERIENCE: FormId = FormId(0x2c9);
    pub const HEALTH: FormId = FormId(0x2d4);
    pub const ACTION_POINTS: FormId = FormId(0x2d5);
    pub const CARRY_WEIGHT: FormId = FormId(0x2dc);
    pub const RADIATION: FormId = FormId(0x2e1);
    /// What the damage of all weapons is multiplied by.
    pub const ATTACK_DAMAGE: FormId = FormId(0x357);
    // The condition of each limb.
    pub const HEAD: FormId = FormId(0x36c);
    pub const TORSO: FormId = FormId(0x36d);
    pub const LEFT_ARM: FormId = FormId(0x36e);
    pub const RIGHT_ARM: FormId = FormId(0x36f);
    pub const LEFT_LEG: FormId = FormId(0x370);
    pub const RIGHT_LEG: FormId = FormId(0x371);
}

/// An actor value or what was added to it as a whole number, as the original processor makes it.
fn whole(number: f32) -> i32 {
    Value::from(number).integer()
}

/// What an entry of the tree has for the movie. What is not there is nothing.
fn shown(tree: &Tree, entry: Option<Entry>) -> Value {
    entry.and_then(|entry| tree.value(entry)).map_or(Value::Undefined, Value::from)
}

/// Makes an object of the movie with these members. What is nothing is left out.
pub(super) fn create(movie: &mut dyn Movie, members: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let created = movie.create_object(None);
    if let Value::Object(object) = &created {
        for (name, value) in members.into_iter().filter(|(_, value)| *value != Value::Undefined) {
            movie.set_member(object, name, value);
        }
    }
    created
}

/// Puts other items into a list that `info` has. The list stays the same object, as the movie keeps it.
pub(super) fn replace_items(
    movie: &mut dyn Movie,
    info: &Object,
    name: &str,
    items: impl FnOnce(&mut dyn Movie) -> Vec<Value>,
) {
    let Value::Object(list) = movie.member(info, name) else { return };
    let count = movie.member(&list, "length").unsigned();
    let mut arguments = vec![Value::Unsigned(0), count.into()];
    arguments.extend(items(movie));
    movie.invoke(&list, "splice", &arguments, &mut Nobody);
}
