//! What happens in the world: the game's own functions tell made-up listeners the same events, with the same contents
//! and in the same order.
//!
//! The game's functions make each event out of their arguments, keep the lists of listeners, and call those. The
//! listeners are made here. They write down what they are told, and do the same in both: send other events, let
//! somebody join or leave, or keep the event from the others.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    ops::ControlFlow,
    sync::{MutexGuard, OnceLock},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    equipment::{Ammo, Weapon},
    placed::PlacedObject,
};
use f4_oracle::{
    game::{Game, game, text as letters_at},
    numbers::many_cases,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::events::{
    Boundary, CombatState, Contact, Event, EventKind, Events, FollowUp, Hit, ItemNumber, Journey, Listeners,
    PackageChange, QuestChange, Strike, StrikeFlags,
};
use glam::Vec3;
use proptest::prelude::*;

/// Where an object of the game is.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with the machine code, and the objects are the game's own or have its layout.
        unsafe {
            let function: unsafe extern "win64" fn($($type),*) $(-> $result)? =
                std::mem::transmute($address as *const c_void);
            function($($argument),*)
        }
    };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the callers take the places from the original's classes.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: as for `read`.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// How a part of an event is kept in the memory of the original, and how its function is given it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    /// A reference, by the address of a pointer.
    Thing,
    /// A reference, by a pointer.
    ThingItself,
    /// A form, by a pointer.
    Form,
    /// A form, by the address of a pointer.
    FormPlace,
    /// Four bytes.
    Number,
    /// Two bytes.
    Small,
    /// One byte.
    Byte,
    /// Yes or no.
    Flag,
    /// Four bytes, of which only the lowest numbers mean something.
    Choice(u32),
    /// A number with a fraction.
    Real,
    /// Four of these.
    Vector,
    /// Text that the game keeps once.
    Text,
    /// The same, but it is given as letters.
    Letters,
    /// What goes on afterwards, by the address of a pointer.
    AfterScript,
    /// The same, but nobody ever gives one.
    NothingAfterScript,
    /// All that there is of a hit.
    WholeHit,
}
use Field::*;

/// The functions of the original for a kind of events.
struct Row {
    kind: EventKind,
    join: usize,
    leave: usize,
    send: usize,
    /// Which fields its arguments are.
    arguments: &'static [usize],
    /// Where the fields are in the event.
    fields: &'static [(usize, Field)],
}

const fn row(
    kind: EventKind,
    join: usize,
    leave: usize,
    send: usize,
    arguments: &'static [usize],
    fields: &'static [(usize, Field)],
) -> Row {
    Row { kind, join, leave, send, arguments, fields }
}

/// Tells that somebody is dead. The one in the table is for who begins to die.
const SEND_DEATH: usize = 0x1_4043_5740;
const SEND_DYING: usize = 0x1_4043_57e0;
/// Sends a hit in a fight. The one in the table is for all others.
const SEND_FIGHT: usize = 0x1_4043_61a0;

