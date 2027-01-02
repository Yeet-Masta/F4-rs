//! How the menus are registered, and the settings that they begin with.

use f4_core::settings::{Settings, Value};
use f4_oracle::{game::game, scaleform::Files};
use f4_platform::settings::current::Value as Setting;
use f4_ui::{
    menu::{Depth, Features, MenuKind},
    menus::{credits, main, pause, saves, settings},
};

use super::{
    border,
    ours::Engine,
    pause::INTERFACE,
    theirs::{self, CREDITS, Kind, MAIN, PAUSE, Theirs},
};

/// The bits that the constructors set.
const FEATURES: [(u32, Features); 11] = [
    (0x1, Features::PAUSES),
    (0x8, Features::NAVIGATES),
    (0x10, Features::IS_MODAL),
    (0x80, Features::BLOCKS_PAUSE_MENU),
    (0x200, Features::HIDES_OTHERS),
    (0x400, Features::CURSOR_WITHOUT_GAMEPAD),
    (0x800, Features::ALLOWS_SAVING),
    (0x4_0000, Features::HAS_BUTTONS),
    (0x40_0000, Features::BLURS_WORLD),
    (0x100_0000, Features::KEEPS_PICTURE),
    (0x800_0000, Features::WALKING_IS_DIRECTION),
];

fn assert_same_kind(kind: Kind, number: u8, ours: &MenuKind<Engine>, depth: Depth) {
    /// That it is drawn on a model, and that the mouse is there as there is no gamepad.
    const WHEN_OPEN: u32 = 0x8004;
    /// Asks a console not to give other programs more of its processor.
    const FOR_CONSOLES: u32 = 0x2_0000;

    let mut game = game();
    let prepared = theirs::prepare(&mut game, kind);
    let mut ours_can: Vec<_> = ours.functions.iter().map(ToString::to_string).collect();
    let mut theirs_can = theirs::function_names();
    ours_can.sort();
    theirs_can.sort();
    assert_eq!(ours_can, theirs_can, "{}", kind.name);

    game.with_scaleform(Files::open(&[INTERFACE]), |_| {
        let theirs = Theirs::open(&prepared, kind, true);
        let (their_depth, flags) = theirs.behavior();
        assert_eq!(their_depth, number, "{}", kind.name);
        assert_eq!(ours.behavior.depth, depth, "{}", kind.name);
        let features = FEATURES.into_iter().filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| feature);
        assert_eq!(ours.behavior.features, features.collect(), "{}: {flags:#x}", kind.name);
        let known = FEATURES.iter().fold(WHEN_OPEN | FOR_CONSOLES, |known, (bit, _)| known | bit);
        assert_eq!(flags & !known, 0, "{}: {flags:#x}", kind.name);
    });
    border::heard();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_menus_are_of_the_same_kind() {
    assert_same_kind(PAUSE, 11, &pause::kind(), Depth::Pause);
    assert_same_kind(MAIN, 14, &main::kind(), Depth::Loading);
    assert_same_kind(CREDITS, 15, &credits::kind(), Depth::Message);
}

fn assert_same_settings<T: Settings>() {
    T::default().visit(&mut |_, name, ours| {
        let ours = match ours {
            Value::Bool(value) => Setting::Bool(*value),
            Value::Integer(value) => Setting::Integer(*value),
            Value::Unsigned(value) => Setting::Unsigned(*value),
            Value::Float(value) => Setting::Float(*value),
        };
        assert_eq!(ours, border::setting(name), "{name}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_settings_begin_the_same() {
    let _game = game();
    assert_same_settings::<settings::Chosen>();
    assert_same_settings::<settings::WorkbenchColors>();
    assert_same_settings::<settings::Limits>();
    assert_same_settings::<pause::Hidden>();
    assert_same_settings::<pause::Leaving>();
    assert_same_settings::<main::Beginning>();
    assert_same_settings::<saves::Pace>();
    assert_same_settings::<credits::Pace>();
}
