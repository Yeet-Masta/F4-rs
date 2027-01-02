//! What a save says about the player that it says about nobody else.
//!
//! The player is saved as an [actor](f4_save::ChangedActor). What is here stands behind what every actor has.

mod stored;
#[cfg(test)]
mod tests;
mod things;
mod views;

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{LongList, Reader, Writer, base_actor::Tint};

use self::stored::{Source, Stored, stored};
pub use self::{
    things::{Action, Ammo, AmmoStack, HeldItem, LoadedWeapon},
    views::{DialogueView, FirstPersonView, FreeView, MountedView, ThirdPersonView, Views},
};

/// A time that lies infinitely long ago, as something never happened.
pub const NEVER: f32 = f32::MIN;

/// Nowhere.
const NOWHERE: [f32; 3] = [f32::MAX; 3];

/// No form.
const NONE: FormId = FormId(0);

stored! {
    /// All that only the player has, in the order of the file.
    ///
    /// Its default is what the player has before a game begins. Moments are in seconds from the one of saving.
    pub struct SavedPlayer {
        /// Whether one sees the player's whole body.
        pub shows_body: bool = false,
        /// How long the player still sleeps or waits, in seconds of the game.
        pub rest_seconds: u32 = 0,
        /// Whether somebody is near enough to notice how the player sneaks.
        pub is_in_sneak_range: bool = false,
        /// Whether somebody is greeting the player.
        pub is_greeted: bool = false,
        /// How long until somebody may greet the player again, in seconds.
        pub greeting_seconds: f32 = 0.0,
        /// How many hours the player chose to sleep.
        pub hours_to_sleep: i32 = 0,
        /// Whether the player is a murderer. It can have other values than 0 and 1.
        pub is_murderer: u8 = 0,
        /// What the stolen goods were worth that the player sold.
        pub stolen_goods_sold: i32 = 0,
        /// Whether somebody attacked the player.
        pub was_attacked: bool = false,
        /// How far the player turned on a seat, in radians.
        pub sitting_turn: f32 = 0.0,
        /// Where the player put a marker on the map. [`marker_space`](Self::marker_space) says whether there is one.
        pub marker: [f32; 3] = [0.0; 3],
        /// How high the eyes are, in game units.
        pub eye_height: f32 = 118.0,
        /// How often the player was taught something since the last level.
        pub trainings: u32 = 0,
        /// Whether the player sleeps or waits.
        pub is_resting: bool = false,
        /// What is not possible while the player is being made.
        pub creation: u8 = 0,
        /// How long this game was played, in milliseconds.
        pub play_time: u64 = 0,
        /// Whether guards are after the player.
        pub is_chased: bool = false,
        /// How the player holds something in front of them, by the numbers of the original.
        pub hold_kind: i32 = 0,
        /// How heavy it is.
        pub held_weight: f32 = 0.0,
        /// How far away it is, in game units.
        pub held_distance: f32 = 0.0,
        /// Whether the inventory shows things that belong to quests.
        pub shows_quest_items: bool = true,
        /// The number that chance begins with for this player. A new player gets the time of day for it.
        pub seed: u32 = 0,
        /// For how long the player has been fighting, in seconds.
        pub combat_seconds: f32 = 0.0,
        /// How long until the player may yield again, in seconds.
        pub yield_seconds: f32 = 0.0,
        /// How often somebody warned the player for stealing.
        pub stealing_warnings: i32 = 0,
        /// How long these warnings still count, in seconds, or -1.
        pub stealing_warning_seconds: f32 = -1.0,
        /// How often somebody warned the player for picking pockets.
        pub pickpocket_warnings: i32 = 0,
        /// How long these warnings still count, in seconds, or -1.
        pub pickpocket_warning_seconds: f32 = -1.0,
        /// When somebody told the player to leave.
        pub told_to_leave: f32 = NEVER,
        /// Whether the player is speaking.
        pub is_speaking: bool = false,
        /// Whether an enemy has noticed the player.
        pub is_detected_by_enemy: bool = false,
        /// How well others noticed that the player fed as a vampire, which an older game has.
        pub vampire_detection: i32 = 0,
        /// How many crimes the player committed, by kind.
        pub crimes: [i32; 7] = [0; 7],
        /// Where the player last stood on ground that people can walk on.
        pub last_walkable_place: [f32; 3] = [0.0; 3],
        /// How fast the player moved.
        pub velocity: [f32; 3] = [0.0; 3],
        /// When that was.
        pub velocity_time: f32 = NEVER,
        /// How fast the player moved before.
        pub velocities: Vec<Velocity> = Vec::new(),
        /// Where the player flies to.
        pub flight: Option<Destination> = None,
        /// The class that the player had at first.
        pub first_class: FormId = NONE,
        /// The world or cell of the marker on the map.
        pub marker_space: FormId = NONE,
        /// The region whose weather the player saw last.
        pub weather_region: FormId = NONE,
        /// The weather of that region.
        pub region_weather: FormId = NONE,
        /// The talk of others that is nearest.
        pub nearest_talk: FormId = NONE,
        /// The talk of others that goes on.
        pub running_talk: FormId = NONE,
        /// What the player holds in front of them.
        pub held: FormId = NONE,
        /// At whom the game helps the player to aim.
        pub aimed_at: FormId = NONE,
        /// What the player did, the last first.
        pub actions: Vec<Action> = Vec::new(),
        /// What is in the journal, the newest first.
        pub journal: Vec<JournalEntry> = Vec::new(),
        /// The objectives in the journal.
        pub objectives: Vec<JournalObjective> = Vec::new(),
        /// The number of the group that the player fights in, or 0.
        pub combat_group: u32 = 0,
        /// How strongly the camera shakes.
        pub shaking: f32 = 0.0,
        /// For how long it still shakes, in seconds.
        pub shaking_seconds: f32 = 0.0,
        /// The camera.
        pub views: Views = Views::default(),
        /// What factions want for crimes.
        pub bounties: Vec<Bounty> = Vec::new(),
        /// Whom the player gives a command to.
        pub commanded: FormId = NONE,
        /// How far away something is that the player moves by magic, in game units.
        pub telekinesis_distance: f32 = 0.0,
        /// What the player stole.
        pub thefts: Vec<Theft> = Vec::new(),
        /// Whether the player tried to yield in this fight.
        pub tried_to_yield: bool = false,
        /// The crime for which the player resists arrest.
        pub resisted_crime: ResistedCrime = ResistedCrime(None),
        /// The world that the player was last in.
        pub last_world: FormId = NONE,
        /// Where they were in it.
        pub last_world_position: [f32; 3] = NOWHERE,
        /// What cells are loaded around while the player flies.
        pub flight_center: [f32; 3] = [0.0; 3],
        /// How long a command to somebody still waits, in seconds.
        pub command_seconds: f32 = 0.0,
        /// What the player rode last.
        pub last_mount: FormId = NONE,
        /// Where somebody waits by the player's command.
        pub wait_marker: FormId = NONE,
        /// Whom the player's light falls on.
        pub lit: FormId = NONE,
        /// The race that the player had before it changed for a while.
        pub former_race: FormId = NONE,
        /// The race that the player was made with.
        pub chosen_race: FormId = NONE,
        /// The race that the player has now.
        pub race: FormId = NONE,
        /// The sex: 0 is male, 1 is female.
        pub sex: u32 = 0,
        /// The paint on the face.
        pub tints: LongList<Tint> = LongList::default(),
        /// The skin of the face.
        pub complexion: FormId = NONE,
        /// For how many days the player is in prison.
        pub jail_days: i32 = 0,
        /// Whose prison it is.
        pub jailer: FormId = NONE,
        /// How many friends the player has among owners.
        pub friends: Vec<FactionFriends> = Vec::new(),
        /// Whether the player is breaking out of prison.
        pub is_escaping: bool = false,
        /// Whether crimes of the player are reported.
        pub crimes_are_reported: bool = true,
        /// Whether one does not see the player's own hands.
        pub hides_hands: bool = false,
        /// Whether the game led the player somewhere.
        pub is_led_to: bool = false,
        /// Whether the game led the player away from somewhere.
        pub is_led_from: bool = false,
        /// Whether a package leads the player.
        pub is_led_by_package: bool = false,
        /// Crosshairs that magic shows, which an older game has. Their meaning is not known.
        pub magic_crosshairs: Vec<u32> = Vec::new(),
        /// What the player last had in one hand.
        pub last_held: Vec<HeldItem> = Vec::new(),
        /// How many perks the player can still choose.
        pub perk_points: u8 = 0,
        /// Lines that are only said again after a while.
        pub resting_lines: Vec<SaidLine> = Vec::new(),
        /// How long until the next strong blow, in seconds.
        pub power_attack_seconds: f32 = 0.0,
        /// Whether the game explained health.
        pub knows_health: bool = false,
        /// Whether the game explained magic, which an older game has.
        pub knows_magic: bool = false,
        /// Whether the game explained action points.
        pub knows_stamina: bool = false,
        /// Whether the game looks for somebody that the player aims at.
        pub finds_aim: bool = true,
        /// Whether an empty weapon is loaded again by itself.
        pub reloads_by_itself: bool = true,
        /// Whether the player looks through a scope that fills the screen.
        pub uses_scope: bool = false,
        /// How full the meter for critical hits is.
        pub critical_charge: f32 = 0.0,
        /// How many critical hits the player has saved up.
        pub critical_hits: u32 = 0,
        /// How many they can save up.
        pub most_critical_hits: u32 = 0,
        /// Rumors that the player heard.
        pub rumors: LongList<FormId> = LongList::default(),
        /// A line that is tried, for somebody who looks for an error.
        pub tried_line: FormId = NONE,
        /// Whether the player just persuaded somebody, and is to be rewarded for it.
        pub is_rewarded_for_speech: bool = false,
        /// For how long the player's arms have been moving back to where they belong, in seconds.
        pub arms_return_seconds: f32 = 0.0,
        /// Whether they do so.
        pub arms_return: bool = false,
        /// What a command is about.
        pub command_target: FormId = NONE,
        /// Whether the radio of the Pip-Boy is on.
        pub radio_is_on: bool = false,
        /// The frequency that it is tuned to.
        pub radio_frequency: f32 = 0.0,
        /// Whether the light of the Pip-Boy is on.
        pub light_is_on: bool = false,
        /// The only scene that can take the camera for a talk.
        pub dialogue_camera_scene: FormId = NONE,
        /// Who leaves a workbench for the player.
        pub leaves_workbench: FormId = NONE,
        /// The workbench.
        pub left_workbench: FormId = NONE,
        /// What the player uses for as long as they hold the key.
        pub held_activation: FormId = NONE,
        /// Who says hello to the player.
        pub hello: FormId = NONE,
        /// What is left for the weapons of the player.
        pub ammo: LongList<Ammo> = LongList::default(),
        /// Whether companions do not chat.
        pub companions_are_silent: bool = false,
        /// How long until others are told again that the player shoots, in seconds.
        pub shot_seconds: f32 = 0.0,
        /// Whether somebody chats.
        pub is_chatted: bool = false,
        /// Lines for persuading that can only be tried again after a while.
        pub resting_persuasions: Vec<SaidLine> = Vec::new(),
        /// Terminals that locked the player out.
        pub locked_terminals: LongList<LockedTerminal> = LongList::default(),
        /// The frame of power armor that the player used last.
        pub last_power_armor: FormId = NONE,
        /// What the player threw last.
        pub last_thrown: FormId = NONE,
        /// Whether the player is on an elevator.
        pub is_on_elevator: bool = false,
        /// Whether somebody answers to a command.
        pub command_is_answered: bool = false,
        /// Which view comes next: 0 for none.
        pub queued_view: i8 = 0,
        /// Which parts of the HUD are left out while the player is being made.
        pub creation_hud: u32 = 0,
        /// Whether the HUD is that of a memory.
        pub is_in_memory: bool = false,
        /// Whether this game was ever played with mods.
        pub was_modded: bool = false,
    }

    /// How fast the player was at some moment.
    pub struct Velocity {
        /// In game units per second.
        pub velocity: [f32; 3] = [0.0; 3],
        /// When.
        pub time: f32 = NEVER,
    }

    /// Where the player is to go.
    pub struct Destination {
        /// The world.
        pub world: FormId = NONE,
        /// The place in it.
        pub position: [f32; 3] = [0.0; 3],
        /// How the player is turned, in radians.
        pub rotation: [f32; 3] = [0.0; 3],
        /// The furniture that the player is put on.
        pub furniture: FormId = NONE,
        /// The marker that the player travels to.
        pub marker: FormId = NONE,
        /// Whether the weather is chosen anew.
        pub resets_weather: bool = true,
        /// Whether the game may save then.
        pub allows_saving: bool = true,
        /// Whether no loading screen is shown.
        pub hides_loading: bool = false,
        /// Whether the sky changes slowly.
        pub blends_sky: bool = false,
    }

    /// An entry of a quest in the journal.
    pub struct JournalEntry {
        /// The quest.
        pub quest: FormId = NONE,
        /// The number of the stage.
        pub stage: u16 = 0,
        /// Which of its entries.
        pub number: u8 = 0,
    }

    /// An objective in the journal.
    pub struct JournalObjective {
        /// The quest.
        pub quest: FormId = NONE,
        /// The number of the objective.
        pub objective: u32 = 0,
        /// Which texts of the quest belong to it.
        pub instance: u32 = 0,
        /// What became of it, by the numbers of [`ObjectiveState`](f4_save::quest::ObjectiveState).
        pub state: u32 = 0,
    }

    /// What a faction wants for crimes, in caps. Infamy is all that there ever was.
    pub struct Bounty {
        /// The faction.
        pub faction: FormId = NONE,
        /// For crimes without violence.
        pub peaceful: f32 = 0.0,
        /// For crimes with violence.
        pub violent: f32 = 0.0,
        /// The infamy for crimes without violence.
        pub peaceful_infamy: f32 = 0.0,
        /// The infamy for crimes with violence.
        pub violent_infamy: f32 = 0.0,
    }

    /// What the player stole from a faction, in caps.
    pub struct Theft {
        /// The faction.
        pub faction: FormId = NONE,
        /// What was worth how much that nobody saw.
        pub unseen: i32 = 0,
        /// What was worth how much that was a crime.
        pub seen: i32 = 0,
    }

    /// How many friends the player has in a faction that owns something.
    pub struct FactionFriends {
        /// The faction.
        pub faction: FormId = NONE,
        /// How many there are, by how good friends they are.
        pub counts: [u16; 4] = [0; 4],
    }

    /// A line that can be said again after a while.
    pub struct SaidLine {
        /// The line.
        pub line: FormId = NONE,
        /// The date on which it was said, packed as by the original.
        pub date: u32 = 0,
        /// The hour of the day.
        pub hour: f32 = 0.0,
    }

    /// A terminal that the player cannot try again for a while.
    pub struct LockedTerminal {
        /// The terminal.
        pub terminal: FormId = NONE,
        /// Until when.
        pub until: f32 = 0.0,
    }
}

