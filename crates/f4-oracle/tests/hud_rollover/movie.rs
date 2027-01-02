//! Both parts in the HUD's movie, in the game's own player: the game's objects and the port's, on two movies of one file.

use std::{
    ffi::{CString, c_char, c_void},
    sync::Arc,
};

use f4_core::{name::Name, random::Random};
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_platform::input::controls::Context;
use f4_ui::{
    Calls, Movie, Value,
    buttons::{self, Icons, Request, SaveMessage},
    cursor::Cursor,
    hud::{
        self, Hud, Make, Place, Player, Scene, Settings, Widget,
        crosshair::IsCrime,
        modes::Mode,
        panel::{Fading, Moment, Panel},
        power_armor::{self, Ammunition, Change, Dial, Gauges, Scales},
        quick_container::{self, Contents, Kind, QuickContainer},
        rollover::{self, Prompt, Remapped, Rollover},
        values::{Fact, Knows},
        widgets::{self, LightIsOn},
    },
    items::shown::{Pages, Shown, Wearing},
    menu::Reach,
    movie::Nobody,
    names::{GameMenu, Named},
    objects::{self, color::GameColors},
    stack::{Change as Told, Surroundings},
};
use f4_world::{Message, MessageKind, Payload, ReferenceKey};

use super::{
    cases, once_in, one_of,
    player::{Raw, Replaced, Running},
    world::{Address, Given, World, call, exact_name, get, memory, name, set, stand_ins, text},
};

const HUD: &str = r"Interface\HUDMenu.swf";

/// Our game, as far as these parts ask it.
struct Engine {
    messages: Vec<Message>,
    settings: Settings,
    scales: Scales,
    list: quick_container::Settings,
    moment: Moment,
    colors: GameColors,
    modes: Fact<Vec<Mode>>,
    prompt: Fact<Prompt>,
    is_crime: Fact<IsCrime>,
    contents: Fact<Contents>,
    remapped: Fact<Remapped>,
    ammunition: Fact<Ammunition>,
    light: Fact<LightIsOn>,
    /// How the player has changed the buttons.
    keys: u32,
    /// Whether there is something dark behind the lines of the list.
    is_shaded: bool,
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

    fn tell(&mut self, _: Told) {}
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

    fn play_sound(&mut self, _: Name) {}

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

impl hud::Host for Engine {
    fn moment(&self) -> Moment {
        self.moment
    }

    fn settings(&self) -> &Settings {
        &self.settings
    }

    fn player(&self) -> Player {
        Player { can_move: true, ..Player::default() }
    }

    fn modes(&mut self) -> &mut Fact<Vec<Mode>> {
        &mut self.modes
    }

    fn button_text(&self, action: Name) -> String {
        action.to_string()
    }

    fn stop_commanding(&mut self) {}

