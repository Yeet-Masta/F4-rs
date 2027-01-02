//! What commands want to happen to people, and to the quests and talk that they are in.

use f4_ai::{packages::rules::kind::Kind, values::Layer};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link,
    actor_value::ActorValue,
    cell::Cell,
    class::Class,
    combat::CombatStyle,
    effect::{ArtObject, ReferenceEffect},
    faction::Faction,
    global::Global,
    idle::Idle,
    magic::{MagicEffect, SpellKind},
    package::Package,
    perk::Perk,
    person::Person,
    quest::Quest,
    race::Race,
};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

use crate::{
    factions::{Attitude, relationships::Level},
    quests::ObjectiveState,
};

/// Something that a command wants to happen.
///
/// Whoever does it also does what always follows from it, such as that somebody without health dies. What only a command
/// lets follow is another deed.
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the text of each deed says what its fields are")]
pub enum Deed {
    // Actor values and levels.
    /// Something has this as the base of a value from now on.
    SetValue { of: ReferenceKey, value: Link<ActorValue>, to: f32 },
    /// Adds to what has changed a value.
    ChangeValue { of: ReferenceKey, layer: Layer, value: Link<ActorValue>, by: f32 },
    /// Takes back so much of the damage to a value.
    RestoreValue { of: ReferenceKey, value: Link<ActorValue>, by: f32 },
    /// Adds to the health of somebody in power armor. Its parts take what is less than 0.
    ChangeHealthInPowerArmor { of: ActorKey, by: f32 },
    /// The player used a skill so much, and learns from it.
    UseSkill { skill: Link<ActorValue>, by: f32 },
    /// A skill of the player rises by one point.
    RaiseSkill(Option<Link<ActorValue>>),
    /// The player has this level from now on, whatever their experience.
    SetPlayersLevel(u16),
    /// The player gets the experience for this level, if it is higher than theirs.
    RaisePlayerTo(u32),
    /// The player gets the levels for which they have the experience.
    UpdatePlayersLevel,
    /// Everybody with this base has this level.
    SetLevel { person: Link<Person>, level: u16 },
    /// The level of everybody with this base is that of the player, multiplied by what stands for the level.
    FollowPlayersLevel(Link<Person>),
    /// Everybody with this base has at least this level.
    SetLeastLevel { person: Link<Person>, level: u16 },
    /// Everybody with this base has at most this level.
    SetHighestLevel { person: Link<Person>, level: u16 },
    /// Somebody notices that the level of their base is another one.
    UpdateLevel(ActorKey),
    /// Everybody with this base has this class, or none.
    SetClass { person: Link<Person>, class: Option<Link<Class>> },
    /// Somebody forgets the bases of their values, as what these come from has changed.
    ForgetValues(ActorKey),

    // Life, and its end.
    /// Somebody who is down stands up, and can be killed.
    EndBleedout(ActorKey),
    /// Somebody dies, by the hand of the killer if there is one.
    Kill { who: ActorKey, killer: Option<ActorKey> },
    /// The whole body of somebody falls to pieces.
    BlowUp(ActorKey),
    /// Somebody comes back to life with what they had at first. If they are seen, their body is made anew.
    Resurrect { who: ActorKey, is_seen: bool },
    /// Everybody with this base cannot die, or only the player can kill them.
    SetEssential { person: Link<Person>, is_essential: bool },
    /// Everybody with this base can be killed by others than the player again, or not.
    SetProtected { person: Link<Person>, is_protected: bool },
    /// Nothing can hurt somebody, or everything can again.
    SetGhost { who: ActorKey, is_ghost: bool },
    /// Somebody who went down does not get up by themselves, or does again.
    SetStaysDown { who: ActorKey, stays_down: bool },
    /// Somebody turns to dust or goo, as after the last hit of an energy weapon.
    SetCriticalStage { who: ActorKey, stage: u32 },
    /// Somebody staggers as far as one can.
    Stagger(ActorKey),
    /// Somebody who lies there shows that their legs hurt.
    ShowHurtLegs(ActorKey),
    /// The limbs whose condition is this value cannot be used any more.
    CrippleLimbs { of: ActorKey, condition: Link<ActorValue> },
    /// Somebody vanishes, but is still known.
    Disable(ActorKey),

