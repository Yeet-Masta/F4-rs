//! What the menus of all workbenches do.
//!
//! Each menu has a [`Bench`] with what they have in common, and is a [`Station`]. That has a function for everything
//! that one menu does in another way. [`call`], [`receive`] and [`update`] do the rest.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_platform::input::{event::Signal, gamepad::Side};
use f4_world::{Message, MessageKind, Payload};
use glam::Vec2;

use super::{
    Choice, Host, NeededPerk, WorkSound,
    confirm::{About, Question, number_of, title_of},
    look::Look,
};
use crate::{
    items::card::Card,
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::lock::Bar,
    models::usual::WORKBENCH,
    movie::{Object, Value},
    names::{GameMenu, Named},
    objects::{clear, color::Colored, items, push},
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.BaseInstance";
/// The movie of all workbenches.
const MOVIE: &str = "ExamineMenu";

/// What all menus of workbenches know.
#[derive(Debug, Default)]
pub struct Bench {
    /// The menu in the movie.
    pub(in crate::menus) root: Option<Object>,
    /// Its parts, once the movie has given them.
    pub(in crate::menus) clips: Option<Clips>,
    phase: Phase,
    /// What the player is asked at the moment.
    asked: Option<Asked>,
    work: Work,
    look: Look,
    /// How long the last frame was.
    seconds: f32,
    /// Whether the movie waits for the model of what is shown now.
    pub(in crate::menus) waits_for_model: bool,
    /// Whether what stands in the world is new. The next frame shows it, and then the movie waits for it too.
    pub(in crate::menus) is_new_in_world: bool,
}

/// How far a menu is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// The movie is there, and not seen yet.
    #[default]
    Loading,
    /// The player uses it.
    Open,
    /// The player wants to go, as soon as they sit.
    Leaving,
    /// The player gets up.
    Left,
}

/// What a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::menus) enum Asked {
    /// Whether the player wants to leave the workbench.
    Leave,
    /// Whether the chosen thing is made.
    Build,
    /// Whether the chosen thing is taken apart.
    Scrap,
    /// Nothing that could be done.
    Nothing,
}

/// The parts of the movie that the game fills. The lists are objects that the movie shows in one place or another.
#[derive(Clone, Debug)]
pub(in crate::menus) struct Clips {
    /// The things of the player.
    pub(in crate::menus) things: Object,
    /// The name of what is shown.
    pub(in crate::menus) title: Object,
    /// The card of what is shown.
    pub(in crate::menus) card: Object,
    /// The places for parts, or the kinds of recipes.
    pub(in crate::menus) places: Object,
    /// What can be made.
    pub(in crate::menus) choices: Object,
    /// What that takes.
    pub(in crate::menus) needs: Object,
}

impl Clips {
    /// How many parts the movie gives.
    const COUNT: usize = 12;

    fn new(arguments: &[Value]) -> Option<Self> {
        let object = |place: usize| arguments.get(place).and_then(Value::object).cloned();
        (arguments.len() == Self::COUNT).then_some(())?;
        Some(Self {
            things: object(1)?,
            title: object(2)?,
            card: object(4)?,
            places: object(6)?,
            choices: object(7)?,
            needs: object(9)?,
        })
    }
}

/// What one hears while something is made.
#[derive(Debug, Default)]
struct Work {
    /// The parts that are used up. The last one comes first.
    parts: Vec<FormId>,
    is_heard: bool,
    /// How long ago the last one was heard, in milliseconds.
    waited: f32,
}

