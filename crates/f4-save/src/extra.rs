//! What only some references have, and things that somebody carries.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    ActorChanges, BaseActorChanges, ObjectChanges, Reader, ReferenceChanges, Writer,
    base_actor::{ChangedBaseActor, FactionRank},
    fields::{Field, LongList, Result, Stop, Text, fields},
    reference::flags,
};

// The bits that say that extra data is saved. Some have another meaning for objects than for actors.
const OWNER: u32 = ReferenceChanges::OWNER.bits();
const LINKS: u32 = ReferenceChanges::LINKS.bits();
const WORKSHOP: u32 = ReferenceChanges::WORKSHOP.bits();
const PROMOTED: u32 = ReferenceChanges::PROMOTED.bits();
const ACTIVATED_CHILDREN: u32 = ReferenceChanges::ACTIVATED_CHILDREN.bits();
const ENCOUNTER_ZONE: u32 = ReferenceChanges::ENCOUNTER_ZONE.bits();
const CREATED: u32 = ReferenceChanges::CREATED.bits();
const GAME_ONLY: u32 = ReferenceChanges::GAME_ONLY.bits();
const ITEM: u32 = ObjectChanges::ITEM.bits();
const AMMO: u32 = ObjectChanges::AMMO.bits();
const LOCK: u32 = ObjectChanges::LOCK.bits();
const TELEPORT: u32 = ObjectChanges::TELEPORT.bits();
const PACKAGE: u32 = ActorChanges::PACKAGE.bits();
const LOST_LIMBS: u32 = ActorChanges::LOST_LIMBS.bits();
const LEVELED_ACTOR: u32 = ActorChanges::LEVELED_ACTOR.bits();

