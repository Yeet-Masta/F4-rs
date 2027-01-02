//! What scripts wait for, and what they want to be told about.
//!
//! Who is told is an [object](super::Object), by its number. Whoever owns these things in the game, such as timers, takes
//! its part of them.

use f4_forms::FormId;

use super::{
    bytes,
    deed::DelayedDeed,
    expect_version,
    value::{ObjectNumber, TextId, Thing},
};
use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, Text, fields, read_part, write_part},
};

/// Text whose length takes four bytes. That of a plain [`Text`] takes two.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LongText(pub Text);

impl Field for LongText {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let length: u32 = reader.read()?;
        Ok(Self(Text(reader.bytes(length as usize)?.into())))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let Text(text) = &self.0;
        u32::try_from(text.len()).unwrap_or(u32::MAX).write(writer);
        writer.bytes(text);
    }
}

/// The version of the layout.
const VERSION: u16 = 17;

/// Declares the whole part, whose fields are stored in this order behind the version.
macro_rules! waiting {
    ($($(#[$about:meta])* $name:ident: $type:ty,)*) => {
        /// What scripts wait for, and what they want to be told about.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct Waiting { $($(#[$about])* pub $name: $type,)* }

        impl Field for Waiting {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                expect_version(reader, "what scripts wait for", VERSION)?;
                Ok(Self { $($name: Field::read(reader)?,)* })
            }

            fn write(&self, writer: &mut Writer<'_>) {
                VERSION.write(writer);
                $(self.$name.write(writer);)*
            }
        }
    };
}

waiting! {
    /// Stacks that wait for some time, which also goes by in menus.
    waits: LongList<Wait>,
    /// Stacks that wait for some time outside of menus.
    waits_outside_menus: LongList<Wait>,
    /// Stacks that wait for some time of the game.
    game_waits: LongList<Wait>,
    /// Timers that scripts have started, the next one first.
    timers: LongList<Timer>,
    /// The same for time of the game.
    game_timers: LongList<Timer>,
    /// The names of logs that scripts write.
    logs: LongList<LongText>,
    /// What scripts asked for and the last frame had no time for, of what the game does before all else. It comes in the
    /// frame after the next one.
    left_over_deeds: LongList<DelayedDeed>,
    /// The same for what was asked for since then. It comes in the next frame.
    new_deeds: LongList<DelayedDeed>,
    /// As `left_over_deeds`, of what the game does after everything is drawn.
    left_over_deeds_after_drawing: LongList<DelayedDeed>,
    /// As `new_deeds`, of what the game does after everything is drawn.
    new_deeds_after_drawing: LongList<DelayedDeed>,
    /// Who wants to know whether somebody sees something.
    sights: LongList<Sight>,
    /// Who wants to know when the player sleeps.
    sleep: LongList<ObjectNumber>,
    /// Who wants to know about numbers that the game counts.
    statistics: LongList<Statistic>,
    /// Which items scripts want to know about.
    inventories: LongList<Inventory>,
    /// Who wants to know about events that scripts themselves send.
    custom_events: LongList<CustomEvents>,
    /// Who wants to know about hits.
    hits: LongList<Registration<HitFilters>>,
    /// Who wants to know about effects of magic.
    magic: LongList<Registration<MagicFilters>>,
    /// Who wants to know about damage by radiation.
    radiation: LongList<Registration<ObjectNumber>>,
    /// Who wants to know how far apart two things are.
    distances: LongList<Distance>,
    /// Who wants to know when menus open and close.
    menus: LongList<Menu>,
    /// Who wants to know about the menu for faces.
    face_menu: LongList<ObjectNumber>,
    /// Who wants to know about hints of the tutorial, by their names.
    tutorials: LongList<Menu>,
    /// Who wants to know when the player waits.
    player_waits: LongList<ObjectNumber>,
    /// Who wants to know when the player is somewhere else at once.
    teleports: LongList<ObjectNumber>,
    /// References that fade in or out for a script that waits.
    fading: LongList<Fading>,
    /// What scripts want to know about animations.
    animations: LongList<AnimationEvents>,
    /// Stacks that wait until an actor has got somewhere.
    paths: LongList<PathRequest>,
    /// Stacks that wait until a quest has started.
    quest_starts: LongList<StageWaits>,
    /// Stacks that wait for stages of quests.
    quest_stages: LongList<QuestStages>,
    /// Stacks that wait until the story teller has done something about an event.
    story_events: LongList<StageWaits>,
    /// Stacks that wait for the end of a sound.
    sounds: LongList<Sound>,
}

/// Who wants to know whether somebody sees something.
#[derive(Clone, Debug, PartialEq)]
pub struct Sight {
    /// The script.
    pub object: ObjectNumber,
    /// Who looks.
    pub viewer: Thing,
    /// At what.
    pub target: Thing,
    /// Whether it is told when that begins, or when it ends.
    pub kind: SightKind,
    /// The names of the nodes between which nothing may be, or empty ones. Without them it counts whether an actor
    /// notices the target.
    pub nodes: Option<[TextId; 2]>,
}

impl Field for Sight {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let has_nodes = match reader.read::<u8>()? {
            0 => false,
            1 => true,
            kind => return Err(reader.invalid(format!("looking in the way {kind}")).into()),
        };
        Ok(Self {
            object: Field::read(reader)?,
            viewer: Field::read(reader)?,
            target: Field::read(reader)?,
            kind: Field::read(reader)?,
            nodes: read_part(reader, has_nodes)?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.nodes.is_some().write(writer);
        self.object.write(writer);
        self.viewer.write(writer);
        self.target.write(writer);
        self.kind.write(writer);
        write_part(&self.nodes, writer);
    }
}

// Not `fields!`, as that knows no parameters.
/// What scripts want to know about a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Registration<T> {
    /// The thing. 0 is any.
    pub thing: Thing,
    /// Who is told, and if it depends on something, about what.
    pub objects: LongList<T>,
}

impl<T: Field> Field for Registration<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { thing: Field::read(reader)?, objects: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.thing.write(writer);
        self.objects.write(writer);
    }
}

