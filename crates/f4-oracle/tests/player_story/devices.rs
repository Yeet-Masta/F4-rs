//! Holotapes, the light of the Pip-Boy and locked terminals, against the game.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_gameplay::player::{
    Lockouts, PipBoyLight, TapePlayer,
    holotape::{Order, TapeScene},
    light::{LightColor, LightOrder, LightSource, Wearer},
    lockouts::LockoutTime,
    radar::RadarSettings,
};
use f4_oracle::shading::Memory;
use f4_world::{ReferenceKey, calendar::Calendar};
use slotmap::KeyData;

use crate::original::{FunctionTable, LIGHT_WAITS, Original, RADIO_WAITS, itself, lasting, nothing};

/// What the game did, and what it asked about.
#[derive(Default)]
struct Devices {
    tape: Vec<Order>,
    light: Vec<LightOrder>,
    sound: String,
    device_light: Option<bool>,
    wearer: Wearer,
    /// The body of the player, the lamp in it, and the light of that.
    body: usize,
    lamp: usize,
    lamp_light: usize,
    override_light: usize,
    default_objects: usize,
    /// How far away something is, squared: from place to place, and from surface to surface. And whether it glows.
    distances: [f32; 2],
    glows: bool,
    /// How many times longer a terminal stays locked.
    lock_factor: f32,
}

static DEVICES: LazyLock<Mutex<Devices>> = LazyLock::new(Mutex::default);

fn devices() -> MutexGuard<'static, Devices> {
    DEVICES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sound of a tape that runs, which the original keeps in one place.
const HUM: usize = 0x1_4379_5df0;

mod scene {
    /// Flags of a scene: it runs, it pauses, it was told to end.
    pub const FLAGS: usize = 0x28;
    pub const RUNS: u32 = 1;
    pub const PAUSES: u32 = 1 << 2;
    pub const ENDS: u32 = 1 << 20;
    /// More flags, and the one for a scene that goes on.
    pub const MORE_FLAGS: usize = 0xb8;
    pub const RESUMED: u32 = 0x100;
}

/// The scene of a holotape.
unsafe extern "win64" fn scene_of(tape: *const Memory) -> usize {
    // SAFETY: the test gives its holotapes their scene there.
    unsafe { (*tape).get(0x80) }
}

unsafe extern "win64" fn run_scene(scene: *mut Memory, runs: bool) {
    assert!(runs);
    devices().tape.push(Order::Begin);
    // SAFETY: the scene is that of the test.
    unsafe { (*scene).set(scene::FLAGS, (*scene).get::<u32>(scene::FLAGS) | scene::RUNS) };
}

extern "win64" fn repeat_phase(_: usize) {
    devices().tape.push(Order::RepeatPhase);
}

extern "win64" fn cut_voice(_: usize, _: bool) {
    devices().tape.push(Order::CutVoice);
}

extern "win64" fn switch_radio(is_on: bool, is_quiet: bool) {
    assert!(is_quiet);
    devices().tape.push(Order::Radio(is_on));
}

extern "win64" fn play_sound(sound: usize) -> bool {
    assert_eq!(sound, HUM);
    devices().tape.push(Order::BeginHum);
    true
}

extern "win64" fn stop_sound(sound: usize) -> bool {
    devices().tape.push(if sound == HUM { Order::EndHum } else { Order::EndSound });
    true
}

extern "win64" fn tell_of_tape() {
    devices().tape.push(Order::Tell);
}

/// Looks for a lamp in the body.
unsafe extern "win64" fn find_lamp(_body: usize, found: *const [*mut usize; 2]) {
    let devices = devices();
    if devices.wearer.has_lamp {
        // SAFETY: the game passes the places for the light and the node.
        unsafe {
            let [light, node] = *found;
            light.write(devices.lamp_light);
            node.write(devices.lamp);
            *((devices.lamp + 0x08) as *mut u32) = 100;
        }
    }
}

extern "win64" fn body(_: usize, _: bool) -> usize {
    let devices = devices();
    if devices.wearer.has_body { devices.body } else { 0 }
}

extern "win64" fn has_keyword(_: usize, _: usize) -> bool {
    devices().wearer.has_other_light
}