    fn hud_opened(&mut self) {}
}

impl rollover::Host for Engine {
    fn icons(&self, action: Name) -> Icons {
        let [key, gamepad] = button_names(&action, self.keys).map(Arc::<str>::from);
        Icons { key, play_station: gamepad.clone(), xbox: gamepad }
    }
}

impl quick_container::Host for Engine {
    fn quick_container(&self) -> &quick_container::Settings {
        &self.list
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
knows!(Prompt: prompt, IsCrime: is_crime, Contents: contents, Remapped: remapped, Ammunition: ammunition, LightIsOn: light);

/// What the key and the button of a gamepad for an action are called.
fn button_names(action: &str, keys: u32) -> [String; 2] {
    let place = ["Activate", "ReadyWeapon", "Jump"].iter().position(|known| *known == action).expect("a known action");
    let place = (place + keys as usize) % 3;
    let (key, button) = (["E", "R", "T"][place], ["Xenon_A", "Xenon_X", "Xenon_Y"][place]);
    [key.to_owned(), button.to_owned()]
}

static KEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// `UIUtils::GetAllButtonsForUserEvent`
extern "win64" fn find_buttons(action: Address, key: Address, gamepad: Address) {
    let keys = KEYS.load(std::sync::atomic::Ordering::Relaxed);
    for (into, name) in [key, gamepad].into_iter().zip(button_names(&text(get(action, 0)), keys)) {
        set(into, 0, exact_name(&name));
    }
}

/// Our list, which says what is behind its lines.
#[derive(Debug)]
struct Watched(QuickContainer);

impl Watched {
    /// The place of the brackets among the parts of the list.
    const BRACKETS: usize = 1;
}

impl Widget<Engine> for Watched {
    fn panel(&mut self) -> &mut Panel {
        Widget::<Engine>::panel(&mut self.0)
    }

    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        Widget::<Engine>::recolor(&mut self.0, movie, colors);
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, Engine>) {
        self.0.update(scene);
        scene.reach.engine.is_shaded = self.panel().colored.parts[Self::BRACKETS].backdrop().is_some();
    }
}

/// Our HUD with its game.
struct Ours {
    hud: Hud<Engine>,
    engine: Engine,
}

impl Ours {
    fn with_reach<R>(
        &mut self,
        movie: &mut dyn Movie,
        work: impl FnOnce(&mut Hud<Engine>, &mut Reach<'_, Engine>) -> R,
    ) -> R {
        let Self { hud, engine } = self;
        let mut behavior = hud::kind::<Engine>([]).behavior;
        let cursor = &mut Cursor::default();
        let reach =
            &mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] };
        work(hud, reach)
    }
}

impl Calls for Ours {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        use f4_ui::Menu;
        self.with_reach(movie, |hud, reach| hud.call(function, arguments, reach))
    }
}

/// The game's `HUDMenu` with the same parts.
struct Theirs {
    menu: Address,
    movie: Running,
}

impl Theirs {
    /// `HUDMenu::AddHUDObject` for both.
    const PARTS: [(usize, Place); 2] = [(0x1_4128_0570, Place::Rollover), (0x1_4128_02b0, Place::QuickContainer)];
    /// How many parts the menu has, and where they are.
    const COUNT: usize = 0x1f8;
    const LIST: usize = 0xf8;

    fn new(mut movie: Running, world: &mut World) -> Self {
        /// Where the `PowerArmorGeometry` is, of which the HUD changes the modes.
        const COCKPIT: usize = 0x1_45a6_01b0;
        let cockpit = memory(0x180);
        let modes = call!(0x1_40a4_f9f0, () -> Address,);
        call!(0x1_40a4_eef0, (Address, Address) -> Address, cockpit.wrapping_byte_add(0x140), modes);
        world.set_global(COCKPIT, cockpit as u64);

        let menu = memory(0x220);
        set(menu, 0xf0, 0x8000_0000_u32);
        let root = movie.variable("root1");
        let root = movie.raw(&root);
        let target = memory(0xb0);
        call!(0x1_420f_1770, (Address, *const Raw) -> Address, target, &root);
        set(menu, 0x88, target);
        for (address, place) in Self::PARTS {
            // The game keeps the text for as long as it is open.
            let path = CString::new(place.text()).unwrap();
            call!(address, (Address, *const c_char), menu, path.into_raw());
        }
        // `HUDMenu::InitializeHUD`
        call!(0x1_4127_9470, (Address), menu);
        Self { menu, movie }
    }

    fn part(&self, index: usize) -> Address {
        get(self.menu, Self::LIST + index * 8)
    }

    /// Whether there is something dark behind the lines of the list.
    fn is_shaded(&self) -> bool {
        const BRACKETS: usize = 0x1a8;
        let [flags, backdrop] = [0x8c, 0xac].map(|place| get::<u32>(self.part(1), BRACKETS + place));
        // It can be switched on without a backdrop, which the movies of some mods do not ask for.
        flags & 1 != 0 && backdrop != 0
    }

    /// Calls `OnEventReceived` of what a part listens with.
    fn tell(&self, part: usize, offset: usize, receive: usize, event: Address) {
        call!(receive, (Address, Address), self.part(part).wrapping_byte_add(offset), event);
    }
}