/// All kinds, in the order of [`EventKind::ALL`].
#[rustfmt::skip]
const ROWS: [Row; EventKind::ALL.len()] = [
    row(EventKind::Activated, 0x1_4043_4900, 0x1_4043_4930, 0x1_4043_4960, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::OpenedOrClosed, 0x1_4043_6ad0, 0x1_4043_6b00, 0x1_4043_6b30, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Flag)]),
    row(EventKind::LockChanged, 0x1_4043_66e0, 0x1_4043_6710, 0x1_4043_6740, &[0], &[(0x0, Thing)]),
    row(EventKind::Grabbed, 0x1_4043_5f50, 0x1_4043_5f80, 0x1_4043_5fb0, &[0, 1], &[(0x0, Thing), (0x8, Flag)]),
    row(EventKind::DestructionChanged, 0x1_4043_5880, 0x1_4043_58b0, 0x1_4043_58e0, &[0, 1, 2], &[(0x0, Thing), (0x8, Number), (0xc, Number)]),
    row(EventKind::TriggerEntered, 0x1_4043_7cc0, 0x1_4043_7cf0, 0x1_4043_7d20, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::TriggerOccupied, 0x1_4043_7bc0, 0x1_4043_7bf0, 0x1_4043_7c20, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::TriggerLeft, 0x1_4043_7dc0, 0x1_4043_7df0, 0x1_4043_7e20, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::TrapTouched, 0x1_4043_7a80, 0x1_4043_7ab0, 0x1_4043_7ae0, &[2, 0, 1, 3, 4, 5, 7, 6], &[(0x0, Thing), (0x8, Thing), (0x10, Choice(2)), (0x20, Vector), (0x30, Vector), (0x40, Number), (0x44, Number), (0x48, Flag)]),
    row(EventKind::Moved, 0x1_4043_79c0, 0x1_4043_79f0, 0x1_4043_7a20, &[0, 1], &[(0x0, Thing), (0x8, Choice(3))]),
    row(EventKind::ItemsMoved, 0x1_4043_54a0, 0x1_4043_54d0, 0x1_4043_5500, &[0, 1, 2, 3, 4, 5], &[(0x0, Number), (0x4, Number), (0x8, Number), (0xc, Number), (0x10, Number), (0x14, Small)]),
    row(EventKind::Equipped, 0x1_4043_5c50, 0x1_4043_5c80, 0x1_4043_5cb0, &[0, 1, 3, 2, 4], &[(0x0, Thing), (0x8, Number), (0xc, Number), (0x10, Small), (0x12, Flag)]),
    row(EventKind::Sold, 0x1_4043_7490, 0x1_4043_74c0, 0x1_4043_74f0, &[0, 1, 2], &[(0x0, Thing), (0x8, Number), (0xc, Small)]),
    row(EventKind::ItemNumberChanged, 0x1_4043_7ec0, 0x1_4043_7ef0, 0x1_4043_7f20, &[3, 0, 4, 1, 2], &[(0x0, Number), (0x4, Number), (0x8, Number), (0xc, Small), (0xe, Small)]),
    row(EventKind::BookRead, 0x1_4043_4ce0, 0x1_4043_4d10, 0x1_4043_4d40, &[0, 2, 1], &[(0x0, Thing), (0x8, Number), (0xc, Small)]),
    row(EventKind::HolotapePlayed, 0x1_4043_63c0, 0x1_4043_63f0, 0x1_4043_6420, &[0, 1, 2, 3], &[(0x0, ThingItself), (0x8, ThingItself), (0x10, Number), (0x14, Small)]),
    row(EventKind::HolotapeSpoke, 0x1_4043_6270, 0x1_4043_62a0, 0x1_4043_62d0, &[0, 3, 4, 5, 1, 2], &[(0x0, Thing), (0x8, Letters), (0x10, Real), (0x18, Thing), (0x20, Number), (0x24, Small)]),
    row(EventKind::TerminalItemRun, 0x1_4043_4840, 0x1_4043_4870, 0x1_4043_48a0, &[2, 3, 1, 0], &[(0x0, AfterScript), (0x8, Form), (0x10, Number), (0x14, Small)]),
    row(EventKind::Hit, 0x1_4043_6010, 0x1_4043_6040, 0x1_4043_6070, &[], &[(0x0, WholeHit)]),
    row(EventKind::CombatChanged, 0x1_4043_5020, 0x1_4043_5050, 0x1_4043_5080, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Choice(3))]),
    row(EventKind::Died, 0x1_4043_56e0, 0x1_4043_5710, 0x1_4043_5740, &[0, 1], &[(0x0, Thing), (0x8, Thing), (0x10, Flag)]),
    row(EventKind::DeathDeferred, 0x1_4043_55e0, 0x1_4043_5610, 0x1_4043_5640, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::BleedoutBegan, 0x1_4043_5950, 0x1_4043_5980, 0x1_4043_59b0, &[0], &[(0x0, Thing)]),
    row(EventKind::ConsciousnessChanged, 0x1_4043_8140, 0x1_4043_8170, 0x1_4043_81a0, &[1, 0], &[(0x0, Thing), (0x8, Flag)]),
    row(EventKind::LimbCrippled, 0x1_4043_8240, 0x1_4043_8270, 0x1_4043_82a0, &[1, 2, 0, 3], &[(0x0, Thing), (0x8, Form), (0x10, Flag), (0x11, Flag)]),
    row(EventKind::Irradiated, 0x1_4043_84c0, 0x1_4043_84f0, 0x1_4043_8520, &[0, 1], &[(0x0, Thing), (0x8, Flag)]),
    row(EventKind::EffectReceived, 0x1_4043_6830, 0x1_4043_6860, 0x1_4043_6890, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Number)]),
    row(EventKind::EffectChanged, 0x1_4043_4b00, 0x1_4043_4b30, 0x1_4043_4b60, &[0, 1, 2, 3], &[(0x0, Thing), (0x8, Thing), (0x10, Small), (0x12, Flag)]),
    row(EventKind::SpellCast, 0x1_4043_7750, 0x1_4043_7780, 0x1_4043_77b0, &[0, 1], &[(0x0, Thing), (0x8, Number)]),
    row(EventKind::FurnitureUsed, 0x1_4043_5e50, 0x1_4043_5e80, 0x1_4043_5eb0, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Choice(2))]),
    row(EventKind::FurnitureLeft, 0x1_4043_4a00, 0x1_4043_4a30, 0x1_4043_4a60, &[0, 1], &[(0x0, Thing), (0x8, Thing)]),
    row(EventKind::SneakingBegan, 0x1_4043_5a10, 0x1_4043_5a40, 0x1_4043_5a70, &[0], &[(0x0, Thing)]),
    row(EventKind::EscortWaitBegan, 0x1_4043_5ad0, 0x1_4043_5b00, 0x1_4043_5b30, &[0], &[(0x0, Thing)]),
    row(EventKind::EscortWaitEnded, 0x1_4043_5b90, 0x1_4043_5bc0, 0x1_4043_5bf0, &[0], &[(0x0, Thing)]),
    row(EventKind::LocationChanged, 0x1_4043_4c10, 0x1_4043_4c40, 0x1_4043_4c70, &[0, 1, 2], &[(0x0, Thing), (0x8, Form), (0x10, Form)]),
    row(EventKind::PackageChanged, 0x1_4043_6bd0, 0x1_4043_6c00, 0x1_4043_6c30, &[1, 0, 2], &[(0x0, Thing), (0x8, Number), (0xc, Choice(3))]),
    row(EventKind::IdleWanted, 0x1_4043_8340, 0x1_4043_8370, 0x1_4043_83a0, &[0], &[(0x0, Thing)]),
    row(EventKind::RaceChanged, 0x1_4043_8080, 0x1_4043_80b0, 0x1_4043_80e0, &[0], &[(0x0, Thing)]),
    row(EventKind::PickpocketFailed, 0x1_4043_6db0, 0x1_4043_6de0, 0x1_4043_6e10, &[0], &[(0x0, Thing)]),
    row(EventKind::PerkEntryRun, 0x1_4043_6ca0, 0x1_4043_6cd0, 0x1_4043_6d00, &[2, 3, 0, 1], &[(0x0, Thing), (0x8, Thing), (0x10, Number), (0x14, Small)]),
    row(EventKind::PlayerFell, 0x1_4043_8700, 0x1_4043_8730, 0x1_4043_8760, &[0], &[(0x0, Real)]),
    row(EventKind::PlayerFired, 0x1_4043_89b0, 0x1_4043_89e0, 0x1_4043_8a10, &[0], &[(0x0, Form)]),
    row(EventKind::PlayerSwam, 0x1_4043_8a40, 0x1_4043_8a70, 0x1_4043_8aa0, &[], &[]),
    row(EventKind::PlayerEnteredVertibird, 0x1_4043_8ad0, 0x1_4043_8b00, 0x1_4043_8b30, &[0], &[(0x0, Thing)]),
    row(EventKind::PlayerUsedWorkbench, 0x1_4043_8b90, 0x1_4043_8bc0, 0x1_4043_8bf0, &[0], &[(0x0, Thing)]),
    row(EventKind::PlayerModifiedItem, 0x1_4043_8790, 0x1_4043_87c0, 0x1_4043_87f0, &[0, 1], &[(0x0, Form), (0x8, Form)]),
    row(EventKind::PlayerBuiltRobot, 0x1_4043_8820, 0x1_4043_8850, 0x1_4043_8880, &[0], &[(0x0, Thing)]),
    row(EventKind::PlayerModifiedRobot, 0x1_4043_88e0, 0x1_4043_8910, 0x1_4043_8940, &[0, 1], &[(0x0, Thing), (0x8, Form)]),
    row(EventKind::PlayerHealedFollower, 0x1_4043_8580, 0x1_4043_85b0, 0x1_4043_85e0, &[0], &[(0x0, Thing)]),
    row(EventKind::SleepBegan, 0x1_4043_7560, 0x1_4043_7590, 0x1_4043_75c0, &[0, 1, 2], &[(0x0, Real), (0x4, Real), (0x8, Thing)]),
    row(EventKind::SleepEnded, 0x1_4043_7660, 0x1_4043_7690, 0x1_4043_76c0, &[0, 1], &[(0x0, Flag), (0x8, Thing)]),
    row(EventKind::WaitBegan, 0x1_4043_7f60, 0x1_4043_7f90, 0x1_4043_7fc0, &[0, 1], &[(0x0, Real), (0x4, Real)]),
    row(EventKind::WaitEnded, 0x1_4043_7ff0, 0x1_4043_8020, 0x1_4043_8050, &[0], &[(0x0, Flag)]),
    row(EventKind::StatisticChanged, 0x1_4043_7910, 0x1_4043_7940, 0x1_4043_7970, &[0, 1], &[(0x0, Text), (0x8, Number)]),
    row(EventKind::CommandsBegan, 0x1_4043_5220, 0x1_4043_5250, 0x1_4043_5280, &[0], &[(0x0, Thing)]),
    row(EventKind::CommandsEnded, 0x1_4043_52e0, 0x1_4043_5310, 0x1_4043_5340, &[0], &[(0x0, Thing)]),
    row(EventKind::CommandGiven, 0x1_4043_53a0, 0x1_4043_53d0, 0x1_4043_5400, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Number)]),
    row(EventKind::CommandCompleted, 0x1_4043_5120, 0x1_4043_5150, 0x1_4043_5180, &[0, 1, 2], &[(0x0, Thing), (0x8, Thing), (0x10, Number)]),
    row(EventKind::CompanionDismissed, 0x1_4043_8640, 0x1_4043_8670, 0x1_4043_86a0, &[0], &[(0x0, Thing)]),
    row(EventKind::SettlerSent, 0x1_4043_64c0, 0x1_4043_64f0, 0x1_4043_6520, &[0, 1, 2], &[(0x0, Thing), (0x8, Form), (0x10, Form)]),
    row(EventKind::DialogueTargeted, 0x1_4043_8400, 0x1_4043_8430, 0x1_4043_8460, &[0], &[(0x0, Thing)]),
    row(EventKind::SpeechChallengeAvailable, 0x1_4043_8c50, 0x1_4043_8c80, 0x1_4043_8cb0, &[0], &[(0x0, Thing)]),
    row(EventKind::LineSpoken, 0x1_4043_7810, 0x1_4043_7840, 0x1_4043_7870, &[1, 0, 2, 3, 4], &[(0x0, Thing), (0x10, Number), (0x14, Choice(2)), (0x18, Small), (0x8, NothingAfterScript)]),
    row(EventKind::SceneChanged, 0x1_4043_7230, 0x1_4043_7260, 0x1_4043_7290, &[0, 1, 2, 3], &[(0x0, Number), (0x4, Choice(2)), (0x8, Small), (0x10, AfterScript)]),
    row(EventKind::ScenePhaseChanged, 0x1_4043_73c0, 0x1_4043_73f0, 0x1_4043_7420, &[0, 1, 2, 3, 4], &[(0x0, Number), (0x4, Number), (0x8, Choice(2)), (0xc, Small), (0x10, AfterScript)]),
    row(EventKind::SceneActionEnded, 0x1_4043_72f0, 0x1_4043_7320, 0x1_4043_7350, &[0, 1, 2, 3, 4, 5], &[(0x0, Number), (0x4, Number), (0x8, Number), (0xc, Number), (0x10, Small), (0x18, AfterScript)]),
    row(EventKind::QuestInitialized, 0x1_4043_6e70, 0x1_4043_6ea0, 0x1_4043_6ed0, &[0], &[(0x0, Number)]),
    row(EventKind::QuestChanged, 0x1_4043_7050, 0x1_4043_7080, 0x1_4043_70b0, &[0, 1, 2], &[(0x0, Number), (0x4, Flag), (0x5, Flag)]),
    row(EventKind::QuestStageSet, 0x1_4043_6f00, 0x1_4043_6f30, 0x1_4043_6f60, &[1, 2, 3, 0], &[(0x0, AfterScript), (0x8, Number), (0xc, Small), (0xe, Byte)]),
    row(EventKind::QuestStageDone, 0x1_4043_6fc0, 0x1_4043_6ff0, 0x1_4043_7020, &[0, 1, 2], &[(0x0, Number), (0x4, Small), (0x6, Byte)]),
    row(EventKind::StoryEventHandled, 0x1_4043_47b0, 0x1_4043_47e0, 0x1_4043_4810, &[0, 1], &[(0x0, Number), (0x4, Flag)]),
    row(EventKind::ScriptsWanted, 0x1_4043_6590, 0x1_4043_65c0, 0x1_4043_65f0, &[0], &[(0x0, Thing)]),
    row(EventKind::Loaded, 0x1_4043_6a40, 0x1_4043_6a70, 0x1_4043_6aa0, &[0, 1], &[(0x0, Number), (0x4, Flag)]),
    row(EventKind::Attached, 0x1_4043_4db0, 0x1_4043_4e10, 0x1_4043_4e40, &[0, 1], &[(0x0, Thing), (0x8, Flag)]),
    row(EventKind::CellLoaded, 0x1_4043_4ea0, 0x1_4043_4f00, 0x1_4043_4f30, &[0], &[(0x0, Form)]),
    row(EventKind::CellReadyForDecals, 0x1_4043_4f60, 0x1_4043_4fc0, 0x1_4043_4ff0, &[0], &[(0x0, Form)]),
    row(EventKind::LocationLoaded, 0x1_4043_5550, 0x1_4043_5580, 0x1_4043_55b0, &[0], &[(0x0, FormPlace)]),
    row(EventKind::LocationCleared, 0x1_4043_6650, 0x1_4043_6680, 0x1_4043_66b0, &[0], &[(0x0, Form)]),
    row(EventKind::Reset, 0x1_4043_70e0, 0x1_4043_7110, 0x1_4043_7140, &[0], &[(0x0, Thing)]),
    row(EventKind::Deleted, 0x1_4043_5d30, 0x1_4043_5d60, 0x1_4043_5e20, &[0], &[(0x0, Number)]),
    row(EventKind::PersonReplaced, 0x1_4043_5d90, 0x1_4043_5dc0, 0x1_4043_5df0, &[0, 1], &[(0x0, Number), (0x4, Number)]),
    row(EventKind::TemplatesResolved, 0x1_4043_71a0, 0x1_4043_71d0, 0x1_4043_7200, &[0], &[(0x0, Number)]),
    row(EventKind::GameLoaded, 0x1_4043_67a0, 0x1_4043_67d0, 0x1_4043_6800, &[], &[]),
];