extern "win64" fn override_light() -> usize {
    devices().override_light
}

extern "win64" fn default_objects() -> usize {
    devices().default_objects
}

extern "win64" fn is_in_power_armor(_: usize) -> bool {
    devices().wearer.is_in_power_armor
}

unsafe extern "win64" fn make_light(
    light: usize,
    _: usize,
    _node: usize,
    _: bool,
    _: bool,
    _: bool,
    made: *mut usize,
    _: f32,
    _: bool,
) -> usize {
    let mut devices = devices();
    let source = if light == devices.lamp_light {
        LightSource::Lamp
    } else if light == devices.override_light {
        LightSource::PowerArmor
    } else {
        LightSource::PipBoy
    };
    devices.light.push(LightOrder::Make(source));
    let light = lasting();
    light.set(0x08, 100_u32);
    // SAFETY: the game passes its place for the light.
    unsafe { made.write(light.address()) };
    0
}

unsafe extern "win64" fn show_lamp(_lamp: usize, shows: *const *const bool) {
    // SAFETY: the game passes the place of its argument.
    let shows = unsafe { **shows };
    devices().light.push(LightOrder::LampGlow(shows));
}

extern "win64" fn show_screen(_: usize, shows: bool) {
    devices().light.push(LightOrder::ScreenGlow(shows));
}

/// Shows what glows, once for the body and once for the hands.
extern "win64" fn show_worn(_: usize, shows: bool, _: bool) {
    devices().light.push(LightOrder::WornGlow(shows));
}

unsafe extern "win64" fn tell_of_light(_: usize, event: &[bool; 2]) {
    assert!(event[1]);
    devices().light.push(LightOrder::Tell(event[0]));
}

unsafe extern "win64" fn menu_sound(name: *const c_char) {
    // SAFETY: the game passes a constant.
    devices().sound = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
}

extern "win64" fn light_gamepad(_: usize, kind: u32, is_on: bool) {
    assert_eq!(kind, 2);
    devices().device_light = Some(is_on);
}

/// Lets perks change how long a terminal stays locked.
unsafe extern "win64" fn ask_perks(entry_point: u32, _: usize, value: *mut f32) {
    assert_eq!(entry_point, 0x7f);
    // SAFETY: the game passes the place of a number.
    unsafe { *value *= devices().lock_factor };
}

extern "win64" fn distance_of_places(_: usize, _: usize) -> f32 {
    devices().distances[0]
}

extern "win64" fn distance_of_surfaces(_: usize, _: usize) -> f32 {
    devices().distances[1]
}

extern "win64" fn glows(_: usize, _: usize) -> bool {
    devices().glows
}

pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_4056_ea70, scene_of as *const c_void),
    (0x1_4058_da70, run_scene as *const c_void),
    (0x1_4058_fa10, repeat_phase as *const c_void),
    (0x1_403f_8220, cut_voice as *const c_void),
    (0x1_40cc_1b90, switch_radio as *const c_void),
    (0x1_41ac_81f0, nothing as *const c_void),
    (0x1_41ac_9a70, nothing as *const c_void),
    (0x1_41ac_a5d0, nothing as *const c_void),
    (0x1_41ac_8040, play_sound as *const c_void),
    (0x1_41ac_8110, stop_sound as *const c_void),
    (0x1_40ec_2c40, nothing as *const c_void),
    (0x1_40ee_70f0, tell_of_tape as *const c_void),
    (0x1_40ed_5140, find_lamp as *const c_void),
    (0x1_40e9_ff10, body as *const c_void),
    (0x1_4040_0050, has_keyword as *const c_void),
    (0x1_401e_29f0, nothing as *const c_void),
    (0x1_401e_2c30, override_light as *const c_void),
    (0x1_4006_b2a0, default_objects as *const c_void),
    (0x1_409c_c980, is_in_power_armor as *const c_void),
    (0x1_4032_0a60, make_light as *const c_void),
    (0x1_40ed_4fc0, show_lamp as *const c_void),
    (0x1_40ec_1450, show_screen as *const c_void),
    (0x1_40ec_7280, show_worn as *const c_void),
    (0x1_40ac_3430, itself as *const c_void),
    (0x1_40ac_f270, tell_of_light as *const c_void),
    (0x1_412b_e320, menu_sound as *const c_void),
    (0x1_41b2_c080, light_gamepad as *const c_void),
    (0x1_4056_0d00, ask_perks as *const c_void),
    (0x1_410b_6b10, distance_of_places as *const c_void),
    (0x1_410b_6e20, distance_of_surfaces as *const c_void),
    (0x1_40ee_d760, glows as *const c_void),
];