impl Drop for Theirs {
    fn drop(&mut self) {
        for index in (0..get::<u32>(self.menu, Self::COUNT) as usize).rev() {
            let part = self.part(index);
            let destroy: usize = get(get(part, 0), 0);
            call!(destroy, (Address, u32) -> Address, part, 1);
        }
        call!(0x1_420f_16d0, (Address), get::<Address>(self.menu, 0x88));
    }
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

fn some_colors(random: &mut Random) -> GameColors {
    let mut color = || [(); 3].map(|()| random.below(256) as f32 / 255.0);
    GameColors {
        hud: color(),
        chosen: color(),
        power_armor: color(),
        warning: color(),
        other_warning: color(),
        hud_background: color(),
        chosen_background: color(),
        power_armor_background: color(),
    }
}

const TEXTS: [&str; 7] = [
    "Take",
    "",
    "Unlock\n[Requires Key]",
    "$TAKE",
    "Cap\u{e9}",
    "A very long name of something",
    "<b>Bold</b> &amp; old",
];

/// A `ShowRolloverParameters`, or none.
fn prompt_event(prompt: Option<&Prompt>) -> Address {
    let event = memory(0x40);
    if let Some(prompt) = prompt {
        set(event, 0, [&prompt.name, &prompt.button, &prompt.second_button].map(|text| name(text)));
        let Prompt { is_enabled, is_second_enabled, is_holotape, is_legendary, is_tagged, .. } = *prompt;
        set(event, 0x18, [is_enabled, is_second_enabled, is_holotape, is_legendary, is_tagged]);
        set(event, 0x28, true);
    }
    event
}

/// A prompt whose words the game does not know in another spelling.
fn some_prompt(random: &mut Random) -> Prompt {
    let mut text = || one_of(&TEXTS, random).to_owned();
    let [name, button, second_button] = [text(), text(), text()];
    Prompt {
        name,
        button,
        second_button,
        is_enabled: once_in(2, random),
        is_second_enabled: once_in(2, random),
        is_holotape: once_in(2, random),
        is_legendary: once_in(2, random),
        is_tagged: once_in(2, random),
    }
}

fn some_contents(key: ReferenceKey, random: &mut Random) -> Contents {
    let count = random.below(6) as usize;
    let kind = one_of(&Kind::ALL, random);
    let wearing = [Wearing::No, Wearing::Worn, Wearing::RightHand];
    let lines: Vec<_> = (0..count)
        .map(|_| Shown {
            name: one_of(&TEXTS, random).to_owned(),
            count: random.below(4),
            wearing: one_of(&wearing, random),
            pages: one_of(&[Pages::WEAPONS, Pages::JUNK | Pages::FAVORITES], random),
            is_favorite: once_in(2, random),
            is_legendary: once_in(2, random),
            is_tagged: once_in(2, random),
            is_better: once_in(2, random),
        })
        .collect();
    Contents {
        container: key,
        inventory: key,
        name: one_of(&TEXTS, random).into(),
        button: kind.button(),
        perk_button: one_of(&["", "Hotwire"], random).into(),
        chosen: (count > 0 && !once_in(5, random)).then(|| random.below(count as u32) as usize),
        kind,
        lines,
        is_perk_enabled: once_in(2, random),
        is_enabled: once_in(2, random),
        is_menu_enabled: once_in(2, random),
        is_new: once_in(3, random),
        fits_anew: once_in(3, random),
        is_locked: false,
        has_dropped: false,
        is_used: false,
    }
}

/// A `QuickContainerStateData`, or none.
fn contents_event(contents: Option<&Contents>) -> Address {
    const INLINE: u32 = 1 << 31;
    let event = memory(0xd0);
    set(event, 0, INLINE);
    let Some(contents) = contents else { return event };
    for (place, shown) in contents.lines.iter().enumerate() {
        let item = event.wrapping_byte_add(8 + place * 0x18);
        set(item, 0, exact_name(&shown.name));
        set(item, 8, [shown.count, shown.wearing as u32, shown.pages.bits()]);
        set(item, 0x14, [shown.is_legendary, shown.is_favorite, shown.is_tagged, shown.is_better]);
    }
    set(event, 0x80, contents.lines.len() as u32);
    set(event, 0x90, exact_name(contents.button));
    set(event, 0x98, name(&contents.name));
    set(event, 0xa0, exact_name(&contents.perk_button));
    set(event, 0xa8, contents.chosen.map_or(-1, |line| line as i32));
    set(event, 0xac, Kind::ALL.iter().position(|kind| *kind == contents.kind).unwrap() as u32);
    let Contents { is_perk_enabled, is_new, is_enabled, is_menu_enabled, fits_anew, .. } = *contents;
    set(event, 0xb0, [is_perk_enabled, is_new, false, false, is_enabled, is_menu_enabled, fits_anew, false]);
    set(event, 0xb8, true);
    event
}

/// Both, and the world around them.
struct Both {
    ours: Ours,
    our_movie: Running,
    theirs: Theirs,
    world: World,
}

impl Both {
    /// Where the setting `bAutoSizeQuickContainer` has its value.
    const FITS_ALWAYS: usize = 0x1_4377_2a38;