/// A part of an event.
#[derive(Clone, Debug)]
enum Value {
    /// A reference or another form, or none for 0.
    Thing(FormId),
    Number(u32),
    Vector(Vec3),
    Text(String),
    FollowUp(FollowUp),
    /// What is given to send a hit.
    Blow(Blow),
    /// What is told of one.
    Hit(Hit),
}

/// What a hit is made of.
#[derive(Clone, Debug)]
struct Blow {
    target: FormId,
    cause: FormId,
    source: FormId,
    projectile: FormId,
    material: Option<String>,
    /// How it was, if it was in a fight, with the number of the material.
    strike: Option<(Strike, u32)>,
}

/// The parts of an event, in the order of [`Row::fields`].
struct Values<'a>(&'a [Value]);

impl Values<'_> {
    fn thing(&self, place: usize) -> Option<FormId> {
        match self.0[place] {
            Value::Thing(id) => Some(id).filter(|id| *id != FormId(0)),
            Value::Number(id) => Some(FormId(id)).filter(|id| *id != FormId(0)),
            ref other => panic!("{other:?} is no thing"),
        }
    }

    /// The same where an event always has one. Nothing counts as the number 0 on both sides.
    fn sure(&self, place: usize) -> FormId {
        self.thing(place).unwrap_or_default()
    }

    fn link<T>(&self, place: usize) -> Option<Link<T>> {
        self.thing(place).map(Link::new)
    }

    fn sure_link<T>(&self, place: usize) -> Link<T> {
        Link::new(self.sure(place))
    }

    fn number(&self, place: usize) -> u32 {
        let Value::Number(number) = self.0[place] else { panic!("{:?} is no number", self.0[place]) };
        number
    }

    fn small(&self, place: usize) -> u16 {
        self.number(place).try_into().unwrap()
    }

    fn flag(&self, place: usize) -> bool {
        self.number(place) != 0
    }

    fn real(&self, place: usize) -> f32 {
        f32::from_bits(self.number(place))
    }

    fn vector(&self, place: usize) -> Vec3 {
        let Value::Vector(vector) = self.0[place] else { panic!("{:?} is no vector", self.0[place]) };
        vector
    }

    fn text(&self, place: usize) -> &str {
        let Value::Text(text) = &self.0[place] else { panic!("{:?} is no text", self.0[place]) };
        text
    }

    fn then(&self, place: usize) -> FollowUp {
        let Value::FollowUp(then) = self.0[place] else { panic!("{:?} follows nothing", self.0[place]) };
        then
    }

    /// The stage of a quest, of which the highest number means none.
    fn stage(&self, place: usize) -> Option<u16> {
        Some(self.small(place)).filter(|stage| *stage != u16::MAX)
    }

    fn boundary(&self, place: usize) -> Boundary {
        if self.number(place) == 0 { Boundary::Begin } else { Boundary::End }
    }

    fn item(&self, owner: usize, number: usize) -> ItemNumber {
        ItemNumber { owner: self.sure(owner), number: self.small(number) }
    }
}