    // Fights.
    /// The player wakes up.
    WakePlayer,
    /// It no longer counts that somebody changed for a short time.
    ForgetBriefChange(ActorKey),
    /// Somebody began the fight that comes.
    BeginsFight(ActorKey),
    /// Somebody fights somebody else.
    Fight { who: ActorKey, against: ActorKey },
    /// Somebody who fights would rather have this opponent than any other.
    PreferOpponent { who: ActorKey, opponent: ActorKey },
    /// Somebody casts the spell that their package gives them for a fight on themselves.
    CastSpellOfPackage(ActorKey),
    /// Somebody stops fighting when they think about it next.
    EndFightSoon(ActorKey),
    /// Somebody stops fighting at once.
    StopFight(ActorKey),
    /// Nobody fights somebody any more, or is alarmed by them.
    StopFightsAndAlarms { about: ActorKey, also_of_teammates: bool },
    /// Somebody forgets what the player did to them.
    ForgetCrimesOfPlayer(ActorKey),
    /// Somebody is angry with the player, or not any more.
    SetAngry { who: ActorKey, is_angry: bool },
    /// Somebody draws their weapon, or puts it away.
    SetAlert { who: ActorKey, is_alert: bool },
    /// Somebody flees to a place or a thing, or just away.
    Flee { who: ActorKey, to_cell: Option<Link<Cell>>, to: Option<ReferenceKey> },
    /// Somebody fights like this, or as their base does.
    SetCombatStyle { who: ActorKey, style: Option<Link<CombatStyle>> },
    /// Somebody puts on what suits them best now.
    DressAnew(ActorKey),
    /// Somebody uses a weapon as a package of its own.
    UseWeapon(WeaponUse),
    /// Something fires a weapon, which it does not have to hold.
    FireWeapon { from: ReferenceKey, weapon: FormId, ammo: Option<FormId> },
    /// Somebody is pushed away from something.
    Push { who: ActorKey, from: ReferenceKey, force: f32 },
    /// Everything around something is pushed away.
    PushAllAround { what: ReferenceKey, force: f32, radius: f32 },
    /// VATS can aim at something, or cannot, if that is not as its record says.
    SetAgainstRecordInVats { what: ReferenceKey, is_against: bool },

    // Factions and what people are to each other.
    /// Somebody joins a faction.
    JoinFaction { who: ActorKey, faction: Link<Faction>, rank: i8 },
    /// Somebody gets a rank in a faction, or is thrown out with -1.
    SetFactionRank { who: ActorKey, faction: Link<Faction>, rank: i8 },
    /// Somebody gets a higher or lower rank in a faction that they are in.
    ChangeFactionRank { who: ActorKey, faction: Link<Faction>, by: i8 },
    /// Somebody leaves a faction.
    LeaveFaction { who: ActorKey, faction: Link<Faction> },
    /// Somebody leaves all factions.
    LeaveAllFactions(ActorKey),
    /// This faction hears of crimes against somebody.
    SetCrimeFaction { who: ActorKey, faction: Link<Faction> },
    /// A faction likes another one so much.
    SetLiking { of: Link<Faction>, other: Link<Faction>, to: i32 },
    /// A faction likes another one more or less than before.
    ChangeLiking { of: Link<Faction>, other: Link<Faction>, by: i32 },
    /// Members of a faction treat those of another one like this if there is a fight.
    SetAttitude { of: Link<Faction>, other: Link<Faction>, to: Attitude },
    /// Everybody works out anew whom to fight for.
    ForgetAttitudes,
    /// A faction remembers such a crime of the player, or forgets it.
    SetRemembered { faction: Link<Faction>, crime: Remembered, is_remembered: bool },
    /// The player is an enemy of a faction from now on.
    MakeEnemy(Link<Faction>),
    /// The player is no enemy of a faction any more, and it forgets their crimes.
    MakePeace(Link<Faction>),
    /// The player is no enemy any more of any faction whose people they hurt with somebody, who is not angry any more.
    MakePeaceForAllOf(ActorKey),
    /// Two people are this to each other.
    SetRelationship { people: [Link<Person>; 2], level: Level },
    /// Somebody works out anew whether to fight for somebody else.
    ForgetAttitudeTo { who: ActorKey, other: ActorKey },
    /// The story hears that two people are something else to each other.
    TellRelationship { people: [ActorKey; 2], before: Level, now: Level },