    fn new(random: &mut Random) -> Self {
        let mut world = World::new(Given::default());
        let colors = some_colors(random);
        let fits_always = once_in(3, random);
        world.set_global(Self::FITS_ALWAYS, u64::from(fits_always));
        KEYS.store(0, std::sync::atomic::Ordering::Relaxed);
        let engine = Engine {
            messages: Vec::new(),
            settings: Settings {
                fading: Fading::default(),
                naming: widgets::Naming::default(),
                recovering: widgets::Recovering::default(),
                pointing: widgets::Pointing::default(),
                no_power: "".into(),
            },
            scales: Scales::default(),
            list: quick_container::Settings { fits_always, ..quick_container::Settings::default() },
            moment: Moment::default(),
            colors,
            modes: Fact::default(),
            prompt: Fact::default(),
            is_crime: Fact::default(),
            contents: Fact::default(),
            remapped: Fact::default(),
            ammunition: Fact::default(),
            light: Fact::default(),
            keys: 0,
            is_shaded: false,
        };
        let [mut our_movie, their_movie] = [(); 2].map(|()| {
            let mut movie = Running::open(HUD);
            for _ in 0..5 {
                movie.advance(1.0 / 30.0, &mut Nobody);
            }
            movie
        });
        set_colors(&colors);
        let parts: [(Place, Make<Engine>); 2] = [
            (Place::QuickContainer, |scene, clip| Box::new(Watched(QuickContainer::new(scene, clip)))),
            (Place::Rollover, |scene, clip| Box::new(Rollover::new(scene, clip))),
        ];
        let mut ours = Ours { hud: Hud::new(parts), engine };
        let show = Message { menu: GameMenu::Hud.name(), kind: MessageKind::Show, payload: Payload::None };
        ours.with_reach(&mut our_movie, |hud, reach| {
            use f4_ui::Menu;
            hud.receive(&show, reach)
        });
        let theirs = Theirs::new(their_movie, &mut world);
        let both = Self { ours, our_movie, theirs, world };
        // In the game, whoever knows a value is there first, and answers at once that there is none yet.
        both.theirs.tell(0, 0x510, 0x1_40ab_5240, prompt_event(None));
        both.theirs.tell(1, 0x708, 0x1_40a8_e940, contents_event(None));
        both
    }