/// The event with these contents.
#[expect(clippy::too_many_lines, reason = "one line for each kind of event")]
fn event_of(kind: EventKind, values: &[Value]) -> Event {
    let v = Values(values);
    match kind {
        EventKind::Activated => Event::Activated { thing: v.sure(0), by: v.thing(1) },
        EventKind::OpenedOrClosed => Event::OpenedOrClosed { thing: v.sure(0), by: v.thing(1), is_open: v.flag(2) },
        EventKind::LockChanged => Event::LockChanged { thing: v.sure(0) },
        EventKind::Grabbed => Event::Grabbed { thing: v.sure(0), is_held: v.flag(1) },
        EventKind::DestructionChanged => {
            Event::DestructionChanged { thing: v.sure(0), from: v.number(1), to: v.number(2) }
        }
        EventKind::TriggerEntered => Event::TriggerEntered { trigger: v.sure(0), by: v.thing(1) },
        EventKind::TriggerOccupied => Event::TriggerOccupied { trigger: v.sure(0), by: v.thing(1) },
        EventKind::TriggerLeft => Event::TriggerLeft { trigger: v.sure(0), by: v.thing(1) },
        EventKind::TrapTouched => {
            let contact = Contact {
                velocity: v.vector(3),
                position: v.vector(4),
                material: v.number(5),
                motion: v.number(6),
                is_first: v.flag(7),
            };
            Event::TrapTouched { trap: v.sure(0), target: v.thing(1), contact: (v.number(2) == 0).then_some(contact) }
        }
        EventKind::Moved => {
            let journey = [Journey::Failed, Journey::Complete, Journey::AlmostComplete][v.number(1) as usize];
            Event::Moved { thing: v.sure(0), journey }
        }
        EventKind::ItemsMoved => Event::ItemsMoved {
            from: v.thing(0),
            to: v.thing(1),
            item: v.link(2),
            count: v.number(3).cast_signed(),
            reference: v.thing(4),
            number: v.small(5),
        },
        EventKind::Equipped => Event::Equipped {
            person: v.sure(0),
            item: v.sure_link(1),
            reference: v.thing(2),
            number: v.small(3),
            is_equipped: v.flag(4),
        },
        EventKind::Sold => Event::Sold { seller: v.thing(0), item: v.item(1, 2) },
        EventKind::ItemNumberChanged => {
            Event::ItemNumberChanged { item: v.sure_link(2), from: v.item(0, 3), to: v.item(1, 4) }
        }
        EventKind::BookRead => Event::BookRead { reference: v.thing(0), item: v.item(1, 2) },
        EventKind::HolotapePlayed => {
            Event::HolotapePlayed { reference: v.thing(0), terminal: v.thing(1), item: v.item(2, 3) }
        }
        EventKind::HolotapeSpoke => Event::HolotapeSpoke {
            player: v.sure(0),
            reference: v.thing(3),
            item: v.item(4, 5),
            text: v.text(1).into(),
            number: v.real(2),
        },
        EventKind::TerminalItemRun => Event::TerminalItemRun {
            terminal: v.sure_link(2),
            item: v.small(3),
            reference: v.thing(1),
            then: v.then(0),
        },
        EventKind::Hit => Event::Hit(match &v.0[0] {
            Value::Hit(hit) => hit.clone(),
            Value::Blow(blow) => blow.hit(),
            other => panic!("{other:?} is no hit"),
        }),
        EventKind::CombatChanged => {
            let states = [CombatState::Peaceful, CombatState::Fighting, CombatState::Searching];
            Event::CombatChanged { fighter: v.sure(0), enemy: v.thing(1), state: states[v.number(2) as usize] }
        }
        EventKind::Died => Event::Died { victim: v.sure(0), killer: v.thing(1), is_dead: v.flag(2) },
        EventKind::DeathDeferred => Event::DeathDeferred { victim: v.sure(0), killer: v.thing(1) },
        EventKind::BleedoutBegan => Event::BleedoutBegan { person: v.sure(0) },
        EventKind::ConsciousnessChanged => Event::ConsciousnessChanged { person: v.sure(0), is_unconscious: v.flag(1) },
        EventKind::LimbCrippled => Event::LimbCrippled {
            person: v.sure(0),
            limb: v.sure_link(1),
            is_crippled: v.flag(2),
            is_partial: v.flag(3),
        },
        EventKind::Irradiated => Event::Irradiated { person: v.sure(0), is_ingested: v.flag(1) },
        EventKind::EffectReceived => Event::EffectReceived { target: v.sure(0), caster: v.thing(1), effect: v.link(2) },
        EventKind::EffectChanged => {
            Event::EffectChanged { caster: v.thing(0), target: v.thing(1), number: v.small(2), is_active: v.flag(3) }
        }
        EventKind::SpellCast => Event::SpellCast { caster: v.sure(0), spell: v.sure_link(1) },
        EventKind::FurnitureUsed => {
            Event::FurnitureUsed { person: v.sure(0), furniture: v.sure(1), is_entering: v.number(2) == 0 }
        }
        EventKind::FurnitureLeft => Event::FurnitureLeft { furniture: v.sure(0), by: v.thing(1) },
        EventKind::SneakingBegan => Event::SneakingBegan { person: v.sure(0) },
        EventKind::EscortWaitBegan => Event::EscortWaitBegan { person: v.sure(0) },
        EventKind::EscortWaitEnded => Event::EscortWaitEnded { person: v.sure(0) },
        EventKind::LocationChanged => Event::LocationChanged { person: v.sure(0), from: v.link(1), to: v.link(2) },
        EventKind::PackageChanged => {
            let change = [PackageChange::Begin, PackageChange::End, PackageChange::Change][v.number(2) as usize];
            Event::PackageChanged { person: v.sure(0), package: v.sure_link(1), change }
        }
        EventKind::IdleWanted => Event::IdleWanted { person: v.sure(0) },
        EventKind::RaceChanged => Event::RaceChanged { person: v.sure(0) },
        EventKind::PickpocketFailed => Event::PickpocketFailed { victim: v.sure(0) },
        EventKind::PerkEntryRun => {
            Event::PerkEntryRun { perk: v.sure_link(2), entry: v.small(3), target: v.thing(0), owner: v.thing(1) }
        }
        EventKind::PlayerFell => Event::PlayerFell { damage: v.real(0) },
        EventKind::PlayerFired => Event::PlayerFired { weapon: v.link(0) },
        EventKind::PlayerSwam => Event::PlayerSwam,
        EventKind::PlayerEnteredVertibird => Event::PlayerEnteredVertibird { vertibird: v.sure(0) },
        EventKind::PlayerUsedWorkbench => Event::PlayerUsedWorkbench { workbench: v.sure(0) },
        EventKind::PlayerModifiedItem => Event::PlayerModifiedItem { item: v.link(0), part: v.link(1) },
        EventKind::PlayerBuiltRobot => Event::PlayerBuiltRobot { robot: v.sure(0) },
        EventKind::PlayerModifiedRobot => Event::PlayerModifiedRobot { robot: v.sure(0), part: v.link(1) },
        EventKind::PlayerHealedFollower => Event::PlayerHealedFollower { follower: v.sure(0) },
        EventKind::SleepBegan => Event::SleepBegan { start: v.real(0), planned_end: v.real(1), bed: v.thing(2) },
        EventKind::SleepEnded => Event::SleepEnded { is_interrupted: v.flag(0), bed: v.thing(1) },
        EventKind::WaitBegan => Event::WaitBegan { start: v.real(0), planned_end: v.real(1) },
        EventKind::WaitEnded => Event::WaitEnded { is_interrupted: v.flag(0) },
        EventKind::StatisticChanged => {
            Event::StatisticChanged { statistic: v.text(0).into(), value: v.number(1).cast_signed() }
        }
        EventKind::CommandsBegan => Event::CommandsBegan { follower: v.sure(0) },
        EventKind::CommandsEnded => Event::CommandsEnded { follower: v.sure(0) },
        EventKind::CommandGiven => {
            Event::CommandGiven { follower: v.sure(0), target: v.thing(1), command: v.number(2).cast_signed() }
        }
        EventKind::CommandCompleted => {
            Event::CommandCompleted { follower: v.sure(0), target: v.thing(1), command: v.number(2).cast_signed() }
        }
        EventKind::CompanionDismissed => Event::CompanionDismissed { companion: v.sure(0) },
        EventKind::SettlerSent => Event::SettlerSent { settler: v.sure(0), to: v.link(1), reason: v.link(2) },
        EventKind::DialogueTargeted => Event::DialogueTargeted { person: v.sure(0) },
        EventKind::SpeechChallengeAvailable => Event::SpeechChallengeAvailable { person: v.sure(0) },
        EventKind::LineSpoken => {
            Event::LineSpoken { line: v.sure_link(1), speaker: v.thing(0), boundary: v.boundary(2), stage: v.stage(3) }
        }
        EventKind::SceneChanged => {
            Event::SceneChanged { scene: v.sure_link(0), boundary: v.boundary(1), stage: v.stage(2), then: v.then(3) }
        }
        EventKind::ScenePhaseChanged => Event::ScenePhaseChanged {
            scene: v.sure_link(0),
            phase: v.number(1),
            boundary: v.boundary(2),
            stage: v.stage(3),
            then: v.then(4),
        },
        EventKind::SceneActionEnded => Event::SceneActionEnded {
            scene: v.sure_link(0),
            action: v.number(1),
            quest: v.sure_link(2),
            alias: v.number(3),
            stage: v.stage(4),
            then: v.then(5),
        },
        EventKind::QuestInitialized => Event::QuestInitialized { quest: v.sure_link(0) },
        EventKind::QuestChanged => {
            let change = match (v.flag(1), v.flag(2)) {
                (_, true) => QuestChange::CouldNotStart,
                (true, false) => QuestChange::Started,
                (false, false) => QuestChange::Stopped,
            };
            Event::QuestChanged { quest: v.sure_link(0), change }
        }
        EventKind::QuestStageSet => {
            Event::QuestStageSet { quest: v.sure_link(1), stage: v.small(2), entry: v.number(3) as u8, then: v.then(0) }
        }
        EventKind::QuestStageDone => {
            Event::QuestStageDone { quest: v.sure_link(0), stage: v.small(1), entry: v.number(2) as u8 }
        }
        EventKind::StoryEventHandled => Event::StoryEventHandled { event: v.number(0), has_started_quest: v.flag(1) },
        EventKind::ScriptsWanted => Event::ScriptsWanted { thing: v.sure(0) },
        EventKind::Loaded => Event::Loaded { thing: v.sure(0), is_loaded: v.flag(1) },
        EventKind::Attached => Event::Attached { thing: v.sure(0), is_attached: v.flag(1) },
        EventKind::CellLoaded => Event::CellLoaded { cell: v.sure_link(0) },
        EventKind::CellReadyForDecals => Event::CellReadyForDecals { cell: v.sure_link(0) },
        EventKind::LocationLoaded => Event::LocationLoaded { location: v.sure_link(0) },
        EventKind::LocationCleared => Event::LocationCleared { location: v.sure_link(0) },
        EventKind::Reset => Event::Reset { thing: v.sure(0) },
        EventKind::Deleted => Event::Deleted { thing: v.sure(0) },
        EventKind::PersonReplaced => Event::PersonReplaced { from: v.sure(0), to: v.sure(1) },
        EventKind::TemplatesResolved => Event::TemplatesResolved { person: v.sure_link(0) },
        EventKind::GameLoaded => Event::GameLoaded,
    }
}