fields! {
    /// A stack that waits for some time.
    pub struct Wait {
        /// How many milliseconds are left. It can be over already.
        pub left: i32,
        /// The stack.
        pub stack: u32,
    }

    /// A timer.
    pub struct Timer {
        /// How many milliseconds are left. It can be over already.
        pub left: i32,
        /// The number that the script has given it.
        pub number: u32,
        /// Who is told.
        pub object: ObjectNumber,
    }

    /// Who wants to know about a number that the game counts.
    pub struct Statistic {
        /// The name of the number.
        pub name: LongText,
        /// Who is told, and when.
        pub targets: LongList<StatisticTarget>,
    }

    /// Who is told about a number.
    pub struct StatisticTarget {
        /// The script.
        pub object: ObjectNumber,
        /// It is told once the number is this high.
        pub threshold: i32,
    }

    /// Which items a script wants to know about.
    pub struct Inventory {
        /// The script.
        pub object: ObjectNumber,
        /// The items, or lists of items.
        pub filters: LongList<FormId>,
    }

    /// Who wants to know about events that a script sends.
    pub struct CustomEvents {
        /// The script that sends them.
        pub sender: ObjectNumber,
        /// Its events.
        pub events: LongList<super::EventTargets>,
    }

    /// Which hits a script wants to know about.
    pub struct HitFilters {
        /// The script.
        pub object: ObjectNumber,
        /// It is told if one of these fits.
        pub filters: LongList<HitFilter>,
    }

    /// Which hits count.
    pub struct HitFilter {
        /// Who hits. 0 is anybody.
        pub culprit: Thing,
        /// With what, or 0.
        pub source: FormId,
        /// With which projectile, or 0.
        pub projectile: FormId,
        /// Whether it has to be a strong attack.
        pub power: Trinary,
        /// Whether it has to be one that nobody expected.
        pub sneak: Trinary,
        /// Whether it has to be one with the side of the weapon.
        pub bash: Trinary,
        /// Whether it has to be blocked.
        pub block: Trinary,
        /// Whether hits count that fit. Otherwise all others count.
        pub is_match: bool,
    }

    /// Which effects of magic a script wants to know about.
    pub struct MagicFilters {
        /// The script.
        pub object: ObjectNumber,
        /// It is told if one of these fits.
        pub filters: LongList<MagicFilter>,
    }

    /// Which effects count.
    pub struct MagicFilter {
        /// Who casts them. 0 is anybody.
        pub caster: Thing,
        /// The effect, or 0.
        pub effect: FormId,
        /// Whether effects count that fit. Otherwise all others count.
        pub is_match: bool,
    }

    /// Who wants to know how far apart two things are.
    pub struct Distance {
        /// The script.
        pub object: ObjectNumber,
        /// The things.
        pub things: [Thing; 2],
        /// Whether it is told when they are closer, or farther apart.
        pub kind: DistanceKind,
        /// The square of the distance, in game units.
        pub squared: f32,
    }

    /// Who wants to know about something with a name.
    pub struct Menu {
        /// The name.
        pub name: Text,
        /// Who is told.
        pub objects: LongList<ObjectNumber>,
    }

    /// A reference that fades in or out.
    pub struct Fading {
        /// The reference.
        pub object: FormId,
        /// Whether it fades in.
        pub appears: bool,
    }

    /// What scripts want to know about the animations of a reference.
    pub struct AnimationEvents {
        /// The reference.
        pub object: FormId,
        /// The events.
        pub events: LongList<AnimationEvent>,
    }

    /// Who wants to know about an event in animations.
    pub struct AnimationEvent {
        /// Its name.
        pub name: LongText,
        /// Stacks that wait for it.
        pub waits: LongList<LatentAnimation>,
        /// Scripts that are told.
        pub objects: LongList<ObjectNumber>,
    }

    /// A stack that waits for an animation.
    pub struct LatentAnimation {
        /// How many events it still waits for.
        pub events_left: u32,
        /// The stack.
        pub stack: u32,
    }

    /// A stack that waits until an actor has got somewhere.
    pub struct PathRequest {
        /// The number of the request for a path.
        pub request: u32,
        /// The stack.
        pub stack: u32,
    }

    /// Stacks that wait for a quest or an event.
    pub struct StageWaits {
        /// The quest or the keyword of the event.
        pub form: FormId,
        /// The stacks.
        pub waits: LongList<StageWait>,
    }

    /// A stack that waits for a quest to start.
    pub struct StageWait {
        /// Whether the quest gets a stage then.
        pub sets_stage: bool,
        /// The stage.
        pub stage: u32,
        /// The stack.
        pub stack: u32,
    }

    /// Stages of a quest that stacks wait for.
    pub struct QuestStages {
        /// The quest.
        pub quest: FormId,
        /// The stages.
        pub stages: LongList<QuestStage>,
    }

    /// A stage that stacks wait for.
    pub struct QuestStage {
        /// The number of the stage.
        pub number: u32,
        /// Who waits for what.
        pub items: StageItems,
    }

    /// Who waits for the items of a stage.
    pub struct StageItems {
        /// The stacks.
        pub stacks: LongList<u32>,
        /// The items whose scripts have to end first.
        pub items: LongList<StageItem>,
        /// The number of the stage, once more.
        pub stage: u32,
    }

    /// An item of a stage.
    pub struct StageItem {
        /// Its number.
        pub number: u32,
        /// Whether its script has ended.
        pub is_done: bool,
    }

    /// Stacks that wait for the end of a sound.
    pub struct Sound {
        /// The number of the sound.
        pub sound: u32,
        /// The stacks.
        pub stacks: LongList<u32>,
    }
}

bytes! {
    /// What a filter asks for.
    pub enum Trinary {
        /// Either.
        Any = 0,
        /// It has to be so.
        Yes = 1,
        /// It must not be so.
        No = 2,
    }

    /// When a script is told about a distance.
    pub enum DistanceKind {
        /// Once it is less.
        Less = 0,
        /// Once it is more.
        More = 1,
    }

    /// When a script is told that somebody sees something.
    pub enum SightKind {
        /// Once it is seen.
        Gained = 0,
        /// Once it is not seen any more.
        Lost = 1,
    }
}
