//! Commands that answer something.
//!
//! Most of them ask what conditions ask too: [`answer`] hands what was typed to the
//! [function](crate::conditions::Function) with the same number. The others have a line of their own here, and ask the
//! world through [`Knowledge`].

use f4_ai::conditions::{self, ParameterKind, Question, Scope};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link,
    condition::{Comparison, Condition, Parameter, ParametersAre, Subject, Value},
    faction::Faction,
    image::ImageModifier,
    quest::Quest,
};
use f4_script::console::{Answer, Argument, Call};
use f4_world::{ActorKey, ReferenceKey};

use crate::{conditions::people::Player, quests::ObjectiveState};

/// What these commands have to know that no condition asks.
pub trait Knowledge: Player {
    /// The number of something that is in the world.
    fn id(&self, reference: ReferenceKey) -> Option<FormId>;

    /// What to call a form in a line: its name in the editor, or else the one that players see.
    fn name(&self, form: FormId) -> String;

    /// What something is one of.
    fn base(&self, reference: ReferenceKey) -> Option<FormId>;

    /// The type of what something is one of.
    fn type_of_base(&self, reference: ReferenceKey) -> Option<Tag>;

    /// Whether something is always in the world, also if its cell is not.
    fn is_always_there(&self, reference: ReferenceKey) -> bool;

    /// Who or what uses something at this moment.
    fn user(&self, reference: ReferenceKey) -> Option<ReferenceKey>;

    /// What something is only there with.
    fn enable_parent(&self, reference: ReferenceKey) -> Option<ReferenceKey>;

    /// The single actor to whom something belongs, if they are in the world.
    fn owner_in_world(&self, reference: ReferenceKey) -> Option<ReferenceKey>;

    /// Whether something belongs to a single actor, wherever they are.
    fn has_single_owner(&self, reference: ReferenceKey) -> bool;

    /// The level of somebody or something, as the place where it is makes it.
    fn level_of_reference(&self, reference: ReferenceKey) -> u16;

    /// What the level of a place is multiplied by for people who were placed as harder or easier ones: 0 easy,
    /// 1 medium, 2 hard, 3 very hard. For any other number it is 1.
    fn challenge(&self, difficulty: u32) -> f32;

    /// Whether anybody knows of a crime, by its number.
    fn is_crime_known(&self, crime: u32, asked: Crime) -> bool;

    /// How much members of a faction like those of another one: more is better, and 0 is nothing.
    fn liking(&self, faction: Link<Faction>, other: Link<Faction>) -> i32;

    /// For how many seconds the player still sleeps.
    fn seconds_of_sleep(&self) -> u32;

    /// What the player drags around.
    fn grabbed(&self) -> Option<ReferenceKey>;

    /// Whether a script makes somebody run.
    fn has_to_run(&self, actor: ActorKey) -> bool;

    /// Whether a script makes somebody sneak.
    fn has_to_sneak(&self, actor: ActorKey) -> bool;

    /// Whether somebody does anything by themselves.
    fn is_processed(&self, actor: ActorKey) -> bool;

    /// What the package of somebody is about now.
    fn package_target(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// What it costs to bribe somebody, in caps.
    fn bribe(&self, actor: ActorKey) -> u32;

    /// Whether the model of something plays an animation of its own: this one, or any.
    fn is_animated(&self, reference: ReferenceKey, animation: Option<i32>) -> bool;

    /// What became of an objective of a quest, if the quest has one with this number.
    fn objective(&self, quest: Link<Quest>, number: u32) -> Option<ObjectiveState>;

    /// Whether something changes the whole picture now.
    fn is_picture_changed_by(&self, modifier: Link<ImageModifier>) -> bool;

    /// Which button the player pressed in the last box that a line about this reference has shown, from 0. After that, the
    /// world forgets it.
    fn take_pressed_button(&mut self, about: Option<FormId>) -> Option<u8>;

    /// The value of a setting that plugins can change, if there is one with this name.
    fn game_setting(&self, name: &str) -> Option<GameSetting>;

    /// The command `GetINISetting`.
    fn ini_setting(&self, name: &str) -> Answer;
}

/// Who had to do with a crime. Whoever is missing does not count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crime {
    /// Who did it.
    pub criminal: Option<ActorKey>,
    /// To whom it was done.
    pub victim: Option<ActorKey>,
    /// Who knows of it.
    pub witness: Option<ActorKey>,
}

