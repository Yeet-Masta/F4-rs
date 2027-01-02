//! The menu that changes what somebody looks like: at the beginning of the game, at a barber's and at a surgeon's.
//!
//! [`LooksMenu`] is the game's half of `LooksMenu`. It works on plain data: an [`Editor`] has the looks of a person and what
//! there is to choose from, and whatever changes goes to the game as a [`Change`].

mod axes;
pub mod body;
mod choices;
mod editor;
mod gaze;
mod host;
mod input;
mod lists;
mod regions;
mod repeat;
mod tints;
mod undo;
mod waiting;

use f4_core::name::Name;
use f4_platform::input::{
    controls::Context,
    layers::{Actions, Features as InputFeatures, LayerId, Sender},
};
use f4_world::{Message, MessageKind, Payload};

pub use self::{
    axes::{Axis, Mapping, Shown},
    choices::{Choices, Mode, Named, Region, Source},
    editor::{Editor, Redraw},
    gaze::{Gaze, HeadPlace, Turning},
    host::{Change, Host, Opening, Pick, Pose, Question, Remark, Stick},
    regions::read_regions,
    repeat::Repeating,
    undo::{Before, Work},
};
use self::{
    input::Hands,
    lists::{Feature, NONE, count_of, number_of},
    waiting::{Waiting, is_other},
};
use super::lock::Bar;
use crate::{
    hud::{message::set_mode, modes::Mode as HudMode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Input, Object, Value},
    names::{GameMenu, Named as _},
    objects::{
        self, Clip,
        color::{Colored, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.LooksMenu_mc";

/// What keys mean while the menu is open.
const KEYS: [Context; 4] = [Context::Menu, Context::Sticks, Context::VirtualController, Context::Looks];

/// The functions that the movie calls.
const FUNCTIONS: [&str; 39] = [
    "ConfirmAndCloseMenu",
    "ChangeSex",
    "ChangeCharacterPreset",
    "HighlightBoneRegion",
    "ClearBoneRegionTint",
    "ChangeBoneRegionAxis",
    "ChangeBoneRegionMorphSlider",
    "ChangePreset",
    "ChangePresetIntensity",
    "GetLastCharacterPreset",
    "StartBodyEdit",
    "EndBodyEdit",
    "SetSculptMode",
    "SetFeatureMode",
    "SetBumpersRepeat",
    "ChangeBeard",
    "ChangeHairStyle",
    "ChangeHairColor",
    "ChangeColor",
    "GetStepperMax",
    "GetStepperCurrent",
    "NotifyForWittyBanter",
    "SetHairHighlight",
    "CreateUndoPoint",
    "UndoLastAction",
    "CreateSavePoint",
    "LoadLastSave",
    "GetDetailIntensity",
    "SetDetailIntensity",
    "GetDetailColorCount",
    "GetDetailColor",
    "SetDetailColor",
    "ClearDetails",
    "ClearTemporaryDetail",
    "GetHasDetailsApplied",
    "GetFeatureData",
    "GetExtraGroupName",
    "ClearPickData",
    "WeightPointChange",
];

/// What others tell the menu, as the name in a message of the kind [`MessageKind::Custom`]: the player wants the looks of
/// a finished person, whose number goes with it.
const PRESET_TAKEN: &str = "PresetTaken";

/// Opens the menu. Somebody at a barber's or a surgeon's has to sit there, which is `is_interacting`.
pub fn opening(mode: Mode, is_interacting: bool) -> Option<Message> {
    let can_open = match mode {
        Mode::Beginning | Mode::Everything => true,
        Mode::Hair | Mode::Face => is_interacting,
    };
    can_open.then(|| to_menu(MessageKind::Show, Payload::None))
}

/// What the menu has to be told after a button was pressed below a question. Buttons count from 0.
pub fn answered(question: Question, button: u32) -> Option<Message> {
    match (question, button) {
        (Question::Done, 0) => Some(to_menu(MessageKind::Hide, Payload::None)),
        // As the menu is open, it gets this as `ShowAgain`.
        (Question::Done, _) => Some(to_menu(MessageKind::Show, Payload::None)),
        (Question::Preset(preset), 0) => {
            let preset = Payload::Unsigned(preset);
            Some(to_menu(MessageKind::Custom, Payload::Named(Name::new(PRESET_TAKEN), Box::new(preset))))
        }
        (Question::Preset(_), _) => None,
    }
}

fn to_menu(kind: MessageKind, payload: Payload) -> Message {
    Message { menu: GameMenu::Looks.name(), kind, payload }
}

/// Somebody whom the player can become.
#[derive(Debug)]
struct Someone {
    editor: Editor,
    /// Whether the player has changed something, by what the movie says. It is asked when the player becomes the other
    /// one.
    is_changed: bool,
    /// How they were before the last thing that the player did.
    undo: Before,
    /// How they were when the player began with something that can be cancelled.
    save: Before,
}

/// What the cursor is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    #[default]
    Nothing,
    Hair,
    Face,
}

/// The values of `menuMode` in the movie that matter here.
mod movie_mode {
    /// The player points at the face.
    pub const FACE: u32 = 1;
    /// The player changes how the body is built.
    pub const BODY: u32 = 2;
    /// The player changes a region.
    pub const SCULPTING: u32 = 3;
    /// The player points at the hair.
    pub const HAIR: u32 = 4;
}

/// The game's half of `LooksMenu`.
#[derive(Debug, Default)]
pub struct LooksMenu {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
    /// What has the color of the HUD.
    colored: Vec<Colored>,
    /// Keeps the player from what does not go with the menu.
    layer: Option<LayerId>,
    mode: Mode,
    people: [Option<Someone>; 2],
    /// Which of them the player is at the moment.
    person: usize,
    waiting: Waiting,
    /// Whether one can see the menu, which needs the picture with the regions.
    is_seen: bool,
    target: Target,
    shown_target: Target,
    /// The region of the face that the cursor is on.
    region: Option<u32>,
    shown_region: Option<u32>,
    is_hair_lit: bool,
    /// Whether the head has to follow the point again.
    has_to_follow: bool,
    gaze: Gaze,
    hands: Hands,
    /// How many seconds the menu is open.
    time: f32,
    /// When the person was last made anew.
    last_redraw: Option<f32>,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::CURSOR_WITHOUT_GAMEPAD
        | Features::DRAWS_CURSOR
        | Features::WALKING_IS_DIRECTION
        | Features::HAS_BUTTONS;
    let open = |_: &mut E| Box::new(LooksMenu::default()) as Box<dyn Menu<E>>;
    MenuKind::new(GameMenu::Looks.text(), ROOT, Depth::Standard, features, FUNCTIONS, open)
}

fn hud_mode(is_on: bool) -> Message {
    let payload = Payload::Hud(set_mode(HudMode::Looks, is_on));
    Message { menu: GameMenu::Hud.name(), kind: MessageKind::Update, payload }
}

/// Opening and closing.
impl LooksMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        for context in KEYS {
            reach.engine.add_keys(context);
        }
        reach.engine.messages().push(hud_mode(true));
        let Opening { mode, people, is_female } = reach.engine.opening();
        self.mode = mode;
        self.people = people.map(|editor| {
            editor.map(|editor| Someone { editor, is_changed: false, undo: Before::Nothing, save: Before::Nothing })
        });
        self.root = reach.movie.variable(ROOT).object().cloned();
        self.set(reach, "visible", false.into());
        self.show_regions(reach);
        self.show_preset_count(reach);
        self.tell(reach, "InitList", &[]);
        if let Some(root) = self.root.clone() {
            let colors = reach.engine.colors();
            let menu = Clip::new(reach.movie, root.clone());
            let mut menu = Colored::new(reach.movie, menu, &colors);
            menu.paint(reach.movie, Tint::Hud, 1.0, &colors);
            self.colored.push(menu);
            self.bar = Bar::open(GameMenu::Looks.text(), &root, self, reach);
        }
        let layers = reach.engine.layers();
        self.layer = layers.allocate("Looks Menu Input Layer");
        if let Some(layer) = self.layer {
            layers.set_features(layer, InputFeatures::FAVORITES, false, Sender::Menu);
            layers.set_actions(layer, Actions::POINT_OF_VIEW, false, Sender::Menu);
        }
        self.hands.radius = self.read(reach, "cursorRadius").number();
        self.show_cursor(reach);
        reach.engine.change(Change::Follow { person: self.person, is_on: true });
        self.look(reach);
        self.set(reach, "isFemale", u32::from(is_female).into());
        self.set(reach, "editMode", (mode as u32).into());
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.light_region(None, reach);
        reach.engine.change(Change::MeetCamera(false));
        let looks =
            self.people.each_ref().map(|someone| someone.as_ref().map(|one| Box::new(one.editor.looks.clone())));
        reach.engine.change(Change::Finish { person: self.person, looks });
        reach.engine.messages().push(hud_mode(false));
        if let Some(layer) = self.layer.take() {
            reach.engine.layers().release(layer);
        }
        for context in KEYS.into_iter().rev() {
            reach.engine.remove_keys(context);
        }
        self.bar.close(reach);
    }
}