impl Blow {
    fn hit(&self) -> Hit {
        let [target, cause] = [self.target, self.cause].map(|id| Some(id).filter(|id| *id != FormId(0)));
        let material = self.material.as_deref().map(f4_core::name::Name::new);
        match self.strike {
            Some((strike, _)) => {
                let hands = cause.map(|_| Link::new(HANDS));
                Hit::in_fight(target, cause, hands, self.projectile.link(), material, strike)
            }
            None => Hit {
                target,
                cause,
                source: self.source.link(),
                projectile: self.projectile.link(),
                material,
                strike: None,
            },
        }
    }
}

/// How many things there are, whose numbers begin with [`THINGS`].
const COUNT: u32 = 6;
const THINGS: u32 = 0x0100_0800;
/// A weapon.
const GUN: FormId = FormId(0x0100_0900);
/// The weapon that stands for hands.
const HANDS: FormId = FormId(0x0100_0901);

/// The objects of the game that events are about. They stay for all tests.
struct Objects {
    by_id: HashMap<FormId, Address>,
    /// The number of the handle that the game has for a reference.
    handles: HashMap<u32, FormId>,
    ammunition: Address,
}

thread_local! {
    /// What happens in the original. The game runs in the thread that asks it.
    static STAGE: RefCell<Stage> = RefCell::default();
}

#[derive(Default)]
struct Stage {
    told: Vec<(u8, Event)>,
    reactions: std::vec::IntoIter<Reaction>,
}

/// What somebody does who is told of an event.
#[derive(Clone, Debug, Default)]
struct Reaction {
    steps: Vec<Step>,
    keeps_event: bool,
}

#[derive(Clone, Debug)]
enum Step {
    Send(EventKind, Vec<Value>),
    Join(EventKind, u8),
    Leave(EventKind, u8),
}

fn objects() -> &'static Objects {
    static OBJECTS: OnceLock<Objects> = OnceLock::new();
    OBJECTS.get().unwrap_or_else(|| {
        let game = game();
        OBJECTS.get_or_init(|| Objects::new(&game))
    })
}

impl Objects {
    fn new(game: &Game) -> Self {
        // The game holds on to references by places in a table, which it only prepares when it starts.
        call!(0x1_40d4_d320, fn());
        let make = |tag: Tag, id: FormId| {
            let form = game.create_form(tag).unwrap().address;
            write(form, 0x14, id.0);
            form
        };
        let mut by_id = HashMap::new();
        let mut handles = HashMap::new();
        for id in (THINGS..THINGS + COUNT).map(FormId) {
            let thing = make(PlacedObject::TAG, id);
            // Somebody holds it, as the game deletes what nobody holds.
            write(thing, 0x28, read::<u32>(thing, 0x28) + 1);
            let mut handle = 0;
            call!(0x1_4041_1410, fn(Address, &mut u32) -> Address, thing, &mut handle);
            assert_ne!(handle, 0);
            by_id.insert(id, thing);
            handles.insert(handle, id);
        }
        by_id.extend([GUN, HANDS].map(|id| (id, make(Weapon::TAG, id))));
        Self { by_id, handles, ammunition: make(Ammo::TAG, FormId(0x0100_0902)) }
    }

    fn address(&self, id: FormId) -> Address {
        if id == FormId(0) { 0 } else { self.by_id[&id] }
    }

    fn handle(&self, id: FormId) -> u32 {
        self.handles.iter().find(|(_, thing)| **thing == id).map_or(0, |(handle, _)| *handle)
    }

    /// Some of the game's functions let go of what they are given, which a caller in the game holds for them.
    fn hold(&self) {
        for id in self.handles.values() {
            let thing = self.by_id[id];
            write(thing, 0x28, read::<u32>(thing, 0x28) & !0x3ff | 0x100);
        }
    }
}

fn id_at(object: Address) -> FormId {
    if object == 0 { FormId(0) } else { FormId(read(object, 0x14)) }
}

/// Makes a `BSFixedString`, which is never freed.
fn make_text(text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0;
    call!(0x1_41b4_1d40, fn(&mut usize, *const c_char) -> usize, &mut made, text.as_ptr());
    made
}

/// The text of the `BSFixedString` at an address.
fn text_at(place: Address) -> String {
    let letters = call!(0x1_41b4_1fe0, fn(Address) -> *const u8, place);
    // SAFETY: the game gives text that ends with a zero, or nothing.
    if letters.is_null() { String::new() } else { unsafe { letters_at(letters) } }
}

/// Where the original keeps what goes on after a script.
mod follow_up {
    pub const NAME: [&str; 6] =
        ["SceneResults", "SceneActionResults", "ScenePhaseResults", "QuestStage", "TopicInfo", "TerminalRunResults"];
    pub const FORM: usize = 0x10;
    pub const NUMBER: usize = 0x14;
    pub const ENTRY: usize = 0x16;
}

