//! The HUD in its movie: two movies of the same file run side by side in the game's player. The game's own `HUDMenu`
//! works on one, with its parts, and ours on the other.

use std::{
    ffi::{CString, c_char, c_void},
    sync::Arc,
};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_platform::input::controls::Context;
use f4_ui::{
    Calls, Menu, Movie, Object, Reaction, Value,
    buttons::{self, Request, SaveMessage},
    cursor::Cursor,
    hud::{
        self, Host, Hud, Make, Place, Player, Scene, Settings, Widget,
        message::{MeterKind, Order, set_mode},
        meter::{Bar, FlashSounds, Meter, Staying, ValueMeter, percent_left},
        modes::{Mode, Part},
        notifications::{self, Told},
        panel::{Fading, Moment, Panel},
        power_armor::{self, Ammunition, Change, Dial, Gauges, Scales},
        subtitles::{self, Dialogue, Importance, Line, People, Presence},
        values::{Fact, Knows},
        widgets::{
            self, BatteryWarning, Condition, Explosive, ExplosiveKind, ExplosivePointers, Explosives, Face, Flashlight,
            Hit, HitMark, HitPointers, Hits, LightIsOn, Limbs, Location, LowBattery, Stealth, StealthMeter, VaultBoy,
        },
    },
    menu::{Reach, Surface},
    movie::{Input, Nobody},
    names::{GameMenu, Named},
    objects::{self, Clip, color::GameColors},
    stack::{Change as Toggled, Surroundings},
};
use f4_world::{Message, MessageKind, Payload, ReferenceKey};
use proptest::{
    prelude::*,
    test_runner::{TestCaseError, TestRunner},
};

use super::{
    cases,
    models::{self, Event, Models, any_event},
    orders,
    player::{Raw, Replaced, Running, original},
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
    settings: Settings,
    staying: Staying,
    scales: Scales,
    moment: Moment,
    player: Player,
    is_loading: bool,
    colors: GameColors,
    sounds: Vec<String>,
    modes: Fact<Vec<Mode>>,
    /// How often the HUD told its modes.
    times_told: u64,
    watch: hud::values::Watch<Vec<Mode>>,
    life: (f32, f32),
    /// What is new beside the meter. The length of the text says the rest.
    label: Option<&'static str>,
    stealth: Fact<Stealth>,
    condition: Fact<Condition>,
    light: Fact<LightIsOn>,
    low_battery: Fact<LowBattery>,
    explosives: Fact<Explosives>,
    hits: Fact<Hits>,
    ammunition: Fact<Ammunition>,
    told: Told,
    is_console_open: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            settings: Settings {
                fading: Fading::default(),
                naming: widgets::Naming::default(),
                recovering: widgets::Recovering::default(),
                pointing: widgets::Pointing::default(),
                no_power: "No Power. Hold [Activate] to Exit.".into(),
            },
            staying: Staying::default(),
            scales: Scales::default(),
            moment: Moment::default(),
            player: Player { can_move: true, ..Player::default() },
            is_loading: false,
            colors: GameColors::default(),
            sounds: Vec::new(),
            modes: Fact::default(),
            times_told: 0,
            watch: hud::values::Watch::default(),
            life: (0.0, 0.0),
            label: None,
            stealth: Fact::default(),
            condition: Fact::default(),
            light: Fact::default(),
            low_battery: Fact::default(),
            explosives: Fact::default(),
            hits: Fact::default(),
            ammunition: Fact::default(),
            told: Told::default(),
            is_console_open: false,
        }
    }
}

impl Engine {
    pub fn modes(&self) -> &[Mode] {
        self.modes.get().map_or(&[], Vec::as_slice)
    }

    /// Takes the sounds that were played since this was last asked.
    pub fn take_sounds(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sounds)
    }

    /// How many times modes were told until now, if this is asked after each change.
    pub fn modes_told(&mut self) -> u64 {
        self.times_told += u64::from(self.watch.news(&self.modes).is_some());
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
        &self.colors
    }
}