    /// Something is new, and says what.
    fn change(&mut self, key: ReferenceKey, random: &mut Random) -> String {
        let Self { ours: Ours { engine, .. }, theirs, .. } = self;
        match random.below(9) {
            0..=2 => {
                let prompt = (!once_in(4, random)).then(|| some_prompt(random));
                theirs.tell(0, 0x510, 0x1_40ab_5240, prompt_event(prompt.as_ref()));
                let what = format!("{prompt:?}");
                match prompt {
                    Some(prompt) => engine.prompt.tell(prompt),
                    None => engine.prompt.clear(),
                }
                what
            }
            3 => {
                let is_crime = (!once_in(4, random)).then(|| once_in(2, random));
                let event = memory(0x10);
                set(event, 0, [is_crime == Some(true), is_crime.is_some()]);
                theirs.tell(0, 0x558, 0x1_40a2_6540, event);
                match is_crime {
                    Some(is) => engine.is_crime.tell(IsCrime(is)),
                    None => engine.is_crime.clear(),
                }
                format!("a crime: {is_crime:?}")
            }
            4..=6 => {
                let contents = (!once_in(4, random)).then(|| some_contents(key, random));
                theirs.tell(1, 0x708, 0x1_40a8_e940, contents_event(contents.as_ref()));
                let what = format!("{contents:?}");
                match contents {
                    Some(contents) => engine.contents.tell(contents),
                    None => engine.contents.clear(),
                }
                what
            }
            7 => {
                engine.keys = random.below(3);
                KEYS.store(engine.keys, std::sync::atomic::Ordering::Relaxed);
                engine.remapped.tell(Remapped);
                let event = memory(0x10);
                set(event, 0, [true, true]);
                theirs.tell(0, 0x570, 0x1_40a8_e8a0, event);
                theirs.tell(1, 0x7e0, 0x1_40a8_e8a0, event);
                format!("other keys: {}", engine.keys)
            }
            _ => {
                engine.colors = some_colors(random);
                set_colors(&engine.colors);
                "other colors".to_owned()
            }
        }
    }

    fn frame(&mut self, milliseconds: u32) {
        use f4_ui::Menu;
        let Self { ours, our_movie, theirs, world } = self;
        let seconds = milliseconds as f32 / 1000.0;
        let moment = &mut ours.engine.moment;
        moment.milliseconds += u64::from(milliseconds);
        moment.seconds = seconds;
        world.set_time(moment.milliseconds, seconds);
        ours.with_reach(our_movie, |hud, reach| hud.update(seconds, reach));
        our_movie.advance(seconds, ours);
        // `HUDMenu::UpdateHUD`
        call!(0x1_4127_9010, (Address), theirs.menu);
        theirs.movie.advance(seconds, &mut Nobody);
    }

