//! The HUD in its movie: two movies of the same file run side by side in the game's player. The game's own `HUDMenu`
//! works on one, with its parts, and ours on the other.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{Arc, LazyLock, atomic::Ordering},
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_platform::input::controls::Context;
use f4_ui::{
    Calls, Menu, Movie, Object, Reaction, Value,
    buttons::{self, Icons, Request, SaveMessage},
    cursor::Cursor,
    hud::{
        self, Hud, Make, Place, Player, Scene, Widget,
        colors::Palette,
        compass::{self, Compass},
        crosshair::{self, Aim, IsCrime, Lens, Spread},
        facts::{Facts, Host},
        markers::Area,
        message::{MeterKind, Order, set_mode},
        meter::{Bar, FlashSounds, Meter, Staying, ValueMeter, percent_left},
        modes::{Mode, Part},
        notifications::{self, Progress, Told},
        panel::{Fading, Panel},
        power_armor::{self, Change, Dial},
        rollover::Remapped,
        subtitles::{self, Dialogue, Importance, Line, LongSubtitle, People, Presence, WideSubtitle},
        widgets::{
            self, Condition, Explosive, ExplosiveKind, Explosives, Face, Hit, Hits, LightIsOn, Limbs, LowBattery,
            Stealth,
        },
    },
    menu::{Reach, Surface},
    movie::{
        Input, Nobody,
        screen::{Rect, Stage},
    },
    names::{GameMenu, Named},
    objects::{self, Clip, color::GameColors},
    stack::{Change as Toggled, Surroundings},
};
use f4_world::{Message, MessageKind, Payload, Reference, ReferenceKey, References};
use proptest::{
    prelude::*,
    strategy::ValueTree,
    test_runner::{TestCaseError, TestRunner},
};

use super::{
    cases, marks, meters,
    models::{self, Event, Models, any_event},
    orders,
    player::{Raw, Replaced, Running, original},
    told::{KEYS, button_names, contents_event, find_buttons, prompt_event, some_contents, some_prompt},
    world::{self, Address, Given, World, call, get, memory, name, set, stand_ins, take_sounds},
};

const HUD: &str = r"Interface\HUDMenu.swf";
/// The value whose meter blinks here.
const LIFE: FormId = FormId(0x2d4);
/// What one hears while it does, in the order of the game's fields.
const SOUNDS: [&str; 3] = ["Begin", "Bright", "Dark"];

/// A movie that has nothing.
pub struct Empty;

impl Movie for Empty {
    fn variable(&mut self, _: &str) -> Value {
        Value::Undefined
    }

    fn member(&mut self, _: &Object, _: &str) -> Value {
        Value::Undefined
    }

    fn set_member(&mut self, _: &Object, _: &str, _: Value) {}

    fn create_object(&mut self, _: Option<&str>) -> Value {
        Value::Undefined
    }

    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Undefined
    }

    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }

    fn elements(&mut self, _: &Object) -> Vec<Value> {
        Vec::new()
    }

    fn invoke(&mut self, _: &Object, _: &str, _: &[Value], _: &mut dyn Calls) -> Value {
        Value::Undefined
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}

    fn resize(&mut self, _: [u32; 2]) {}
}

/// Our game, as far as the HUD asks it.
pub struct Engine {
    pub messages: Vec<Message>,
    pub facts: Facts,
    is_loading: bool,
    sounds: Vec<String>,
    /// How often the HUD told its modes.
    times_told: u64,
    watch: hud::values::Watch<Vec<Mode>>,
    /// What [`Life`] shows.
    life: (f32, f32),
    /// What is new beside that meter. The length of the text says the rest.
    label: Option<&'static str>,
    sights: marks::Sights,
    /// How many new levels were shown.
    levels: u32,
    /// How the player has changed the buttons.
    keys: u32,
}

impl Default for Engine {
    fn default() -> Self {
        let mut facts = Facts::default();
        let settings = &mut facts.settings;
        settings.hud.no_power = "No Power. Hold [Activate] to Exit.".into();
        settings.meters.too_tired = "+FATIGUE".into();
        settings.meters.experience = "XP".into();
        settings.meters.level_up = "LEVEL UP!".into();
        facts.present.player.can_move = true;
        let sights = marks::Sights::default();
        sights.give(&mut facts);
        Self {
            messages: Vec::new(),
            facts,
            is_loading: false,
            sounds: Vec::new(),
            times_told: 0,
            watch: hud::values::Watch::default(),
            life: (0.0, 0.0),
            label: None,
            sights,
            levels: 0,
            keys: 0,
        }
    }
}

impl Engine {
    pub fn modes(&self) -> &[Mode] {
        self.facts.modes.get().map_or(&[], Vec::as_slice)
    }

    /// Takes the sounds that were played since this was last asked.
    pub fn take_sounds(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sounds)
    }

    /// How many times modes were told until now, if this is asked after each change.
    pub fn modes_told(&mut self) -> u64 {
        self.times_told += u64::from(self.watch.news(&self.facts.modes).is_some());
        self.times_told
    }
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, _: Context) {}

    fn remove_keys(&mut self, _: Context) -> bool {
        true
    }

    fn has_button_for(&self, _: Name) -> bool {
        false
    }

    fn uses_gamepad(&self) -> bool {
        false
    }

    fn tell(&mut self, _: Toggled) {}
}

impl buttons::Host for Engine {
    fn take_requests(&mut self) -> Vec<Request> {
        Vec::new()
    }

    fn click(&mut self, _: Name, _: usize) {}

    fn take_save_message(&mut self) -> Option<Option<SaveMessage>> {
        None
    }

    fn is_workshop_open(&self) -> bool {
        false
    }

    fn play_sound(&mut self, sound: Name) {
        self.sounds.push(sound.to_string());
    }

    fn colors(&self) -> &GameColors {
        &self.facts.colors
    }
}

impl Host for Engine {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn facts_mut(&mut self) -> &mut Facts {
        &mut self.facts
    }

    fn button_text(&self, action: Name) -> String {
        format!("[{action}]")
    }

    fn icons(&self, action: Name) -> Icons {
        let [key, gamepad] = button_names(&action, self.keys).map(Arc::<str>::from);
        Icons { key, play_station: gamepad.clone(), xbox: gamepad }
    }

    fn stop_commanding(&mut self) {}

    fn hud_opened(&mut self) {}

    fn play_form(&mut self, sound: FormId) {
        self.sounds.push(format!("the sound {}", sound.0));
    }

    fn new_level_shown(&mut self) {
        self.levels += 1;
    }

    fn load_cockpit(&mut self) -> bool {
        false
    }

    fn turn(&mut self, _: &[(Dial, f32)]) {}

    fn change_cockpit(&mut self, _: Change) {}
}

/// Somebody who says something, right beside the player.
struct Near(&'static str);

impl People for Near {
    fn presence(&self, _: ReferenceKey) -> Presence {
        Presence::At(0.0)
    }

    fn name_of_record(&self, _: FormId) -> Option<Arc<str>> {
        None
    }

    fn short_name(&self, _: ReferenceKey) -> Option<Arc<str>> {
        None
    }

    fn shown_name(&self, _: ReferenceKey) -> Arc<str> {
        self.0.into()
    }
}

/// Our HUD with its game.
pub struct Ours {
    hud: Hud<Engine>,
    pub engine: Engine,
}

impl Ours {
    pub fn new(parts: Vec<(Place, Make<Engine>)>, engine: Engine) -> Self {
        Self { hud: Hud::new(parts), engine }
    }

    fn with_reach<R>(
        &mut self,
        movie: &mut dyn Movie,
        work: impl FnOnce(&mut Hud<Engine>, &mut Reach<'_, Engine>) -> R,
    ) -> R {
        let Self { hud, engine } = self;
        let mut behavior = hud::kind::<Engine>([]).behavior;
        assert!(matches!(behavior.surface, Surface::Model(_)));
        let open = [(engine.is_loading, GameMenu::Loading), (engine.facts.present.is_console_open, GameMenu::Console)];
        let open: Vec<_> = open.into_iter().filter(|(is_open, _)| *is_open).map(|(_, menu)| menu.name()).collect();
        let cursor = &mut Cursor::default();
        let reach =
            &mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &open, functions: &[], added: &[] };
        work(hud, reach)
    }

    pub fn receive(&mut self, movie: &mut dyn Movie, kind: MessageKind) -> Reaction {
        self.take(movie, &Message { menu: GameMenu::Hud.name(), kind, payload: Payload::None })
    }

    pub fn take(&mut self, movie: &mut dyn Movie, message: &Message) -> Reaction {
        self.with_reach(movie, |hud, reach| hud.receive(message, reach))
    }
}

impl Calls for Ours {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with_reach(movie, |hud, reach| hud.call(function, arguments, reach))
    }
}