/// The value of a setting that plugins can change.
#[derive(Clone, Debug, PartialEq)]
pub enum GameSetting {
    /// A whole number. Its name begins with `i`.
    Whole(i32),
    /// Any number. Its name begins with `f`.
    Number(f32),
    /// A text. Its name begins with `s`.
    Text(String),
    /// Something that the command cannot show, such as what is on or off.
    Other,
}

/// Answers a command, or says nothing if it fails.
///
/// A reference that is not in the world now counts as none.
pub fn answer<W: Knowledge>(world: &mut W, call: &Call<'_>) -> Option<Answer> {
    let asked = Asked { about: call.about.and_then(|id| world.reference(id)), call };
    if asked.name() == "GetButtonPressed" {
        const NONE: f32 = -1.0;
        let button = world.take_pressed_button(call.about);
        return Some(button.map_or(NONE, f32::from).into());
    }
    about_references(world, asked)
        .or_else(|| about_actors(world, asked))
        .or_else(|| about_the_game(world, asked))
        .or_else(|| arithmetic(asked))
        .or_else(|| ask_condition(world, asked).map(Answer::from))
}

/// A command whose reference was looked up.
#[derive(Clone, Copy)]
struct Asked<'a> {
    about: Option<ReferenceKey>,
    call: &'a Call<'a>,
}

impl<'a> Asked<'a> {
    fn name(self) -> &'a str {
        &self.call.command.name
    }

    fn argument(self, place: usize) -> Option<&'a Argument> {
        self.call.arguments.get(place)
    }

    fn form(self, place: usize) -> Option<FormId> {
        match self.argument(place)? {
            Argument::Form(form) => Some(form.id),
            _ => None,
        }
    }

    fn link<T>(self, place: usize) -> Option<Link<T>> {
        self.form(place).map(Link::new)
    }

    fn actor(self, place: usize, world: &impl Knowledge) -> Option<ActorKey> {
        world.actor(world.reference(self.form(place)?)?)
    }

    fn whole(self, place: usize) -> Option<i32> {
        match self.argument(place)? {
            Argument::Whole(number) => Some(*number),
            _ => None,
        }
    }

    fn text(self, place: usize) -> &'a str {
        match self.argument(place) {
            Some(Argument::Text(text)) => text,
            _ => "",
        }
    }
}

/// Commands about any reference.
fn about_references(world: &impl Knowledge, asked: Asked<'_>) -> Option<Answer> {
    /// `GetLeveledEncounterValue` without a number, which means that nobody was placed as harder or easier.
    const NO_CHALLENGE: i32 = 4;

    let about = asked.about;
    let find = |find: &dyn Fn(ReferenceKey) -> Option<ReferenceKey>| found(world, asked, about.and_then(find));
    Some(match asked.name() {
        "GetSelf" => found(world, asked, about.filter(|&about| can_be_named(world, about))),
        "GetActionRef" => find(&|about| world.user(about)),
        "IsActionRef" => {
            let user = about.and_then(|about| world.user(about));
            whether(user.is_some() && user == asked.form(0).and_then(|id| world.reference(id)))
        }
        "GetParentRef" => find(&|about| world.enable_parent(about)),
        "GetLinkedRef" => find(&|about| world.linked(about, asked.link(0))),
        // Only a script can be in a container, and only the quest of a script has aliases.
        "GetContainer" | "GetAliasedRef" => found(world, asked, None),
        "GetActorRefOwner" | "IsActorRefOwner" => {
            let owner = about.and_then(|about| world.owner_in_world(about)).and_then(|owner| world.id(owner));
            let line = owner.map_or_else(
                || "Not owned by a ref.".to_owned(),
                |owner| format!("{} ({owner}) is the owner.", world.name(owner)),
            );
            Answer { line: Some(line), ..whether(owner.is_some()) }
        }
        "HasActorRefOwner" => whether(about.is_some_and(|about| world.has_single_owner(about))),
        "GetLeveledEncounterValue" => {
            let Some(about) = about else { return Some(0.0.into()) };
            let difficulty = asked.whole(0).unwrap_or(NO_CHALLENGE).cast_unsigned();
            let level = f32::from(world.level_of_reference(about)) * world.challenge(difficulty);
            level.floor().max(1.0).into()
        }
        "GetIsFormType" => {
            let kind = about.and_then(|about| world.type_of_base(about));
            whether(kind.is_some_and(|kind| kind.0 == *asked.text(0).as_bytes()))
        }
        "IsAnimPlaying" => whether(about.is_some_and(|about| world.is_animated(about, asked.whole(0)))),
        _ => return None,
    })
}