/// What the movie shows.
impl LooksMenu {
    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) -> Value {
        let root = self.root.clone();
        root.map_or(Value::Undefined, |root| reach.invoke(self, &root, function, arguments))
    }

    /// A value of the menu in the movie.
    fn read<E>(&self, reach: &mut Reach<'_, E>, name: &str) -> Value {
        self.root.as_ref().map_or(Value::Undefined, |root| reach.movie.member(root, name))
    }

    fn set<E>(&self, reach: &mut Reach<'_, E>, name: &str, value: Value) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value);
        }
    }

    fn someone(&self) -> Option<&Someone> {
        self.people[self.person].as_ref()
    }

    fn editor(&self) -> Option<&Editor> {
        self.someone().map(|someone| &someone.editor)
    }

    fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.people[self.person].as_mut().map(|someone| &mut someone.editor)
    }

    /// Tells the movie what can be changed in the faces of everybody.
    fn show_regions<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let Value::Object(list) = self.read(reach, "FacialBoneRegions") else { return };
        objects::clear(reach.movie, &list);
        for someone in self.people.iter().flatten() {
            let regions = someone.editor.regions(reach.movie);
            objects::push(reach.movie, &list, regions);
        }
    }

    fn show_preset_count<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let count = self.editor().map(|editor| editor.choices.presets.len());
        self.set(reach, "characterPresetCount", count_of(count.unwrap_or(0)).into());
    }

    fn show_build<E: Host>(&mut self, weight: [f32; 3], reach: &mut Reach<'_, E>) {
        self.tell(reach, "SetWeightPoint", &body::point_of(weight).to_array().map(Value::from));
    }

    /// Changes how the person is built, by a point in the triangle.
    fn build<E: Host>(&mut self, point: [f32; 2], reach: &mut Reach<'_, E>) {
        let weight = body::chosen_weights(point.into());
        self.show_build(weight, reach);
        if let Some(editor) = self.editor_mut() {
            editor.set_weight(weight);
        }
    }

    fn light_region<E: Host>(&self, region: Option<u32>, reach: &mut Reach<'_, E>) {
        reach.engine.change(Change::LightRegion { person: self.person, region });
    }

    fn light_hair<E: Host>(&mut self, is_on: bool, reach: &mut Reach<'_, E>) {
        if std::mem::replace(&mut self.is_hair_lit, is_on) != is_on {
            reach.engine.change(Change::LightHair { person: self.person, is_on });
        }
    }

    /// Says where the person looks now.
    fn look<E: Host>(&self, reach: &mut Reach<'_, E>) {
        if let Some(head) = reach.engine.head(self.person) {
            reach.engine.change(Change::LookAt(self.gaze.target(head)));
        }
    }
}