    fn differences(&mut self) -> Vec<String> {
        let (ours, theirs) = (read_all(&mut self.our_movie), read_all(&mut self.theirs.movie));
        assert!(ours.len() > 1_000, "only {} readings", ours.len());
        let mut different: Vec<_> = ours
            .iter()
            .zip(&theirs)
            .filter(|(ours, theirs)| !is_same(ours, theirs))
            .map(|(ours, theirs)| format!("{ours:?} and {theirs:?}"))
            .collect();
        if ours.len() != theirs.len() {
            different.push(format!("{} and {} readings", ours.len(), theirs.len()));
        }
        let (ours, theirs) = (self.ours.engine.is_shaded, self.theirs.is_shaded());
        if ours != theirs {
            different.push(format!("something dark behind the lines: {ours} and {theirs}"));
        }
        different.truncate(8);
        different
    }
}

/// Something that can be read about a thing in a movie, with its path.
type Reading = (String, &'static str, Value);

/// Text that the game places can be a 20th of a pixel beside ours, and so can what is around it: see
/// `notes/2-ui-objects.md`.
fn is_same(ours: &Reading, theirs: &Reading) -> bool {
    const TWO_TWIPS: f32 = 0.1001;
    match ours.1 {
        "x" | "y" | "width" | "height" => (ours.2.number() - theirs.2.number()).abs() <= TWO_TWIPS,
        // The game has the percent, and scripts the share of 1.
        "alpha" => (ours.2.number() - theirs.2.number()).abs() <= 2e-7,
        _ => ours == theirs,
    }
}

/// All that both parts show, and what the movie knows of their buttons and lines.
fn read_all(movie: &mut Running) -> Vec<Reading> {
    const NAMES: [&str; 12] = [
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
    ];
    const COLORS: [&str; 4] = ["redMultiplier", "greenMultiplier", "blueMultiplier", "alphaMultiplier"];
    const OF_BUTTON: [&str; 7] =
        ["ButtonText", "ButtonDisabled", "ButtonVisible", "ButtonFlashing", "PCKey", "PSNButton", "XenonButton"];
    const OF_LINE: [&str; 8] = [
        "text",
        "count",
        "equipState",
        "filterFlag",
        "favorite",
        "isLegendary",
        "taggedForSearch",
        "isBetterThanEquippedItem",
    ];

    let mut readings = Vec::new();
    for (place, buttons) in [
        (Place::Rollover, ["ActivateButton", "PlayHolotapeButton"].as_slice()),
        (Place::QuickContainer, &["AButton", "XButton", "YButton"]),
    ] {
        let part = movie.variable(&format!("root1.{}", place.text())).object().expect("the movie has the part").clone();
        for button in buttons {
            let object = movie.member(&part, button).object().expect("the part has the button").clone();
            readings.extend(OF_BUTTON.map(|name| (format!("{place:?}.{button}"), name, movie.member(&object, name))));
        }
        if let Some(list) = movie.member(&part, "ItemDataA").object().cloned() {
            for (index, line) in objects::items(movie, &list).into_iter().enumerate() {
                let line = line.object().expect("a line").clone();
                readings.extend(OF_LINE.map(|name| (format!("line {index}"), name, movie.member(&line, name))));
            }
            readings.extend(
                ["containerName", "bracketsVisible"]
                    .map(|name| (format!("{place:?}"), name, movie.member(&part, name))),
            );
        }
        let mut found = vec![(format!("{place:?}"), part)];
        let mut next = 0;
        while let Some((path, object)) = found.get(next).cloned() {
            for index in 0..movie.member(&object, "numChildren").unsigned() {
                let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
                if let Some(child) = child.object() {
                    let name = movie.member(child, "name").text();
                    // What has no name gets one when it is first asked for.
                    let name = if name.starts_with("instance") { "?" } else { &*name };
                    found.push((format!("{path}.{name}"), child.clone()));
                }
            }
            readings.extend(NAMES.map(|name| (path.clone(), name, movie.member(&object, name))));
            let colors = objects::find(movie, &object, "transform.colorTransform");
            let colors = colors.object().expect("what is shown has colors").clone();
            readings.extend(COLORS.map(|name| (path.clone(), name, movie.member(&colors, name))));
            next += 1;
        }
    }
    readings
}

extern "win64" fn nothing() -> usize {
    0
}

/// Lets the game ask nobody about its buttons and pictures.
fn more_stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(game, [(0x1_412c_0af0, find_buttons as *const c_void), (0x1_4127_a3e0, nothing as *const c_void)])
    }
}

/// The movies of the game. `F4_MOD` can name the folder of a mod whose movies count before them.
fn files() -> Arc<Files> {
    const ARCHIVES: [&str; 1] = ["Fallout4 - Interface.ba2"];
    match std::env::var_os("F4_MOD") {
        Some(folder) => Files::with_loose(folder.as_ref(), &ARCHIVES),
        None => Files::open(&ARCHIVES),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_movie_shows_the_same() {
    let mut game = game();
    let _stand_ins = (stand_ins(&mut game), more_stand_ins(&mut game));
    let mut keys = slotmap::SlotMap::<ReferenceKey, ()>::with_key();
    let key = keys.insert(());
    game.with_scaleform(files(), |_| {
        for round in 0..cases(60) {
            let random = &mut Random::new(round);
            let mut both = Both::new(random);
            both.frame(0);
            let different = both.differences();
            assert!(different.is_empty(), "round {round}, at the beginning: {different:#?}");
            for step in 0..20 {
                let what = both.change(key, random);
                for _ in 0..1 + random.below(3) {
                    both.frame(one_of(&[33, 33, 0, 250], random));
                }
                let different = both.differences();
                assert!(different.is_empty(), "round {round}, step {step}, after {what}: {different:#?}");
            }
        }
    });
}