    // Crimes.
    /// Somebody was attacked and calls for help.
    AlarmAboutAttack { victim: ActorKey, attacker: ActorKey },
    /// Somebody notices a trespasser in the cell where that one is.
    AlarmAboutTrespasser { who: ActorKey, trespasser: ActorKey },
    /// Others notice that somebody steals something.
    AlarmAboutTheft { thief: ActorKey, thing: ReferenceKey },
    /// The player resists arrest for what they did to somebody, by this faction.
    ResistArrest { about: ActorKey, faction: Option<Link<Faction>> },
    /// The player owes this to a faction for crimes in which nobody was hurt.
    SetBounty { faction: Link<Faction>, caps: u32 },
    /// The player owes more or less to a faction.
    ChangeBounty { faction: Link<Faction>, is_violent: bool, caps: i32 },
    /// The player goes to jail.
    GoToJail { faction: Option<Link<Faction>>, loses_stolen_things: bool, is_shown: bool },
    /// Somebody is free again.
    EndArrest(ActorKey),

    // Owners.
    /// Something belongs to somebody, or to nobody.
    SetOwner { what: ReferenceKey, owner: Option<Who> },
    /// A cell and what is in it belongs to somebody.
    SetOwnerOfCell { cell: Link<Cell>, owner: Who },

    // Things that people have.
    /// Something gets things. Of a leveled list it gets some by chance, and of a list of forms so many of each. Whoever
    /// is not the player puts on what suits them better.
    AddItems { to: ReferenceKey, what: FormId, count: i32, is_silent: bool },
    /// Somebody gets one thing, without anybody being told.
    AddOne { to: ActorKey, what: FormId },
    /// Something loses things.
    RemoveItems { from: ReferenceKey, what: FormId, count: i32 },
    /// Somebody drops something.
    Drop { who: ReferenceKey, what: Option<FormId>, count: i32 },
    /// Something loses everything that it has, and the other one gets it.
    MoveAllItems { from: ReferenceKey, to: Option<ReferenceKey>, keeps_owners: bool },
    /// Something else gets the same things once more.
    CopyAllItems { from: ReferenceKey, to: Option<ReferenceKey> },
    /// The markers of quests that lead to somebody who has something may lead elsewhere now.
    UpdateQuestTargets(ReferenceKey),
    /// Something has what it had at first.
    ResetItems(ReferenceKey),
    /// The model of somebody is loaded anew.
    ReloadModel(ReferenceKey),
    /// Somebody gives up what came from leveled lists, and gets something new from them.
    TakeFromListsAnew(ActorKey),
    /// Somebody puts on what they wear by default.
    WearDefaults(ActorKey),
    /// Somebody puts on something else in place of what they lost.
    ReplaceWorn(ActorKey),
    /// Somebody puts something on or takes it into their hands. If it is fixed, they cannot take it off.
    Equip { who: ActorKey, what: FormId, count: u32, is_fixed: bool },
    /// Somebody takes something off that they wear. They may not be allowed to put it on again.
    Unequip { who: ActorKey, what: FormId, hand: u32, is_forbidden: bool },
    /// Something cannot be taken off any more, or can be again.
    SetFixed { who: ActorKey, what: FormId, is_fixed: bool },
    /// Somebody takes off the armor in this place.
    UnequipSlot { who: ReferenceKey, slot: u32 },
    /// What a base is worth, in caps.
    SetWorth { base: FormId, caps: i32 },
    /// A menu shows what a follower of the player has.
    OpenItemsOf(ActorKey),
    /// The player can take things that quests need, or see them in menus.
    SetShowsQuestItems(bool),
    /// A leveled list has something more, which did not come from a plugin.
    AddToList { list: FormId, what: FormId, level: u16, count: u16 },
    /// A leveled list has only what plugins say.
    RevertList(FormId),

    // Magic and perks.
    /// Somebody learns a spell. It did not work if they knew it.
    AddSpell { who: ActorKey, spell: FormId },
    /// Somebody forgets a spell. It did not work if they did not know it.
    RemoveSpell { who: ActorKey, spell: FormId },
    /// Somebody has a spell ready in a hand.
    ChooseSpell { who: ActorKey, spell: Option<FormId>, source: u32 },
    /// Somebody puts a spell into a hand, as if they had chosen it in the menu.
    EquipSpell { who: ActorKey, spell: FormId, source: u32 },
    /// Whatever somebody casts with a hand ends.
    InterruptHand { who: ActorKey, source: u32 },
    /// Whatever something casts ends.
    InterruptCasting(ReferenceKey),
    /// Somebody casts a spell at once, without any cost.
    Cast { who: ActorKey, spell: FormId, source: u32, at: Option<ReferenceKey> },
    /// Whatever something casts at once, without a hand, ends.
    InterruptCastingAtOnce(ReferenceKey),
    /// Something casts a spell at once on itself.
    CastOnSelf { by: ReferenceKey, spell: FormId },
    /// Somebody casts what is ready in their hands with both.
    CastWithBothHands { who: ActorKey, at: Option<ReferenceKey> },
    /// The magic ends that something worked on somebody who had it.
    DispelFrom { who: ActorKey, what: FormId },
    /// All magic that works on somebody ends.
    DispelAll(ActorKey),
    /// Magic that works on something and that has conditions looks at them again.
    CheckSpellConditions(ReferenceKey),
    /// Somebody gets a perk, or its next rank.
    AddPerk { who: ActorKey, perk: Link<Perk> },
    /// Somebody loses a perk.
    RemovePerk { who: ActorKey, perk: Link<Perk> },