/// How the menu of a workbench is registered. All have the same movie, which can call the same functions.
pub(in crate::menus) fn kind<E, S: Menu<E> + Default + 'static>(menu: GameMenu) -> MenuKind<E>
where
    E: Host,
{
    const FUNCTIONS: [&str; 37] = [
        "RegisterComponents",
        "PlaySound",
        "StartAnimation",
        "ConfirmBuild",
        "StartBuildConfirm",
        "CancelConfirm",
        "HideMenu",
        "SendTutorialEvent",
        "OnAlternateButton",
        "RegisterRequirementList",
        "UpdateItemSelectList",
        "ShowItem",
        "FillModPartArray",
        "SwitchMod",
        "ItemSelect",
        "RequestItemSelectListData",
        "StartItemSelection",
        "SetName",
        "RevertChanges",
        "CheckRequirements",
        "HasNullMod",
        "UpdateRequirements",
        "SwitchBaseItem",
        "ToggleFavoriteMod",
        "ShouldShowTagForSearchButton",
        "ToggleItemEquipped",
        "RepairSelectedItem",
        "CanRepairSelectedItem",
        "IsSelectedItemEquipped",
        "ScrapItem",
        "SetItemSelectValuesForComponents",
        "OnBuildFailed",
        "StartRotate3DItem",
        "EndRotate3DItem",
        "RemoveHighlight",
        "ZoomIn",
        "ZoomOut",
    ];
    debug_assert!(menu != GameMenu::ExamineConfirm, "that one has a movie of its own");
    let features = Features::NAVIGATES
        | Features::IS_UPDATED
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::SHOWS_ITEMS
        | Features::HAS_BUTTONS
        | Features::WALKING_IS_DIRECTION;
    let mut kind = MenuKind::new(MOVIE, ROOT, Depth::Terminal, features, FUNCTIONS, |host: &mut E| {
        host.play("UIModsMenuEnter");
        Box::new(S::default())
    });
    kind.behavior.keys = Some(f4_platform::input::controls::Context::VirtualController);
    kind.behavior.surface = Surface::Model(Name::new(WORKBENCH));
    kind.behavior.is_hidden = true;
    kind
}

/// A menu of a workbench.
pub(in crate::menus) trait Station<E: Host>: Menu<E> + Sized {
    /// Which one it is.
    const MENU: GameMenu;

    /// What it has in common with the others.
    fn bench(&mut self) -> &mut Bench;

