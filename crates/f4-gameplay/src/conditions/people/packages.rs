//! Questions about what somebody has to do, and about the inputs of their package.

use f4_ai::{
    conditions::{ParameterKind::Form, ParameterKind::Number, Question},
    packages::{
        inputs::{Inputs, Value},
        rules::kind::Kind,
    },
};
use f4_forms::{Link, package::Package, quest::Quest};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, number, one, subject};

/// What these questions have to know.
pub trait Packages: Player {
    /// What kind of package somebody does now, also if it only interrupts another one.
    fn current_kind(&self, actor: ActorKey) -> Option<Kind>;

    /// The package that somebody has now.
    fn current_package(&self, actor: ActorKey) -> Option<PackageNow>;

    /// The package that somebody had before the game made one for them.
    fn package_before(&self, actor: ActorKey) -> Option<PackageNow>;

    /// How often somebody was warned, if they trespass and so have a package for it.
    fn warnings_as_trespasser(&self, actor: ActorKey) -> Option<i32>;

    /// How often somebody has warned others, if they guard a place.
    fn warnings_as_guard(&self, actor: ActorKey) -> Option<i32>;

    /// Whether somebody goes on with their package only because the player is near.
    fn continues_for_player(&self, actor: ActorKey) -> bool;

    /// Whether the package of somebody belongs to a scene.
    fn has_scene_package(&self, actor: ActorKey) -> bool;

    /// Whether the package of somebody wants to have idles that are not allowed now.
    fn wants_blocked_idles(&self, actor: ActorKey) -> bool;

    /// The number of what the player did that somebody reacts to, or 0.
    fn noticed_action(&self, actor: ActorKey) -> i32;

    /// Whether an input of a package has a value for somebody, such as a reference that is there.
    fn has_value(&self, inputs: &Inputs, number: u8, user: ReferenceKey, quest: Option<Link<Quest>>) -> bool;

    /// Whether something is at the place that an input of a package means for somebody.
    fn is_at(
        &self,
        reference: Option<ReferenceKey>,
        inputs: &Inputs,
        number: u8,
        user: ReferenceKey,
        quest: Option<Link<Quest>>,
    ) -> bool;
}

/// A package that somebody has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PackageNow {
    /// Which one.
    pub package: Link<Package>,
    /// The package from which it has its steps.
    pub template: Option<Link<Package>>,
    /// Whether the game made it, for example for somebody who flees.
    pub is_made_by_game: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Packages>(id: u16) -> Option<Function<W>> {
    Some(match id {
        61 => Function::<W>::whether("GetAlarmed", |world, actor| world.current_kind(actor) == Some(Kind::Alarm)),
        110 => Function::<W>::how_much("GetCurrentAIPackage", |world, actor| {
            world.current_kind(actor).map_or(0.0, number_of_kind)
        }),
        144 => Function::<W>::asked("GetTrespassWarningLevel", |world, question| {
            subject(world, question).and_then(|actor| warnings(world, actor)).map_or(-1.0, |count| count as f32)
        }),
        150 => Function::<W>::whether("IsContinuingPackagePCNear", W::continues_for_player),
        161 => Function::<W>::whether_asked("GetIsCurrentPackage", has_package).with(one(Form)),
        305 => Function::<W>::how_much("GetPlayerAction", |world, actor| world.noticed_action(actor) as f32),
        325 => Function::<W>::whether_asked("GetWithinPackageLocation", is_at_place).with(one(Number)),
        429 => Function::<W>::whether("IsScenePackageRunning", W::has_scene_package),
        611 => Function::<W>::whether_asked("IsNullPackageData", lacks_value).with(one(Number)),
        612 => Function::<W>::asked("GetNumericPackageData", |_, question| number_of_input(question)).with(one(Number)),
        770 => Function::<W>::whether("IsPackageRequestingBlockedIdles", W::wants_blocked_idles),
        _ => return None,
    })
}

