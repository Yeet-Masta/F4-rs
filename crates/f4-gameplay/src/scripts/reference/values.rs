//! Actor values of people and things.

use f4_forms::{Form, FormId, Link, actor_value::ActorValue as Value, actor_value::ActorValueKind, body::BodyParts};
use f4_script::{Call, Natives, Object, native::Severity};
use f4_world::{ActorKey, ReferenceKey};

use super::{ObjectReference, Reference, Thing, Things, classes::ActorValue, details, find, link};

/// What the functions need to know and to change about actor values. Things that are no actors have some too.
pub trait Values: Things {
    /// A value as it is now.
    fn value(&mut self, whose: ReferenceKey, value: Link<Value>) -> f32;

    /// A value without what effects and damage add to it.
    fn permanent_value(&mut self, whose: ReferenceKey, value: Link<Value>) -> f32;

    /// A value as the records or the last script say it.
    fn base_value(&mut self, whose: ReferenceKey, value: Link<Value>) -> f32;

    /// A value of the base of somebody, whoever they are.
    fn value_of_person(&mut self, who: ActorKey, value: Link<Value>) -> f32;

    /// Makes this the value that others are added to.
    fn set_base_value(&mut self, whose: ReferenceKey, value: Link<Value>, to: f32);

    /// Adds to a value for good.
    fn change_value(&mut self, whose: ReferenceKey, value: Link<Value>, by: f32);

    /// Adds to the damage of a value. Most damage is negative.
    fn damage_value(&mut self, whose: ReferenceKey, value: Link<Value>, by: f32);

    /// Takes away damage from a value, but not more than there is.
    fn restore_value(&mut self, whose: ReferenceKey, value: Link<Value>, by: f32);

    /// Whether somebody is a child.
    fn is_child(&self, who: ActorKey) -> bool;

    /// Lets somebody lose health, and do what they do then.
    fn hurt(&mut self, who: ActorKey, by: f32);

    /// Whether somebody lies on the ground.
    fn is_knocked_down(&self, who: ActorKey) -> bool;

    /// Whether somebody can move by themselves.
    fn can_move(&self, who: ActorKey) -> bool;

    /// The body that somebody has.
    fn body(&self, who: ActorKey) -> Option<Link<BodyParts>>;

    /// Lets somebody feel that a part of their body is crippled.
    fn cripple(&mut self, who: ActorKey, blow: Blow);
}

/// What happens to somebody when a part of their body is crippled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    /// Who lies on the ground cannot use their legs.
    LegsFail,
    /// Who stands staggers as much as one can.
    Stagger,
    /// The part itself is crippled. This is its [kind](f4_forms::body::BodyPartNumbers::kind).
    Part(u8),
}

/// Adds the functions of this file.
pub(super) fn add_to<W: Values>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("DamageValue", damage)
        .method("GetBaseValue", base)
        .method("GetValue", now)
        .method("GetValuePercentage", part)
        .method("ModValue", change)
        .method("RestoreValue", restore)
        .method("SetValue", set)
        .immediate(&["GetBaseValue", "GetValue"]);
}

/// A value, as scripts name it.
type Given = Option<Object<ActorValue>>;

/// The value that a script gave, or a complaint that `function` needs one.
fn given(call: &mut Call<'_>, value: Given, function: &str) -> Option<Link<Value>> {
    let value = link(value);
    if value.is_none() {
        call.complain(Severity::Error, format!("Cannot {function} with None ActorValue"));
    }
    value
}

/// The same for a function that changes the value. Scripts may not change some of them.
fn changeable<'a>(
    call: &mut Call<'_>,
    world: &'a impl Things,
    value: Given,
    function: &str,
) -> Option<&'a Form<Value>> {
    const SCRIPTS_CANNOT_CHANGE: u32 = 1 << 3;
    let value = world.forms().get(given(call, value, function)?)?;
    if value.data.flags & SCRIPTS_CANNOT_CHANGE == 0 {
        return Some(value);
    }
    complain(call, value, "cannot be modified in scripts");
    None
}

/// Writes into the log that something is wrong with a value. Longer names and texts are cut off.
fn complain(call: &mut Call<'_>, value: &Form<Value>, text: &str) {
    const LONGEST: usize = 79;
    let name = value.name.map(|name| name.to_string()).unwrap_or_default();
    let cut = |text: &str| text.chars().take(LONGEST).collect::<String>();
    call.complain(Severity::Error, format!("Actor Value \"{}\" {}.", cut(&name), cut(text)));
}

/// `float Function GetValue(ActorValue akAV) native`
///
/// What is not there for now has no values, but people have those of their base.
fn now(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given) -> f32 {
    let Some(value) = given(call, value, "GetValue") else { return 0.0 };
    let Some(key) = find(world, thing) else { return 0.0 };
    if !details(world, thing).is_some_and(Thing::is_disabled) {
        return world.value(key, value);
    }
    world.references().actor(key).map_or(0.0, |who| world.value_of_person(who, value))
}

/// `float Function GetBaseValue(ActorValue akAV) native`
fn base(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given) -> f32 {
    let value = given(call, value, "GetBaseValue");
    find(world, thing).zip(value).map_or(0.0, |(key, value)| world.base_value(key, value))
}

/// `float Function GetValuePercentage(ActorValue akAV) native`
///
/// What part of it is left, where 1 is all. What has nothing of a value has all of it.
fn part(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given) -> f32 {
    let value = given(call, value, "GetValuePercentage");
    let Some((key, value)) = find(world, thing).zip(value) else { return 0.0 };
    let all = world.permanent_value(key, value);
    if is_nothing(all) { 1.0 } else { world.value(key, value) / all }
}