/// Lets the game make what goes on after a script, as it does for a save, and fills it in.
fn make_follow_up(then: FollowUp) -> Address {
    let (name, form, number, entry) = match then {
        FollowUp::Scene(scene) => (0, scene.id, None, None),
        FollowUp::SceneAction { scene, action } => (1, scene.id, Some(action), None),
        FollowUp::ScenePhase { scene, phase } => (2, scene.id, Some(phase), None),
        FollowUp::QuestStage { quest, stage, entry } => (3, quest.id, Some(stage.into()), Some(entry)),
        FollowUp::Line => (4, FormId(0), None, None),
        FollowUp::TerminalItem => (5, FormId(0), None, None),
    };
    let text = CString::new(follow_up::NAME[name]).unwrap();
    let factory = call!(0x1_4043_4380, fn(*const c_char) -> Address, text.as_ptr());
    assert_ne!(factory, 0, "{}", follow_up::NAME[name]);
    let mut made = 0;
    call!(virtual_function(factory, 1), fn(Address, &mut Address), factory, &mut made);
    if name < 4 {
        write(made, follow_up::FORM, form.0);
    }
    if let Some(number) = number {
        write(made, follow_up::NUMBER, number);
    }
    if let Some(entry) = entry {
        write(made, follow_up::ENTRY, entry);
    }
    made
}

fn read_follow_up(object: Address) -> FollowUp {
    let name = call!(virtual_function(object, 3), fn(Address) -> Address, object);
    let form = FormId(read(object, follow_up::FORM));
    match text_at(name).as_str() {
        "SceneResults" => FollowUp::Scene(Link::new(form)),
        "SceneActionResults" => {
            FollowUp::SceneAction { scene: Link::new(form), action: read(object, follow_up::NUMBER) }
        }
        "ScenePhaseResults" => FollowUp::ScenePhase { scene: Link::new(form), phase: read(object, follow_up::NUMBER) },
        "QuestStage" => FollowUp::QuestStage {
            quest: Link::new(form),
            stage: read(object, follow_up::NUMBER),
            entry: read(object, follow_up::ENTRY),
        },
        "TopicInfo" => FollowUp::Line,
        "TerminalRunResults" => FollowUp::TerminalItem,
        other => panic!("{other} follows a script"),
    }
}

/// The address of a function in the table that an object begins with.
fn virtual_function(object: Address, place: usize) -> usize {
    read(read(object, 0), 8 * place)
}

/// Lets the game send an event.
fn send(kind: EventKind, values: &[Value]) {
    let row = &ROWS[kind as usize];
    let objects = objects();
    if let [Value::Blow(blow)] = values {
        return send_hit(row.send, blow);
    }
    // What the arguments point to.
    let mut slots: Vec<Box<[u128; 2]>> = Vec::new();
    let mut texts = Vec::new();
    let mut point_to = |value: [u128; 2]| {
        slots.push(Box::new(value));
        slots.last().map_or(0, |slot| (&raw const **slot).addr())
    };
    let arguments: Vec<usize> = row
        .arguments
        .iter()
        .map(|&place| match (row.fields[place].1, &values[place]) {
            (Thing | FormPlace, Value::Thing(id)) => point_to([objects.address(*id) as u128, 0]),
            (ThingItself | Form, Value::Thing(id)) => objects.address(*id),
            (Vector, Value::Vector(vector)) => {
                let bits = vector.extend(0.5).to_array().map(f32::to_bits);
                point_to([bits.iter().rev().fold(0, |all, &bits| all << 32 | u128::from(bits)), 0])
            }
            (Text, Value::Text(text)) => point_to([make_text(text) as u128, 0]),
            (Letters, Value::Text(text)) => {
                texts.push(CString::new(text.as_str()).unwrap());
                texts.last().map_or(0, |text| text.as_ptr().addr())
            }
            (AfterScript, Value::FollowUp(then)) => point_to([make_follow_up(*then) as u128, 0]),
            (NothingAfterScript, _) => point_to([0; 2]),
            (_, Value::Number(number)) => *number as usize,
            (field, value) => panic!("{value:?} is no {field:?}"),
        })
        .collect();
    let function = match kind {
        EventKind::Died if Values(values).flag(2) => SEND_DEATH,
        EventKind::Died => SEND_DYING,
        _ => row.send,
    };
    let argument = |place: usize| arguments.get(place).copied().unwrap_or(0);
    if let Some((_, Real)) = row.fields.first() {
        // Numbers with a fraction go through other registers, if they are among the first four arguments.
        let [first, second] = [0, 1].map(|place| f32::from_bits(argument(place) as u32));
        call!(function, fn(f32, f32, usize), first, second, argument(2));
    } else {
        let [a, b, c, d, e, f, g, h] = std::array::from_fn(argument);
        call!(function, fn(usize, usize, usize, usize, usize, usize, usize, usize), a, b, c, d, e, f, g, h);
    }
}

/// Places in `HitData`, and in the event behind it.
mod hit {
    pub const ATTACKER: usize = 0x40;
    pub const TARGET: usize = 0x44;
    pub const OBJECT: usize = 0x48;
    pub const WEAPON: usize = 0x58;
    pub const AMMUNITION: usize = 0x80;
    pub const HEALTH_DAMAGE: usize = 0x90;
    pub const LIMB_DAMAGE: usize = 0x9c;
    pub const SNEAK_BONUS: usize = 0xb0;
    pub const FLAGS: usize = 0xc4;
    pub const MATERIAL: usize = 0xcc;
    pub const LIMB: usize = 0xd0;
    pub const SIZE: usize = 0xe0;
    pub const IS_IN_FIGHT: usize = 0x100;
    /// The projectile in `TESAmmo`.
    pub const PROJECTILE: usize = 0x160;
}

fn send_hit(send: usize, blow: &Blow) {
    let objects = objects();
    let Some((strike, material)) = blow.strike else {
        let [target, cause] = [blow.target, blow.cause].map(|id| objects.address(id));
        let material = make_text(blow.material.as_deref().unwrap_or_default());
        call!(send, fn(&usize, &usize, u32, u32, &usize), &target, &cause, blow.source.0, blow.projectile.0, &material);
        return;
    };
    let mut data = Box::new([0_u128; hit::SIZE / 16]);
    let data = (&raw mut *data).addr();
    call!(0x1_40fb_de20, fn(Address) -> Address, data);
    write(data, hit::ATTACKER, objects.handle(blow.cause));
    write(data, hit::TARGET, objects.handle(blow.target));
    write(data, hit::OBJECT, objects.handle(strike.object.unwrap_or_default()));
    write(data, hit::WEAPON, objects.address(strike.weapon.map(|weapon| weapon.id).unwrap_or_default()));
    if blow.projectile != FormId(0) {
        write(objects.ammunition, hit::PROJECTILE, objects.address(blow.projectile));
        write(data, hit::AMMUNITION, objects.ammunition);
    }
    write(data, hit::HEALTH_DAMAGE, strike.health_damage);
    write(data, hit::LIMB_DAMAGE, strike.limb_damage);
    write(data, hit::LIMB, strike.limb);
    write(data, hit::SNEAK_BONUS, strike.sneak_bonus);
    write(data, hit::FLAGS, strike.flags.bits());
    write(data, hit::MATERIAL, material);
    call!(SEND_FIGHT, fn(Address), data);
}

/// Asks an event of a hit as the game's listeners do.
fn read_hit(event: Address) -> Hit {
    let objects = objects();
    let target = id_at(call!(0x1_4043_4510, fn(Address) -> Address, event));
    let cause = id_at(call!(0x1_4043_4560, fn(Address) -> Address, event));
    let material = text_at(call!(0x1_4043_45b0, fn(Address) -> Address, event));
    let source = FormId(call!(0x1_4043_4650, fn(Address) -> u32, event));
    let projectile = FormId(call!(0x1_4043_4740, fn(Address) -> u32, event));
    let some = |id: FormId| Some(id).filter(|id| *id != FormId(0));
    let strike = Strike {
        weapon: id_at(read(event, hit::WEAPON)).link(),
        object: objects.handles.get(&read(event, hit::OBJECT)).copied(),
        flags: StrikeFlags::from_bits_retain(read(event, hit::FLAGS)),
        health_damage: read(event, hit::HEALTH_DAMAGE),
        limb_damage: read(event, hit::LIMB_DAMAGE),
        limb: read(event, hit::LIMB),
        sneak_bonus: read(event, hit::SNEAK_BONUS),
    };
    Hit {
        target: some(target),
        cause: some(cause),
        source: source.link(),
        projectile: projectile.link(),
        material: (!material.is_empty()).then(|| f4_core::name::Name::new(&material)),
        strike: read::<bool>(event, hit::IS_IN_FIGHT).then_some(strike),
    }
}