/// A meter with all that one can have, also what none of the game has: sounds while it blinks, and other texts. It is where
/// that of the player's health would be.
struct Life(ValueMeter);

impl Life {
    fn new(scene: &mut Scene<'_, '_, Engine>, clip: Clip) -> Self {
        let panel = scene.panel(clip, Part::HealthMeter);
        let (colors, staying) = (scene.colors, scene.reach.engine.facts.settings.meters.staying);
        let bar = Bar::new(scene.reach.movie, panel, &colors);
        let meter = Meter::new(bar, MeterKind::Health, &staying);
        let mut meter =
            ValueMeter::new(scene.reach.movie, meter, LIFE, |function| Place::HealthMeter.function(function));
        let [start, bright, dark] = SOUNDS.map(|sound| Some(Name::new(sound)));
        meter.sounds = FlashSounds { start, bright, dark };
        Self(meter)
    }

    fn percent(scene: &Scene<'_, '_, Engine>) -> f32 {
        let (value, damage) = scene.reach.engine.life;
        percent_left(value, damage)
    }
}

impl Widget<Engine> for Life {
    fn panel(&mut self) -> &mut Panel {
        &mut self.0.meter.bar.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, Engine>) {
        if let Some(label) = scene.reach.engine.label.take() {
            let bar = &mut self.0.meter.bar;
            scene.with_movie(|movie, game| {
                bar.set_label(movie, label, label.len() > 3, game);
                bar.fill_second(movie, label.len() as f32);
                bar.set_flashing(movie, label.len() > 3, game);
            });
        }
        let percent = Self::percent(scene);
        self.0.meter.update(scene.reach.movie, percent, &scene.now);
    }

    fn take(&mut self, order: &Order, scene: &mut Scene<'_, '_, Engine>) -> bool {
        let (percent, now) = (Self::percent(scene), scene.now);
        let taken = scene.with_movie(|movie, game| self.0.take(movie, order, percent, &now, game));
        scene.play(taken.sound);
        taken.is_taken
    }

    fn call(&mut self, function: &str, _: &[Value], scene: &mut Scene<'_, '_, Engine>) {
        let sound = self.0.call(function, &scene.now);
        scene.play(sound);
    }
}

/// Which parts are in the HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cast {
    /// All of them.
    Whole,
    /// Only [`Life`].
    Life,
}

impl Cast {
    /// Our parts.
    fn parts(self) -> Vec<(Place, Make<Engine>)> {
        match self {
            Self::Whole => hud::parts(),
            Self::Life => vec![(Place::HealthMeter, |scene, clip| Box::new(Life::new(scene, clip)))],
        }
    }

    /// `HUDMenu::AddHUDObject` for the same parts. [`Theirs::add_life`] adds that meter.
    fn theirs(self) -> Vec<(usize, Place)> {
        match self {
            Self::Whole => {
                [&Theirs::SMALL[..], &Theirs::SIGHTS, &Theirs::NEWS, &Theirs::TARGET, &meters::PARTS].concat()
            }
            Self::Life => Vec::new(),
        }
    }
}

/// The game's `HUDMenu` with the same parts.
struct Theirs {
    menu: Address,
    /// The `ActorValueInfo` of the meter of [`Life`].
    value: Address,
    meter: Address,
    /// Its parts, in their order.
    places: Vec<Place>,
    movie: Running,
}

impl Theirs {
    /// `HUDMenu::AddHUDObject` for the small parts.
    const SMALL: [(usize, Place); 8] = [
        (0x1_4128_06d0, Place::StealthMeter),
        (0x1_4127_e580, Place::VaultBoyCondition),
        (0x1_4127_e2a0, Place::Explosives),
        (0x1_4127_e120, Place::DirectionalHits),
        (0x1_4127_e420, Place::HitIndicator),
        (0x1_4127_f780, Place::LocationText),
        (0x1_4127_f4a0, Place::Flashlight),
        (0x1_4127_fe90, Place::BatteryWarning),
    ];
    /// The same for compass, crosshair and what floats.
    const SIGHTS: [(usize, Place); 3] = [
        (0x1_4127_edc0, Place::Crosshair),
        (0x1_4127_eb00, Place::Compass),
        (0x1_4127_f620, Place::FloatingQuestMarkers),
    ];
    /// The same for what one looks at.
    const TARGET: [(usize, Place); 2] = [(0x1_4128_0570, Place::Rollover), (0x1_4128_02b0, Place::QuickContainer)];
    /// The same for news and subtitles.
    const NEWS: [(usize, Place); 7] = [
        (0x1_4128_0150, Place::QuestVaultBoy),
        (0x1_4127_fa70, Place::ObjectiveUpdates),
        (0x1_4127_fff0, Place::QuestUpdates),
        (0x1_4128_09b0, Place::TutorialText),
        (0x1_4127_f910, Place::Messages),
        (0x1_4128_0850, Place::Subtitles),
        (0x1_4127_fbd0, Place::PerkVaultBoy),
    ];

    fn new(mut movie: Running, world: &mut World, cast: Cast) -> Self {
        /// Where the `PowerArmorGeometry` is, of which the HUD changes the modes.
        const COCKPIT: usize = 0x1_45a6_01b0;
        let cockpit = memory(0x180);
        let modes = call!(0x1_40a4_f9f0, () -> Address,);
        call!(0x1_40a4_eef0, (Address, Address) -> Address, cockpit.wrapping_byte_add(0x140), modes);
        world.set_global(COCKPIT, cockpit as u64);

        let menu = orders::empty_menu();
        let root = movie.variable("root1");
        let root = movie.raw(&root);
        let target = memory(0xb0);
        call!(0x1_420f_1770, (Address, *const Raw) -> Address, target, &root);
        set(menu, 0x88, target);
        let (value, meter) = (memory(0x190), memory(0x410));
        let mut theirs = Self { menu, value, meter, places: Vec::new(), movie };
        let makers = cast.theirs();
        for place in Place::ALL {
            if let Some((address, _)) = makers.iter().find(|(_, other)| other == place) {
                let path = CString::new(place.text()).unwrap();
                // The game keeps the text for as long as it is open.
                call!(*address, (Address, *const c_char), menu, path.into_raw());
            } else if cast == Cast::Life && *place == Place::HealthMeter {
                theirs.add_life(target);
            } else {
                continue;
            }
            theirs.places.push(*place);
        }
        theirs
    }

    /// Adds the meter of [`Life`].
    fn add_life(&mut self, target: Address) {
        let Self { menu, value, meter, .. } = *self;
        set(value, 0x14, LIFE.0);
        let modes = call!(0x1_40a4_f520, () -> Address,);
        let path = CString::new(Place::HealthMeter.text()).unwrap();
        type Make = unsafe extern "win64" fn(Address, Address, *const c_void, *const c_char, Address) -> Address;
        // SAFETY: the signature of `HUDActorValueMeterBase::HUDActorValueMeterBase`. The second part of an object is its
        // value of the movie.
        unsafe {
            original::<Make>(0x1_40a0_db00)(meter, value, target.byte_add(8), path.into_raw(), modes);
        }
        for (offset, sound) in [0x3e0, 0x3e8, 0x3f0].into_iter().zip(SOUNDS) {
            set(meter, offset, name(sound));
        }
        let health = MeterKind::ALL.iter().position(|kind| *kind == MeterKind::Health).unwrap();
        set(meter, 0x328, health as u32);
        let count: u32 = get(menu, 0x1f8);
        set(menu, 0xf8 + count as usize * 8, meter);
        set(menu, 0x1f8, count + 1);
    }

    /// A part of it.
    fn part(&self, place: Place) -> Address {
        get(self.menu, 0xf8 + self.places.iter().position(|other| *other == place).unwrap() * 8)
    }