/// The crime for which the player resists arrest, by its kind and its place among those of the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResistedCrime(pub Option<(u8, u16)>);

impl ResistedCrime {
    /// The kind that says that there is none.
    const NO_KIND: u8 = u8::MAX;
}

impl Stored for ResistedCrime {
    fn read(source: &mut Source<'_, '_>) -> Result<Self> {
        match source.number()? {
            Self::NO_KIND => Ok(Self(None)),
            kind => Ok(Self(Some((kind, source.number()?)))),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self.0 {
            Some((kind, place)) => {
                kind.write(writer);
                place.write(writer);
            }
            None => Self::NO_KIND.write(writer),
        }
    }
}

impl SavedPlayer {
    /// The oldest layout that can be read. The newest differences are far older.
    pub const OLDEST_LAYOUT: u8 = 67;

    /// Reads it from the place behind what every actor has.
    ///
    /// # Errors
    ///
    /// If the data is broken, or older than [`OLDEST_LAYOUT`](Self::OLDEST_LAYOUT).
    pub fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let version = reader.version();
        let mut source = Source::new(reader);
        if version < Self::OLDEST_LAYOUT {
            return Err(source.invalid(format!("the layout {version} of the player is too old")));
        }
        Stored::read(&mut source)
    }

    /// Writes it.
    pub fn write(&self, writer: &mut Writer<'_>) {
        Stored::write(self, writer);
    }
}