    // How people look.
    /// A model is shown on something, for some seconds or if less than 0 until somebody ends it.
    ShowModel { on: ReferenceKey, model: Link<ArtObject>, seconds: f32, toward: Option<ReferenceKey>, hangs: Hanging },
    /// The surface of something looks different for some seconds, or if less than 0 until somebody ends it.
    ShowShader { on: ReferenceKey, shader: FormId, seconds: f32, toward: Option<ReferenceKey> },
    /// A model is no longer shown on something.
    HideModel { on: ReferenceKey, model: Link<ArtObject> },
    /// The surface of something does not look different any more.
    HideShader { on: ReferenceKey, shader: FormId },
    /// What happens where something flies against a surface happens where a line from something ends.
    ShowImpact(Impact),
    /// How much one sees of somebody, from 0 to 1.
    SetVisible { who: ActorKey, part: f32, fades: bool },
    /// Scripts want somebody to be seen like glass that bends light so much.
    SetBending { who: ActorKey, strength: f32 },
    /// One sees somebody as if nothing made them invisible.
    ShowWhole(ActorKey),
    /// Somebody is seen like glass now, or not any more.
    Bend { who: ActorKey, strength: Option<f32> },
    /// How much one sees of somebody is worked out again.
    UpdateVisible(ActorKey),
    /// Somebody gets another race.
    SetRace { who: ActorKey, race: Option<Link<Race>> },
    /// The body of somebody is made anew.
    MakeBodyAnew(ActorKey),
    /// A base has the name that a message has as its title.
    SetName { base: FormId, message: FormId },
    /// The menu opens in which one changes how somebody looks.
    OpenLooksMenu { who: Option<ReferenceKey>, mode: u32 },

    // What people do by themselves.
    /// Somebody thinks about what to do next.
    EvaluatePackage(ActorKey),
    /// A package waits, or goes on.
    SetWaiting { package: Link<Package>, waits: bool },
    /// Somebody who follows a path of a package stops there, or goes on.
    SetPatrolWaits { who: ActorKey, waits: bool },
    /// The timer at whose end the package of somebody ends has this much left.
    SetPackageTimer { who: ActorKey, left: f32 },
    /// Somebody does things by themselves, or nothing at all.
    SetActive { who: ActorKey, is_active: bool },
    /// Somebody turns their head to something, also after loading a save.
    LookAt { who: ActorKey, what: ReferenceKey },
    /// Somebody turns their whole body to something.
    Face { who: ActorKey, what: ReferenceKey },
    /// Somebody does not turn their head to anything any more.
    StopLooking(ActorKey),
    /// Somebody does not turn their body to anything any more.
    StopFacing(ActorKey),
    /// Somebody plays an animation that suits them now.
    PlayAnyIdle(ActorKey),
    /// Somebody plays this animation. It did not work if they cannot.
    PlayIdle { who: ActorKey, idle: Link<Idle>, with: Option<ReferenceKey> },
    /// The animation that somebody plays by themselves ends.
    EndIdle(ActorKey),
    /// Somebody is unconscious, or wakes up.
    SetUnconscious { who: ActorKey, is_unconscious: bool },
    /// Somebody cannot move, or can again.
    SetRestrained { who: ActorKey, is_restrained: bool },
    /// Somebody does not go where they wanted to.
    ForgetWay(ActorKey),
    /// Somebody does not wait for another animation.
    ForgetIdleTime(ActorKey),
    /// Somebody follows the player, or does not any more.
    SetTeammate { who: ActorKey, is_teammate: bool },
    /// The player does what a package says, or the one in front of the screen does again.
    SetPlayerDriven(bool),
    /// Somebody gets onto somebody else. It did not work if they cannot.
    Mount { who: ActorKey, mount: ActorKey },
    /// Somebody gets off. It did not work if they cannot.
    Dismount(ActorKey),
    /// Somebody rides on this one if they ride.
    SetHorse { who: ActorKey, horse: ActorKey },