    /// Calls `OnEventReceived` of what listens to a value.
    fn tell(&self, place: Place, offset: usize, receive: usize, event: Address) {
        call!(receive, (Address, Address), self.part(place).wrapping_byte_add(offset), event);
    }

    /// Lets both know of something that the meters show.
    fn tell_meters(&self, step: &meters::Step, ours: &mut Facts, world: &World) {
        if let meters::Step::Costs(costs) = step {
            orders::give(self.menu, 0, Some(meters::costs_data(costs)));
        }
        meters::tell_both(step, ours, world, &|place, offset, receive, event| self.tell(place, offset, receive, event));
    }
}

impl Drop for Theirs {
    fn drop(&mut self) {
        let count: u32 = get(self.menu, 0x1f8);
        for index in (0..count as usize).rev() {
            let part: Address = get(self.menu, 0xf8 + index * 8);
            // Only the meter was not made by the game.
            destroy(part, part != self.meter);
        }
        call!(0x1_420f_16d0, (Address), get::<Address>(self.menu, 0x88));
    }
}

/// Calls the destructor of a part. Otherwise it would hear of the next colors, when its movie is gone.
fn destroy(part: Address, frees: bool) {
    let destroy: usize = get(get(part, 0), 0);
    call!(destroy, (Address, u32) -> Address, part, u32::from(frees));
}

/// A part of the game in memory of ours, which ends with this, also if a test fails.
struct Borrowed(Address);

impl Drop for Borrowed {
    fn drop(&mut self) {
        destroy(self.0, false);
    }
}

/// Something new about the compass, the crosshair, or what floats.
#[derive(Clone, Debug)]
pub enum Sight {
    /// What there is to find, and where the camera looks and north is.
    Mark(Vec<marks::Seen>, [f32; 2]),
    Waits(bool),
    Aim(Option<Aim>),
    Crime(Option<IsCrime>),
    /// Who aims: whether one sees it with their eyes, and whether they ride.
    Spread(Option<Spread>, Lens, [bool; 2]),
    /// What one looks at, and what is in it. Both are made up from a number, if there is one.
    Prompt(Option<u32>),
    Contents(Option<u32>),
    /// Other buttons do the same.
    Keys(u32),
    /// What the player wants to see of the compass, the crosshair and what floats, and how much of the crosshair.
    Wish([bool; 3], f32),
}

/// What the HUD learns of what one looks at, as long as that is nothing.
const LOOKS_AT_NOTHING: [Sight; 3] = [Sight::Aim(None), Sight::Prompt(None), Sight::Contents(None)];

/// Something that happens to both.
#[derive(Clone, Debug)]
pub enum Step {
    Order(Order),
    Meters(meters::Step),
    Stealth(Option<Stealth>),
    Condition(Option<Condition>),
    Light(Option<LightIsOn>),
    LowBattery(bool),
    Explosives(Option<Explosives>),
    Hits(Option<Hits>),
    Life(f32, f32),
    Die(bool),
    Recolor(GameColors),
    Label(&'static str),
    Sight(Sight),
    /// Something that the HUD tells.
    News(Event),
    /// Who says something, and what.
    Subtitle(Option<(&'static str, &'static str)>),
    Console(bool),
    /// So many frames pass, each with so many milliseconds.
    Wait(u32, u32),
    /// Frames pass, and the movies are compared so many times meanwhile, to see how something fades.
    Look(u32),
}

fn any_colors() -> impl Strategy<Value = GameColors> {
    prop::array::uniform8(prop::array::uniform3(0.0..=1.0_f32)).prop_map(
        |[
            hud,
            chosen,
            power_armor,
            warning,
            other_warning,
            hud_background,
            chosen_background,
            power_armor_background,
        ]| {
            GameColors {
                hud,
                chosen,
                power_armor,
                warning,
                other_warning,
                hud_background,
                chosen_background,
                power_armor_background,
            }
        },
    )
}

fn any_order() -> impl Strategy<Value = Order> {
    // In most of these, most parts are shown.
    let mode = prop::sample::select(vec![
        Mode::All,
        Mode::ActivateType,
        Mode::IronSights,
        Mode::SitWait,
        Mode::Vertibird,
        Mode::PowerArmor,
        Mode::Pipboy,
        Mode::DialogueCamera,
    ]);
    let meter = prop::sample::select(vec![MeterKind::Health, MeterKind::Health, MeterKind::Critical]);
    let place = prop::sample::select(vec!["Sanctuary", "SANCTUARY", "Red Rocket", "Concord"]);
    prop_oneof![
        3 => (mode, prop::bool::weighted(0.4)).prop_map(|(mode, is_on)| set_mode(mode, is_on)),
        1 => (meter, any::<bool>()).prop_map(|(meter, is_kept)| Order::KeepMeter { meter, is_kept }),
        2 => prop::sample::select(vec![LIFE, LIFE, FormId(0x2d5)]).prop_map(Order::FlashMeter),
        1 => Just(Order::RefreshMeters),
        2 => Just(Order::ShowHit),
        3 => place.prop_map(|place| Order::ShowLocation(place.into())),
    ]
}

fn angle() -> impl Strategy<Value = f32> {
    prop_oneof![-7.0..7.0_f32, prop::sample::select(vec![0.0, std::f32::consts::PI])]
}

fn any_sight() -> impl Strategy<Value = Sight> {
    let direction = prop::array::uniform2(angle());
    let lens = (prop::sample::select(vec![1280, 1920]), 30.0..110.0_f32)
        .prop_map(|(picture_width, field_of_view)| Lens { picture_width, field_of_view });
    let wish = prop::array::uniform3(prop::bool::weighted(0.8));
    let alpha = prop_oneof![-20.0..130.0_f32, Just(100.0_f32)];
    prop_oneof![
        6 => (prop::collection::vec(marks::any_seen(), 0..14), direction).prop_map(|(seen, at)| Sight::Mark(seen, at)),
        1 => any::<bool>().prop_map(Sight::Waits),
        3 => prop::option::weighted(0.9, marks::any_aim()).prop_map(Sight::Aim),
        2 => prop::option::of(any::<bool>().prop_map(IsCrime)).prop_map(Sight::Crime),
        3 => (prop::option::weighted(0.9, marks::any_spread()), lens, any::<[bool; 2]>())
            .prop_map(|(spread, lens, who)| Sight::Spread(spread, lens, who)),
        1 => (wish, alpha).prop_map(|(wish, alpha)| Sight::Wish(wish, alpha)),
        4 => prop::option::weighted(0.8, any::<u32>()).prop_map(Sight::Prompt),
        4 => prop::option::weighted(0.8, any::<u32>()).prop_map(Sight::Contents),
        1 => (0..3_u32).prop_map(Sight::Keys),
    ]
}

fn any_step(cast: Cast) -> BoxedStrategy<Step> {
    match cast {
        Cast::Whole => prop_oneof![
            28 => any_small_step(),
            10 => any_sight().prop_map(Step::Sight),
            3 => meters::any_order().prop_map(Step::Order),
            14 => meters::any_step().prop_map(Step::Meters),
            10 => any_event().prop_map(Step::News),
            4 => prop::option::weighted(0.8, any_subtitle()).prop_map(Step::Subtitle),
            1 => prop::bool::weighted(0.3).prop_map(Step::Console),
        ]
        .boxed(),
        Cast::Life => prop_oneof![
            4 => any_life_step(),
            2 => any_order().prop_map(Step::Order),
            1 => prop::bool::weighted(0.3).prop_map(Step::Die),
            1 => any_colors().prop_map(Step::Recolor),
            4 => (1..12_u32, prop::sample::select(vec![0, 7, 33, 120, 1250]))
                .prop_map(|(count, each)| Step::Wait(count, each)),
        ]
        .boxed(),
    }
}

/// For [`Life`].
fn any_life_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => (-10.0..100.0_f32, -60.0..=0.0_f32).prop_map(|(value, damage)| Step::Life(value, damage)),
        1 => prop::sample::select(vec!["HP", "Health", "LEBEN", ""]).prop_map(Step::Label),
    ]
}