/// Whether a value is 0. What is no number counts as 0, as in the original.
fn is_nothing(value: f32) -> bool {
    value == 0.0 || value.is_nan()
}

/// `Function SetValue(ActorValue akAV, float afValue) native`
fn set(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given, to: f32) {
    let Some(value) = given(call, value, "SetValue").and_then(|value| world.forms().get(value)) else { return };
    if !is_allowed(value, to) {
        return complain(call, value, &format!("- attempt made to set illegal value ({to:.2})."));
    }
    let value = Link::new(value.id);
    if let Some(key) = find(world, thing) {
        world.set_base_value(key, value, to);
    }
}

/// Whether scripts can give a value this number. Some values stand for one of a few choices, such as how aggressive
/// somebody is, and take only the numbers of these. Negative ones are not refused.
fn is_allowed(value: &Form<Value>, number: f32) -> bool {
    const IS_CHOICE: u32 = 1 << 2;
    /// From here on, numbers do not fit into 32 bits, and the original takes them for others.
    const END: f32 = 2_147_483_648.0;

    let is_whole = (-END..END).contains(&number) && number.fract() == 0.0;
    value.data.flags & IS_CHOICE == 0 || number.is_nan() || is_whole && number < choices(value.id) as f32
}

/// How many choices a value has. Only the game itself can say that, so values of plugins have none.
pub(crate) fn choices(value: FormId) -> u32 {
    const AGGRESSION: FormId = FormId(700);
    const CONFIDENCE: FormId = FormId(701);
    const MORALITY: FormId = FormId(703);
    const ASSISTANCE: FormId = FormId(705);
    match value {
        AGGRESSION | MORALITY => 4,
        CONFIDENCE => 5,
        ASSISTANCE => 3,
        _ => 0,
    }
}

/// `Function ModValue(ActorValue akAV, float afAmount) native`
fn change(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given, by: f32) {
    let value = changeable(call, world, value, "ModValue").map(|value| Link::new(value.id));
    if let Some((key, value)) = find(world, thing).zip(value) {
        world.change_value(key, value, by);
    }
}

/// `Function RestoreValue(ActorValue akAV, float afAmount) native`
fn restore(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given, by: f32) {
    let value = changeable(call, world, value, "RestoreValue").map(|value| Link::new(value.id));
    if let Some((key, value)) = find(world, thing).zip(value) {
        world.restore_value(key, value, by);
    }
}

/// `Function DamageValue(ActorValue akAV, float afDamage) native`
///
/// The sign of the damage does not matter.
fn damage(call: &mut Call<'_>, world: &mut impl Values, thing: Reference, value: Given, by: f32) {
    /// More damage makes the value larger, such as that by radiation.
    const DAMAGE_ADDS: u32 = 1 << 26;
    const HEALTH: FormId = FormId(724);

    let Some(value) = changeable(call, world, value, "DamageValue") else { return };
    let by = if value.data.flags & DAMAGE_ADDS == 0 { -by.abs() } else { by.abs() };
    let is_condition = value.data.kind == ActorValueKind::Condition;
    let value = Link::new(value.id);
    let Some(key) = find(world, thing) else { return };
    let who = world.references().actor(key);
    if let Some(who) = who
        && value.id == HEALTH
        && world.is_child(who)
    {
        return world.hurt(who, by);
    }
    let was_whole = world.value(key, value) > 0.0;
    world.damage_value(key, value, by);
    if is_condition
        && was_whole
        && !is_more_than_nothing(world.value(key, value))
        && let Some(who) = who
    {
        cripple(world, who, value);
    }
}

fn is_more_than_nothing(value: f32) -> bool {
    value > 0.0
}

/// Lets somebody feel that what has this condition is crippled, unless they ignore such things.
fn cripple(world: &mut impl Values, who: ActorKey, condition: Link<Value>) {
    const IGNORES_CRIPPLED_LIMBS: FormId = FormId(760);
    /// The flag of a part of which others hear that it is crippled.
    const CAN_BE_CRIPPLED: u8 = 1 << 5;

    if !is_nothing(world.value(who.into(), Link::new(IGNORES_CRIPPLED_LIMBS))) {
        return;
    }
    if world.is_knocked_down(who) {
        world.cripple(who, Blow::LegsFail);
    } else if world.can_move(who) {
        world.cripple(who, Blow::Stagger);
    }
    let Some(body) = world.body(who).and_then(|body| world.forms().get(body)) else { return };
    let parts = body.data.parts.iter().map(|part| &part.numbers);
    let mut crippled: Vec<u8> = parts
        .filter(|part| part.actor_value == Some(condition) && part.flags & CAN_BE_CRIPPLED != 0)
        .map(|part| part.kind)
        .collect();
    crippled.sort_unstable();
    for part in crippled {
        world.cripple(who, Blow::Part(part));
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, FormId, actor_value::ActorValue};

    use super::is_allowed;

    #[test]
    fn choices_are_whole_and_not_too_high() {
        const IS_CHOICE: u32 = 1 << 2;
        // How aggressive somebody is, which goes from 0 to 3.
        let value =
            |flags| Form { id: FormId(700), data: ActorValue { flags, ..ActorValue::default() }, ..Form::default() };
        let allowed = |number| is_allowed(&value(IS_CHOICE), number);
        assert_eq!([0.0, 3.0, 4.0, 1.5, 3e9].map(allowed), [true, true, false, false, false]);
        // The original does not refuse these either.
        assert_eq!([-1.0, f32::NAN].map(allowed), [true; 2]);
        assert!(is_allowed(&value(0), 1.5));
    }
}