/// What the player wants.
impl LooksMenu {
    /// Whether nothing can be done about the person now.
    fn is_busy<E: Host>(&self, reach: &Reach<'_, E>) -> bool {
        reach.engine.is_loading(self.person) || reach.engine.is_moving()
    }

    /// The player becomes the other one.
    fn choose_other<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.people.iter().any(Option::is_none) {
            return;
        }
        self.gaze = Gaze::default();
        self.look(reach);
        if self.is_busy(reach) {
            return;
        }
        let (before, is_hair_lit) = (self.person, self.is_hair_lit);
        self.light_hair(false, reach);
        self.person = 1 - before;
        reach.engine.change(Change::Choose { person: self.person });
        self.light_hair(is_hair_lit, reach);
        self.set(reach, "currentActor", number_of(Some(self.person)).into());
        self.set(reach, "isFemale", (self.person == 1).into());
        self.show_preset_count(reach);
        let is_changed = self.read(reach, "dirty").is_true();
        if let Some(someone) = &mut self.people[before] {
            someone.is_changed = is_changed;
        }
        self.set(reach, "dirty", self.someone().is_some_and(|someone| someone.is_changed).into());
        if let (1, Some(first)) = (self.person, &self.people[0]) {
            reach.engine.change(Change::Marry(Box::new(first.editor.looks.clone())));
        }
    }

    /// Goes to the finished person before or after the last one.
    fn choose_preset<E: Host>(&mut self, is_back: bool, reach: &mut Reach<'_, E>) {
        let Some(editor) = self.editor().filter(|_| !reach.engine.is_loading(self.person)) else { return };
        // Without finished people, the numbers go on, and only the movie is told anew what there is.
        let last = count_of(editor.choices.presets.len()).wrapping_sub(1);
        let old = editor.preset;
        let new = match is_back {
            true => old.checked_sub(1).unwrap_or(last),
            false if old < last => old + 1,
            false => 0,
        };
        if old == new {
            return;
        }
        if self.read(reach, "dirty").is_true() {
            reach.engine.ask(Question::Preset(new));
        } else {
            self.take_preset(new, reach);
        }
    }

    /// The person looks like a finished one from now on.
    fn take_preset<E: Host>(&mut self, preset: u32, reach: &mut Reach<'_, E>) {
        let Some(editor) = self.editor_mut() else { return };
        let person = editor.choices.presets.get(preset as usize).copied();
        if let Some(looks) = person.and_then(|person| reach.engine.looks_of(person)) {
            editor.copy(&looks);
        }
        editor.preset = preset;
        self.show_regions(reach);
        self.tell(reach, "onCommitCharacterPresetChange", &[preset.into()]);
    }

    /// Begins or ends changing the body. Says whether that is possible now.
    fn show_body<E: Host>(&mut self, is_on: bool, reach: &mut Reach<'_, E>) -> bool {
        reach.engine.change(Change::Remark(if is_on { Remark::BODY } else { Remark::BODY_DONE }));
        if is_on {
            if self.mode == Mode::Beginning {
                reach.engine.change(Change::Follow { person: self.person, is_on: false });
            }
            reach.engine.change(Change::MeetCamera(false));
            self.gaze = Gaze::default();
            self.look(reach);
            reach.engine.change(Change::TurnCamera(0.5));
        } else if self.mode == Mode::Beginning {
            self.has_to_follow = true;
        }
        let can_change = self.mode != Mode::Hair && !reach.engine.is_moving();
        if can_change {
            reach.engine.change(Change::Pose(if is_on { Pose::Body } else { Pose::Face }));
            if let Some(weight) = self.editor().map(|editor| editor.looks.weight).filter(|_| is_on) {
                self.show_build(weight, reach);
            }
        }
        can_change
    }

    /// Whether the color that the player can change is that of the eyes, and not that of the skin.
    fn is_at_eyes(&self) -> bool {
        // The region can still be one of the other person.
        let region = self.editor().zip(self.region).and_then(|(editor, region)| editor.choices.region(region));
        region.is_some_and(|region| region.part == Some(Choices::EYES))
    }

    /// The feature that the movie asks for numbers of.
    fn stepper(&self, number: &Value) -> Option<Feature> {
        match Feature::from_number(number.integer())? {
            Feature::Skin if self.is_at_eyes() => Some(Feature::Eyes),
            feature => Some(feature),
        }
    }

    /// Chooses one of the changes of a region.
    fn choose_shape(&mut self, region: u32, place: usize) {
        let current = self.region;
        let Some(editor) = self.editor_mut() else { return };
        if let Some(part) = current.and_then(|region| editor.choices.face_part_of(region)) {
            for other in 0..editor.choices.face_parts[part].choices.len() {
                editor.set_face_part(part, other, if other == place { 1.0 } else { 0.0 });
            }
        }
        editor.choose_shape(region, place, 1.0);
    }

    /// Remembers how the person is before the player does something.
    fn remember<E: Host>(&mut self, function: &str, arguments: &[Value], reach: &Reach<'_, E>) {
        let is_loading = reach.engine.is_loading(self.person);
        let current = self.region;
        let Self { people, person, waiting, .. } = self;
        let Some(Someone { editor, undo, save, .. }) = &mut people[*person] else { return };
        let mut work = arguments.first().and_then(|number| Work::from_number(number.integer()));
        let region = arguments.get(1).map_or(NONE, Value::unsigned);
        let is_for_undo = function == "CreateUndoPoint";
        if is_for_undo && work == Some(Work::Shape) {
            // What is chosen for brows is a tint.
            let has_tints = current.is_some_and(|region| editor.choices.face_part_of(region).is_some());
            work = Some(if has_tints { Work::Details } else { Work::Shape });
        }
        let now = |work: Option<Work>| work.map_or(Before::Nothing, |work| editor.remember(work, region));
        if is_for_undo {
            *undo = now(work);
            *save = now(work);
        } else if is_loading {
            waiting.remember(work, region);
        } else {
            *save = now(work);
        }
    }

    /// Goes back to what was remembered.
    fn go_back(&mut self, is_undo: bool) {
        // What was to be remembered later is what the person still looks like.
        if !is_undo && self.waiting.forget() {
            return;
        }
        if let Some(Someone { editor, undo, save, .. }) = &mut self.people[self.person] {
            editor.go_back(if is_undo { undo } else { save });
        }
    }

    /// Answers the movie's questions about the person.
    fn answer(&self, function: &str, arguments: &[Value], movie: &mut dyn crate::Movie) -> Option<Value> {
        let editor = self.editor()?;
        let number = |place: usize| arguments.get(place).map_or(0, Value::unsigned);
        let [group, detail] = [0, 1].map(|place| number(place) as usize);
        Some(match function {
            "GetLastCharacterPreset" => editor.preset.into(),
            "GetStepperMax" => editor.count(self.stepper(arguments.first()?)?, number(1))?.into(),
            "GetStepperCurrent" => editor.chosen(self.stepper(arguments.first()?)?)?.into(),
            "GetDetailIntensity" => {
                let with_tried = arguments.get(2).is_some_and(Value::is_true);
                editor.detail_strength(group, detail, with_tried).into()
            }
            "GetDetailColorCount" => f64::from(count_of(editor.detail_colors(group, detail))).into(),
            "GetDetailColor" => number_of(editor.detail_color(group, detail)).into(),
            "GetHasDetailsApplied" => editor.has_details().into(),
            "GetExtraGroupName" => editor.group_name(number(0)).unwrap_or_default().into(),
            "GetFeatureData" => {
                let list = arguments.first()?.object()?;
                let feature = Feature::from_number(number(1).cast_signed())?;
                let within = arguments.get(2).map_or(NONE, Value::unsigned);
                editor.fill_list(list, feature, within, movie).into()
            }
            _ => return None,
        })
    }

    /// Changes the person at once.
    fn edit(&mut self, function: &str, arguments: &[Value]) {
        let number = |place: usize| arguments.get(place).map_or(0, Value::unsigned);
        let amount = |place: usize| arguments.get(place).map_or(0.0, Value::number);
        let [first, second] = [0, 1].map(|place| number(place) as usize);
        if function == "ChangePreset" {
            self.choose_shape(number(0), second);
            return;
        }
        let Some(editor) = self.editor_mut() else { return };
        match function {
            "ChangeBoneRegionAxis" => {
                if let Some(axis) = Axis::from_number(number(1)) {
                    editor.set_region(number(0), axis, amount(2));
                }
            }
            "ChangeBoneRegionMorphSlider" => {
                if let Some(axis) = Axis::from_number(number(1)) {
                    editor.set_slider(number(0), axis, amount(2));
                }
            }
            "SetDetailIntensity" => {
                let is_tried = arguments.get(3).is_some_and(Value::is_true);
                editor.set_detail(first, second, amount(2), is_tried);
            }
            "SetDetailColor" => editor.set_detail_color(first, second, number(2) as usize),
            "ClearDetails" => editor.clear_details(),
            "ClearTemporaryDetail" => editor.end_trial(first),
            _ => {}
        }
    }

    /// Changes something that has to wait while the head is made. Says whether it is another one, if that is known.
    fn change_later<E: Host>(&mut self, function: &str, value: &Value, reach: &Reach<'_, E>) -> Option<bool> {
        let is_loading = reach.engine.is_loading(self.person);
        let (is_at_eyes, region) = (self.is_at_eyes(), self.region);
        let Self { people, person, waiting, .. } = self;
        let editor = &mut people[*person].as_mut()?.editor;
        let place = value.unsigned() as usize;
        match function {
            "ChangePresetIntensity" => {
                waiting.set_amount(region?, value.number(), editor, is_loading);
                None
            }
            "ChangeBeard" => Some(waiting.set_part(Choices::BEARD, place, editor, is_loading)),
            "ChangeHairStyle" => Some(waiting.set_part(Choices::HAIR, place, editor, is_loading)),
            "ChangeHairColor" => {
                let is_new = editor.hair_color()? != place;
                if is_new {
                    waiting.set_hair_color(place, editor, is_loading);
                }
                Some(is_new)
            }
            _ if is_at_eyes => waiting.set_eyes(place, editor, is_loading),
            _ => {
                let is_new = is_other(editor.skin(), place);
                if is_new {
                    waiting.set_skin(place, editor, is_loading);
                }
                Some(is_new)
            }
        }
    }
}