fn any_small_step() -> impl Strategy<Value = Step> {
    let word = prop::sample::select(vec!["HIDDEN", "CAUTION", "Caution", "DANGER"]);
    let percent = prop_oneof![-20.0..130.0_f32, prop::sample::select(vec![0.0, 100.0, f32::NAN])];
    let stealth =
        (word, percent, any::<bool>()).prop_map(|(text, percent, warns)| Stealth { text: text.into(), percent, warns });
    // Mostly nothing is hurt, so that the Vault Boy goes again.
    let condition = (prop::sample::select(vec![0, 0, 0, 1, 6]), prop::sample::select(vec![0, 0, 2, 9, 16, 31]));
    let condition = condition.prop_map(|(limbs, face)| Condition {
        limbs: Limbs::from_bits_retain(limbs),
        face: Face::from_bits_retain(face),
    });
    let kind = prop::sample::select(vec![ExplosiveKind::Grenade, ExplosiveKind::Car, ExplosiveKind::Mine]);
    let explosive = (kind, angle()).prop_map(|(kind, angle)| Explosive { kind, angle });
    let hit = (angle(), any::<bool>()).prop_map(|(angle, is_new)| Hit { angle, is_new });
    prop_oneof![
        8 => any_order().prop_map(Step::Order),
        3 => prop::option::weighted(0.8, stealth).prop_map(Step::Stealth),
        3 => prop::option::weighted(0.8, condition).prop_map(Step::Condition),
        1 => prop::option::weighted(0.8, any::<bool>().prop_map(LightIsOn)).prop_map(Step::Light),
        1 => any::<bool>().prop_map(Step::LowBattery),
        // There is room for eight and sixteen.
        2 => prop::option::weighted(0.8, prop::collection::vec(explosive, 0..11))
            .prop_map(|explosives| Step::Explosives(explosives.map(Explosives))),
        2 => prop::option::weighted(0.8, prop::collection::vec(hit, 0..19)).prop_map(|hits| Step::Hits(hits.map(Hits))),
        1 => prop::bool::weighted(0.3).prop_map(Step::Die),
        1 => any_colors().prop_map(Step::Recolor),
        6 => (1..12_u32, prop::sample::select(vec![0, 7, 33, 120, 1250])).prop_map(|(count, each)| Step::Wait(count, each)),
    ]
}

/// It does not fit without smaller letters.
const LONG_TEXT: &str = "I told you that I would be back before the sun goes down, and that somebody has to look after the \
         water while I am away, but of course nobody listens to me. Nobody ever does. So now there is no water, the \
         brahmin are gone, and the raiders know where we live. Do you have any idea what that means for all of us? ";

/// It does not fit without a wider place for it either.
pub static WIDE_TEXT: LazyLock<String> = LazyLock::new(|| LONG_TEXT.repeat(3));

/// Short ones, long ones, and some for which letters have to be smaller.
fn any_subtitle() -> impl Strategy<Value = (&'static str, &'static str)> {
    let speaker = prop::sample::select(vec!["Preston Garvey", "Codsworth"]);
    (speaker, 0..5_usize).prop_map(|(speaker, text)| {
        (speaker, ["War never changes.", "Hello.", &LONG_TEXT[..190], LONG_TEXT, WIDE_TEXT.as_str()][text])
    })
}

/// A `BSTOptional` with a `BSTArray` in it. `write` puts an item to its place.
fn list<T>(items: Option<&[T]>, size: usize, write: impl Fn(Address, &T)) -> Address {
    let event = memory(0x20);
    if let Some(items) = items {
        let data = memory(size * items.len().max(1));
        for (index, item) in items.iter().enumerate() {
            write(data.wrapping_byte_add(index * size), item);
        }
        set(event, 0, data);
        set(event, 0x8, items.len() as u32);
        set(event, 0x10, items.len() as u32);
        set(event, 0x18, true);
    }
    event
}

/// A `BSTOptional` with a `bool` in it.
fn yes_or_no(answer: Option<bool>) -> Address {
    let event = memory(0x10);
    if let Some(is_so) = answer {
        set(event, 0, [is_so, true]);
    }
    event
}