/// Declares the kinds of extra data, each with its number in files, the bits that say that it is saved, and what
/// is stored.
macro_rules! extras {
    ($($(#[$about:meta])* $number:literal $name:ident($type:ty) if $changes:expr,)*) => {
        /// Something that only some references have. Things that somebody carries have it too.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Extra {
            $($(#[$about])* $name($type),)*
        }

        impl Extra {
            /// The number that files have for its kind.
            pub const fn number(&self) -> u8 {
                match self {
                    $(Self::$name(_) => $number,)*
                }
            }

            /// The bits of which one has to be set for it to be saved: those of [`ReferenceChanges`], and of
            /// [`ObjectChanges`] or [`ActorChanges`]. For things that somebody carries, [`ObjectChanges::ITEM`] is.
            pub const fn changes(&self) -> u32 {
                match self {
                    $(Self::$name(_) => $changes,)*
                }
            }
        }

        impl Field for Extra {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                match reader.read::<u8>()? {
                    $($number => Field::read(reader).map(Self::$name),)*
                    number => Err(Stop::Unknown(reader.invalid(format!("extra data of the kind {number:#04x}")))),
                }
            }

            fn write(&self, writer: &mut Writer<'_>) {
                self.number().write(writer);
                match self {
                    $(Self::$name(value) => value.write(writer),)*
                }
            }
        }
    };
}

extras! {
    /// Keywords that it has or lost since.
    0x0c Keywords(ChangedKeywords) if GAME_ONLY,
    /// Whether it cannot die, or only by the player.
    0x17 Essential(Essential) if GAME_ONLY,
    /// Where an actor began with a package.
    0x18 PackageStart(PackageStart) if PACKAGE,
    /// That actors follow it.
    0x1d Followers(()) if PACKAGE,
    /// How hard an actor from a leveled list is.
    0x1e LevelModifier(u32) if CREATED,
    /// Whether nothing can hurt it.
    0x1f Ghost(bool) if GAME_ONLY,
    /// Where a thing belongs that somebody carries.
    0x1c Origin(Origin) if ITEM,
    /// Whose it is.
    0x21 Owner(Owner) if OWNER | ITEM,
    /// The global that decides whether the owner minds.
    0x22 OwnerGlobal(FormId) if OWNER | ITEM,
    /// The rank in the faction that owns it, from which on one may have it.
    0x23 OwnerRank(i32) if OWNER | ITEM,
    /// How many there are.
    0x24 Count(u16) if ITEM,
    /// How much of its health it has, where 1 is all.
    0x25 Health(f32) if ITEM,
    /// How long it still burns or the like.
    0x27 TimeLeft(f32) if ITEM,
    /// How much charge is left.
    0x28 Charge(f32) if ITEM,
    /// Its lock.
    0x2a Lock(Lock) if LOCK,
    /// Where its door leads.
    0x2b Teleport(Teleport) if TELEPORT,
    /// What the map shows of a marker. The bits are not known yet.
    0x2c MapMarker(u8) if GAME_ONLY,
    /// Who was chosen from a leveled list.
    0x2d LeveledActor(Box<LeveledActor>) if LEVELED_ACTOR,
    /// The leveled list that it comes from. The original saves the number of today and never converts it, so it is
    /// wrong once the load order changed.
    0x2e LeveledItem(u32) if ITEM,
    /// Its size.
    0x2f Scale(f32) if ITEM,
    /// What it casts, if it is no actor.
    0x31 MagicCaster(ObjectCaster) if GAME_ONLY,
    /// Crimes of the player that an actor knows of.
    0x34 PlayerCrimes(Vec<Crime>) if GAME_ONLY,
    /// Its mods.
    0x35 Mods(Mods) if GAME_ONLY | ITEM,
    /// Who dropped it.
    0x38 Dropper(FormId) if GAME_ONLY,
    /// That nobody can wear it.
    0x3d NotWearable(()) if ITEM,
    /// The poison on it.
    0x3e Poison(Poison) if ITEM,
    /// The world or cell in which it began.
    0x48 StartingPlace(FormId) if ITEM,
    /// The key that it has among the favorites, or -1.
    0x49 Favorite(i8) if ITEM,
    /// To what it is linked.
    0x50 Links(Vec<LinkedReference>) if LINKS,
    /// When it activates its children, in seconds.
    0x53 ChildrenTimer(f32) if ACTIVATED_CHILDREN,
    /// Whether one can talk to it.
    0x54 CanTalkToPlayer(bool) if GAME_ONLY,
    /// How much health it has left until it breaks.
    0x55 ObjectHealth(f32) if GAME_ONLY,
    /// The model that it has since it is damaged.
    0x58 DamagedModel(DamagedModel) if GAME_ONLY,
    /// Its radius.
    0x59 Radius(f32) if CREATED,
    /// Ranks in factions that differ from the record.
    0x5b Factions(ChangedFactions) if GAME_ONLY,
    /// The limbs that an actor lost.
    0x5c LostLimbs(LostLimbs) if LOST_LIMBS,
    /// The number of whom to blame for it, or -1. They are in [`Part::ActorCauses`](crate::Part::ActorCauses).
    0x5d Cause(i32) if GAME_ONLY,
    /// How much ammunition is in it.
    0x6a Ammo(u32) if AMMO,
    /// The area with enemies that it belongs to.
    0x70 EncounterZone(FormId) if ENCOUNTER_ZONE,
    /// What it is saying.
    0x71 Speech(Box<Speech>) if GAME_ONLY,
    /// The sound of a creature that is awake.
    0x79 AwakeSound(AwakeSound) if GAME_ONLY,
    /// The pile of ash that became of it.
    0x85 AshPile(FormId) if GAME_ONLY,
    /// How an actor swims after another.
    0x87 SwimTrail(SwimTrail) if GAME_ONLY,
    /// The aliases of quests that it fills.
    0x88 Aliases(Vec<Alias>) if GAME_ONLY | ITEM,
    /// The location that it belongs to.
    0x89 Location(FormId) if CREATED,
    /// What kind of reference it is in a location.
    0x8b LocationType(FormId) if CREATED,
    /// What needs it to stay loaded.
    0x8c Promoters(Vec<FormId>) if PROMOTED,
    /// The outfit that it belongs to.
    0x8e Outfit(FormId) if ITEM,
    /// The scene that it is in.
    0x92 Scene(FormId) if GAME_ONLY,
    /// The alias that it was given for.
    0x95 FromAlias(Alias) if ITEM,
    /// Its name.
    0x99 Name(ChangedName) if GAME_ONLY | ITEM,
    /// Its enchantment.
    0x9b Enchantment(Enchantment) if ITEM,
    /// The number by which scripts find it among what somebody carries.
    0x9f UniqueId(UniqueId) if GAME_ONLY | ITEM,
    /// What one can do with it.
    0xa0 Interactions(Interactions) if GAME_ONLY | ITEM,
    /// The path on which a script moves it.
    0xa1 Path(Path) if GAME_ONLY,
    /// Its size, as it is drawn and as the reference has it.
    0xb0 DrawnScale([f32; 2]) if GAME_ONLY,
    /// The shape of something that bends, such as a wire.
    0xb4 Spline(Spline) if GAME_ONLY,
    /// The power armor in which an actor is.
    0xbb PowerArmor(PowerArmor) if GAME_ONLY,
    /// What belongs to a workshop.
    0xbf Workshop(Workshop) if WORKSHOP,
    /// What its radio plays.
    0xc0 Radio(Radio) if GAME_ONLY,
    /// Bones with all below them that are not drawn.
    0xc1 HiddenBones(Vec<Text>) if GAME_ONLY,
    /// Actor values of something that is no actor.
    0xc2 ActorValues(ActorValues) if GAME_ONLY,
    /// How much health each of its bodies has left.
    0xc6 BodyHealth(Vec<f32>) if GAME_ONLY,
    /// The rank of a mod.
    0xc9 ModRank(u32) if GAME_ONLY | ITEM,
    /// Sounds of its animations that go on.
    0xcf AnimationSounds(Vec<AnimationSound>) if GAME_ONLY,
    /// Wires to other things in a workshop.
    0xd0 PowerLinks(Vec<PowerLink>) if WORKSHOP,
    /// How much the player invested in a shop.
    0xd3 Invested(u32) if GAME_ONLY,
    /// The voice of an actor.
    0xd5 Voice(FormId) if GAME_ONLY,
}

fields! {
    /// Keywords that differ from those of the record.
    pub struct ChangedKeywords {
        /// The keywords.
        pub keywords: Vec<FormId>,
        /// For each of them, whether it has it now.
        pub has: Vec<bool>,
    }

    /// Who can kill an actor, if that is not as the base says.
    pub struct Essential {
        /// Whether nobody can.
        pub is_essential: Override,
        /// Whether only the player can.
        pub is_protected: Override,
    }

    /// Where an actor began with a package.
    pub struct PackageStart {
        /// The cell or world.
        pub location: FormId,
        /// In game units.
        pub position: [f32; 3],
        /// Around the vertical axis, in radians.
        pub angle: f32,
    }

    /// Where a thing belongs.
    pub struct Origin {
        /// The reference that it was before somebody took it.
        pub reference: FormId,
        /// Who has it.
        pub container: FormId,
    }

    /// Who owns something.
    pub struct Owner {
        /// The person or faction.
        pub owner: FormId,
        /// The reference of that person, if only that one owns it.
        pub reference: FormId,
        /// Whether it is no crime to take it.
        pub is_free_to_take: bool,
    }

    /// A lock.
    pub struct Lock {
        /// How hard it is.
        pub level: u8,
        /// Whether it is locked, among others. The bits are not known yet.
        pub flags: u8,
        /// The key that opens it.
        pub key: FormId,
        /// How often somebody tried to pick it.
        pub tries: u32,
    }

    /// Where a door leads.
    pub struct Teleport {
        /// In game units.
        pub position: [f32; 3],
        /// In radians.
        pub angles: [f32; 3],
        /// The bits are not known yet.
        pub flags: u8,
        /// The door on the other side.
        pub door: FormId,
    }

    /// Something that is no actor, and casts a spell.
    pub struct ObjectCaster {
        /// What it casts.
        pub magic: Magic,
        /// The reference that casts.
        pub caster: FormId,
        /// Who is to blame.
        pub blamed: FormId,
    }

    /// Something that is cast. Times are in seconds.
    pub struct Magic {
        /// How far it is.
        pub state: u32,
        /// The spell or the like.
        pub spell: FormId,
        /// How long it still takes.
        pub timer: f32,
        /// What it costs.
        pub cost: f32,
        /// At whom or what.
        pub target: FormId,
        /// Until the next projectile.
        pub projectile_timer: f32,
    }

    /// A crime. The crimes themselves are in [`Part::Processes`](crate::Part::Processes).
    pub struct Crime {
        /// Its number among those of its kind.
        pub number: u32,
        /// What was done.
        pub kind: u32,
    }

    /// The mods of a thing.
    pub struct Mods {
        /// Which of the combinations in the record it is, or `FFFF` for none.
        pub combination: u16,
        /// The mods.
        pub mods: LongList<Mod>,
    }

    /// A mod on a thing.
    pub struct Mod {
        /// The mod.
        pub form: FormId,
        /// Which of several equal places it is on.
        pub place: u8,
        /// Its rank.
        pub rank: u8,
        /// Whether it is switched off.
        pub is_disabled: bool,
    }

    /// Poison on a weapon.
    pub struct Poison {
        /// The poison.
        pub poison: FormId,
        /// For how many hits it lasts.
        pub count: u32,
    }

    /// A link to another reference.
    pub struct LinkedReference {
        /// What the link means.
        pub keyword: FormId,
        /// The other one.
        pub reference: FormId,
    }

    /// The model of something that is damaged.
    pub struct DamagedModel {
        /// The form whose record has the model.
        pub form: FormId,
        /// Which one of its models.
        pub index: i32,
    }

    /// Factions of an actor that differ from those of the base.
    pub struct ChangedFactions {
        /// Factions, and the ranks in them.
        pub ranks: Vec<FactionRank>,
        /// Who minds crimes against them.
        pub crime_faction: FormId,
        /// Whether nobody does.
        pub has_no_crime_faction: bool,
    }

    /// The limbs that an actor lost.
    pub struct LostLimbs {
        /// Has a bit for each.
        pub limbs: u16,
        /// What the actor died of, or -1.
        pub cause_of_death: i32,
        /// What was hit last, or -1.
        pub last_hit: i32,
        /// Whether somebody ate of the body.
        pub is_eaten: bool,
        /// What killed the actor.
        pub killed_by: FormId,
        /// More about each.
        pub lost: Vec<LostLimb>,
    }

    /// A limb that came off.
    pub struct LostLimb {
        /// How far along the bone it was cut, in the units of the game.
        pub offset: f32,
        /// Which one it is.
        pub limb: u8,
        /// Whether it burst.
        pub is_exploded: bool,
        /// Whether it wears the same as the body.
        pub wears_the_same: bool,
        /// Whether it is off.
        pub is_removed: bool,
        /// Whether it is falling to ash or to goo.
        pub is_disintegrating: bool,
        /// The bone at which it was cut.
        pub bone: Text,
        /// What it wears.
        pub worn: Vec<Worn>,
    }

    /// Something that is worn.
    pub struct Worn {
        /// What it is.
        pub base: FormId,
        /// Which of the stacks of the one who carries it, or `FFFFFFFF`.
        pub stack: u32,
    }

    /// What something says.
    pub struct Speech {
        /// The topic.
        pub topic: FormId,
        /// Whether the voice ended.
        pub is_voice_done: bool,
        /// For the voice, in seconds.
        pub timer: f32,
        /// The branch of dialogue that it is in, and does not leave.
        pub dialogue_branch: FormId,
        /// How long the voice takes, in seconds.
        pub length: f32,
        /// The lines.
        pub lines: Lines,
        /// How the voice sounds.
        pub output: FormId,
        /// The category of the sound.
        pub category: FormId,
        /// The number of the running sound.
        pub sound: u32,
    }

    /// Lines that somebody says one after the other.
    pub struct Lines {
        /// The lines.
        pub lines: Vec<Line>,
        /// Which one is next, or -1.
        pub current: i16,
        /// The record that they come from.
        pub info: FormId,
        /// Its topic.
        pub topic: FormId,
        /// Its quest.
        pub quest: FormId,
        /// Who says them.
        pub speaker: FormId,
        /// Whether the last one ended.
        pub is_done: bool,
    }

    /// A line of dialogue.
    pub struct Line {
        /// What is shown.
        pub text: Text,
        /// The file with the voice.
        pub voice: Text,
        /// Whether the face shows an emotion.
        pub uses_emotion: bool,
        /// What the speaker does meanwhile.
        pub speaker_idle: FormId,
        /// What the listener does meanwhile.
        pub listener_idle: FormId,
        /// A sound instead of a voice.
        pub sound: FormId,
        /// Whether the lips move with that sound.
        pub moves_lips: bool,
        /// How strong the emotion is, in percent.
        pub emotion: u16,
        /// How the face moves.
        pub face: FormId,
        /// Whether it stops when the scene ends.
        pub ends_with_scene: bool,
    }

    /// The sound of a creature that is awake.
    pub struct AwakeSound {
        /// How loud it is.
        pub volume: f32,
        /// What it does.
        pub state: u32,
    }

    /// The way of an actor that others swim after.
    pub struct SwimTrail {
        /// Where the leader is, in game units.
        pub leader: [f32; 3],
        /// The navigation mesh there.
        pub leader_mesh: FormId,
        /// What the leader does.
        pub leader_state: u32,
        /// The way.
        pub steps: Vec<SwimStep>,
    }

    /// A place where the leader got into water or out of it.
    pub struct SwimStep {
        /// Where it begins, in game units.
        pub start: [f32; 3],
        /// The navigation mesh there.
        pub start_mesh: FormId,
        /// Where it ends, in game units.
        pub end: [f32; 3],
        /// The navigation mesh there.
        pub end_mesh: FormId,
        /// Whether it leads into the water.
        pub enters_water: bool,
    }

    /// An alias of a quest.
    pub struct Alias {
        /// The quest.
        pub quest: FormId,
        /// Its number in the quest.
        pub alias: u32,
    }

    /// An enchantment on a thing.
    pub struct Enchantment {
        /// The enchantment.
        pub enchantment: FormId,
        /// How much charge it has when it is full.
        pub charge: u16,
    }

    /// The number of a thing that somebody carries.
    pub struct UniqueId {
        /// The number.
        pub number: u16,
        /// What the one who carries it is a reference of.
        pub base: FormId,
    }

    /// A path on which something is moved.
    pub struct Path {
        /// Where it begins.
        pub start: PathEnd,
        /// Where it leads.
        pub goal: PathEnd,
        /// In game units in a second.
        pub speed: f32,
        /// The highest speed of turning, or 0 for any.
        pub turning_speed: f32,
        /// How far it is, from 0 to 1.
        pub progress: f32,
        /// The shape of the path.
        pub kind: u32,
    }

    /// The beginning or the end of a path.
    pub struct PathEnd {
        /// In game units.
        pub position: [f32; 3],
        /// The direction of the path there.
        pub tangent: [f32; 3],
        /// In radians.
        pub angles: [f32; 3],
    }

    /// The shape of something that bends.
    pub struct Spline {
        /// How thick it is.
        pub thickness: f32,
        /// How many pieces it has for its length.
        pub detail: f32,
        /// Half of the distance between its ends, in game units.
        pub half_extents: [f32; 3],
        /// Whether its end hangs loose.
        pub is_detached: bool,
        /// What was in memory there. It means nothing, and only makes saves come out the same.
        pub unused: [u8; 3],
    }

    /// Power armor with somebody in it.
    pub struct PowerArmor {
        /// The reference that it was before.
        pub furniture: FormId,
        /// How far they are in getting in or out.
        pub state: u8,
    }

    /// What belongs to a workshop.
    pub struct Workshop {
        /// Things that share power.
        pub grids: LongList<PowerGrid>,
        /// What was scrapped.
        pub scrapped: LongList<Scrapped>,
    }

    /// Things that share power.
    pub struct PowerGrid {
        /// What is connected.
        pub wires: LongList<Wire>,
        /// How much power there is.
        pub capacity: f32,
        /// How much is used.
        pub load: f32,
        /// What gets power.
        pub powered: Vec<FormId>,
    }

    /// A connection between two things.
    pub struct Wire {
        /// What it connects.
        pub ends: [FormId; 2],
        /// The wire itself.
        pub wire: FormId,
    }

    /// Things that were scrapped.
    pub struct Scrapped {
        /// What they were.
        pub base: FormId,
        /// How many.
        pub count: u32,
    }

    /// What a radio plays.
    pub struct Radio {
        /// The frequency.
        pub frequency: f32,
        /// How loud it is.
        pub volume: f32,
        /// Whether it is on.
        pub is_on: bool,
        /// How it sounds.
        pub output: FormId,
    }

    /// Actor values that differ from those of the record.
    #[derive(Default)]
    pub struct ActorValues {
        /// Actor values with their bases.
        pub bases: Vec<BaseValue>,
        /// Actor values with what is added to them.
        pub modifiers: Vec<ValueModifiers>,
    }

    /// The base of an actor value.
    pub struct BaseValue {
        /// The actor value.
        pub value: FormId,
        /// How high it is.
        pub base: f32,
    }

    /// What is added to an actor value.
    pub struct ValueModifiers {
        /// The actor value.
        pub value: FormId,
        /// For good.
        pub permanent: f32,
        /// For a time.
        pub temporary: f32,
        /// What was used up, such as lost health.
        pub damage: f32,
    }

    /// A sound of an animation.
    pub struct AnimationSound {
        /// What the animation calls it.
        pub event: Text,
        /// The bone at which it sounds.
        pub bone: Text,
        /// The number of the sound. Whether the load order matters for it is not known yet.
        pub sound: u32,
    }

    /// A wire to another thing.
    pub struct PowerLink {
        /// The other thing.
        pub reference: FormId,
        /// The number that the original keeps with it. What it means is not known yet.
        pub number: u32,
    }
}

bitflags! {
    /// What one cannot do with a reference. Other bits are kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Interactions: u32 {
        /// Nobody can activate it.
        const BLOCKED = 1;
        /// The player cannot activate it.
        const BLOCKED_FOR_PLAYER = 1 << 1;
        /// Scripts do not hear when it is loaded.
        const NO_LOAD_EVENTS = 1 << 2;
        /// The text for activating it is not shown.
        const NO_TEXT = 1 << 3;
        /// The player had it once.
        const PLAYER_HAD_IT = 1 << 5;
        /// Its place for wires does not move.
        const FIXED_CONNECTOR = 1 << 6;

        const _ = !0;
    }
}
flags!(Interactions);

/// An answer that a script gave instead of the record. Without one, the record counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Override(pub Option<bool>);

impl Field for Override {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u8>()? {
            0 => Ok(Self(None)),
            1 => Ok(Self(Some(true))),
            2 => Ok(Self(Some(false))),
            answer => Err(reader.invalid(format!("the answer {answer}, which is neither yes nor no")).into()),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let answer: u8 = match self.0 {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        };
        answer.write(writer);
    }
}

/// An actor that was chosen from a leveled list.
#[derive(Clone, Debug, PartialEq)]
pub struct LeveledActor {
    /// What the record says that the actor is.
    pub original: FormId,
    /// What was chosen, for each of the things that a base can take from a template.
    pub templates: [FormId; 13],
    /// What the actor is now. The game made it.
    pub base: FormId,
    /// What changed about that.
    pub changes: BaseActorChanges,
    /// What it is now.
    pub changed: ChangedBaseActor,
}

impl Field for LeveledActor {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let (original, templates, base) = (Field::read(reader)?, Field::read(reader)?, Field::read(reader)?);
        let changes = BaseActorChanges::from_bits_retain(reader.read()?);
        Ok(Self { original, templates, base, changes, changed: ChangedBaseActor::read(changes, reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.original.write(writer);
        self.templates.write(writer);
        self.base.write(writer);
        self.changes.bits().write(writer);
        self.changed.write(writer);
    }
}

/// A name that differs from that of the record.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedName {
    /// Where it comes from.
    pub source: NameSource,
    /// Has [`IS_WRITTEN`](Self::IS_WRITTEN). The other bits are not known yet.
    pub flags: u16,
    /// What to put into the text, by the words that stand for it there.
    pub replacements: Vec<Replacement>,
}

/// Where the name of a reference comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum NameSource {
    /// A player or a script gave it.
    Given(Text),
    /// A quest gives it.
    Quest {
        /// The message with the text.
        message: FormId,
        /// The quest.
        quest: FormId,
        /// Which run of the quest it is for.
        instance: i32,
    },
}

fields! {
    /// A form whose name stands in a text.
    pub struct Replacement {
        /// What stands for it in the text.
        pub word: Text,
        /// The form.
        pub form: FormId,
    }
}

impl ChangedName {
    /// The bit of a name that the player or a script wrote, and not of one that the parts of a thing make.
    pub const IS_WRITTEN: u16 = 1;
}

impl NameSource {
    /// The number of the run of a quest for a name that was given.
    const GIVEN: i32 = -2;
}

impl Field for ChangedName {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let (message, quest, instance) = (Field::read(reader)?, Field::read(reader)?, reader.read()?);
        let flags = reader.read()?;
        let source = match (message, quest, instance) {
            (FormId(0), FormId(0), NameSource::GIVEN) => NameSource::Given(Field::read(reader)?),
            _ => NameSource::Quest { message, quest, instance },
        };
        Ok(Self { source, flags, replacements: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let (message, quest, instance, text) = match &self.source {
            NameSource::Given(text) => (FormId(0), FormId(0), NameSource::GIVEN, Some(text)),
            NameSource::Quest { message, quest, instance } => (*message, *quest, *instance, None),
        };
        message.write(writer);
        quest.write(writer);
        instance.write(writer);
        self.flags.write(writer);
        if let Some(text) = text {
            text.write(writer);
        }
        self.replacements.write(writer);
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{
        ActorValues, Alias, BaseValue, ChangedName, Essential, Extra, Lock, NameSource, Override, Radio, Replacement,
        ValueModifiers,
    };
    use crate::{
        BaseActorChanges, ChangedObject, ChangedReference, FormNumbers, Reader, ReferenceChanges, Text, Writer,
    };

    /// Three bytes for the form F.
    const FORM: [u8; 3] = [0x40, 0, 0x0f];

    /// Reads a list with one thing in it, and checks that it gives the same bytes again.
    fn read(extra: &[u8]) -> ChangedReference {
        let data = [&[1 << 2], extra].concat();
        let mut numbers = FormNumbers::default();
        let reader = Reader::new(&data, &numbers, 68);
        let object = ChangedObject::read(FormId(0x0100_0800), ReferenceChanges::GAME_ONLY, reader).unwrap();
        let mut writer = Writer::new(&mut numbers);
        object.write(&mut writer);
        assert_eq!(writer.finish(), data);
        object.reference
    }

    fn read_one(extra: &[u8]) -> Extra {
        let [extra] = <[Extra; 1]>::try_from(read(extra).extra.unwrap()).unwrap();
        extra
    }

    #[test]
    fn a_name_is_given_or_comes_from_a_quest() {
        let given = [&[0x99, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff, 1, 0, 3, 0][..], b"Dog", &[0]].concat();
        let source = NameSource::Given(Text(b"Dog"[..].into()));
        assert_eq!(read_one(&given), Extra::Name(ChangedName { source, flags: 1, replacements: Vec::new() }));

        let quest = [&[0x99][..], &FORM, &FORM, &[7, 0, 0, 0, 0, 0, 1 << 2, 2, 0], b"Me", &FORM].concat();
        let source = NameSource::Quest { message: FormId(0x0f), quest: FormId(0x0f), instance: 7 };
        let replacements = vec![Replacement { word: Text(b"Me"[..].into()), form: FormId(0x0f) }];
        assert_eq!(read_one(&quest), Extra::Name(ChangedName { source, flags: 0, replacements }));
    }

    #[test]
    fn who_can_die_is_as_the_base_says_or_not() {
        // The game keeps 0, 1 and 2, where a plain byte for yes and no would turn the 2 into a 1.
        let expected = Essential { is_essential: Override(Some(false)), is_protected: Override(None) };
        assert_eq!(read_one(&[0x17, 2, 0]), Extra::Essential(expected));
        let expected = Essential { is_essential: Override(None), is_protected: Override(Some(true)) };
        assert_eq!(read_one(&[0x17, 0, 1]), Extra::Essential(expected));
    }

    #[test]
    fn lists_have_their_length_in_front() {
        let aliases = [&[0x88, 2 << 2][..], &FORM, &[1, 0, 0, 0], &FORM, &[2, 0, 0, 0]].concat();
        let expected = [1, 2].map(|alias| Alias { quest: FormId(0x0f), alias });
        assert_eq!(read_one(&aliases), Extra::Aliases(expected.into()));
    }

    #[test]
    fn numbers_are_whole_or_have_a_fraction_as_in_the_game() {
        let one = 1.0f32.to_le_bytes();
        let values =
            [&[0xc2, 1 << 2][..], &FORM, &one, &[1 << 2], &FORM, &one, &[0; 4], &(-2.5f32).to_le_bytes()].concat();
        let expected = ActorValues {
            bases: vec![BaseValue { value: FormId(0x0f), base: 1.0 }],
            modifiers: vec![ValueModifiers { value: FormId(0x0f), permanent: 1.0, temporary: 0.0, damage: -2.5 }],
        };
        assert_eq!(read_one(&values), Extra::ActorValues(expected));

        let lock = [&[0x2a, 50, 1][..], &FORM, &[3, 0, 0, 0]].concat();
        assert_eq!(read_one(&lock), Extra::Lock(Lock { level: 50, flags: 1, key: FormId(0x0f), tries: 3 }));
        let radio = [&[0xc0][..], &98.5f32.to_le_bytes(), &one, &[1], &FORM].concat();
        let expected = Radio { frequency: 98.5, volume: 1.0, is_on: true, output: FormId(0x0f) };
        assert_eq!(read_one(&radio), Extra::Radio(expected));
        assert_eq!(read_one(&[0x23, 0xff, 0xff, 0xff, 0xff]), Extra::OwnerRank(-1));
        assert_eq!(read_one(&[0x24, 0x00, 0x01]), Extra::Count(256));
    }

    #[test]
    fn a_leveled_actor_has_the_changes_of_its_base() {
        let actor = |changes: BaseActorChanges, rest: &[u8]| {
            [&[0x2d][..], &FORM.repeat(15), &changes.bits().to_le_bytes(), rest].concat()
        };
        let name = BaseActorChanges::NAME | BaseActorChanges::SEX;
        let Extra::LeveledActor(named) = read_one(&actor(name, &[2, 0, b'M', b'e', 1])) else { panic!("no actor") };
        assert_eq!((named.changed.name, named.changed.is_female), (Some(Text(b"Me"[..].into())), Some(true)));
        assert_eq!((named.changed.races, named.templates), (None, [FormId(0x0f); 13]));

        // A face without colors and morphs, with the head part F, and without regions and tints.
        let face = [&[0, 1 << 2][..], &FORM, &[0; 1 + 4 + 4]].concat();
        let Extra::LeveledActor(actor) = read_one(&actor(BaseActorChanges::FACE, &face)) else { panic!("no actor") };
        assert_eq!(actor.changed.face.unwrap().parts, [FormId(0x0f)]);
    }
}