    // Animations.
    /// The behavior of something gets an event. It did not work if that has no meaning now.
    SendAnimation { to: ReferenceKey, event: String },
    /// The behavior of somebody gets an event, and plays the animation in this file for it.
    SendAnimationFile { to: ActorKey, event: String, file: String },
    /// Everybody who listens to the behavior of something hears an event. It did not work if nobody could.
    TellAnimation { of: ReferenceKey, event: String, with: String },
    /// A variable of the behavior of something changes. It did not work if there is none that can have such a value.
    SetAnimationVariable { of: ReferenceKey, name: String, words: [String; 3] },

    // Quests and talk.
    /// A quest begins at once.
    StartQuest(Link<Quest>),
    /// A quest ends when quests are looked at next.
    StopQuest(Link<Quest>),
    /// A quest ends at once.
    EndQuest(Link<Quest>),
    /// A quest comes to a stage.
    SetStage { quest: Link<Quest>, stage: u16 },
    /// The player has finished a quest.
    CompleteQuest(Link<Quest>),
    /// A quest is as if it had never been anywhere.
    ResetQuest(Link<Quest>),
    /// A quest begins with what its aliases stand for already.
    BeginQuest(Link<Quest>),
    /// A quest looks at its conditions once in so many seconds.
    SetQuestDelay { quest: Link<Quest>, seconds: f32 },
    /// Something becomes of an objective.
    SetObjective { quest: Link<Quest>, objective: u16, to: ObjectiveState },
    /// The player has done everything that a quest wants.
    CompleteObjectives(Link<Quest>),
    /// The player has failed in everything that a quest still wants.
    FailObjectives(Link<Quest>),
    /// The texts of a quest have the value that a variable has now. It did not work if they do not have it.
    UpdateQuestText { quest: Link<Quest>, variable: Option<Link<Global>> },
    /// Somebody can talk about something from now on.
    AddTopic(FormId),
    /// Somebody goes to somebody else to talk.
    Talk { who: ActorKey, with: ActorKey, at: [Option<ReferenceKey>; 2] },
    /// Something is used, as if somebody had pressed the key for it.
    Activate { what: ReferenceKey, by: ReferenceKey },
    /// Something that talks does so with the voice of somebody.
    SetVoiceOfActivator { activator: FormId, actor: Option<ActorKey> },
    /// The words of everybody are shown, or only those of people who talk to the player.
    SetShowsAllWords(bool),

    // The player.
    /// The player reads at the edge of the screen that they have something now, or not any more.
    Announce { what: FormId, notice: Notice },
    /// The player is seen with what they wear now.
    UpdatePlayersBody,
    /// The player can do this, or cannot.
    SetControls { controls: Controls, are_on: bool },
    /// The player sleeps.
    Sleep { hours: i32 },
}

/// A crime of the player that a faction remembers until somebody lets it forget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remembered {
    /// The player attacked a member.
    Attack,
    /// The player murdered a member.
    Murder,
}

/// What the player reads about a thing or a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// They know this spell now.
    Learned,
    /// They wear it or have it in their hands.
    Equipped,
    /// They took it off.
    Unequipped,
}

/// How somebody uses a weapon as a package of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponUse {
    /// Who does.
    pub who: ActorKey,
    /// The weapon.
    pub weapon: Option<FormId>,
    /// Where they stand.
    pub at: Option<ReferenceKey>,
    /// At what they aim.
    pub target: Option<ReferenceKey>,
    /// Where the target has to be.
    pub target_at: Option<ReferenceKey>,
    /// How often they attack.
    pub attacks: i32,
    /// Whether they crouch to load the weapon.
    pub crouches_to_reload: bool,
    /// Whether they hold the trigger.
    pub holds_fire: bool,
    /// Whether they never miss.
    pub always_hits: bool,
    /// Whether it hurts nobody.
    pub does_no_damage: bool,
}

/// Where a model that is shown on something is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hanging {
    /// It is in front of the camera.
    pub is_on_camera: bool,
    /// It turns with the object.
    pub turns_with_object: bool,
}