/// What happens each frame.
impl LooksMenu {
    /// Takes what the cursor is on, and lets it shine.
    fn aim<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(pick) = reach.engine.take_pick() {
            self.target = match pick {
                Pick::Hair if self.mode != Mode::Face => Target::Hair,
                Pick::Nothing | Pick::Hair => Target::Nothing,
                Pick::Face(_) | Pick::Eyes => Target::Face,
            };
            let choices = self.editor().map(|editor| &editor.choices);
            self.region = match pick {
                Pick::Face(shade) => choices.and_then(|choices| choices.mapping.region_of_shade(shade)),
                Pick::Eyes => choices.and_then(|choices| choices.region_of_part(Choices::EYES)),
                Pick::Nothing | Pick::Hair => self.region,
            };
        }
        if self.target == Target::Nothing {
            self.region = None;
        }
        if self.region != self.shown_region {
            self.shown_region = self.region;
            self.set(reach, "currentBoneRegionID", self.region.unwrap_or(NONE).into());
            self.light_region(self.region, reach);
            if self.target != Target::Hair {
                self.light_hair(false, reach);
            }
        }
        if self.target != self.shown_target {
            self.shown_target = self.target;
            let (region, has_hair) = match self.target {
                Target::Hair => (None, self.mode != Mode::Face),
                Target::Nothing | Target::Face => (self.region, self.mode == Mode::Hair),
            };
            self.light_region(region, reach);
            let mode = if has_hair { movie_mode::HAIR } else { movie_mode::FACE };
            self.set(reach, "menuMode", mode.into());
        }
    }

    /// Does what had to wait until the head is ready.
    fn catch_up<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Self { people, person, waiting, .. } = self;
        if let Some(Someone { editor, save, .. }) = &mut people[*person]
            && let Some(before) = waiting.carry_out(editor)
        {
            *save = before;
        }
        if self.has_to_follow {
            reach.engine.change(Change::Remark(Remark::LOOKS_BACK));
            if !reach.engine.is_moving() {
                reach.engine.change(Change::Follow { person: self.person, is_on: true });
                reach.engine.change(Change::MeetCamera(true));
                self.has_to_follow = false;
            }
        }
    }

    /// Shows the person as they are now, if the last time is long enough ago.
    fn redraw<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let pause = reach.engine.turning().pause as f32 / 1000.0;
        let is_time = self.hands.repeats.is_sculpting() || self.last_redraw.is_none_or(|last| self.time - last > pause);
        let (person, time) = (self.person, self.time);
        let Some(editor) = self.editor_mut().filter(|_| is_time) else { return };
        let (can_move_bones, is_loading) = (reach.engine.can_move_bones(person), reach.engine.is_loading(person));
        let redraws = editor.take_redraws(can_move_bones, is_loading);
        if !redraws.is_empty() {
            let looks = Box::new(editor.looks.clone());
            reach.engine.change(Change::Show { person, looks, redraws });
        }
        self.last_redraw = Some(time);
    }
}