/// Gives the game these colors, which tells everything that has one.
fn set_colors(colors: &GameColors) {
    let all = [
        colors.hud,
        colors.chosen,
        colors.power_armor,
        colors.warning,
        colors.other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    call!(0x1_420f_1f40, (*const [[f32; 3]; 8]), &all);
}

/// The `HUDData` for how hidden the player is.
fn stealth_data(stealth: Option<&Stealth>) -> Address {
    let (kind, text, percent, warns) = match stealth {
        Some(Stealth { text, percent, warns }) => ("HDT_SHOW_STEALTH_METER", &**text, *percent, *warns),
        None => ("HDT_HIDE_STEALTH_METER", "", 0.0, false),
    };
    let data = memory(0x50);
    set(data, 0x18, name(kind));
    set(data, 0x20, 1_u32);
    set(data, 0x28, world::exact_name(text));
    set(data, 0x3c, warns);
    set(data, 0x48, percent);
    data
}

/// Both, and the world around them.
struct Both {
    ours: Ours,
    our_news: models::Ours,
    our_movie: Running,
    theirs: Theirs,
    /// What tells the game's HUD news, if that is compared. They outlive the HUD, as in the game.
    models: Option<Models>,
    world: World,
    objects: marks::Objects,
    /// What can have a marker.
    targets: Vec<ReferenceKey>,
}

impl Both {
    fn new(given: &Given, colors: &GameColors, (cast, settings): (Cast, &notifications::Settings)) -> Self {
        let mut world = World::new(given.clone());
        let objects = marks::Objects::new(&mut world);
        let mut engine = Engine { is_loading: given.is_loading, ..Engine::default() };
        engine.facts.colors = *colors;
        // Some settings of the game are for two parts.
        engine.facts.settings.hud.naming.stays = settings.timing.place;
        engine.facts.settings.meters.tuning.quest_fade_speed = settings.timing.fade_speed;
        engine.facts.told.settings = settings.clone();
        engine.facts.present.player = Player {
            can_move: !given.cannot_move,
            wears_power_armor: given.wears_power_armor,
            is_inside_memory: given.is_inside_memory,
            beginning: given.beginning,
        };
        let [mut our_movie, their_movie] = [(); 2].map(|()| {
            let mut movie = Running::open(HUD);
            for _ in 0..5 {
                movie.advance(1.0 / 30.0, &mut Nobody);
            }
            movie
        });
        let Rect { left, top, right, bottom } = our_movie.visible_frame();
        engine.sights.area = Area { first: [left, top], last: [right, bottom] };
        engine.sights.give(&mut engine.facts);
        set_colors(colors);
        KEYS.store(0, Ordering::Relaxed);
        let mut ours = Ours::new(cast.parts(), engine);
        assert_eq!(ours.receive(&mut our_movie, MessageKind::Show), Reaction::Handled);
        let models = (cast == Cast::Whole).then(Models::new);
        let theirs = Theirs::new(their_movie, &mut world, cast);
        // `HUDMenu::InitializeHUD`
        call!(0x1_4127_9470, (Address), theirs.menu);
        let mut references = References::default();
        let targets = (1..).map(|id| references.add(Reference::object(FormId(id))).unwrap()).take(marks::TARGETS);
        let (our_news, targets) = (models::Ours::default(), targets.collect());
        let mut both = Self { ours, our_news, our_movie, theirs, models, world, objects, targets };
        if cast == Cast::Life {
            return both;
        }
        // In the game, whoever knows a value is there first, and answers at once that there is none yet.
        for step in [Step::Condition(None), Step::Light(None), Step::Explosives(None), Step::Hits(None)] {
            both.tell(&step);
        }
        for step in meters::beginning().into_iter().map(Step::Meters).chain(LOOKS_AT_NOTHING.map(Step::Sight)) {
            both.tell(&step);
        }
        both
    }

    /// Does a step, and compares in each frame of it what is decided and heard.
    fn step(&mut self, step: &Step) -> Result<(), TestCaseError> {
        let (count, each) = match step {
            Step::Wait(count, each) => (*count, *each),
            _ => (1, 33),
        };
        self.tell(step);
        for _ in 0..count {
            self.frame(each);
            prop_assert_eq!(self.ours.engine.take_sounds(), take_sounds(), "in {:?}", step);
            if let Some(models) = &self.models {
                prop_assert_eq!(self.our_news.shown(&self.ours.engine.facts.told), models.shown(), "in {:?}", step);
                prop_assert_eq!(self.told_to_others(), self.told_to_others_by_theirs(), "in {:?}", step);
            }
        }
        Ok(())
    }

    fn tell_sight(&mut self, sight: &Sight) {
        self.change_sights(sight);
        let engine = &mut self.ours.engine;
        engine.sights.give(&mut engine.facts);
    }

    fn change_sights(&mut self, sight: &Sight) {
        let Self { ours, theirs, objects, targets, .. } = self;
        let engine = &mut ours.engine;
        match sight {
            Sight::Mark(seen, direction) => {
                let sights = &mut engine.sights;
                sights.direction = *direction;
                sights.view = marks::view(direction[0]);
                let settings = sights.compass.markers;
                sights.markers = seen.iter().map(|seen| seen.marker(targets, &settings)).collect();
                objects.tell(sights);
            }
            Sight::Waits(is_waiting) => engine.sights.is_waiting = *is_waiting,
            Sight::Aim(aim) => {
                let event = memory(0x10);
                match aim {
                    Some(aim) => {
                        set(event, 0, marks::number(*aim));
                        set(event, 4, true);
                        engine.facts.finder.aim.tell(*aim);
                    }
                    None => engine.facts.finder.aim.clear(),
                }
                for (place, offset) in [(Place::Crosshair, 0x5c8), (Place::Ammunition, 0x1f0)] {
                    theirs.tell(place, offset, 0x1_40a1_76b0, event);
                }
            }
            Sight::Crime(crime) => {
                for (place, offset) in [(Place::Crosshair, 0x5e8), (Place::Rollover, 0x558)] {
                    theirs.tell(place, offset, 0x1_40a2_6540, yes_or_no(crime.map(|IsCrime(is)| is)));
                }
                match crime {
                    Some(crime) => engine.facts.finder.is_crime.tell(*crime),
                    None => engine.facts.finder.is_crime.clear(),
                }
            }
            Sight::Spread(spread, lens, [is_first_person, is_mounted]) => {
                let sights = &mut engine.sights;
                (sights.spread, sights.lens) = (*spread, *lens);
                (sights.is_first_person, sights.is_mounted) = (*is_first_person, *is_mounted);
                objects.tell(sights);
            }
            Sight::Prompt(seed) => {
                let prompt = seed.map(|seed| some_prompt(&mut Random::new(seed)));
                theirs.tell(Place::Rollover, 0x510, 0x1_40ab_5240, prompt_event(prompt.as_ref()));
                match prompt {
                    Some(prompt) => engine.facts.finder.prompt.tell(prompt),
                    None => engine.facts.finder.prompt.clear(),
                }
            }
            Sight::Contents(seed) => {
                let contents = seed.map(|seed| some_contents(targets[0], &mut Random::new(seed)));
                theirs.tell(Place::QuickContainer, 0x708, 0x1_40a8_e940, contents_event(contents.as_ref()));
                match contents {
                    Some(contents) => engine.facts.keeper.contents.tell(contents),
                    None => engine.facts.keeper.contents.clear(),
                }
            }
            Sight::Keys(keys) => {
                engine.keys = *keys;
                KEYS.store(*keys, Ordering::Relaxed);
                engine.facts.remapped.tell(Remapped);
                for (place, offset) in [(Place::Rollover, 0x570), (Place::QuickContainer, 0x7e0)] {
                    theirs.tell(place, offset, 0x1_40a8_e8a0, yes_or_no(Some(true)));
                }
            }
            Sight::Wish([compass, crosshair, floating], alpha) => {
                let sights = &mut engine.sights;
                sights.compass.strip.is_shown = *compass;
                sights.compass.floating.is_shown = *floating;
                (sights.crosshair.is_shown, sights.crosshair.alpha) = (*crosshair, *alpha);
                objects.tell(sights);
            }
        }
    }

    /// Lets both know what is new, before the next frame.
    fn tell(&mut self, step: &Step) {
        if let Step::Sight(sight) = step {
            return self.tell_sight(sight);
        }
        let Self { ours, our_movie, theirs, world, .. } = self;
        let engine = &mut ours.engine;
        match step {
            Step::Sight(_) => unreachable!("`tell_sight` has them"),
            Step::Order(order) => {
                let reaction = ours.take(our_movie, &order.clone().into());
                assert_eq!(orders::give(theirs.menu, 0, Some(orders::data_of(order))), reaction);
            }
            Step::Meters(step) => theirs.tell_meters(step, &mut engine.facts, world),
            Step::Stealth(stealth) => {
                orders::give(theirs.menu, 0, Some(stealth_data(stealth.as_ref())));
                match stealth {
                    Some(stealth) => engine.facts.stealth.tell(stealth.clone()),
                    None => engine.facts.stealth.clear(),
                }
            }
            Step::Condition(condition) => {
                let event = memory(0x10);
                match condition {
                    Some(Condition { limbs, face }) => {
                        set(event, 0, [limbs.bits(), face.bits()]);
                        set(event, 8, true);
                        engine.facts.condition.tell(Condition { limbs: *limbs, face: *face });
                    }
                    None => engine.facts.condition.clear(),
                }
                theirs.tell(Place::VaultBoyCondition, 0x148, 0x1_40b3_7610, event);
            }
            Step::Light(light) => {
                let event = memory(0x10);
                match light {
                    Some(LightIsOn(is_on)) => {
                        set(event, 0, [*is_on, true]);
                        engine.facts.light.tell(LightIsOn(*is_on));
                    }
                    None => engine.facts.light.clear(),
                }
                theirs.tell(Place::Flashlight, 0xf8, 0x1_4128_74e0, event);
            }
            Step::LowBattery(is_low) => {
                engine.facts.low_battery.tell(LowBattery(*is_low));
                let receiver = theirs.part(Place::BatteryWarning).wrapping_byte_add(0xf8);
                call!(0x1_4127_c640, (Address, *const bool) -> u32, receiver, is_low);
            }
            Step::Explosives(explosives) => {
                let items = explosives.as_ref().map(|Explosives(items)| items.as_slice());
                let event = list(items, 0xc, |place, Explosive { kind, angle }| {
                    let number = match kind {
                        ExplosiveKind::Grenade => 0_u32,
                        ExplosiveKind::Car => 1,
                        ExplosiveKind::Mine => 2,
                    };
                    set(place, 0, number);
                    set(place, 8, *angle);
                });
                theirs.tell(Place::Explosives, 0x110, 0x1_4128_7470, event);
                match explosives {
                    Some(explosives) => engine.facts.explosives.tell(explosives.clone()),
                    None => engine.facts.explosives.clear(),
                }
            }
            Step::Hits(hits) => {
                let items = hits.as_ref().map(|Hits(items)| items.as_slice());
                let event = list(items, 0x18, |place, Hit { angle, is_new }| {
                    set(place, 8, *angle);
                    set(place, 0x14, *is_new);
                });
                theirs.tell(Place::DirectionalHits, 0x110, 0x1_4128_7400, event);
                match hits {
                    Some(hits) => engine.facts.hits.tell(hits.clone()),
                    None => engine.facts.hits.clear(),
                }
            }
            Step::Life(value, damage) => {
                engine.life = (*value, *damage);
                let info = theirs.value as usize;
                world.change(|given| _ = given.values.insert(info, (*value, *damage)));
            }
            Step::Die(is_dead) => {
                engine.facts.present.moment.player_is_dead = *is_dead;
                world.change(|given| given.is_dead = *is_dead);
            }
            Step::Recolor(colors) => {
                engine.facts.colors = *colors;
                set_colors(colors);
            }
            Step::Label(label) => {
                engine.label = Some(label);
                let (text, is_long) = (CString::new(*label).unwrap(), label.len() > 3);
                call!(0x1_40a4_e550, (Address, *const c_char, bool), theirs.meter, text.as_ptr(), is_long);
                call!(0x1_40a4_e520, (Address, f32), theirs.meter, label.len() as f32);
                call!(0x1_40a4_e600, (Address, bool), theirs.meter, is_long);
            }
            Step::News(_) | Step::Subtitle(_) | Step::Console(_) => self.tell_news(step),
            Step::Wait(..) | Step::Look(_) => {}
        }
    }

    /// As [`Self::tell`], for what the HUD tells.
    fn tell_news(&mut self, step: &Step) {
        let Self { ours, our_news, theirs, models, world, .. } = self;
        let engine = &mut ours.engine;
        match step {
            Step::News(event) => {
                our_news.tell(event, &mut engine.facts.told, &engine.facts.present.moment);
                models.as_mut().expect("only a HUD that has them gets news").tell(event);
                if let Event::Featured(is_featured) = event {
                    set(theirs.part(Place::Messages), 0x1d0, [*is_featured, true]);
                }
            }
            Step::Subtitle(subtitle) => {
                let reading = subtitles::Reading { general: true, ..Default::default() };
                engine.facts.told.subtitles.clear();
                let part = theirs.part(Place::Subtitles);
                set(part, 0x270, subtitle.is_some());
                set(part, 0x278, true);
                if let Some((speaker, text)) = *subtitle {
                    let speaker_key = ReferenceKey::default();
                    let importance = Importance::Usual;
                    let line = Line { speaker: speaker_key, text: text.into(), importance, named_after: None };
                    engine.facts.told.subtitles.add(line, Dialogue::None, &reading);
                    engine.facts.told.subtitles.update(false, &reading, &Near(speaker));
                    set(part, 0x260, [speaker, text].map(world::exact_name));
                }
            }
            Step::Console(is_open) => {
                engine.facts.present.is_console_open = *is_open;
                world.change(|given| given.is_console_open = *is_open);
            }
            _ => {}
        }
    }

    fn frame(&mut self, milliseconds: u32) {
        let Self { ours, our_news, our_movie, theirs, models, world, .. } = self;
        let seconds = milliseconds as f32 / 1000.0;
        let moment = &mut ours.engine.facts.present.moment;
        moment.milliseconds += u64::from(milliseconds);
        moment.seconds = seconds;
        world.set_time(moment.milliseconds, seconds);

        if let Some(models) = models {
            let Engine { facts: Facts { told, present, modes, .. }, sounds, .. } = &mut ours.engine;
            let modes = modes.get().map_or(&[][..], Vec::as_slice);
            let news = our_news.update(told, &present.moment, modes, present.is_console_open);
            sounds.extend(news.iter().map(Name::to_string));
            models.update();
        }

        ours.with_reach(our_movie, |hud, reach| hud.update(seconds, reach));
        our_movie.advance(seconds, ours);
        // `HUDMenu::UpdateHUD`
        call!(0x1_4127_9010, (Address), theirs.menu);
        theirs.movie.advance(seconds, &mut Nobody);
    }

    /// What other parts of the HUD have to know: whether objectives are where experience would be, and whether the
    /// subtitle is long or wide.
    fn told_to_others(&self) -> [bool; 3] {
        let Told { notifications, subtitles, .. } = &self.ours.engine.facts.told;
        let is_long = subtitles.long().get() == Some(&LongSubtitle(true));
        let is_wide = subtitles.wide().get() == Some(&WideSubtitle(true));
        [notifications.hides_experience(), is_long, is_wide]
    }

    fn told_to_others_by_theirs(&self) -> [bool; 3] {
        // Each is a value, and behind it whether there is one.
        [(Place::ObjectiveUpdates, 0x1c0), (Place::Subtitles, 0x290), (Place::Subtitles, 0x2a8)]
            .map(|(place, offset)| get::<[bool; 2]>(self.theirs.part(place), offset) == [true; 2])
    }

    /// What is not the same.
    fn differences(&mut self) -> Vec<String> {
        let (ours, theirs) = (read_all(&mut self.our_movie), read_all(&mut self.theirs.movie));
        let mut different: Vec<_> = ours
            .iter()
            .zip(&theirs)
            .filter(|(ours, theirs)| !is_same(ours, theirs))
            .map(|(ours, theirs)| format!("{ours:?} and {theirs:?}"))
            .collect();
        if ours.len() != theirs.len() {
            different.push(format!("{} and {} readings", ours.len(), theirs.len()));
        }
        different.truncate(8);
        different
    }
}

/// Something that can be read about a thing in a movie, with the thing's number.
type Reading = (usize, String, &'static str, Value);

/// Text that the game places can be a 20th of a pixel beside ours, and so can what is around it: see
/// `notes/2-ui-objects.md`.
fn is_same(ours: &Reading, theirs: &Reading) -> bool {
    const TWO_TWIPS: f32 = 0.1001;
    match ours.2 {
        "x" | "y" | "width" | "height" => (ours.3.number() - theirs.3.number()).abs() <= TWO_TWIPS,
        // The game has the percent, and scripts the share of 1.
        "alpha" => (ours.3.number() - theirs.3.number()).abs() <= 2e-7,
        // Meters without a value have none, and that is not equal to itself.
        _ => ours == theirs || [ours, theirs].iter().all(|reading| matches!(reading.3, Value::Number(x) if x.is_nan())),
    }
}

/// All that is shown in a movie, and what can be read about it.
fn read_all(movie: &mut Running) -> Vec<Reading> {
    /// The movie throws dice for the head that one sees beside help.
    const BY_CHANCE: &str = "TutorialHeads_mc";
    const NAMES: [&str; 18] = [
        "x",
        "y",
        "rotation",
        "scaleX",
        "scaleY",
        "alpha",
        "visible",
        "width",
        "height",
        "currentFrame",
        "text",
        "numChildren",
        "Percent",
        "BodyFlags",
        "HeadFlags",
        "IconFrame",
        "bInPowerArmorMode",
        "autoSize",
    ];
    const COLORS: [&str; 4] = ["redMultiplier", "greenMultiplier", "blueMultiplier", "alphaMultiplier"];

    let root = movie.variable("root1").object().expect("the movie has a root").clone();
    let mut found = vec![(String::from("root"), root)];
    let (mut readings, mut next) = (Vec::new(), 0);
    while let Some((path, object)) = found.get(next).cloned() {
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
            if let Some(child) = child.object() {
                let name = movie.member(child, "name").text();
                // What has no name gets one with a number when it is first asked for. Mods make other names of these, and
                // count themselves what they make.
                let name = name.split_once("instance").map_or(&*name, |(before, _)| before);
                let name = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
                if name != BY_CHANCE {
                    found.push((format!("{path}.{name}"), child.clone()));
                }
            }
        }
        readings.extend(NAMES.map(|name| (next, path.clone(), name, movie.member(&object, name))));
        let colors = objects::find(movie, &object, "transform.colorTransform");
        let colors = colors.object().expect("what is shown has colors").clone();
        readings.extend(COLORS.map(|name| (next, path.clone(), name, movie.member(&colors, name))));
        next += 1;
    }
    readings
}

/// Lets both do these steps, and compares them after each.
fn compare(
    given: &Given,
    colors: &GameColors,
    setup: (Cast, &notifications::Settings),
    steps: &[Step],
) -> Result<(), TestCaseError> {
    let mut both = Both::new(given, colors, setup);
    let different = both.differences();
    prop_assert!(different.is_empty(), "at the beginning: {different:#?}");
    prop_assert_eq!(both.ours.engine.modes(), orders::modes(both.theirs.menu));
    take_sounds();
    meters::take_levels();
    let looks = |step: &Step| match step {
        Step::Look(count) => vec![Step::Wait(5, 33); *count as usize],
        _ => vec![step.clone()],
    };
    for step in &steps.iter().flat_map(looks).collect::<Vec<_>>() {
        both.step(step)?;
        let different = both.differences();
        prop_assert!(different.is_empty(), "after {step:?}: {different:#?}");
        let levels = std::mem::take(&mut both.ours.engine.levels);
        prop_assert_eq!(levels, meters::take_levels(), "{:?}", step);
    }
    Ok(())
}

/// Series for what is rare by chance.
fn chosen_steps() -> [Vec<Step>; 5] {
    let arrive = |place: &str| Step::Order(Order::ShowLocation(place.into()));
    let aim = |aim| Step::Sight(Sight::Aim(Some(aim)));
    let aims_from = |is_first_person, is_mounted| {
        let spread = Spread { least: 0.01, most: 0.05, now: 0.03 };
        let lens = Lens { picture_width: 1920, field_of_view: 70.0 };
        Step::Sight(Sight::Spread(Some(spread), lens, [is_first_person, is_mounted]))
    };
    let hits = Step::Hits(Some(Hits(vec![Hit { angle: 1.0, is_new: true }])));
    [
        // The player dies and lives again.
        vec![hits, Step::Die(true), Step::Wait(9, 33), Step::Die(false), Step::Wait(9, 33)],
        // The same place does not come twice in a row, also if its pause is over.
        vec![
            arrive("Concord"),
            Step::Wait(1, 40_000),
            arrive("Concord"),
            Step::Wait(3, 33),
            arrive("Red Rocket"),
            Step::Wait(1, 40_000),
            arrive("Concord"),
            Step::Wait(3, 33),
        ],
        // Who rides and does not look along the gun has no crosshair.
        vec![
            aim(Aim::Gun),
            aims_from(false, true),
            Step::Wait(9, 33),
            aims_from(true, true),
            Step::Wait(9, 33),
            aim(Aim::Sights),
            Step::Wait(9, 33),
            aims_from(false, false),
            Step::Wait(9, 33),
        ],
        // The player looks at one thing after the other, in all ways, changes the buttons, and looks away. Without colors,
        // nobody would see a warning.
        [Step::Recolor(Palette::default().colors(false))]
            .into_iter()
            .chain(
                (0..12)
                    .flat_map(|seed| [Sight::Prompt(Some(seed)), Sight::Contents(Some(seed)), Sight::Keys(seed % 3)])
                    .chain([Sight::Crime(Some(IsCrime(true))), Sight::Prompt(None), Sight::Contents(None)])
                    .flat_map(|sight| [Step::Sight(sight), Step::Wait(3, 33)]),
            )
            .collect(),
        // There is only room for two digits: 99 is shown, and 100 is not.
        vec![Step::Sight(Sight::Mark(marks::Seen::quests(&[9_999.0, 10_000.0, 10_099.0, 950.0]), [0.0; 2]))],
    ]
}

/// The same for [`Life`].
fn chosen_life() -> [Vec<Step>; 3] {
    let flash = || Step::Order(Order::FlashMeter(LIFE));
    [
        // A bar blinks until it is done, and then once more.
        vec![Step::Life(50.0, -50.0), flash(), Step::Wait(100, 33), flash(), Step::Wait(20, 33)],
        // The player dies and lives again.
        vec![Step::Life(50.0, -50.0), Step::Die(true), Step::Wait(9, 33), Step::Die(false), Step::Wait(9, 33)],
        // A meter goes in just the frame in which its time is over.
        vec![Step::Life(50.0, -50.0), Step::Wait(4, 1250), Step::Wait(1, 0), Step::Wait(3, 33)],
    ]
}

/// The same for news and subtitles.
fn chosen_news() -> [Vec<Step>; 5] {
    let note = |text, comes_once| Step::News(Event::Note { text, sound: None, comes_once, is_warning: true });
    let heavy = || note("Too heavy", true);
    let words = |text| Step::Subtitle(Some(("Codsworth", text)));
    [
        // A message can come again at once if all were taken away.
        vec![
            heavy(),
            Step::Wait(9, 33),
            heavy(),
            Step::Wait(9, 33),
            Step::News(Event::Clear),
            heavy(),
            Step::Wait(9, 33),
        ],
        // The same message comes again after five seconds, and not before, in whatever case. Another one is shown behind
        // it, as nothing comes again while one sees it.
        [heavy(), note("Saved", false), Step::Wait(20, 33), note("TOO HEAVY", true), Step::Wait(120, 33)]
            .into_iter()
            .chain((0..15).map(|_| heavy()))
            .chain([Step::Wait(60, 33)])
            .collect(),
        // The pictures of a quest and of a perk, and objectives, go only when one does not see them any more.
        vec![
            Step::News(Event::QuestStarted(0)),
            Step::News(Event::Objective(0, "Find Nick", Progress::Completed)),
            Step::Look(42),
        ],
        vec![Step::News(Event::Perk(0, true)), Step::Look(30)],
        // Nobody has to make room for a long subtitle that one does not see.
        vec![
            words(LONG_TEXT),
            Step::Wait(9, 33),
            Step::Order(set_mode(Mode::Pause, true)),
            Step::Order(set_mode(Mode::Pause, false)),
            words("Hello."),
            Step::Wait(3, 33),
        ],
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_hud_does_the_same() {
    let usual = chosen_steps()
        .into_iter()
        .chain(meters::chosen_steps())
        .chain(meters::steps_beside_subtitles())
        .chain(chosen_news());
    let usual = usual.map(|steps| (Given::default(), steps));
    let in_power_armor = Given { wears_power_armor: true, ..Given::default() };
    compare_many(Cast::Whole, usual.chain([(in_power_armor, meters::steps_in_power_armor())]));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_meter_can_do_all_the_same() {
    compare_many(Cast::Life, chosen_life().map(|steps| (Given::default(), steps)));
}

/// Compares these series, and many that are made up by chance.
fn compare_many(cast: Cast, chosen: impl IntoIterator<Item = (Given, Vec<Step>)>) {
    let player = (any::<[bool; 4]>(), 0..5_u32).prop_map(|([cannot_move, wears, loading, memory], beginning)| Given {
        cannot_move,
        wears_power_armor: wears,
        is_loading: loading,
        is_inside_memory: memory,
        beginning,
        ..Given::default()
    });
    // Mostly the player just walks around.
    let player = prop_oneof![3 => Just(Given::default()), 1 => player];
    let mut game = game();
    let settings = set_usual_settings(&game);
    let _stand_ins = (stand_ins(&mut game), marks::stand_ins(&mut game));
    let _others = (meters::stand_ins(&mut game), models::stand_ins(&mut game));
    // The cockpit has a test of its own.
    // SAFETY: `PowerArmorGeometry::UpdatePowerArmorHUD` has one argument, and nobody looks for what it does.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [(0x1_4127_a3e0, nothing as *const c_void), (0x1_412c_0af0, find_buttons as *const c_void)],
        )
    };
    game.with_scaleform(files(), |_| {
        for (given, steps) in chosen {
            let result = compare(&given, &GameColors::default(), (cast, &settings), &steps);
            result.unwrap_or_else(|failure| panic!("{failure}"));
        }
        let values = (player, any_colors(), prop::collection::vec(any_step(cast), 1..30));
        let mut runner = TestRunner::new(cases(count()));
        let result = runner.run(&values, |(given, colors, steps)| compare(&given, &colors, (cast, &settings), &steps));
        result.unwrap_or_else(|failure| panic!("{failure}"));
    });
}

/// Mostly news, with times that are long enough for some of them.
fn news_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        8 => any_event().prop_map(Step::News),
        2 => prop::option::weighted(0.8, any_subtitle()).prop_map(Step::Subtitle),
        1 => prop::bool::weighted(0.3).prop_map(Step::Console),
        1 => any_order().prop_map(Step::Order),
        5 => (1..60_u32, prop::sample::select(vec![16, 33, 33, 120])).prop_map(|(count, each)| Step::Wait(count, each)),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn news_come_at_the_same_times() {
    let mut game = game();
    set_usual_settings(&game);
    let _stand_ins = (stand_ins(&mut game), marks::stand_ins(&mut game));
    let _others = (meters::stand_ins(&mut game), models::stand_ins(&mut game));
    // SAFETY: as above.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [(0x1_4127_a3e0, nothing as *const c_void), (0x1_412c_0af0, find_buttons as *const c_void)],
        )
    };
    // The first ones have the usual settings. Nobody fades backwards: then the original never lets a picture go.
    let seeds: Vec<_> = (0..).filter(|seed| news_settings(&game, *seed).timing.fade_speed > 0.0).take(4).collect();
    for seed in seeds {
        let settings = news_settings(&game, seed);
        game.with_scaleform(files(), |_| {
            let mut runner = TestRunner::new(cases(count().div_ceil(8)));
            let result = runner.run(&prop::collection::vec(news_step(), 20..60), |steps| {
                compare(&Given::default(), &GameColors::default(), (Cast::Whole, &settings), &steps)
            });
            result.unwrap_or_else(|failure| panic!("with {settings:?}: {failure}"));
        });
    }
    set_usual_settings(&game);
}