/// An impact without anything that flies.
#[derive(Clone, Debug, PartialEq)]
pub struct Impact {
    /// What the line begins at.
    pub from: ReferenceKey,
    /// The name of the set of impacts.
    pub impacts: String,
    /// The part of the model that it begins at, or nothing for the model itself.
    pub node: String,
    /// Where it goes.
    pub direction: [f32; 3],
    /// How long it is, in game units.
    pub length: f32,
    /// Whether it turns with the node.
    pub turns_with_node: bool,
    /// Whether only the turn of the node itself counts, and not that of what it hangs on.
    pub is_local: bool,
}

bitflags::bitflags! {
    /// What the player can do with the controls.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Controls: u16 {
        /// Walk and jump.
        const MOVE = 1;
        /// Fight.
        const FIGHT = 1 << 1;
        /// Change between the first and the third person.
        const SWITCH_VIEW = 1 << 2;
        /// Look around.
        const LOOK = 1 << 3;
        /// Sneak.
        const SNEAK = 1 << 4;
        /// Open menus.
        const MENUS = 1 << 5;
        /// Use things.
        const ACTIVATE = 1 << 6;
        /// Open the journal.
        const JOURNAL = 1 << 7;
        /// Use VATS.
        const VATS = 1 << 8;
        /// Use favorites.
        const FAVORITES = 1 << 9;
    }
}

/// What a magic effect or a visual effect shows on something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// A model.
    pub model: Option<Link<ArtObject>>,
    /// How the surface looks.
    pub shader: Option<FormId>,
    /// Whether the model turns to a target.
    pub faces_target: bool,
    /// Where the model is.
    pub hangs: Hanging,
}

/// An objective of a quest, and what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveNow {
    /// The quest.
    pub quest: Link<Quest>,
    /// The number of the time for which its texts are, if the player knows of it.
    pub instance: u32,
    /// Its number.
    pub number: u16,
    /// What it says.
    pub text: String,
    /// What became of it.
    pub state: ObjectiveState,
}

/// A stage of a quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageNow {
    /// Its number.
    pub number: u16,
    /// How many entries it has.
    pub entries: usize,
    /// Whether the quest has been there.
    pub is_done: bool,
}

/// How far a quest is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestNow {
    /// Whether it goes on, or begins or ends.
    pub is_enabled: bool,
    /// Whether it is beginning or ending.
    pub waits_for_stage: bool,
    /// Whether only something that happens can begin it.
    pub starts_with_event: bool,
    /// Whether it goes on from the beginning of the game.
    pub starts_with_game: bool,
    /// The stage that it has come to.
    pub stage: u16,
    /// All of its stages.
    pub stages: Vec<StageNow>,
}

/// Nobody can do or answer something, as the part of the game for it does not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotThereYet;

/// What is known, or that nobody can know it yet.
pub type Known<T> = Result<T, NotThereYet>;

