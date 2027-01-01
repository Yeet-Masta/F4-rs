//! What a save says about the player that belongs to no form.

use f4_forms::FormId;

use crate::{
    fields::{LongList, Text, fields},
    quest::GlobalValue,
};

fields! {
    /// What the player did so far, in numbers ([`Part::Statistics`](crate::Part::Statistics)).
    pub struct Statistics {
        /// The numbers.
        pub statistics: LongList<Statistic>,
    }

    /// Something that the player did.
    pub struct Statistic {
        /// Its name, in English.
        pub name: Text,
        /// Where the menu shows it: 0 general, 1 quests, 2 combat, 3 crafting, 4 crimes, 5 settlements, 6 the log, 7
        /// nowhere. The game does not read it.
        pub group: u8,
        /// How often, how many or how much.
        pub value: i32,
    }

    /// The values of globals ([`Part::Globals`](crate::Part::Globals)).
    pub struct Globals {
        /// All globals that are not constant.
        pub values: Vec<GlobalValue>,
    }

    /// What scripts forbid the player to do ([`Part::InputLayers`](crate::Part::InputLayers)). Something is allowed if
    /// every layer allows it.
    pub struct InputLayers {
        /// The version of this part. The game knows none but 1.
        pub version: u16,
        /// The highest number of a layer.
        pub highest: u32,
        /// The layers that are in use.
        pub layers: LongList<InputLayer>,
    }

    /// What one script forbids the player to do.
    pub struct InputLayer {
        /// Its number.
        pub number: u32,
        /// Has a bit for each group of controls that it allows, such as movement. `f4_platform` knows them as `Actions`.
        pub controls: u32,
        /// Has a bit for everything else that it allows, such as fast travel. `f4_platform` knows them as `Features`.
        pub others: u32,
        /// What its maker called it, to find mistakes.
        pub name: Text,
    }

    /// What the player's hands and feet do ([`Part::PlayerControls`](crate::Part::PlayerControls)).
    pub struct PlayerControls {
        /// Whether the button for sprinting is held.
        pub is_sprinting: bool,
        /// Whether the button for attacking is held.
        pub is_attacking: bool,
        /// Whether the button for running is held.
        pub is_running: bool,
    }

    /// What the player knows about ingredients ([`Part::Ingredients`](crate::Part::Ingredients)).
    pub struct KnownIngredients {
        /// Pairs that the player tried, and that made nothing.
        pub failures: LongList<[FormId; 2]>,
    }

    /// The conversation with the player ([`Part::Dialogue`](crate::Part::Dialogue)).
    pub struct Conversation {
        /// Who spoke last.
        pub last_speaker: FormId,
        /// Who speaks.
        pub speaker: FormId,
        /// Until the camera looks at the speaker again, in seconds.
        pub look_timer: f32,
        /// How long there has been no menu, in seconds.
        pub no_menu_timer: f32,
        /// The middle between those who take part, in game units.
        pub center: [f32; 3],
        /// How many take part.
        pub people: u32,
        /// Whether the menu is open.
        pub is_open: bool,
        /// Whether it has to close.
        pub must_close: bool,
        /// Whether the player can skip what is said.
        pub can_skip: bool,
        /// Whether the menu is closing.
        pub is_closing: bool,
        /// Whether the menu slows the game down.
        pub is_slow: bool,
        /// Whether the menu stays open.
        pub stays_open: bool,
        /// Whether the camera behind the player is ready.
        pub is_camera_ready: bool,
    }

    /// What is on the radio ([`Part::Radio`](crate::Part::Radio)).
    pub struct KnownStations {
        /// The frequencies that the player found.
        pub frequencies: Vec<f32>,
    }

    /// What menus remember ([`Part::Interface`](crate::Part::Interface)).
    pub struct Interface {
        /// Whether the Pip-Boy shows miscellaneous objectives. The original always saves that it does.
        pub shows_miscellaneous: bool,
        /// Messages that explain the controls.
        pub help: Vec<HelpMessage>,
        /// Which one is shown.
        pub current_help: u32,
        /// The group of those that are shown, or -1.
        pub help_group: i32,
        /// Mods for weapons and armor that are marked in the menu.
        pub favorite_mods: Vec<FormId>,
        /// Components that are marked in menus.
        pub favorite_components: Vec<FavoriteComponent>,
        /// For the weapon in each place of the favorites, how much ammunition is in it.
        pub loaded_ammo: Vec<i32>,
        /// What programs on holotapes saved.
        pub holotapes: LongList<HolotapeData>,
    }

    /// A message that explains controls. Times are in seconds.
    pub struct HelpMessage {
        /// What the player has to do so that it goes away.
        pub event: Text,
        /// The text.
        pub text: Text,
        /// How long it is shown.
        pub duration: f32,
        /// Until it is shown again.
        pub interval: f32,
        /// How often it is still shown.
        pub showings_left: u32,
        /// How long it has been shown, or not been shown.
        pub elapsed: f32,
        /// The menu or the like in which it is shown.
        pub context: Text,
        /// Its group. Only one group is shown at a time.
        pub group: i32,
        /// The record that it comes from.
        pub message: FormId,
        /// Whether it is shown now.
        pub is_active: bool,
        /// Whether the game tells others when the player has done it.
        pub tells_completion: bool,
    }

    /// A component that is marked in menus.
    pub struct FavoriteComponent {
        /// The component.
        pub component: FormId,
        /// How many things need it that are marked.
        pub uses: u32,
    }

    /// Something that a program on a holotape saved.
    pub struct HolotapeData {
        /// Its name.
        pub name: Text,
        /// What it is.
        pub value: Text,
    }

    /// V.A.T.S. ([`Part::Vats`](crate::Part::Vats)).
    pub struct SlowTime {
        /// How much magic slows down the world, where 0 is not at all.
        pub world: f32,
        /// The same for the player.
        pub player: f32,
    }

    /// Which lines were spoken ([`Part::SpokenLines`](crate::Part::SpokenLines)).
    pub struct SpokenLines {
        /// Lines with which the player tried to persuade somebody.
        pub persuasions: Vec<Persuasion>,
    }

    /// A line with which the player tried to persuade somebody.
    pub struct Persuasion {
        /// The line.
        pub line: FormId,
        /// Whether it worked: 0 no, 1 yes, and -1 if that is open.
        pub result: i32,
    }
}