impl power_armor::Host for Engine {
    fn gauges(&self) -> Gauges {
        Gauges::default()
    }

    fn scales(&self) -> &Scales {
        &self.scales
    }

    fn wears_power_armor(&self) -> bool {
        false
    }

    fn is_first_person(&self) -> bool {
        false
    }

    fn load_cockpit(&mut self) -> bool {
        false
    }

    fn turn(&mut self, _: &[(Dial, f32)]) {}

    fn change_cockpit(&mut self, _: Change) {}
}

impl Host for Engine {
    fn moment(&self) -> Moment {
        self.moment
    }

    fn settings(&self) -> &Settings {
        &self.settings
    }

    fn player(&self) -> Player {
        self.player
    }

    fn modes(&mut self) -> &mut Fact<Vec<Mode>> {
        &mut self.modes
    }

    fn button_text(&self, action: Name) -> String {
        format!("[{action}]")
    }

    fn stop_commanding(&mut self) {}

    fn hud_opened(&mut self) {}
}

impl notifications::Host for Engine {
    fn told(&mut self) -> &mut Told {
        &mut self.told
    }

    fn play_form(&mut self, sound: FormId) {
        self.sounds.push(format!("the sound {}", sound.0));
    }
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

macro_rules! knows {
    ($($type:ty: $field:ident),*) => {$(
        impl Knows<$type> for Engine {
            fn fact(&self) -> &Fact<$type> {
                &self.$field
            }
        }
    )*};
}
knows!(Stealth: stealth, Condition: condition, LightIsOn: light, LowBattery: low_battery, Explosives: explosives, Hits: hits,
    Ammunition: ammunition
);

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
        let open = [(engine.is_loading, GameMenu::Loading), (engine.is_console_open, GameMenu::Console)];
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

/// The meter of the player's health as the next slice may make it, to have one that blinks.
struct Life(ValueMeter);

impl Life {
    fn new(scene: &mut Scene<'_, '_, Engine>, clip: Clip) -> Self {
        let panel = scene.panel(clip, Part::HealthMeter);
        let (colors, staying) = (scene.colors, scene.reach.engine.staying);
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

    fn call(&mut self, function: &str, scene: &mut Scene<'_, '_, Engine>) {
        let sound = self.0.call(function, &scene.now);
        scene.play(sound);
    }
}

/// The parts that are compared, not in their order.
fn parts() -> Vec<(Place, Make<Engine>)> {
    let mut parts: Vec<(Place, Make<Engine>)> = vec![
        (Place::HealthMeter, |scene, clip| Box::new(Life::new(scene, clip))),
        (Place::BatteryWarning, |scene, clip| Box::new(BatteryWarning::new(scene, clip))),
        (Place::StealthMeter, |scene, clip| Box::new(StealthMeter::new(scene, clip))),
        (Place::VaultBoyCondition, |scene, clip| Box::new(VaultBoy::new(scene, clip))),
        (Place::Explosives, |scene, clip| Box::new(ExplosivePointers::new(scene, clip))),
        (Place::DirectionalHits, |scene, clip| Box::new(HitPointers::new(scene, clip))),
        (Place::HitIndicator, |scene, clip| Box::new(HitMark::new(scene, clip))),
        (Place::LocationText, |scene, clip| Box::new(Location::new(scene, clip))),
        (Place::Flashlight, |scene, clip| Box::new(Flashlight::new(scene, clip))),
    ];
    parts.extend(notifications::parts());
    parts
}

/// The game's `HUDMenu` with the same parts.
struct Theirs {
    menu: Address,
    /// The `ActorValueInfo` of the meter.
    value: Address,
    meter: Address,
    movie: Running,
}

impl Theirs {
    /// `HUDMenu::AddHUDObject` for the parts before the meter, and for those behind it.
    const BEFORE: [(usize, Place); 11] = [
        (0x1_4128_0150, Place::QuestVaultBoy),
        (0x1_4127_fa70, Place::ObjectiveUpdates),
        (0x1_4127_fff0, Place::QuestUpdates),
        (0x1_4128_09b0, Place::TutorialText),
        (0x1_4127_f910, Place::Messages),
        (0x1_4128_06d0, Place::StealthMeter),
        (0x1_4127_e580, Place::VaultBoyCondition),
        (0x1_4127_e2a0, Place::Explosives),
        (0x1_4127_e120, Place::DirectionalHits),
        (0x1_4127_e420, Place::HitIndicator),
        (0x1_4127_f780, Place::LocationText),
    ];
    const BEHIND: [(usize, Place); 4] = [
        (0x1_4128_0850, Place::Subtitles),
        (0x1_4127_fbd0, Place::PerkVaultBoy),
        (0x1_4127_f4a0, Place::Flashlight),
        (0x1_4127_fe90, Place::BatteryWarning),
    ];