/// The movies of the game. `F4_MOD` can name the folder of a mod whose movies count before them.
fn files() -> Arc<Files> {
    const ARCHIVES: [&str; 1] = ["Fallout4 - Interface.ba2"];
    match std::env::var_os("F4_MOD") {
        Some(folder) => Files::with_loose(folder.as_ref(), &ARCHIVES),
        None => Files::open(&ARCHIVES),
    }
}

/// A part that is only there.
struct Plain(Panel);

impl Widget<Engine> for Plain {
    fn panel(&mut self) -> &mut Panel {
        &mut self.0
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_compass_of_the_cockpit_learns_the_modes() {
    let mut game = game();
    game.with_scaleform(files(), |_| {
        let mut movie = Running::open(r"Interface\PowerArmorHUDMenu.swf");
        let mut menu = (power_armor::kind::<Engine>(|scene, clip| {
            let mut panel = scene.panel(clip, Part::PowerArmorCockpit);
            panel.show();
            Box::new(Plain(panel))
        })
        .open)(&mut Engine::default());
        let mut engine = Engine::default();
        let mut show = |modes: &[Mode], kind: Option<MessageKind>| {
            engine.facts.modes.update(modes.to_vec());
            let message =
                kind.map(|kind| Message { menu: GameMenu::PowerArmorHud.name(), kind, payload: Payload::None });
            let mut behavior = hud::kind::<Engine>([]).behavior;
            let cursor = &mut Cursor::default();
            let (movie, engine) = (&mut movie, &mut engine);
            let reach =
                &mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] };
            if let Some(message) = message {
                assert_eq!(menu.receive(&message, reach), Reaction::Handled);
            }
            menu.update(0.0, reach);
            reach.movie.variable("root1.CompassWidget_mc.visible")
        };
        // The modes that were there before it opened count as well.
        assert_eq!(show(&[Mode::PowerArmor], Some(MessageKind::Show)), Value::Bool(true));
        assert_eq!(show(&[Mode::PowerArmor, Mode::Pause], None), Value::Bool(false));
        assert_eq!(show(&[Mode::PowerArmor, Mode::IronSights], None), Value::Bool(true));
    });
}