impl<E: Host> Menu<E> for LooksMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let first = arguments.first().cloned().unwrap_or(Value::Undefined);
        match function {
            "ConfirmAndCloseMenu" => {
                let can_close = !self.is_busy(reach);
                if can_close {
                    reach.engine.ask(Question::Done);
                }
                return can_close.into();
            }
            "ChangeSex" => self.choose_other(reach),
            "ChangeCharacterPreset" => self.choose_preset(first.is_true(), reach),
            "HighlightBoneRegion" => {
                let region = first.integer().cast_unsigned();
                self.light_region((region != NONE).then_some(region), reach);
            }
            "ClearBoneRegionTint" => self.light_region(None, reach),
            "ChangePresetIntensity" | "ChangeBeard" | "ChangeHairStyle" | "ChangeHairColor" | "ChangeColor" => {
                return self.change_later(function, &first, reach).map_or(Value::Undefined, Value::from);
            }
            "ChangeBoneRegionAxis"
            | "ChangeBoneRegionMorphSlider"
            | "ChangePreset"
            | "SetDetailIntensity"
            | "SetDetailColor"
            | "ClearDetails"
            | "ClearTemporaryDetail" => self.edit(function, arguments),
            "StartBodyEdit" | "EndBodyEdit" => return self.show_body(function == "StartBodyEdit", reach).into(),
            "SetSculptMode" => self.hands.repeats.set_sculpting(first.is_true()),
            "SetFeatureMode" => self.hands.repeats.set_choosing(first.is_true()),
            "SetBumpersRepeat" => self.hands.repeats.set_bumpers(first.is_true()),
            "NotifyForWittyBanter" => reach.engine.change(Change::Remark(Remark(first.integer()))),
            "SetHairHighlight" if self.mode != Mode::Face => {
                if first.is_true() {
                    self.light_region(None, reach);
                }
                self.light_hair(first.is_true(), reach);
            }
            "CreateUndoPoint" | "CreateSavePoint" => self.remember(function, arguments, reach),
            "UndoLastAction" => self.go_back(true),
            "LoadLastSave" => self.go_back(false),
            "ClearPickData" => {
                self.light_region(None, reach);
                self.shown_target = Target::Nothing;
                self.shown_region = None;
                self.pick(reach);
                reach.engine.change(Change::Teach("LooksMenuFaceModeEntered"));
            }
            "WeightPointChange" => {
                self.build([0, 1].map(|place| arguments.get(place).map_or(0.0, Value::number)), reach);
            }
            _ => {
                if let Some(answer) = self.answer(function, arguments, reach.movie) {
                    return answer;
                }
                self.bar.call(function, arguments, reach);
            }
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::ShowAgain, _) => self.set(reach, "confirmClose", false.into()),
            (MessageKind::Hide | MessageKind::ForceHide, _) => self.close(reach),
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
            }
            (MessageKind::Custom, Payload::Named(what, preset)) if **what == *PRESET_TAKEN => {
                if let Payload::Unsigned(preset) = **preset {
                    self.take_preset(preset, reach);
                }
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        self.take_mouse(input, reach);
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        self.take_key(action, reach)
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.time += seconds;
        self.take_controls(seconds, reach);
        if !self.is_seen && reach.engine.is_ready() {
            self.is_seen = true;
            self.set(reach, "visible", true.into());
        }
        self.aim(reach);
        let is_loading = reach.engine.is_loading(self.person);
        if !is_loading {
            self.catch_up(reach);
        }
        self.set(reach, "loading", is_loading.into());
        self.set(reach, "enableControls", (!reach.engine.is_moving()).into());
        self.redraw(reach);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}

#[cfg(test)]
mod tests;