    fn new(mut movie: Running, world: &mut World) -> Self {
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
        let add = |parts: &[(usize, Place)]| {
            for (address, place) in parts {
                let path = CString::new(place.text()).unwrap();
                // The game keeps the text for as long as it is open.
                call!(*address, (Address, *const c_char), menu, path.into_raw());
            }
        };
        add(&Self::BEFORE);

        let (value, meter) = (memory(0x190), memory(0x410));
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
        add(&Self::BEHIND);
        Self { menu, value, meter, movie }
    }

    /// A part of it, by its number.
    fn part(&self, place: Place) -> Address {
        let parts = Self::BEFORE.iter().map(|(_, place)| *place).chain([Place::HealthMeter]);
        let mut parts = parts.chain(Self::BEHIND.iter().map(|(_, place)| *place));
        get(self.menu, 0xf8 + parts.position(|other| other == place).unwrap() * 8)
    }

    /// Calls `OnEventReceived` of what listens to a value.
    fn tell(&self, place: Place, offset: usize, receive: usize, event: Address) {
        call!(receive, (Address, Address), self.part(place).wrapping_byte_add(offset), event);
    }
}

impl Drop for Theirs {
    fn drop(&mut self) {
        let count: u32 = get(self.menu, 0x1f8);
        for index in (0..count as usize).rev() {
            let part: Address = get(self.menu, 0xf8 + index * 8);
            let destroy: usize = get(get(part, 0), 0);
            // Only the meter was not made by the game.
            let frees = u32::from(part != self.meter);
            call!(destroy, (Address, u32) -> Address, part, frees);
        }
        call!(0x1_420f_16d0, (Address), get::<Address>(self.menu, 0x88));
    }
}

/// Something that happens to both.
#[derive(Clone, Debug)]
enum Step {
    Order(Order),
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
    /// Something that the HUD tells.
    News(Event),
    /// Who says something, and what.
    Subtitle(Option<(&'static str, &'static str)>),
    Console(bool),
    /// So many frames pass, each with so many milliseconds.
    Wait(u32, u32),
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

fn any_step() -> impl Strategy<Value = Step> {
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
        2 => (-10.0..100.0_f32, -60.0..=0.0_f32).prop_map(|(value, damage)| Step::Life(value, damage)),
        1 => prop::bool::weighted(0.3).prop_map(Step::Die),
        1 => any_colors().prop_map(Step::Recolor),
        1 => prop::sample::select(vec!["HP", "Health", "LEBEN", ""]).prop_map(Step::Label),
        10 => any_event().prop_map(Step::News),
        3 => prop::option::weighted(0.8, any_subtitle()).prop_map(Step::Subtitle),
        1 => prop::bool::weighted(0.3).prop_map(Step::Console),
        6 => (1..12_u32, prop::sample::select(vec![0, 7, 33, 120, 1250])).prop_map(|(count, each)| Step::Wait(count, each)),
    ]
}

/// It does not fit without smaller letters.
const LONG_TEXT: &str = "I told you that I would be back before the sun goes down, and that somebody has to look after the \
         water while I am away, but of course nobody listens to me. Nobody ever does. So now there is no water, the \
         brahmin are gone, and the raiders know where we live. Do you have any idea what that means for all of us? ";

/// Short ones, long ones, and some for which letters have to be smaller.
fn any_subtitle() -> impl Strategy<Value = (&'static str, &'static str)> {
    static LONGER: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| LONG_TEXT.repeat(3));
    let speaker = prop::sample::select(vec!["Preston Garvey", "Codsworth"]);
    (speaker, 0..5_usize).prop_map(|(speaker, text)| {
        (speaker, ["War never changes.", "Hello.", &LONG_TEXT[..190], LONG_TEXT, LONGER.as_str()][text])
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
    /// They outlive the HUD, as in the game.
    models: Models,
    world: World,
}

impl Both {
    fn new(given: &Given, colors: &GameColors, settings: notifications::Settings) -> Self {
        let mut world = World::new(given.clone());
        let mut engine = Engine { colors: *colors, is_loading: given.is_loading, ..Engine::default() };
        // One setting of the game is for both.
        engine.settings.naming.stays = settings.timing.place;
        engine.told.settings = settings;
        engine.player = Player {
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
        set_colors(colors);
        let mut ours = Ours::new(parts(), engine);
        assert_eq!(ours.receive(&mut our_movie, MessageKind::Show), Reaction::Handled);
        let models = Models::new();
        let theirs = Theirs::new(their_movie, &mut world);
        // `HUDMenu::InitializeHUD`
        call!(0x1_4127_9470, (Address), theirs.menu);
        let our_news = models::Ours::default();
        let mut both = Self { ours, our_news, our_movie, theirs, models, world };
        // In the game, whoever knows a value is there first, and answers at once that there is none yet.
        for step in [Step::Condition(None), Step::Light(None), Step::Explosives(None), Step::Hits(None)] {
            both.tell(&step);
        }
        // Until the first frame, our subtitles have the color of the HUD.
        both.frame(33);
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
            prop_assert_eq!(self.our_news.shown(&self.ours.engine.told), self.models.shown(), "in {:?}", step);
            prop_assert_eq!(self.ours.engine.take_sounds(), take_sounds(), "in {:?}", step);
            prop_assert_eq!(self.told_to_others(), self.told_to_others_by_theirs(), "in {:?}", step);
        }
        Ok(())
    }

    /// Lets both know what is new, before the next frame.
    fn tell(&mut self, step: &Step) {
        let Self { ours, our_movie, theirs, world, .. } = self;
        let engine = &mut ours.engine;
        match step {
            Step::Order(order) => {
                let reaction = ours.take(our_movie, &order.clone().into());
                assert_eq!(orders::give(theirs.menu, 0, Some(orders::data_of(order))), reaction);
            }
            Step::Stealth(stealth) => {
                orders::give(theirs.menu, 0, Some(stealth_data(stealth.as_ref())));
                match stealth {
                    Some(stealth) => engine.stealth.tell(stealth.clone()),
                    None => engine.stealth.clear(),
                }
            }
            Step::Condition(condition) => {
                let event = memory(0x10);
                match condition {
                    Some(Condition { limbs, face }) => {
                        set(event, 0, [limbs.bits(), face.bits()]);
                        set(event, 8, true);
                        engine.condition.tell(Condition { limbs: *limbs, face: *face });
                    }
                    None => engine.condition.clear(),
                }
                theirs.tell(Place::VaultBoyCondition, 0x148, 0x1_40b3_7610, event);
            }
            Step::Light(light) => {
                let event = memory(0x10);
                match light {
                    Some(LightIsOn(is_on)) => {
                        set(event, 0, [*is_on, true]);
                        engine.light.tell(LightIsOn(*is_on));
                    }
                    None => engine.light.clear(),
                }
                theirs.tell(Place::Flashlight, 0xf8, 0x1_4128_74e0, event);
            }
            Step::LowBattery(is_low) => {
                engine.low_battery.tell(LowBattery(*is_low));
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
                    Some(explosives) => engine.explosives.tell(explosives.clone()),
                    None => engine.explosives.clear(),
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
                    Some(hits) => engine.hits.tell(hits.clone()),
                    None => engine.hits.clear(),
                }
            }
            Step::Life(value, damage) => {
                engine.life = (*value, *damage);
                let info = theirs.value as usize;
                world.change(|given| _ = given.values.insert(info, (*value, *damage)));
            }
            Step::Die(is_dead) => {
                engine.moment.player_is_dead = *is_dead;
                world.change(|given| given.is_dead = *is_dead);
            }
            Step::Recolor(colors) => {
                engine.colors = *colors;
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
            Step::Wait(..) => {}
        }
    }

    /// As [`Self::tell`], for what the HUD tells.
    fn tell_news(&mut self, step: &Step) {
        let Self { ours, our_news, theirs, models, world, .. } = self;
        let engine = &mut ours.engine;
        match step {
            Step::News(event) => {
                our_news.tell(event, &mut engine.told, &engine.moment);
                models.tell(event);
                if let Event::Featured(is_featured) = event {
                    set(theirs.part(Place::Messages), 0x1d0, [*is_featured, true]);
                }
            }
            Step::Subtitle(subtitle) => {
                let reading = subtitles::Reading { general: true, ..Default::default() };
                engine.told.subtitles.clear();
                let part = theirs.part(Place::Subtitles);
                set(part, 0x270, subtitle.is_some());
                set(part, 0x278, true);
                if let Some((speaker, text)) = *subtitle {
                    let speaker_key = ReferenceKey::default();
                    let importance = Importance::Usual;
                    let line = Line { speaker: speaker_key, text: text.into(), importance, named_after: None };
                    engine.told.subtitles.add(line, Dialogue::None, &reading);
                    engine.told.subtitles.update(false, &reading, &Near(speaker));
                    set(part, 0x260, [speaker, text].map(world::exact_name));
                }
            }
            Step::Console(is_open) => {
                engine.is_console_open = *is_open;
                world.change(|given| given.is_console_open = *is_open);
            }
            _ => {}
        }
    }

    fn frame(&mut self, milliseconds: u32) {
        let Self { ours, our_news, our_movie, theirs, models, world } = self;
        let seconds = milliseconds as f32 / 1000.0;
        let moment = &mut ours.engine.moment;
        moment.milliseconds += u64::from(milliseconds);
        moment.seconds = seconds;
        world.set_time(moment.milliseconds, seconds);

        let Engine { told, moment, modes, is_console_open, sounds, .. } = &mut ours.engine;
        let modes = modes.get().map_or(&[][..], Vec::as_slice);
        sounds.extend(our_news.update(told, moment, modes, *is_console_open).iter().map(Name::to_string));
        models.update();

        ours.with_reach(our_movie, |hud, reach| hud.update(seconds, reach));
        our_movie.advance(seconds, ours);
        // `HUDMenu::UpdateHUD`
        call!(0x1_4127_9010, (Address), theirs.menu);
        theirs.movie.advance(seconds, &mut Nobody);
    }

    /// What other parts of the HUD have to know: whether objectives are where experience would be, and whether the
    /// subtitle is long or wide.
    fn told_to_others(&self) -> [bool; 3] {
        let Told { notifications, subtitles, .. } = &self.ours.engine.told;
        [notifications.hides_experience(), subtitles.is_long(), subtitles.is_wide()]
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
    const NAMES: [&str; 15] = [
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
                // What has no name gets one when it is first asked for.
                let name = if name.starts_with("instance") { "?" } else { &*name };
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
    settings: &notifications::Settings,
    steps: &[Step],
) -> Result<(), TestCaseError> {
    let mut both = Both::new(given, colors, settings.clone());
    let different = both.differences();
    prop_assert!(different.is_empty(), "at the beginning: {different:#?}");
    prop_assert_eq!(both.ours.engine.modes(), orders::modes(both.theirs.menu));
    take_sounds();
    for step in steps {
        both.step(step)?;
        let different = both.differences();
        prop_assert!(different.is_empty(), "after {step:?}: {different:#?}");
    }
    Ok(())
}

/// Series for what is rare by chance.
fn chosen_steps() -> [Vec<Step>; 7] {
    let note = |text, comes_once| Step::News(Event::Note { text, sound: None, comes_once, is_warning: true });
    let heavy = || note("Too heavy", true);
    let words = |text| Step::Subtitle(Some(("Codsworth", text)));
    let flash = || Step::Order(Order::FlashMeter(LIFE));
    let arrive = |place: &str| Step::Order(Order::ShowLocation(place.into()));
    let hits = Step::Hits(Some(Hits(vec![Hit { angle: 1.0, is_new: true }])));
    [
        // A bar blinks until it is done, and then once more.
        vec![Step::Life(50.0, -50.0), flash(), Step::Wait(100, 33), flash(), Step::Wait(20, 33)],
        // The player dies and lives again.
        vec![Step::Life(50.0, -50.0), hits, Step::Die(true), Step::Wait(9, 33), Step::Die(false), Step::Wait(9, 33)],
        // A meter goes in just the frame in which its time is over.
        vec![Step::Life(50.0, -50.0), Step::Wait(4, 1250), Step::Wait(1, 0), Step::Wait(3, 33)],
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
    let values = (player, any_colors(), prop::collection::vec(any_step(), 1..30));
    let mut game = game();
    let settings = set_usual_settings(&game);
    let _stand_ins = (stand_ins(&mut game), models::stand_ins(&mut game));
    // The cockpit has a test of its own.
    // SAFETY: `PowerArmorGeometry::UpdatePowerArmorHUD` has one argument, and nobody looks for what it does.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_4127_a3e0, nothing as *const c_void)]) };
    game.with_scaleform(files(), |_| {
        for steps in chosen_steps() {
            let result = compare(&Given::default(), &GameColors::default(), &settings, &steps);
            result.unwrap_or_else(|failure| panic!("{failure}"));
        }
        let mut runner = TestRunner::new(cases(count()));
        let result = runner.run(&values, |(given, colors, steps)| compare(&given, &colors, &settings, &steps));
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
    let _stand_ins = (stand_ins(&mut game), models::stand_ins(&mut game));
    // SAFETY: as above.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_4127_a3e0, nothing as *const c_void)]) };
    // The first ones have the usual settings. Nobody fades backwards: then the original never lets a picture go.
    let seeds: Vec<_> = (0..).filter(|seed| news_settings(&game, *seed).timing.fade_speed > 0.0).take(4).collect();
    for seed in seeds {
        let settings = news_settings(&game, seed);
        game.with_scaleform(files(), |_| {
            let mut runner = TestRunner::new(cases(count().div_ceil(8)));
            let result = runner.run(&prop::collection::vec(news_step(), 20..60), |steps| {
                compare(&Given::default(), &GameColors::default(), &settings, &steps)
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
            engine.modes.update(modes.to_vec());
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

/// How many series are compared. Others can be asked for with `F4_CASES`.
fn count() -> u32 {
    std::env::var("F4_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(40)
}

extern "win64" fn nothing() {}

/// Puts back what other tests may have changed, and checks the names and values of ours.
fn set_usual_settings(game: &Game) -> notifications::Settings {
    let _: (Fading, widgets::Naming, widgets::Recovering) = (game.settings(0), game.settings(0), game.settings(0));
    let _: (widgets::Pointing, Staying) = (game.settings(0), game.settings(0));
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