/// The game's `PowerArmorHUDCompass` and ours, in two movies of the cockpit's compass.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_compass_of_the_cockpit_shows_the_same() {
    const COCKPIT: &str = r"Interface\PowerArmorHUDMenu.swf";
    let mut game = game();
    set_usual_settings(&game);
    let (_stand_ins, _sights) = (stand_ins(&mut game), marks::stand_ins(&mut game));
    game.with_scaleform(files(), |_| {
        let mut world = World::new(Given { wears_power_armor: true, ..Given::default() });
        let objects = marks::Objects::new(&mut world);
        world.set_global(0x1_45a6_01b0, memory(0x180) as u64);
        let colors = GameColors { hud: [0.1, 0.9, 0.2], warning: [0.9, 0.1, 0.0], ..GameColors::default() };
        set_colors(&colors);
        let [mut ours, mut theirs] = [(); 2].map(|()| Running::open(COCKPIT));

        let root = theirs.variable("root1");
        let (root, compass) = (theirs.raw(&root), memory(0x600));
        let path = c"CompassWidget_mc".as_ptr();
        call!(0x1_40a1_cc50, (Address, *const Raw, *const c_char) -> Address, compass, &root, path);
        let _ends = Borrowed(compass);

        let mut engine = Engine::default();
        engine.facts.colors = colors;
        engine.facts.present.player.wears_power_armor = true;
        let mut menu =
            (power_armor::kind::<Engine>(|scene, clip| Box::new(Compass::in_cockpit(scene, clip))).open)(&mut engine);
        let mut behavior = hud::kind::<Engine>([]).behavior;
        let show = Message { menu: GameMenu::PowerArmorHud.name(), kind: MessageKind::Show, payload: Payload::None };
        let mut references = References::default();
        let targets: Vec<_> =
            (1..).map(|id| references.add(Reference::object(FormId(id))).unwrap()).take(marks::TARGETS).collect();

        let mut runner = TestRunner::new(cases(1));
        let steps = prop::collection::vec(prop::collection::vec(marks::any_seen(), 0..10), 60);
        let steps = steps.new_tree(&mut runner).unwrap().current();
        let mut times_seen = 0;
        for (number, seen) in steps.iter().enumerate() {
            // It is there in power armor, but not in the Pip-Boy's own mode on a screen without it.
            let modes: &[Mode] = if number % 9 == 8 { &[Mode::PowerArmor, Mode::Pause] } else { &[Mode::PowerArmor] };
            let direction = number as f32 * 0.7 - 20.0;
            let sights = &mut engine.sights;
            (sights.direction, sights.view) = ([direction, 0.3], marks::view(direction));
            // What hides the compass of the HUD does not hide this one.
            (sights.compass.strip.is_shown, sights.is_waiting) = (number % 2 == 0, number % 3 == 0);
            let settings = sights.compass.markers;
            sights.markers = seen.iter().map(|seen| seen.marker(&targets, &settings)).collect();
            objects.tell(sights);
            set(get::<Address>(0x1_45a6_01b0 as Address, 0), 0x15c, hud::modes::shows_cockpit(modes));
            engine.sights.give(&mut engine.facts);
            engine.facts.modes.tell(modes.to_vec());
            engine.facts.present.moment.seconds = 0.033;
            world.set_time(0, 0.033);

            let cursor = &mut Cursor::default();
            let (movie, engine, behavior) = (&mut ours, &mut engine, &mut behavior);
            let reach = &mut Reach { movie, engine, behavior, cursor, open: &[], functions: &[], added: &[] };
            if number == 0 {
                assert_eq!(menu.receive(&show, reach), Reaction::Handled);
            }
            menu.update(0.033, reach);
            ours.advance(0.033, &mut Nobody);

            // `HUDComponentBase::UpdateHUDMode`, if there is another mode, and `HUDCompassBase::UpdateDisplayObject`.
            if number == 0 || number % 9 == 8 || number % 9 == 0 {
                let (list, names) = (memory(0x20), memory(0x20));
                for (index, mode) in modes.iter().enumerate() {
                    set(names, index * 8, name(mode.text()));
                }
                set(list, 0, names);
                set(list, 0x10, modes.len() as u32);
                call!(0x1_40a2_2c10, (Address, Address), compass, list);
            }
            call!(0x1_40a1_bcf0, (Address), compass);
            theirs.advance(0.033, &mut Nobody);

            let (ours, theirs) = (read_all(&mut ours), read_all(&mut theirs));
            assert_eq!(ours.len(), theirs.len(), "{number}");
            for (ours, theirs) in ours.iter().zip(&theirs) {
                assert!(is_same(ours, theirs), "{number}: {ours:?} and {theirs:?}");
            }
            times_seen += u32::from(hud::modes::shows_cockpit(modes) && !seen.is_empty());
        }
        assert!(times_seen > 30);
    });
}