/// Commands about somebody. What is no actor does nothing.
fn about_actors(world: &impl Knowledge, asked: Asked<'_>) -> Option<Answer> {
    let actor = asked.about.and_then(|about| world.actor(about));
    let name = || world.name(asked.call.about.unwrap_or_default());
    Some(match asked.name() {
        "GetCombatTarget" => found(world, asked, actor.and_then(|actor| world.combat_target(actor))),
        "GetPackageTarget" => found(world, asked, actor.and_then(|actor| world.package_target(actor))),
        "GetForceRun" => whether(actor.is_some_and(|actor| world.has_to_run(actor))),
        "GetForceSneak" => whether(actor.is_some_and(|actor| world.has_to_sneak(actor))),
        "IsActorsAIOff" => {
            let Some(actor) = actor else { return Some(0.0.into()) };
            let is_on = world.is_processed(actor);
            let state = if is_on { "On" } else { "Off" };
            Answer { line: Some(format!("{}'s processing is {state}", name())), ..whether(!is_on) }
        }
        "GetBribeAmount" => {
            let Some(actor) = actor else { return Some(0.0.into()) };
            let caps = world.bribe(actor) as f32;
            Answer { value: caps, line: Some(format!("{} costs {caps:.2} to bribe", name())) }
        }
        _ => return None,
    })
}

/// Commands about the player, quests, factions and settings.
fn about_the_game(world: &impl Knowledge, asked: Asked<'_>) -> Option<Answer> {
    Some(match asked.name() {
        "GetPCSleepHours" => {
            const SECONDS_PER_HOUR: u32 = 3600;
            (world.seconds_of_sleep().div_ceil(SECONDS_PER_HOUR) as f32).into()
        }
        "GetPlayerGrabbedRef" => found(world, asked, world.grabbed()),
        "GetCrimeKnown" => {
            let crime = Crime {
                criminal: asked.actor(1, world),
                victim: asked.actor(2, world),
                witness: asked.about.and_then(|about| world.actor(about)),
            };
            whether(world.is_crime_known(asked.whole(0).unwrap_or_default().cast_unsigned(), crime))
        }
        "GetFactionReaction" => {
            let Some((faction, other)) = asked.link(0).zip(asked.link(1)) else { return Some(0.0.into()) };
            let value = world.liking(faction, other) as f32;
            let names = [faction, other].map(|faction| world.name(faction.id));
            let line = format!("{} reaction to {} is {value:.1}", names[0], names[1]);
            Answer { value, line: Some(line) }
        }
        "GetObjectiveDisplayed" => about_objective(world, asked, ObjectiveState::is_displayed),
        "GetObjectiveCompleted" => about_objective(world, asked, |state| {
            matches!(state, ObjectiveState::Completed | ObjectiveState::CompletedDisplayed)
        }),
        "GetObjectiveFailed" => about_objective(world, asked, |state| {
            matches!(state, ObjectiveState::Failed | ObjectiveState::FailedDisplayed)
        }),
        "IsImageSpaceActive" => {
            let is_active = asked.link(0).is_some_and(|modifier| world.is_picture_changed_by(modifier));
            let line = if is_active { "ImageSpace is active" } else { "ImageSpace is not active" };
            Answer { line: Some(line.to_owned()), ..whether(is_active) }
        }
        "GetGameSetting" => game_setting(world, asked.text(0)),
        "GetINISetting" => world.ini_setting(asked.text(0)),
        _ => return None,
    })
}