/// The number that conditions have for a kind of package, which is another one than packages have themselves. Kinds
/// without a number of their own are -1.
fn number_of_kind(kind: Kind) -> f32 {
    match kind {
        Kind::Explore => 0.0,
        Kind::Follow => 1.0,
        Kind::Escort => 2.0,
        Kind::Eat => 3.0,
        Kind::Sleep => 4.0,
        Kind::InGameDialogue => 6.0,
        Kind::Activate => 7.0,
        Kind::Alarm => 8.0,
        Kind::Spectator => 9.0,
        Kind::Flee => 10.0,
        Kind::Trespass => 11.0,
        Kind::Greet => 12.0,
        Kind::Wander => 13.0,
        Kind::Travel => 14.0,
        Kind::Accompany => 15.0,
        Kind::UseItemAt => 16.0,
        Kind::Ambush => 17.0,
        Kind::FleeWithoutCombat => 18.0,
        Kind::CastMagic => 19.0,
        Kind::GetUp => 21.0,
        Kind::DoNothing => 24.0,
        Kind::Surface => 28.0,
        Kind::SearchForAttacker => 29.0,
        Kind::AvoidReference => 32.0,
        Kind::UseWeapon => 33.0,
        Kind::Dialogue => 34.0,
        Kind::Guard => 35.0,
        Kind::Sandbox => 36.0,
        Kind::Patrol => 37.0,
        Kind::Find
        | Kind::Custom
        | Kind::Template
        | Kind::BumpReaction
        | Kind::GrenadeReaction
        | Kind::StealWarning
        | Kind::PickpocketWarning
        | Kind::MovementBlocked
        | Kind::VampireFeed
        | Kind::Cannibal
        | Kind::Land
        | Kind::Unused
        | Kind::Mount
        | Kind::Dismount
        | Kind::ClearMountPosition
        | Kind::ClearPowerArmorExit => -1.0,
    }
}

/// How often there was a warning in the package that somebody does, if it is one with warnings.
fn warnings(world: &impl Packages, actor: ActorKey) -> Option<i32> {
    match world.current_kind(actor)? {
        Kind::Trespass => world.warnings_as_trespasser(actor),
        Kind::Guard => world.warnings_as_guard(actor),
        _ => None,
    }
}

/// Whether somebody has a package, or one with the steps of it. If the game made theirs, the one before counts.
fn has_package(world: &impl Packages, question: &Question<'_>) -> bool {
    let wanted = form(question, 0);
    let package = |actor| {
        let current = world.current_package(actor)?;
        let before = if current.is_made_by_game { world.package_before(actor) } else { None };
        Some(before.unwrap_or(current))
    };
    wanted.is_some()
        && subject(world, question)
            .and_then(package)
            .is_some_and(|current| Some(current.package) == wanted || current.template == wanted)
}

/// The inputs of the package in whose conditions the question is asked, and the number in the first parameter, if one of
/// them has it.
fn input<'a>(question: &'a Question<'_>) -> Option<(&'a Inputs, u8)> {
    // Only the lowest byte counts.
    let wanted = number(question, 0) as u8;
    let inputs = question.scope.inputs.as_deref()?;
    inputs.get(wanted).map(|_| (inputs, wanted))
}

/// Who does the package in whose conditions the question is asked.
fn user(world: &impl Packages, question: &Question<'_>) -> Option<ReferenceKey> {
    question.scope.actor.or_else(|| subject(world, question)).map(ReferenceKey::from)
}

fn is_at_place(world: &impl Packages, question: &Question<'_>) -> bool {
    user(world, question).zip(input(question)).is_some_and(|(user, (inputs, number))| {
        world.is_at(question.subject, inputs, number, user, question.scope.quest)
    })
}

fn lacks_value(world: &impl Packages, question: &Question<'_>) -> bool {
    user(world, question)
        .zip(input(question))
        .is_some_and(|(user, (inputs, number))| !world.has_value(inputs, number, user, question.scope.quest))
}

/// The number in an input. What is no number is 0.
fn number_of_input(question: &Question<'_>) -> f32 {
    input(question).and_then(|(inputs, number)| inputs.get(number)).map_or(0.0, |value| match *value {
        Value::Int(value) => value as f32,
        Value::Float(value) => value,
        Value::Bool(value) => value.into(),
        Value::Place(_)
        | Value::Area(_)
        | Value::Reference(_)
        | Value::Target(_)
        | Value::Topic(_)
        | Value::Objects(_) => 0.0,
    })
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use f4_ai::conditions::{Argument, Scope};
    use f4_forms::package::PackagePlace;

    use super::{Inputs, Question, Value, number_of_input};

    #[test]
    fn inputs_with_a_number_have_it() {
        let values = [Value::Int(-3), Value::Float(0.5), Value::Bool(true), Value::Place(PackagePlace::default())];
        let mut inputs = Inputs::default();
        (10..).zip(values).for_each(|(number, value)| inputs.set(number, value));
        let scope = Scope { inputs: Some(Cow::Borrowed(&inputs)), ..Scope::default() };
        let number = |place: u32| {
            let arguments = [Argument::Number(place), Argument::Nothing];
            number_of_input(&Question { subject: None, target: None, arguments, scope: &scope })
        };
        assert_eq!([10, 11, 12, 13, 14].map(number), [-3.0, 0.5, 1.0, 0.0, 0.0]);
        // Only the lowest byte counts.
        assert_eq!(number(0x70a), -3.0);
    }
}