/// How many series are compared. Others can be asked for with `F4_CASES`.
fn count() -> u32 {
    std::env::var("F4_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(16)
}

extern "win64" fn nothing() {}

/// Puts back what other tests may have changed, and checks the names and values of ours.
fn set_usual_settings(game: &Game) -> notifications::Settings {
    let _: (Fading, widgets::Naming, widgets::Recovering) = (game.settings(0), game.settings(0), game.settings(0));
    let _: (widgets::Pointing, Staying) = (game.settings(0), game.settings(0));
    let _: (compass::Strip, compass::Floating) = (game.settings(0), game.settings(0));
    let _: (f4_ui::hud::markers::Settings, crosshair::Settings) = (game.settings(0), game.settings(0));
    // `HUDMenuUtils::InitializeMarkerDistances`
    call!(0x1_40ae_2750, (),);
    news_settings(game, 0)
}

/// Gives the game other settings for what the HUD tells, but for a seed of 0.
fn news_settings(game: &Game, seed: u32) -> notifications::Settings {
    let _: f4_core::formulas::experience::Levels = game.settings(0);
    notifications::Settings {
        messages: game.settings(seed),
        timing: game.settings(seed),
        pauses: game.settings(seed),
        counting: game.settings(seed),
        perks: game.settings(seed),
        subtitles: game.settings(seed),
    }
}