/// `Sin`, `Cos` and `Tan` of degrees, or with a number behind them the degrees for a value.
fn arithmetic(asked: Asked<'_>) -> Option<Answer> {
    /// As the game has it, which is a little less than it should be.
    const DEGREES_IN_RADIAN: f32 = 57.295_776;
    const RADIANS_IN_DEGREE: f32 = 0.017_453_292;

    let number = match asked.argument(0) {
        Some(Argument::Number(number)) => *number,
        _ => 0.0,
    };
    let is_inverse = asked.whole(1).is_some_and(|inverse| inverse != 0);
    let angle = number * RADIANS_IN_DEGREE;
    let value = match (asked.name(), is_inverse) {
        ("Sin", false) => angle.sin(),
        ("Cos", false) => angle.cos(),
        ("Tan", false) => angle.tan(),
        ("Sin", true) => number.clamp(-1.0, 1.0).asin() * DEGREES_IN_RADIAN,
        ("Cos", true) => number.clamp(-1.0, 1.0).acos() * DEGREES_IN_RADIAN,
        ("Tan", true) => number.atan() * DEGREES_IN_RADIAN,
        _ => return None,
    };
    Some(value.into())
}

fn whether(is_true: bool) -> Answer {
    if is_true { 1.0 } else { 0.0 }.into()
}

/// The answer for who or what was found: its number, whose bits an expression can keep and compare.
fn found(world: &impl Knowledge, asked: Asked<'_>, found: Option<ReferenceKey>) -> Answer {
    let id = found.and_then(|found| world.id(found)).unwrap_or_default();
    Answer { value: f32::from_bits(id.0), line: Some(format!("{} >> ({id})", asked.name())) }
}

/// Whether a script may hold on to something: not if it can go into a bag, unless it is always there.
fn can_be_named(world: &impl Knowledge, reference: ReferenceKey) -> bool {
    world.is_always_there(reference) || !world.type_of_base(reference).is_some_and(is_item)
}

/// Whether things of a type can be in a container.
pub(super) fn is_item(kind: Tag) -> bool {
    const ITEMS: [&[u8; 4]; 14] = [
        b"SCRL", b"ARMO", b"BOOK", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH", b"NOTE", b"SLGM",
        b"LVLI", b"COBJ",
    ];
    ITEMS.contains(&&kind.0)
}

/// Whether something is true of an objective. Of one that does not exist, nothing is.
fn about_objective(world: &impl Knowledge, asked: Asked<'_>, is_true: fn(ObjectiveState) -> bool) -> Answer {
    let number = asked.whole(1).unwrap_or_default().cast_unsigned();
    let state = asked.link(0).and_then(|quest| world.objective(quest, number));
    whether(state.is_some_and(is_true))
}

fn game_setting(world: &impl Knowledge, name: &str) -> Answer {
    let (value, shown) = match world.game_setting(name) {
        Some(GameSetting::Whole(number)) => (number as f32, number.to_string()),
        Some(GameSetting::Number(number)) => (number, format!("{number:.2}")),
        Some(GameSetting::Text(text)) => (0.0, format!("'{text}'")),
        Some(GameSetting::Other) => (0.0, "UNKNOWN TYPE".to_owned()),
        None => (0.0, "NOT FOUND".to_owned()),
    };
    Answer { value, line: Some(format!("GameSetting {name} >> {shown}")) }
}