/// Stands in for what gives the weapon of somebody's bare hands.
extern "win64" fn bare_hands(_: Address, weapon: &mut [usize; 2]) -> *const [usize; 2] {
    *weapon = [objects().address(HANDS), 0];
    weapon
}

/// The materials that the game would know from its plugins, by their number.
const MATERIALS: [&str; 2] = ["made up stone", "made up wood"];

/// Stands in for what finds a material by its number. There is none with a higher one.
extern "win64" fn find_material(number: u32) -> Address {
    static MADE: OnceLock<[usize; MATERIALS.len()]> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        MATERIALS.map(|name| {
            let material = Box::leak(Box::new([0_usize; 14]));
            material[0x60 / 8] = make_text(name);
            material.as_ptr().addr()
        })
    });
    made.get(number as usize).copied().unwrap_or(0)
}

/// Stands in for what looks a form up in the list of a save. It is only asked for the first place, which is no form, after
/// the data has ended too early.
extern "win64" fn find_in_save(_list: Address, place: u32) -> u32 {
    if place != 0 {
        eprintln!("a save asks for place {place}");
        std::process::abort();
    }
    0
}

/// What the event at an address says.
fn read_event(kind: EventKind, event: Address) -> Event {
    let values: Vec<_> = ROWS[kind as usize]
        .fields
        .iter()
        .map(|&(offset, field)| match field {
            Thing | ThingItself | Form | FormPlace => Value::Thing(id_at(read(event, offset))),
            Number | Choice(_) | Real => Value::Number(read(event, offset)),
            Small => Value::Number(read::<u16>(event, offset).into()),
            Byte | Flag => Value::Number(read::<u8>(event, offset).into()),
            Vector => Value::Vector(Vec3::from_array(read(event, offset))),
            Text | Letters => Value::Text(text_at(event + offset)),
            AfterScript => Value::FollowUp(read_follow_up(read(event, offset))),
            NothingAfterScript => {
                assert_eq!(read::<usize>(event, offset), 0);
                Value::Number(0)
            }
            WholeHit => Value::Hit(read_hit(event)),
        })
        .collect();
    event_of(kind, &values)
}

/// A listener of the original, a `BSTEventSink`, for one kind of events.
#[repr(C)]
struct Sink {
    functions: *const [usize; 2],
    listener: u8,
    kind: EventKind,
}

// SAFETY: nobody changes the table.
unsafe impl Sync for Sink {}
// SAFETY: as above.
unsafe impl Send for Sink {}

/// How many listeners there are.
const LISTENERS: u8 = 5;

fn sink(kind: EventKind, listener: u8) -> Address {
    static SINKS: OnceLock<Vec<Sink>> = OnceLock::new();
    let sinks = SINKS.get_or_init(|| {
        let functions: *const [usize; 2] = Box::leak(Box::new([0, hear as *const () as usize]));
        let of = |kind| (0..LISTENERS).map(move |listener| Sink { functions, listener, kind });
        EventKind::ALL.into_iter().flat_map(of).collect()
    });
    (&raw const sinks[kind as usize * usize::from(LISTENERS) + usize::from(listener)]).addr()
}

/// What the original calls to tell somebody of an event.
extern "win64" fn hear(sink: &Sink, event: Address, _source: Address) -> u32 {
    let event = read_event(sink.kind, event);
    let reaction = STAGE.with_borrow_mut(|stage| {
        stage.told.push((sink.listener, event));
        stage.reactions.next().unwrap_or_default()
    });
    reaction.steps.into_iter().for_each(Step::in_original);
    reaction.keeps_event.into()
}

impl Step {
    fn in_original(self) {
        match self {
            Self::Send(kind, values) => send(kind, &values),
            Self::Join(kind, listener) => call!(ROWS[kind as usize].join, fn(Address), sink(kind, listener)),
            Self::Leave(kind, listener) => call!(ROWS[kind as usize].leave, fn(Address), sink(kind, listener)),
        }
    }
}

/// The game with its objects, in which nobody listens to anything.
fn stage() -> MutexGuard<'static, Game> {
    /// Gives the list of listeners for [`EventKind::CellReadyForDecals`].
    const DECALS: usize = 0x1_4044_2050;
    static IS_READY: OnceLock<()> = OnceLock::new();

    objects();
    let mut game = game();
    IS_READY.get_or_init(|| {
        // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
        unsafe {
            game.replace(0x1_40df_fd80, bare_hands as *const c_void);
            game.replace(0x1_404b_3580, find_material as *const c_void);
            game.replace(0x1_40cd_b310, find_in_save as *const c_void);
        }
        // What puts decals on cells is the only listener that is there from the start.
        let source = call!(DECALS, fn() -> Address);
        assert_eq!(read::<u32>(source, 0x18), 1);
        let decals: Address = read(read(source, 8), 0);
        call!(ROWS[EventKind::CellReadyForDecals as usize].leave, fn(Address), decals);
        assert_eq!(read::<u32>(source, 0x18), 0);
    });
    game
}