    /// Fills the movie for the first time.
    fn begin(&mut self, reach: &mut Reach<'_, E>);

    /// Shows the places for parts, or the kinds of recipes.
    fn show_places(&mut self, reach: &mut Reach<'_, E>);

    /// Shows what can be made for the chosen place.
    fn show_choices(&mut self, reach: &mut Reach<'_, E>);

    /// The one of them that is chosen.
    fn choice(&self) -> Option<&Choice>;

    /// Chooses one of them, and shows how that would look.
    fn choose(&mut self, place: i32, reach: &mut Reach<'_, E>);

    /// Goes back to how it is without what was chosen.
    fn revert(&mut self, reach: &mut Reach<'_, E>);

    /// Shows the model and the name of what the player looks at.
    fn show_subject(&mut self, reach: &mut Reach<'_, E>);

    /// Shows the card of what the player looks at.
    fn show_card(&mut self, compares: bool, reach: &mut Reach<'_, E>);

    /// The question before the chosen one is made.
    fn question(&self, host: &mut E) -> Option<Question>;

    /// Makes the chosen one. The player has agreed to it.
    fn build(&mut self, reach: &mut Reach<'_, E>);

    /// The player does not want that after all.
    fn cancel(&mut self) {}

    /// Says why the chosen one cannot be made.
    fn refuse(&mut self, reach: &mut Reach<'_, E>) {
        let text = reach.engine.texts().cannot_build.to_owned();
        reach.engine.tell(&text);
    }

    /// Takes the chosen thing apart. The player has agreed to it.
    fn scrap(&mut self, _reach: &mut Reach<'_, E>) {}

    /// Answers functions that only some workbenches have. The bar with the buttons gets what is not one of them.
    fn call_own(&mut self, function: &str, _arguments: &[Value], _reach: &mut Reach<'_, E>) -> Option<Value> {
        matches!(function, "HasNullMod" | "CanRepairSelectedItem" | "IsSelectedItemEquipped").then(|| false.into())
    }

    /// The menu goes away.
    fn end(&mut self, _host: &mut E) {}
}

/// Calls a function of the movie.
pub(in crate::menus) fn tell<E: Host>(
    station: &mut impl Station<E>,
    function: &str,
    arguments: &[Value],
    reach: &mut Reach<'_, E>,
) -> Value {
    match station.bench().root.clone() {
        Some(root) => reach.invoke(station, &root, function, arguments),
        None => Value::Undefined,
    }
}

/// Sets something in the movie.
pub(in crate::menus) fn set<E>(bench: &Bench, name: &str, value: Value, reach: &mut Reach<'_, E>) {
    if let Some(root) = &bench.root {
        reach.movie.set_member(root, name, value);
    }
}

fn is_set<E>(bench: &Bench, name: &str, reach: &mut Reach<'_, E>) -> bool {
    bench.root.as_ref().is_some_and(|root| reach.movie.member(root, name).is_true())
}

/// Shows the name of a thing, and what makes it legendary. It can be in capitals, and then it can have tags as in HTML.
pub(in crate::menus) fn show_title<E: Host>(
    station: &mut impl Station<E>,
    title: &str,
    legend: &str,
    is_in_capitals: bool,
    reach: &mut Reach<'_, E>,
) {
    let Some(clips) = station.bench().clips.clone() else { return };
    let arguments = [title.into(), is_in_capitals.into(), is_in_capitals.into()];
    reach.invoke(station, &clips.title, "SetText", &arguments);
    set(station.bench(), "legendaryItemDescription", legend.into(), reach);
}

/// Shows a card, or an empty one.
pub(in crate::menus) fn show_card<E: Host>(
    station: &mut impl Station<E>,
    card: Option<Card>,
    reach: &mut Reach<'_, E>,
) {
    let Some(clips) = station.bench().clips.clone() else { return };
    if let Value::Object(rows) = reach.movie.member(&clips.card, "InfoObj") {
        clear(reach.movie, &rows);
        if let Some(card) = card
            && let Value::Object(holder) = reach.movie.create_object(None)
        {
            // Entries of lists have their cards in this member, while this list is the card itself.
            card.show(reach.movie, &holder);
            if let Value::Object(shown) = reach.movie.member(&holder, "ItemCardInfoList") {
                for row in items(reach.movie, &shown) {
                    push(reach.movie, &rows, row);
                }
            }
        }
    }
    tell(station, "RefreshItemCard", &[], reach);
}

impl Choice {
    /// Makes the entry for the list of what can be made.
    pub(in crate::menus) fn create<E>(&self, reach: &mut Reach<'_, E>) -> Value {
        let perks: Vec<_> = self.perks.iter().map(|perk| perk.create(reach)).collect();
        let perks = reach.movie.create_array(&perks);
        create(
            [
                ("text", Arc::clone(&self.title).into()),
                ("noScroll", true.into()),
                ("description", Arc::clone(&self.description).into()),
                ("hasRequired", self.can_be_made.into()),
                ("modTaggedForSearch", self.is_tagged.into()),
                ("perkData", perks),
            ],
            reach,
        )
    }
}

impl NeededPerk {
    fn create<E>(&self, reach: &mut Reach<'_, E>) -> Value {
        let Self { perk, title, rank, is_missing } = self;
        create(
            [
                ("perkName", Arc::clone(title).into()),
                ("perkLocked", (*is_missing).into()),
                ("perkID", perk.0.into()),
                ("perkRank", (*rank).into()),
            ],
            reach,
        )
    }
}

/// Makes an object with these members.
pub(in crate::menus) fn create<E, const N: usize>(
    members: [(&'static str, Value); N],
    reach: &mut Reach<'_, E>,
) -> Value {
    let created = reach.movie.create_object(None);
    if let Value::Object(object) = &created {
        for (name, value) in members {
            reach.movie.set_member(object, name, value);
        }
    }
    created
}

/// Shows what the chosen one takes, sorted by name.
pub(in crate::menus) fn show_needs<E: Host>(station: &mut impl Station<E>, reach: &mut Reach<'_, E>) {
    let Some(clips) = station.bench().clips.clone() else { return };
    let needs = station.choice().map(|choice| choice.needs.clone().unwrap_or_default());
    let is_chosen = needs.is_some();
    let mut rows = Vec::new();
    for need in reach.engine.look_up(&needs.unwrap_or_default()) {
        let title = Value::from(title_of(need.object, reach.engine.forms()));
        if title == Value::from("") {
            continue;
        }
        rows.push(create(
            [
                ("text", title),
                ("requiredCount", need.count.into()),
                ("taggedForSearch", need.is_tagged.into()),
                ("accountedFor", need.available.into()),
            ],
            reach,
        ));
    }
    if is_chosen && rows.is_empty() {
        let nothing = Value::from(reach.engine.texts().nothing);
        // The movie shows it like a perk that the player has.
        rows.push(create([("text", nothing), ("isPerk", true.into()), ("hasPerk", true.into())], reach));
    }
    let rows = reach.movie.create_array(&rows);
    reach.movie.set_member(&clips.needs, "sort", "text".into());
    reach.movie.set_member(&clips.needs, "entryList", rows);
}

/// Asks the player something.
pub(in crate::menus) fn ask<E: Host>(bench: &mut Bench, asked: Asked, question: Question, host: &mut E) {
    bench.asked = Some(asked);
    host.ask(question);
}

impl Bench {
    /// Lets one hear how these parts are used up.
    pub(in crate::menus) fn work<E: Host>(
        &mut self,
        parts: impl IntoIterator<Item = FormId>,
        host: &mut E,
        sound: WorkSound,
    ) {
        host.stop_work();
        self.work.parts.extend(parts);
        if !self.work.parts.is_empty() {
            self.work.is_heard = true;
            self.work.waited = 0.0;
            host.start_work(sound);
        }
    }

    /// Plays the sound of the next part, once the one before had its time.
    fn go_on_with_work<E: Host>(&mut self, seconds: f32, host: &mut E) {
        let Work { parts, is_heard, waited } = &mut self.work;
        *waited += seconds * 1000.0;
        if *is_heard && *waited > host.pace().each_part as f32 {
            *waited = 0.0;
            if let Some(part) = parts.pop() {
                host.play_used(part, parts.is_empty());
            }
        }
    }

    /// Ends all that goes on at the workbench, and lets the player get up.
    fn leave<E: Host>(host: &mut E) {
        host.close_stage();
        host.stop_work();
        if host.is_seated() {
            host.stand_up();
        }
    }

    /// What the movie shows in colors of the game, for whoever draws it.
    pub(in crate::menus) fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.look.colored()
    }

    /// The player goes, as soon as they sit.
    pub(in crate::menus) fn leave_soon(&mut self) {
        self.phase = Phase::Leaving;
    }

    /// Whether the player can do something in the menu.
    pub(in crate::menus) fn is_in_use(&self) -> bool {
        matches!(self.phase, Phase::Loading | Phase::Open)
    }
}

/// Answers a function that the movie calls.
pub(in crate::menus) fn call<E: Host, S: Station<E>>(
    station: &mut S,
    function: &str,
    arguments: &[Value],
    reach: &mut Reach<'_, E>,
) -> Value {
    match function {
        "RegisterComponents" => {
            if let Some(clips) = Clips::new(arguments) {
                station.bench().clips = Some(clips);
                if let Some(root) = station.bench().root.clone() {
                    station.bench().look = Look::new(S::MENU, &root, station, reach);
                }
                station.begin(reach);
            }
        }
        "PlaySound" => {
            if let [Value::Text(sound)] = arguments {
                reach.engine.play(sound);
            }
        }
        "StartAnimation" => return true.into(),
        "ConfirmBuild" => {
            station.build(reach);
            return true.into();
        }
        "StartBuildConfirm" => return ask_to_build(station, reach).into(),
        "CancelConfirm" => {
            station.cancel();
            return true.into();
        }
        "HideMenu" => {
            if station.bench().phase == Phase::Open {
                let question =
                    Question { text: reach.engine.texts().leave.into(), accept: "$EXIT".into(), about: About::Nothing };
                ask(station.bench(), Asked::Leave, question, reach.engine);
            }
        }
        "SendTutorialEvent" => {
            const PAGES: [Option<&str>; 4] = [
                None,
                Some("OnEnterWorkbenchMenuSlots"),
                Some("OnEnterWorkbenchMenuMods"),
                Some("OnEnterWorkbenchMenuComponents"),
            ];
            if let [Value::Unsigned(page)] = arguments
                && let Some(Some(event)) = PAGES.get(*page as usize)
            {
                reach.engine.teach(event);
            }
        }
        "ShowItem" => {
            let bench = station.bench();
            if !is_set(bench, "resetItemRotation", reach) && !is_set(bench, "isCookingMenu", reach) {
                reach.engine.keep_place();
            }
            if is_set(station.bench(), "shouldReshow", reach) {
                station.show_subject(reach);
            }
            station.show_card(true, reach);
        }
        "FillModPartArray" => station.show_choices(reach),
        "SwitchMod" => {
            if let [place, list] = arguments {
                if let Value::Object(list) = list {
                    clear(reach.movie, list);
                }
                station.choose(place.integer(), reach);
                show_needs(station, reach);
                station.show_card(true, reach);
            }
        }
        "RevertChanges" => {
            station.revert(reach);
            station.show_subject(reach);
        }
        "CheckRequirements" => {
            if let Some(choice) = station.choice() {
                return choice.can_be_made.into();
            }
        }
        "UpdateRequirements" => show_needs(station, reach),
        "ShouldShowTagForSearchButton" => {
            return station
                .choice()
                .and_then(|choice| choice.needs.as_ref())
                .is_some_and(|needs| reach.engine.can_tag(needs))
                .into();
        }
        "ToggleFavoriteMod" => {
            let needs = station.choice().and_then(|choice| choice.needs.clone()).unwrap_or_default();
            let can_tag = reach.engine.can_tag(&needs);
            if can_tag {
                reach.engine.tag(&needs);
                show_needs(station, reach);
            }
            return can_tag.into();
        }
        "OnBuildFailed" => {
            reach.engine.refuse();
            reach.engine.play("UIMenuCancel");
        }
        "StartRotate3DItem" => reach.engine.hold_model(true),
        "EndRotate3DItem" => reach.engine.hold_model(false),
        "RemoveHighlight" => reach.engine.stop_glow(),
        _ => match station.call_own(function, arguments, reach) {
            Some(answer) => return answer,
            None => {
                let mut bar = std::mem::take(&mut station.bench().look.bar);
                bar.call(function, arguments, reach);
                station.bench().look.bar = bar;
            }
        },
    }
    Value::Undefined
}

/// Asks whether the chosen one should be made, and says whether it can be.
pub(in crate::menus) fn ask_to_build<E: Host>(station: &mut impl Station<E>, reach: &mut Reach<'_, E>) -> bool {
    let choice = station.choice().filter(|choice| choice.can_be_made);
    let question = choice.and_then(|_| station.question(reach.engine));
    match question {
        Some(question) => {
            ask(station.bench(), Asked::Build, question, reach.engine);
            true
        }
        None => {
            if station.choice().is_some() {
                reach.engine.play("UIMenuCancel");
            }
            station.refuse(reach);
            false
        }
    }
}

fn message(menu: GameMenu, kind: MessageKind) -> Message {
    Message { menu: menu.name(), kind, payload: Payload::None }
}

/// Takes a message.
pub(in crate::menus) fn receive<E: Host, S: Station<E>>(
    station: &mut S,
    message: &Message,
    reach: &mut Reach<'_, E>,
) -> Reaction {
    match message.kind {
        MessageKind::Show => open(station, reach),
        MessageKind::Update if station.bench().phase == Phase::Loading => {
            station.bench().phase = Phase::Open;
            reach.engine.open_stage();
            tell(station, "RegisterComponents", &[], reach);
            reach.behavior.is_hidden = false;
        }
        MessageKind::Hide | MessageKind::ForceHide => {
            station.bench().look.bar.close(reach);
            close(station, reach.engine);
        }
        MessageKind::Custom => {
            let is_yes = match message.payload {
                Payload::Bool(is_yes) => is_yes,
                Payload::Unsigned(button) => {
                    Bar::click(button, station, |station| &mut station.bench().look.bar, reach);
                    return Reaction::PassOn;
                }
                _ => return Reaction::PassOn,
            };
            match station.bench().asked.take() {
                Some(Asked::Build) if !is_yes => station.cancel(),
                Some(Asked::Build) => station.build(reach),
                Some(Asked::Scrap) if is_yes => station.scrap(reach),
                Some(Asked::Leave) if is_yes => station.bench().phase = Phase::Leaving,
                Some(Asked::Scrap | Asked::Leave | Asked::Nothing) | None => {}
            }
        }
        MessageKind::Update
        | MessageKind::ShowAgain
        | MessageKind::InventoryUpdate
        | MessageKind::InputDeviceChanged => {}
    }
    Reaction::PassOn
}

fn open<E: Host, S: Station<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    station.bench().root = reach.movie.variable(ROOT).object().cloned();
    reach.engine.renew_stock();
    if let Some(event) = reach.engine.kind().first_lesson() {
        reach.engine.teach(event);
    }
    reach.engine.send(self::message(GameMenu::Vignette, MessageKind::Show));
    reach.engine.set_shown(true);
    let language = reach.engine.texts().language.into();
    set(station.bench(), "language", language, reach);
}

fn close<E: Host, S: Station<E>>(station: &mut S, host: &mut E) {
    // Whoever leaves in the usual way is not told anything, as in the original.
    if station.bench().is_in_use()
        && let Some(event) = host.kind().last_lesson()
    {
        host.teach(event);
    }
    station.end(host);
    Bench::leave(host);
    host.play("UIModsMenuExit");
    host.send(message(GameMenu::Vignette, MessageKind::Hide));
    host.set_shown(false);
}

/// Goes on with what takes time.
pub(in crate::menus) fn update<E: Host, S: Station<E>>(station: &mut S, seconds: f32, reach: &mut Reach<'_, E>) {
    station.bench().look.update(reach);
    station.bench().seconds = seconds;
    if station.bench().phase == Phase::Open {
        station.bench().go_on_with_work(seconds, reach.engine);
    }
    if station.bench().waits_for_model && reach.engine.has_model() {
        station.bench().waits_for_model = false;
        station.show_places(reach);
        tell(station, "ExecuteQueuedActions", &[], reach);
    }
    let bench = station.bench();
    bench.waits_for_model |= std::mem::take(&mut bench.is_new_in_world);
    if station.bench().phase == Phase::Leaving && reach.engine.is_seated() {
        station.bench().phase = Phase::Left;
        Bench::leave(reach.engine);
        reach.engine.send(message(S::MENU, MessageKind::Hide));
    }
}

/// Learns whether the buttons of this menu are shown.
pub(in crate::menus) fn redisplay<E: Host>(bench: &mut Bench, display: Display, reach: &mut Reach<'_, E>) {
    bench.look.redisplay(display, reach);
}

/// Whether the menu wants to hear of this.
pub(in crate::menus) fn wants(bench: &Bench, action: &Action) -> bool {
    bench.is_in_use() && !action.is_forbidden && (action.is_new() || action.is_released())
}

/// What a stick does with the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// It turns it, as [`Showcase::feel`](crate::models::showcase::Showcase::feel) does.
    Turn,
    /// It moves it so far to the right and up, for [`Showcase::pan`](crate::models::showcase::Showcase::pan).
    Pan(Vec2),
}

/// Takes a movement of a stick. The left one moves the model. The right one turns it, or goes through what the chosen one
/// takes while the movie wants that.
pub(in crate::menus) fn push_stick<E: Host>(
    station: &mut impl Station<E>,
    signal: &Signal,
    reach: &mut Reach<'_, E>,
) -> Option<Grip> {
    let Signal::Stick { side, position, before, now } = *signal else { return None };
    if !station.bench().is_in_use() {
        return None;
    }
    let can_turn = tell(station, "AllowRotate", &[], reach).is_true();
    match side {
        // While the player is asked something, the other menu gets the left one.
        Side::Left => {
            let is_asked = station.bench().asked.is_some();
            let by = station.bench().seconds * reach.engine.pace().stick_speed;
            (!is_asked).then(|| Grip::Pan(Vec2::from(position) * by))
        }
        Side::Right if before.is_none() && now.is_some() && !can_turn => {
            let direction = now.map_or(0, number_of);
            tell(station, "onRightThumbstickInput", &[direction.into()], reach);
            None
        }
        Side::Right => can_turn.then_some(Grip::Turn),
    }
}