/// Asks the function of conditions that has the number of the command.
fn ask_condition<W: Knowledge>(world: &mut W, asked: Asked<'_>) -> Option<f32> {
    /// The number that a command of scripts has more than the condition that asks the same.
    const FIRST_OF_SCRIPTS: u16 = 0x1000;

    let function = asked.call.command.id.0.checked_sub(FIRST_OF_SCRIPTS)?;
    if asked.name() == "GetActivationHeight" && asked.about.and_then(|about| world.actor(about)).is_none() {
        // This is the only one that fails for what is no actor.
        return None;
    }
    if asked.name() == "IsLastIdlePlayed" && asked.form(0).is_none() {
        // Who has played none has not played this one, although conditions say so.
        return Some(0.0);
    }
    let typed = typed_numbers(world, asked);
    let signature = world.signature(&condition(function, typed[0]))?;
    let argument = |place: usize| match signature.parameters[place] {
        None => conditions::Argument::Nothing,
        Some(ParameterKind::Number) => conditions::Argument::Number(typed[place]),
        Some(ParameterKind::Reference) => asked
            .form(place)
            .and_then(|id| world.reference(id))
            .map_or(conditions::Argument::Nothing, conditions::Argument::Reference),
        // What the second number of `GetVATSValue` means depends on the first. It can be that of a form.
        Some(ParameterKind::Form) => {
            FormId(typed[place]).link().map_or(conditions::Argument::Nothing, conditions::Argument::Form)
        }
        Some(ParameterKind::Text) => conditions::Argument::Text(asked.text(place)),
    };
    let arguments = [argument(0), argument(1)];
    // This one is only about whom one names, and not about what is selected.
    let subject = asked.about.filter(|_| asked.name() != "GetTalkedToPCParam");
    let question = Question { subject, target: None, arguments, scope: &Scope::default() };
    world.ask(function, &question)
}

/// What was typed, as the numbers that conditions have for it.
fn typed_numbers(world: &impl Knowledge, asked: Asked<'_>) -> [u32; 2] {
    /// How many bits higher conditions have the sides of furniture.
    const SIDES_OF_FURNITURE: u32 = 16;

    let numbers = [0, 1].map(|place| asked.argument(place).map_or(0, as_number));
    match asked.name() {
        "GetPlayerControlsDisabled" => [controls(asked), 0],
        "IsFurnitureEntryType" | "IsFurnitureExitType" => [numbers[0] << SIDES_OF_FURNITURE, 0],
        // Without an owner, it is the player.
        "IsCellOwner" if numbers[1] == 0 => [numbers[0], world.base(world.player().into()).unwrap_or_default().0],
        // Without a kind of crime, any counts.
        "GetCrime" if asked.argument(1).is_none() => [numbers[0], u32::MAX],
        // The command never looks at what was typed.
        "GetEventData" => [0; 2],
        _ => numbers,
    }
}

fn as_number(argument: &Argument) -> u32 {
    match *argument {
        Argument::Whole(number) => number.cast_unsigned(),
        // Only distances can have something behind the point, and conditions take them as whole numbers.
        Argument::Number(number) => whole(number).cast_unsigned(),
        Argument::Form(form) => form.id.0,
        Argument::Axis(letter) => letter.into(),
        Argument::Movement([speed, direction]) => speed << 16 | direction,
        Argument::Nothing | Argument::Text(_) => 0,
    }
}

/// The whole part of a number. What does not fit becomes the lowest number, as in the original.
fn whole(number: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}

/// The controls that `GetPlayerControlsDisabled` asks about. Each of its numbers stands for some of them, and asks about
/// them if it is not 0 or not there. Those for the view, for using things, the journal, V.A.T.S. and favorites do
/// nothing.
fn controls(asked: Asked<'_>) -> u32 {
    /// Movement, fighting, looking, sneaking and menus, each with its place in the line.
    const ASKED: [(usize, u32); 5] = [(0, 0x401), (1, 0x40), (3, 0x2), (4, 0x80), (5, 0x100)];

    let is_asked = |place| asked.whole(place) != Some(0);
    ASKED.into_iter().filter(|&(place, _)| is_asked(place)).fold(0, |all, (_, controls)| all | controls)
}

/// A condition that only says which function it asks, and with which first number.
fn condition(function: u16, first: u32) -> Condition {
    Condition {
        comparison: Comparison::Always,
        value: Value::Number(0.0),
        or_next: false,
        function,
        parameters: [Parameter { number: first, ..Parameter::default() }, Parameter::default()],
        parameters_are: ParametersAre::Themselves,
        subject: Subject::Itself,
        reference: None,
        subject_data: 0,
        link_keyword: None,
        has_flag_16: false,
        has_old_actor_values: false,
    }
}