/// Declares questions that nobody can answer until somebody writes the method.
macro_rules! questions {
    ($($(#[$text:meta])* $question:ident($($name:ident: $asked:ty),*) -> $answer:ty;)*) => {
        $(
            $(#[$text])*
            ///
            /// # Errors
            ///
            /// If nobody can know it yet.
            fn $question(&self, $($name: $asked),*) -> Known<$answer> {
                $(let _ = $name;)*
                Err(NotThereYet)
            }
        )*
    };
}

/// What commands about people have to know, and who does what they want.
///
/// Whoever builds a part of the game writes the methods for it where this is implemented. Until then, commands that need
/// them say that they are not there yet.
pub trait Society {
    /// What is in the world with this number.
    fn reference(&self, id: FormId) -> Option<ReferenceKey>;

    /// The actor that something is, if it is one.
    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey>;

    /// What somebody is as something in the world.
    fn reference_of(&self, actor: ActorKey) -> ReferenceKey;

    /// The number of something in the world.
    fn id(&self, reference: ReferenceKey) -> FormId;

    /// What something is one of.
    fn base(&self, reference: ReferenceKey) -> Option<FormId>;

    /// What to call something in a line.
    fn name(&self, form: FormId) -> String;

    /// What to call something in the world in a line, which is the name of its base.
    fn name_of_base(&self, reference: ReferenceKey) -> String;

    /// Whether something is switched off.
    fn is_disabled(&self, reference: ReferenceKey) -> bool;

    /// Whether something was taken out of the game.
    fn is_deleted(&self, reference: ReferenceKey) -> bool;

    /// Writes a line into the console.
    fn print(&mut self, line: String);

    /// Does something, and says whether it worked. Only deeds that say so can fail to work.
    ///
    /// # Errors
    ///
    /// If nobody can do it yet. Then nothing has changed.
    fn do_deed(&mut self, deed: Deed) -> Known<bool>;

    questions! {
        /// The player.
        player() -> ActorKey;
        /// The base of somebody as a person, whatever list they come from.
        person(who: ActorKey) -> Link<Person>;
        /// The class of a person.
        class(person: Link<Person>) -> Option<Link<Class>>;
        /// The level of a person by their record, as it stands there.
        level_of_base(person: Link<Person>) -> u16;
        /// The race of somebody.
        race(who: ActorKey) -> Option<Link<Race>>;
        /// The level of somebody.
        level(who: ActorKey) -> u16;

        /// An actor value as it is now.
        value(of: ReferenceKey, value: Link<ActorValue>) -> f32;
        /// What sort of numbers an actor value can have.
        rule(value: Link<ActorValue>) -> ValueRule;
        /// Whether crippled limbs do nothing to somebody.
        ignores_crippled_limbs(who: ActorKey) -> bool;
        /// How much light somebody bends because they are invisible, between 0 and 1.
        invisibility(who: ActorKey) -> f32;
        /// The least and the greatest strength with which an invisible player bends light.
        strengths_of_invisibility() -> [f32; 2];

        /// Whether somebody is dead.
        is_dead(who: ActorKey) -> bool;
        /// Whether nothing can be done to somebody by magic, as they are dead or for another reason.
        is_invulnerable(who: ActorKey) -> bool;
        /// Whether somebody who cannot die is down.
        is_bleeding_out(who: ActorKey) -> bool;
        /// Whether somebody is unconscious.
        is_unconscious(who: ActorKey) -> bool;
        /// Whether the body of somebody falls to pieces when they die: the condition of the part that does.
        bursts(who: ActorKey) -> Option<Link<ActorValue>>;
        /// Whether somebody lies on the ground.
        is_knocked_down(who: ActorKey) -> bool;
        /// Whether somebody can move.
        can_move(who: ActorKey) -> bool;
        /// Whether somebody is in power armor.
        is_in_power_armor(who: ActorKey) -> bool;

        /// Whether the game does anything with somebody.
        is_processed(who: ActorKey) -> bool;
        /// Whether somebody is so close to the player that they do everything.
        is_near(who: ActorKey) -> bool;
        /// All who are that close, but for the player, in the order of the game.
        near() -> Vec<ActorKey>;
        /// All with whom the game does anything, but for the player.
        all_processed() -> Vec<ActorKey>;
        /// Whether somebody does things by themselves.
        is_active(who: ActorKey) -> bool;
        /// Whether the cell of something is loaded.
        is_cell_loaded(of: ReferenceKey) -> bool;
        /// Whether something has a model that is shown.
        has_model(what: ReferenceKey) -> bool;
        /// Whether there is physics in the cell of something.
        has_physics(what: ReferenceKey) -> bool;
        /// Whether the sleep or rest of the player goes on.
        is_player_asleep() -> bool;

        /// Whether somebody fights.
        is_in_combat(who: ActorKey) -> bool;
        /// Whether somebody fights somebody else.
        fights(who: ActorKey, other: ActorKey) -> bool;
        /// Whether somebody is an enemy of the player.
        is_hostile_to_player(who: ActorKey) -> bool;
        /// Whether somebody guards a place for a faction.
        is_guard(who: ActorKey) -> bool;
        /// Whether members of a faction of somebody fight each other without that being a crime.
        is_combatant(who: ActorKey) -> bool;
        /// Whether somebody talks.
        is_talking(who: ActorKey) -> bool;
        /// Whether somebody flees already.
        is_fleeing(who: ActorKey) -> bool;
        /// Whether the package of somebody has a spell for a fight, and they can cast it.
        has_spell_of_package(who: ActorKey) -> bool;
        /// Whether VATS can aim at things of this kind, as their record says.
        is_target_in_vats(what: ReferenceKey) -> bool;
        /// Whether something can be destroyed or shot at, so that VATS can know it at all.
        can_be_target(what: ReferenceKey) -> bool;

        /// Somebody from a faction who is close to the player, to call for help.
        member_near(faction: Link<Faction>) -> Option<ActorKey>;
        /// The faction that hears of crimes against somebody.
        crime_faction(who: ActorKey) -> Option<Link<Faction>>;
        /// What the player owes to a faction, in caps.
        bounty(faction: Link<Faction>) -> u32;
        /// Whether somebody is under arrest.
        is_arrested(who: ActorKey) -> bool;
        /// What two people are to each other.
        relationship(people: [Link<Person>; 2]) -> Level;

        /// Whether somebody wears something, or has it in their hands.
        wears(who: ActorKey, what: FormId) -> bool;
        /// Whether something has a worth in caps.
        has_worth(base: FormId) -> bool;
        /// Whether somebody follows the player.
        is_teammate(who: ActorKey) -> bool;
        /// How many of a thing something has.
        carried(by: ReferenceKey, what: FormId) -> u32;
        /// The things that are meant with a form that something has: itself, all that are in a list of forms, or the one
        /// that came from a leveled list. Nothing if it can be no thing.
        things_meant(of: ReferenceKey, form: FormId) -> Vec<FormId>;
        /// Whether a leveled list can have forms of this type. Nothing if it is no leveled list.
        can_hold(list: FormId, kind: Tag) -> Option<bool>;

        /// What sort of magic something is.
        kind_of_magic(spell: FormId) -> Option<SpellKind>;
        /// Whether somebody can cast with this hand or source at all.
        can_cast_with(who: ActorKey, source: u32) -> bool;
        /// Whether something can cast at once, without a hand.
        can_cast_at_once(what: ReferenceKey) -> bool;
        /// The rank that somebody has in a perk.
        perk_rank(who: ActorKey, perk: Link<Perk>) -> u8;
        /// What a magic effect shows on whom it hits.
        look_of_magic(effect: Link<MagicEffect>) -> Look;
        /// What a visual effect shows.
        look_of_effect(effect: Link<ReferenceEffect>) -> Look;

        /// Whether somebody has this package now, or it was given to them alone.
        has_package(who: ActorKey, package: Link<Package>) -> bool;
        /// What somebody does because of a package.
        kind_of_package(package: Link<Package>) -> Option<Kind>;
        /// Whether the package of somebody is about the player now.
        is_about_player(who: ActorKey) -> bool;
        /// Whether somebody is among those who follow the player.
        is_follower(who: ActorKey) -> bool;
        /// How many follow the player.
        followers() -> i32;
        /// `iNumberActorsAllowedToFollowPlayer`: how many may follow the player before others are told to wait.
        most_followers() -> i32;
        /// Whether one can ride on somebody.
        can_be_mounted(who: ActorKey) -> bool;
        /// Whether somebody rides.
        is_mounted(who: ActorKey) -> bool;
        /// The animation with this name.
        idle_named(name: &str) -> Option<Link<Idle>>;
        /// Whether something moves by a behavior.
        has_behavior(what: ReferenceKey) -> bool;
        /// Whether a variable of the behavior of something follows something else, so that nobody can set it.
        is_variable_driven(of: ReferenceKey, name: &str) -> bool;

        /// Whether the game goes on, and not only the main menu.
        is_game_running() -> bool;
        /// How far a quest is.
        quest(quest: Link<Quest>) -> QuestNow;
        /// Whether the player has finished a quest.
        is_completed(quest: Link<Quest>) -> bool;
        /// What became of an objective, if the quest has one with this number.
        objective(quest: Link<Quest>, number: u16) -> Option<ObjectiveState>;
        /// All objectives of a quest.
        objectives(quest: Link<Quest>) -> Vec<ObjectiveNow>;
        /// The objectives that the player knows of, in the order of the journal.
        known_objectives() -> Vec<ObjectiveNow>;
        /// The title of a quest as it was at some time.
        quest_title(quest: Link<Quest>, instance: u32) -> String;
        /// For which time the texts of a quest are now.
        instance(quest: Link<Quest>) -> u32;
        /// The value of a variable.
        global(variable: Link<Global>) -> f32;
        /// Whether something is an object that talks, such as a radio.
        is_talking_activator(base: FormId) -> bool;
    }
}

/// What sort of numbers an actor value can have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ValueRule {
    /// Only whole numbers below this one, if it stands for one of several things.
    pub choices: Option<u32>,
    /// Whether neither scripts nor the console may change it.
    pub is_locked: bool,
    /// Whether damage can also raise it.
    pub can_damage_raise: bool,
    /// What it is.
    pub kind: ValueKind,
}

/// What commands that hurt somebody look at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ValueKind {
    /// Health.
    Health,
    /// The condition of a limb.
    Condition,
    /// Anything else.
    #[default]
    Other,
}