/// What the scene of a holotape does, as the flags of the original say.
fn state(scene: &Memory) -> TapeScene {
    let has = |flag| scene.get::<u32>(scene::FLAGS) & flag != 0;
    TapeScene { is_running: has(scene::RUNS), is_paused: has(scene::PAUSES), is_ending: has(scene::ENDS) }
}

/// Does to a scene what the original does by itself, and leaves the orders that it gives to others.
fn follow(orders: Vec<Order>, scene: &mut TapeScene, was_resumed: &mut bool) -> Vec<Order> {
    let mut others = Vec::new();
    for order in orders {
        match order {
            Order::Pause => scene.is_paused = true,
            Order::Continue => scene.is_paused = false,
            Order::MarkResumed => *was_resumed = true,
            Order::End => (scene.is_paused, scene.is_ending) = (false, true),
            Order::Begin => {
                scene.is_running = true;
                others.push(order);
            }
            _ => others.push(order),
        }
    }
    others
}

#[test]
#[ignore = "needs the game's executable"]
fn holotapes_play_the_same() {
    const PLAY: usize = 0x1_40eb_9a30;
    const PAUSE: usize = 0x1_40eb_9b50;
    const STOP: usize = 0x1_40eb_9cd0;
    const IS_PLAYING: usize = 0x1_40eb_99d0;
    const SWITCH_RADIO: usize = 0x1_40eb_9e20;
    /// The holotape in the player, and the flag that the radio comes back.
    const TAPE: usize = 0xa40;
    const FLAGS: usize = 0xe00;
    const RETURNS_TO_RADIO: u8 = 0x80;
    /// Where the game has the sound of a tape that runs.
    const HUM_FORM: usize = 0x1_459d_d908;

    let original = Original::new();
    let tapes = [lasting(), lasting()];
    let scenes = [lasting(), lasting()];
    for (tape, scene) in tapes.iter().zip(&scenes) {
        // SAFETY: as in `Memory::set`, which asks for more than these arrays lend.
        unsafe { ((tape.address() + 0x80) as *mut usize).write(scene.address()) };
    }
    // SAFETY: a pointer of the game to a form, of which only the address is used.
    unsafe { original.game.global::<usize>(HUM_FORM).write(lasting().address()) };

    let mut random = Random::new(3);
    for step in 0..20_000 {
        // One is asked for, or the one in the player is meant. There may be none, and a tape may have no scene.
        let asked = random.below(3) as usize;
        let inside = random.below(3) as usize;
        let meant = if asked < 2 { asked } else { inside };
        let address = |which: usize| tapes.get(which).map_or(0, |tape| tape.address());
        original.player.set(TAPE, address(inside));
        let has_scene = meant < 2 && random.below(8) > 0;
        if meant < 2 {
            let scene = if has_scene { scenes[meant].address() } else { 0 };
            // SAFETY: as above.
            unsafe { ((tapes[meant].address() + 0x80) as *mut usize).write(scene) };
        }
        let mut flags = random.number() & (scene::RUNS | scene::PAUSES | scene::ENDS);
        let is_radio_on = random.below(2) == 0;
        let returns_to_radio = random.below(2) == 0;
        // Flags that have nothing to do with it stay as they are.
        flags |= 0x0040_0000;
        let scene_address = scenes[meant.min(1)].address();
        // SAFETY: numbers of the scene, the player and the game.
        unsafe {
            ((scene_address + scene::FLAGS) as *mut u32).write(flags);
            ((scene_address + scene::MORE_FLAGS) as *mut u32).write(0);
            original.game.global::<bool>(RADIO_WAITS).write(is_radio_on);
        }
        original.player.set(FLAGS, if returns_to_radio { RETURNS_TO_RADIO } else { 0 } | 1);
        devices().tape.clear();

        let before = has_scene.then(|| state(scenes[meant]));
        let tape = (inside < 2).then(|| Link::new(FormId(inside as u32 + 1)));
        let mut ours = TapePlayer { tape, returns_to_radio };
        let player = &raw mut *original.player;
        type OnTape = unsafe extern "win64" fn(*mut Memory, usize) -> bool;
        // SAFETY: the signatures are those of the original. `PlayHolotape` and `StopHolotape` give nothing back.
        let (orders, goes_on) = unsafe {
            let call = |function| original.game.function::<OnTape>(function)(player, address(asked));
            assert_eq!(call(IS_PLAYING), before.is_some_and(TapeScene::is_playing), "step {step}");
            match random.below(4) {
                0 => {
                    call(PLAY);
                    (ours.play(before, is_radio_on), None)
                }
                1 => {
                    // Without a scene, the original asks one that is not there for its flags.
                    if meant < 2 && !has_scene {
                        continue;
                    }
                    let theirs = call(PAUSE);
                    let (orders, goes_on) = ours.toggle_pause(before, is_radio_on);
                    (orders, Some((goes_on, theirs)))
                }
                2 => {
                    call(STOP);
                    (ours.stop(before), None)
                }
                _ => {
                    let turns_on = random.below(2) == 0;
                    type Switch = unsafe extern "win64" fn(*mut Memory, bool);
                    original.game.function::<Switch>(SWITCH_RADIO)(player, turns_on);
                    let mut orders = Vec::new();
                    if turns_on {
                        ours.return_to_radio(&mut orders);
                    } else {
                        ours.silence_radio(is_radio_on, &mut orders);
                    }
                    (orders, None)
                }
            }
        };
        if let Some((ours, theirs)) = goes_on {
            assert_eq!(ours, theirs, "step {step}");
        }
        let (mut after, mut was_resumed) = (before.unwrap_or_default(), false);
        let others = follow(orders, &mut after, &mut was_resumed);
        assert_eq!(others, devices().tape, "step {step}: {before:?}");
        if has_scene {
            assert_eq!(after, state(scenes[meant]), "step {step}: {before:?}");
            let more = scenes[meant].get::<u32>(scene::MORE_FLAGS);
            assert_eq!(if was_resumed { scene::RESUMED } else { 0 }, more, "step {step}");
        }
        let theirs = original.player.get::<u8>(FLAGS);
        assert_eq!((ours.returns_to_radio, theirs & 0x7f), (theirs & RETURNS_TO_RADIO != 0, 1), "step {step}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_light_is_switched_the_same() {
    const SWITCH: usize = 0x1_40eb_9410;
    const TOGGLE: usize = 0x1_40eb_9380;
    const IS_ON: usize = 0x1_40eb_93f0;
    /// The light, and the player's hands.
    const LIGHT: usize = 0xc38;
    const HANDS: usize = 0xb78;
    /// The light of the Pip-Boy among the default objects, the kind of lights, and where a light has its color.
    const PIP_BOY_LIGHT: usize = 0xbc8;
    const KIND_OF_LIGHT: u8 = 0x22;
    const COLOR: usize = 0x150;

    let original = Original::new();
    let [lamp, lamp_light, override_light, default_light, objects, hands, body] = [(); 7].map(|()| lasting());
    for light in [&mut *lamp_light, &mut *override_light] {
        light.set(0x1a, KIND_OF_LIGHT);
    }
    body.set(0x00, FunctionTable::leak(&[(4, itself as *const c_void)]));
    objects.set(PIP_BOY_LIGHT, default_light.address());
    original.player.set(HANDS, hands.address());
    {
        let mut devices = devices();
        (devices.body, devices.lamp) = (body.address(), lamp.address());
        (devices.lamp_light, devices.default_objects) = (lamp_light.address(), objects.address());
    }
    let mut ours = PipBoyLight::default();
    let mut random = Random::new(4);
    let mut colors = 0;
    for step in 0..20_000 {
        let mut chance = || random.below(2) == 0;
        let has_body = chance() || chance();
        let wearer = Wearer {
            has_body,
            has_lamp: has_body && chance() && chance(),
            has_other_light: chance(),
            is_in_power_armor: chance(),
        };
        // Another form can stand in the place of a light.
        let (has_override, has_default) = (chance() || chance(), chance() || chance());
        default_light.set(0x1a, if has_default { KIND_OF_LIGHT } else { 0x23 });
        default_light.set(COLOR, 0x0012_3456_u32);
        let color: LightColor = original.game.settings(random.number());
        {
            let mut devices = devices();
            devices.wearer = wearer;
            devices.override_light = if has_override { override_light.address() } else { 0 };
            devices.light.clear();
        }
        let has_source = |source| match source {
            LightSource::Lamp => true,
            LightSource::PowerArmor => has_override,
            LightSource::PipBoy => has_default,
        };
        ours.waits = false;
        // SAFETY: a byte of the game.
        unsafe { original.game.global::<bool>(LIGHT_WAITS).write(false) };
        let player = &raw mut *original.player;
        let orders = if random.below(2) == 0 {
            // SAFETY: the signature of the original.
            unsafe { original.game.function::<unsafe extern "win64" fn(*mut Memory)>(TOGGLE)(player) };
            let (sound, orders) = ours.toggle(&wearer, has_source);
            let devices = devices();
            assert_eq!((sound, Some(ours.is_on())), (devices.sound.as_str(), devices.device_light), "step {step}");
            orders
        } else {
            let (turns_on, quietly) = (random.below(2) == 0, random.below(3) == 0);
            type Switch = unsafe extern "win64" fn(*mut Memory, bool, bool);
            // SAFETY: the signature of the original.
            unsafe { original.game.function::<Switch>(SWITCH)(player, turns_on, quietly) };
            ours.switch(turns_on, quietly, &wearer, has_source)
        };
        // The original lights up the body and the hands one after the other, and asks nobody to take a light away here,
        // as there is no scene.
        let mut theirs = devices().light.clone();
        theirs.dedup();
        let orders_of_others: Vec<_> = orders.iter().copied().filter(|order| *order != LightOrder::Remove).collect();
        assert_eq!(orders_of_others, theirs, "step {step}: {wearer:?}");
        assert_eq!(ours.is_on(), original.player.get::<usize>(LIGHT) != 0, "step {step}");
        // SAFETY: the signature of the original, and a byte of the game.
        unsafe {
            type IsOn = unsafe extern "win64" fn(*mut Memory) -> bool;
            assert_eq!(ours.is_on(), original.game.function::<IsOn>(IS_ON)(player));
            assert_eq!(ours.waits, original.game.global::<bool>(LIGHT_WAITS).read(), "step {step}");
        }
        let [red, green, blue, _] = default_light.get::<[u8; 4]>(COLOR);
        if orders.contains(&LightOrder::Make(LightSource::PipBoy)) && color.follows_screen {
            assert_eq!(color.light(), [red, green, blue], "step {step}: {color:?}");
            colors += 1;
        } else {
            assert_eq!([red, green, blue], [0x56, 0x34, 0x12], "step {step}");
        }
    }
    assert!(colors > 500, "only {colors} lights had the color of the screen");
}

#[test]
#[ignore = "needs the game's executable"]
fn terminals_lock_the_player_out_the_same() {
    const LOCK: usize = 0x1_40eb_a430;
    const IS_LOCKED: usize = 0x1_40eb_a4e0;
    /// Where the player has the list: its address, and how long it is.
    const LIST: usize = 0xdb0;
    const LENGTH: usize = 0xdc0;
    /// The calendar of the game, which has the days and the speed of time as global variables.
    const CALENDAR: usize = 0x1_458d_0ac0;

    let original = Original::new();
    let (calendar, days, speed) = (lasting(), lasting(), lasting());
    calendar.set(0x28, days.address());
    calendar.set(0x30, speed.address());
    // SAFETY: a pointer of the game.
    unsafe { original.game.global::<usize>(CALENDAR).write(calendar.address()) };
    let terminals: Vec<ReferenceKey> = (1..=6).map(|place| KeyData::from_ffi(1 << 32 | place).into()).collect();

    let mut random = Random::new(5);
    let mut ours = Lockouts::default();
    let mut now = Calendar::default();
    let mut locked = 0;
    for step in 0..20_000 {
        now.days_passed += random.between(0.0, 0.02);
        now.time_scale = random.between(0.0, 60.0);
        days.set(0x30, now.days_passed);
        speed.set(0x30, now.time_scale);
        let which = random.below(6);
        let (terminal, handle) = (terminals[which as usize], which + 1);
        let player = &raw mut *original.player;
        if random.below(4) == 0 {
            let time: LockoutTime = original.game.settings(random.number());
            // Settings of years would lock all terminals for the rest of the test.
            let time = LockoutTime { seconds: time.seconds.rem_euclid(400) - 20 };
            let factor = random.between(0.0, 2.0);
            devices().lock_factor = factor;
            // SAFETY: a number of the game, and the signature of the original.
            unsafe {
                original.game.global::<i32>(0x1_4379_6250 + 8).write(time.seconds);
                type Lock = unsafe extern "win64" fn(*mut Memory, *const u32);
                original.game.function::<Lock>(LOCK)(player, &raw const handle);
            }
            ours.lock(terminal, &time, &now, |seconds| seconds * factor);
        } else {
            type IsLocked = unsafe extern "win64" fn(*mut Memory, *const u32) -> bool;
            // SAFETY: the signature of the original.
            let theirs = unsafe { original.game.function::<IsLocked>(IS_LOCKED)(player, &raw const handle) };
            assert_eq!(ours.is_locked(terminal, &now), theirs, "step {step}");
            locked += u32::from(theirs);
        }
        let length = original.player.get::<u32>(LENGTH) as usize;
        let list = original.player.get::<*const (u32, f32)>(LIST);
        // SAFETY: the list has so many entries.
        let theirs: Vec<_> = (0..length).map(|index| unsafe { list.add(index).read() }).collect();
        let mine: Vec<_> = ours
            .0
            .iter()
            .map(|lockout| {
                let handle = terminals.iter().position(|&key| key == lockout.terminal).unwrap() as u32 + 1;
                (handle, lockout.until)
            })
            .collect();
        assert_eq!(mine, theirs, "step {step}");
    }
    assert!((500..14_000).contains(&locked), "{locked} were locked");
}

#[test]
#[ignore = "needs the game's executable"]
fn containers_glow_from_the_same_distance() {
    const REACHES: usize = 0x1_40ec_7590;
    /// The method that gives the model of a reference, which has to be there.
    const MODEL: usize = 0x460 / 8;

    let original = Original::new();
    let container = lasting();
    container.set(0x00, FunctionTable::leak(&[(MODEL, itself as *const c_void)]));
    let mut random = Random::new(7);
    let mut counts = [0; 2];
    for step in 0..20_000 {
        let settings: RadarSettings =
            if step % 2 == 0 { original.game.settings(random.number()) } else { RadarSettings::default() };
        if step % 2 == 1 {
            // SAFETY: two numbers of the game.
            unsafe {
                original.game.global::<f32>(0x1_4372_c670 + 8).write(settings.margin);
                original.game.global::<f32>(0x1_4372_c688 + 8).write(settings.leaving);
            }
        }
        let reach = random.between(0.0, 1000.0);
        let distances = [(); 2].map(|()| random.between(0.0, 1300.0)).map(|distance| distance * distance);
        let glows = random.below(2) == 0;
        {
            let mut devices = devices();
            (devices.distances, devices.glows) = (distances, glows);
        }
        type Reaches = unsafe extern "win64" fn(usize, f32) -> bool;
        // SAFETY: the signature of the original.
        let theirs = unsafe { original.game.function::<Reaches>(REACHES)(container.address(), reach) };
        let ours = settings.reaches(reach, distances[0], glows, || distances[1]);
        assert_eq!(ours, theirs, "step {step}: {settings:?} {reach} {distances:?} {glows}");
        counts[usize::from(ours)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 2000), "{counts:?}");
}