/// Does the same in both, and gives who was told of what.
fn play(steps: Vec<Step>, reactions: Vec<Reaction>) -> [Vec<(u8, Event)>; 2] {
    let _game = stage();
    STAGE.set(Stage { told: Vec::new(), reactions: reactions.clone().into_iter() });
    let mut kinds: Vec<_> =
        EventKind::ALL.into_iter().filter(|kind| steps.iter().any(|step| step.kind() == *kind)).collect();
    kinds.extend(reactions.iter().flat_map(|reaction| &reaction.steps).map(Step::kind));

    for step in steps.clone() {
        objects().hold();
        step.in_original();
    }
    for &kind in &kinds {
        (0..LISTENERS).for_each(|listener| Step::Leave(kind, listener).in_original());
    }
    let theirs = STAGE.take().told;

    let mut ours = Vec::new();
    let mut reactions = reactions.into_iter();
    let mut events = Events::default();
    let mut listeners = Listeners::default();
    for step in steps {
        match step {
            Step::Send(kind, values) => events.send(event_of(kind, &values)),
            Step::Join(kind, listener) => listeners.join(kind, listener),
            Step::Leave(kind, listener) => listeners.leave(kind, listener),
        }
        events.deliver(&mut listeners, |listener, event, reply| {
            ours.push((listener, event.clone()));
            let reaction = reactions.next().unwrap_or_default();
            for step in reaction.steps {
                match step {
                    Step::Send(kind, values) => reply.send(event_of(kind, &values)),
                    Step::Join(kind, listener) => reply.join(kind, listener),
                    Step::Leave(kind, listener) => reply.leave(kind, listener),
                }
            }
            if reaction.keeps_event { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        });
    }
    [ours, theirs]
}

impl Step {
    fn kind(&self) -> EventKind {
        match *self {
            Self::Send(kind, _) | Self::Join(kind, _) | Self::Leave(kind, _) => kind,
        }
    }

    fn any(random: &mut Random, kinds: &[EventKind]) -> Self {
        let kind = kinds[random.below(kinds.len() as u32) as usize];
        let listener = random.below(LISTENERS.into()) as u8;
        match random.below(5) {
            0 | 1 => Self::Join(kind, listener),
            2 => Self::Leave(kind, listener),
            _ => Self::Send(kind, contents(random, kind)),
        }
    }
}

/// A thing, or sometimes none.
fn any_thing(random: &mut Random) -> FormId {
    let place = random.below(COUNT + 1);
    if place == COUNT { FormId(0) } else { FormId(THINGS + place) }
}

/// A number whose lowest and highest values come often.
fn any_number(random: &mut Random, highest: u32) -> u32 {
    match random.below(4) {
        0 => random.below(3).min(highest),
        1 => highest - random.below(3).min(highest),
        _ => random.number() & highest,
    }
}

fn any_text(random: &mut Random) -> String {
    ["", "statistic one", "statistic two", "what a program says"][random.below(4) as usize].to_owned()
}

/// A form that three bytes in a save can name without a list. Only the running game has that list.
fn any_form(random: &mut Random) -> FormId {
    let highest_byte = if random.below(2) == 0 { 0 } else { 0xff00_0000 };
    FormId(highest_byte | any_number(random, 0x3f_ffff).max(1))
}

fn any_follow_up(random: &mut Random) -> FollowUp {
    let form = any_form(random);
    let number = any_number(random, u32::MAX);
    match random.below(6) {
        0 => FollowUp::Scene(Link::new(form)),
        1 => FollowUp::SceneAction { scene: Link::new(form), action: number },
        2 => FollowUp::ScenePhase { scene: Link::new(form), phase: number },
        3 => FollowUp::QuestStage { quest: Link::new(form), stage: number as u16, entry: random.number() as u8 },
        4 => FollowUp::Line,
        _ => FollowUp::TerminalItem,
    }
}

fn any_blow(random: &mut Random) -> Blow {
    let [target, cause, projectile] = std::array::from_fn(|_| any_thing(random));
    let material = random.below(MATERIALS.len() as u32 + 1);
    let strike = (random.below(3) != 0).then(|| {
        let strike = Strike {
            weapon: (random.below(3) != 0).then(|| Link::new(GUN)),
            object: Some(any_thing(random)).filter(|id| *id != FormId(0)),
            flags: StrikeFlags::from_bits_retain(random.number()),
            health_damage: random.between(0.0, 500.0),
            limb_damage: random.between(0.0, 500.0),
            limb: random.integer_between(-1, 25),
            sneak_bonus: random.between(1.0, 5.0),
        };
        (strike, material)
    });
    Blow {
        target,
        cause,
        source: FormId(any_number(random, u32::MAX)),
        projectile,
        material: MATERIALS.get(material as usize).map(|&name| name.to_owned()),
        strike,
    }
}

/// What an event of this kind could say.
fn contents(random: &mut Random, kind: EventKind) -> Vec<Value> {
    let any = |&(_, field): &(usize, Field)| match field {
        Thing | ThingItself | Form | FormPlace => Value::Thing(any_thing(random)),
        Number => Value::Number(any_number(random, u32::MAX)),
        Small => Value::Number(any_number(random, 0xffff)),
        Byte => Value::Number(any_number(random, 0xff)),
        Flag => Value::Number(random.below(2)),
        Choice(count) => Value::Number(random.below(count)),
        Real => Value::Number(random.between(-1000.0, 1000.0).to_bits()),
        Vector => Value::Vector(Vec3::from_array(std::array::from_fn(|_| random.between(-1000.0, 1000.0)))),
        Text | Letters => Value::Text(any_text(random)),
        AfterScript => Value::FollowUp(any_follow_up(random)),
        NothingAfterScript => Value::Number(0),
        WholeHit => Value::Blow(any_blow(random)),
    };
    ROWS[kind as usize].fields.iter().map(any).collect()
}

/// Every kind of event says the same, to somebody who joined and not to somebody who left.
#[test]
#[ignore = "needs the game's executable"]
fn each_kind_says_the_same() {
    let random = &mut Random::new(1);
    for kind in EventKind::ALL {
        assert_eq!(ROWS[kind as usize].kind, kind);
        let mut steps = vec![Step::Join(kind, 0), Step::Join(kind, 1), Step::Leave(kind, 0)];
        steps.extend((0..200).map(|_| Step::Send(kind, contents(random, kind))));
        let [ours, theirs] = play(steps, Vec::new());
        assert_eq!(ours.len(), 200, "{kind:?}");
        assert_eq!(ours, theirs, "{kind:?}");
    }
}

proptest! {
    #![proptest_config(many_cases())]

    /// Listeners send other events, let others join and leave, and keep events, while they are told.
    #[test]
    #[ignore = "needs the game's executable"]
    fn listeners_are_told_in_the_same_order(seed: u32) {
        let random = &mut Random::new(seed);
        let kinds: Vec<_> = (0..random.index_between(1, 3))
            .map(|_| EventKind::ALL[random.below(EventKind::ALL.len() as u32) as usize])
            .collect();
        let steps = (0..random.index_between(5, 30)).map(|_| Step::any(random, &kinds)).collect();
        let reactions = (0..random.below(40))
            .map(|_| Reaction {
                steps: (0..random.below(4)).map(|_| Step::any(random, &kinds)).collect(),
                keeps_event: random.below(10) == 0,
            })
            .collect();
        let [ours, theirs] = play(steps, reactions);
        prop_assert_eq!(ours, theirs);
    }
}

/// Something that the game saves into and loads from, a `BSStorage`.
#[repr(C)]
struct Storage {
    functions: *const [usize; 6],
    references: usize,
    /// A buffer that the game could write into without a call, and whether it should.
    buffer: [usize; 2],
    data: Vec<u8>,
    position: usize,
}

impl Storage {
    fn new(data: Vec<u8>) -> Self {
        let functions = [0, 0, 0, 0, Self::give as *const () as usize, Self::take as *const () as usize];
        Self { functions: Box::leak(Box::new(functions)), references: 1, buffer: [0; 2], data, position: 0 }
    }

    extern "win64" fn give(&mut self, size: usize, place: *mut u8) -> u32 {
        let Some(bytes) = self.data.get(self.position..).and_then(|rest| rest.get(..size)) else { return 1 };
        // SAFETY: the game has room for what it asks for.
        unsafe { place.copy_from(bytes.as_ptr(), size) };
        self.position += size;
        0
    }

    extern "win64" fn take(&mut self, size: usize, place: *const u8) -> u32 {
        // SAFETY: the game has as many bytes there.
        self.data.extend(unsafe { std::slice::from_raw_parts(place, size) });
        0
    }
}

/// What the original reads from data, and how much of it.
fn load_follow_up(data: &[u8]) -> Option<(FollowUp, usize)> {
    let mut storage = Storage::new(data.to_vec());
    let mut made = 0;
    let is_good = call!(0x1_4043_41e0, fn(&mut Storage, &mut Address) -> bool, &mut storage, &mut made);
    is_good.then(|| (read_follow_up(made), storage.position))
}

proptest! {
    #![proptest_config(many_cases())]

    /// The same bytes in saves, also if they are cut off or name something else.
    #[test]
    #[ignore = "needs the game's executable"]
    fn saves_have_the_same_follow_ups(seed: u32) {
        let random = &mut Random::new(seed);
        let then = any_follow_up(random);
        let _game = stage();

        let object = make_follow_up(then);
        let mut storage = Storage::new(Vec::new());
        prop_assert!(call!(virtual_function(object, 2), fn(Address, &mut Storage) -> bool, object, &mut storage));
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        then.write(&mut writer);
        let mut data = writer.finish();
        prop_assert_eq!(&data, &storage.data);

        let length = data[0];
        match random.below(7) {
            0 => data.truncate(random.below(data.len() as u32) as usize),
            1 => data[4..4 + usize::from(length)].make_ascii_uppercase(),
            2 => data[4 + random.below(length.into()) as usize] = [0, b'x'][random.below(2) as usize],
            3 => data[0] = random.below(u32::from(length) + 3) as u8,
            4 => data.extend([1, 2, 3]),
            5 => {
                // Text of the game ends at a zero, also if more was counted.
                data[0] = length + 2;
                data.splice(4 + usize::from(length)..4 + usize::from(length), *b"\0x");
            }
            _ => {}
        }
        let mut reader = Reader::new(&data, &numbers, 68);
        let ours = FollowUp::read(&mut reader).ok().map(|then| (then, data.len() - reader.left()));
        prop_assert_eq!(ours, load_follow_up(&data));
    }
}
