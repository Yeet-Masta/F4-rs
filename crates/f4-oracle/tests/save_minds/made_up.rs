//! Made-up people.
//!
//! Numbers are written at random, and read as somebody of a save. Where the reader does not know what a number stands
//! for, one that stands for something is put there, until all of it can be read. So every kind of thing comes up that a
//! save can have, and nobody has to write each of them down.

use std::collections::HashMap;

use f4_core::random::Random;
use f4_formats::Error;
use f4_forms::FormId;
use f4_save::{
    ChangedActor, ChangedReference, FormNumbers, Reader, ReferenceChanges, Writer,
    actor::{Attention, Mind, Movement, OnlyActor},
    reference::ChangedPlace,
};

/// The version of the layout that the last versions of the game write.
pub const LAYOUT: u8 = 68;
/// Somebody who is not the player.
const SOMEBODY: FormId = FormId(0x800);

/// The classes that saves have the checksums of.
const CLASSES: &[&str] = &[
    "AABB",
    "Box",
    "BSPathingRequest",
    "BSPathingSolution",
    "Capsule",
    "CombatAimController",
    "CombatAreaHoldPosition",
    "CombatAreaReference",
    "CombatAreaShape",
    "CombatAreaStandard",
    "CombatChargingSearch",
    "CombatCoverLocation",
    "CombatCoverSearch",
    "CombatCoverSearchResult",
    "CombatDisableAimController",
    "CombatFlankingSearch",
    "CombatInventoryItemGrenade",
    "CombatInventoryItemMelee",
    "CombatInventoryItemOneHandedBlock",
    "CombatInventoryItemRanged",
    "CombatInventoryItemShield",
    "CombatInventoryItemThrown",
    "CombatInventoryItemTorch",
    "CombatMatchTargetAimController",
    "CombatMeleeAimController",
    "CombatPathingRequestAdapter",
    "CombatPathingRequestCovered",
    "CombatPathingRequestMultiGoal",
    "CombatPathingRequestStandard",
    "CombatPathingSearchArea",
    "CombatPositionTracker",
    "CombatProjectileAimController",
    "CombatSearchLockData",
    "CombatSuppressiveFireBehavior",
    "CombatTargetLocation",
    "CombatTargetLocationSearch",
    "CombatTargetLocationSearchResult",
    "CombatTargetSelectorFixed",
    "CombatTargetSelectorPreferred",
    "CombatTargetSelectorRandom",
    "CombatTargetSelectorStandard",
    "CombatTrackTargetAimController",
    "CombatViewControllerGlance",
    "CombatViewControllerPath",
    "CombatViewControllerStandard",
    "Cone",
    "HalfSpace",
    "MovementMessageActivateDoor",
    "MovementMessageApproachingDoor",
    "MovementMessageBlocked",
    "MovementMessageFreezeDirection",
    "MovementMessageJump",
    "MovementMessageNewPath",
    "MovementMessagePathCleared",
    "MovementMessagePathComplete",
    "MovementMessagePathFailed",
    "MovementMessagePlayIdle",
    "MovementMessageSetStaticPath",
    "MovementMessageUpdateRequestImmediate",
    "MovementMessageWarpToLocation",
    "MovementMessageWarpToMultiple",
    "MovementParameters",
    "MovementParametersFixed",
    "PathingCell",
    "PathingDoor",
    "PathingLockData",
    "PathingRequest",
    "PathingRequestClosePoint",
    "PathingRequestClosestGoal",
    "PathingRequestCover",
    "PathingRequestFlee",
    "PathingRequestFly",
    "PathingRequestFlyAction",
    "PathingRequestFlyHover",
    "PathingRequestFlyLand",
    "PathingRequestFlyOrbit",
    "PathingRequestFlyTakeOff",
    "PathingRequestHide",
    "PathingRequestLOS",
    "PathingRequestOptimalLocation",
    "PathingRequestRotate",
    "PathingRequestSafeStraightLine",
    "PathingRequestStopMoving",
    "Point",
    "QuestPathingRequest",
    "Sphere",
    "Swept Box",
    "Swept Sphere",
    "Swept2x Box",
    "Swept2x Point",
];

/// Two names that the original joins into the class of one message.
const FIGHT_WARP: [&str; 2] = ["CombatPathMovementMessageEvent", "CombatPathTeleportEvent"];
/// What announces a weapon in a hand. The name that the original makes it of is in the executable only.
const WEAPON_IN_HAND: u32 = 0x6241_c761;

fn checksum(name: &str) -> u32 {
    f4_core::crc::crc32(0, name.bytes())
}

/// Makes people.
pub struct Maker {
    pub random: Random,
    classes: Vec<u32>,
    numbers: FormNumbers,
    /// What was right where something was wrong: a number, and how many bytes it takes.
    known: HashMap<String, Vec<(u32, usize)>>,
}

impl Maker {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            classes: CLASSES.iter().map(|name| checksum(name)).chain([WEAPON_IN_HAND, FIGHT_WARP.map(checksum).into_iter().fold(0, |all, one| all ^ one)]).collect(),
            numbers: plain_numbers(),
            known: HashMap::new(),
        }
    }

    /// Bytes of which many are 0, so that lists are short. None makes a float that is no number.
    fn bytes(&mut self, length: usize) -> Vec<u8> {
        const SOME: [u8; 12] = [1, 1, 2, 3, 4, 4, 5, 8, 0x0c, 0x3f, 0x41, 0xc4];
        let rarity = 4 << self.random.below(3);
        let byte = |random: &mut Random| {
            if random.below(rarity) == 0 { SOME[random.below(SOME.len() as u32) as usize] } else { 0 }
        };
        (0..length).map(|_| byte(&mut self.random)).collect()
    }

    /// Somebody whose bytes begin with `front`, or nothing if that did not work out.
    fn attempt(&mut self, front: &[u8]) -> Option<OnlyActor> {
        /// More numbers than that do not get better.
        const TRIES: usize = 200;
        /// Nobody here is larger than that, in bytes.
        const SIZE: usize = 0x1000;
        let mut bytes = [front, &self.bytes(SIZE)].concat();
        for _ in 0..TRIES {
            match read(&bytes, &self.numbers) {
                Ok(actor) => {
                    // What is not 0 counts as yes, but is written as 1. Only the second time it is as in a save.
                    let written = write(&actor, &mut self.numbers);
                    return read(&written, &self.numbers).ok()?.actor;
                }
                Err(Error::Unread { position, .. }) => {
                    bytes.truncate(position);
                }
                Err(Error::Invalid { position, problem }) => {
                    if problem.starts_with("no form") {
                        // One of the first plugin, whatever its number is.
                        bytes[position - 3] = 0x40;
                    } else if problem.contains(" called ") {
                        return None;
                    } else {
                        // What is wrong, without the number that is there.
                        let what = problem.split(" 0x").next().unwrap_or_default();
                        self.mend(&mut bytes, position, what)?;
                    }
                }
                Err(_) => return None,
            }
        }
        None
    }

    /// Puts something in front of `position` with which one gets farther than where `what` was wrong.
    fn mend(&mut self, bytes: &mut [u8], position: usize, what: &str) -> Option<()> {
        /// How often something is tried that was right before in the same place.
        const KNOWN: u32 = 7;

        let start = self.random.below(self.classes.len() as u32) as usize;
        let classes = self.classes[start..].iter().chain(&self.classes[..start]);
        let small = [self.random.below(4), 3, 0].into_iter();
        let words = classes.copied().chain(small).flat_map(|word| [4, 1, 2].map(|length| (word, length)));
        let known = self.known.get(what).map_or(&[][..], |known| &known[..]);
        let is_known = !known.is_empty() && self.random.below(KNOWN + 1) != 0;
        let first = is_known.then(|| known[self.random.below(known.len() as u32) as usize]);
        for (word, length) in first.into_iter().chain(words) {
            let before = <[u8; 4]>::try_from(&bytes[position - 4..position]).ok()?;
            bytes[position - length..position].copy_from_slice(&word.to_le_bytes()[..length]);
            match read(bytes, &self.numbers) {
                Err(Error::Invalid { position: farther, .. }) if farther <= position => {}
                _ => {
                    let known = self.known.entry(what.to_owned()).or_default();
                    if !known.contains(&(word, length)) {
                        known.push((word, length));
                    }
                    return Some(());
                }
            }
            bytes[position - 4..position].copy_from_slice(&before);
        }
        None
    }

    /// Somebody of whom a part is made up.
    pub fn person(&mut self, part: Made) -> OnlyActor {
        let front = part.front();
        loop {
            if let Some(actor) = self.attempt(&front) {
                return actor;
            }
        }
    }
}

/// Which part of somebody is made up, with all that follows it.
#[derive(Clone, Copy, Debug)]
pub enum Made {
    /// What they think, at a level of attention in the numbers of saves.
    Mind(i32),
    /// How they move.
    Movement,
    /// How they fight.
    Fight,
}

impl Made {
    /// What saves have for somebody who does not think.
    const NO_MIND: i32 = -1;

    /// What a save has in front of it, of somebody of whom there is nothing else to say.
    fn front(self) -> Vec<u8> {
        let head = |attention: i32| [attention.to_le_bytes(), [0; 4]].concat();
        let condition = || {
            let start = [&head(Self::NO_MIND)[..], &part_bytes(|_| {}).0].concat();
            start[..start.len() - BEHIND_CONDITION].to_vec()
        };
        match self {
            Self::Mind(attention) => head(attention),
            Self::Movement => [&condition()[..], &[1]].concat(),
            // Neither moving nor with flags, but fighting.
            Self::Fight => [&condition()[..], &[0, 0, 0, 0, 0, 1]].concat(),
        }
    }
}

/// How many bytes follow how somebody is, if there is nothing to say: not moving, no flags, not fighting, and what else
/// there is.
const BEHIND_CONDITION: usize = 1 + 4 + 1 + 4 + 4 + 4 + 3 + 1 + 4 + 1 + 3;

/// The bytes of somebody who is changed by `change`, without their level and flags, and the list of their forms.
fn part_bytes(change: impl FnOnce(&mut OnlyActor)) -> (Vec<u8>, FormNumbers) {
    let mut actor = OnlyActor::default();
    change(&mut actor);
    let attention = actor.mind.as_ref().map(|mind| mind.attention());
    let (place, reference) = (ChangedPlace { place: None, physics: None }, ChangedReference::default());
    let actor = ChangedActor { place, attention, flags: 0, reference, actor: Some(actor) };
    let mut numbers = plain_numbers();
    (write(&actor, &mut numbers)[8..].to_vec(), numbers)
}

/// The bytes of what somebody thinks.
pub fn mind_bytes(mind: &Mind) -> (Vec<u8>, FormNumbers) {
    let (mut bytes, numbers) = part_bytes(|actor| actor.mind = Some(Box::new(mind.clone())));
    bytes.truncate(bytes.len() - part_bytes(|_| {}).0.len());
    (bytes, numbers)
}

/// What somebody thinks, from its bytes. Both sides have to end at the same place.
pub fn read_mind(attention: Attention, bytes: &[u8], numbers: &FormNumbers) -> Mind {
    let all = [&(attention as i32).to_le_bytes()[..], &[0; 4], bytes, &part_bytes(|_| {}).0].concat();
    let actor = read(&all, numbers).unwrap_or_else(|error| panic!("the game wrote something else: {error}"));
    *actor.actor.expect("all of them is known").mind.expect("they think")
}

/// Numbers of forms are their places here, so that the game needs no list.
pub fn plain_numbers() -> FormNumbers {
    FormNumbers::new((1..=0x5_ffff).map(FormId).collect())
}

fn read(bytes: &[u8], numbers: &FormNumbers) -> f4_formats::Result<ChangedActor> {
    ChangedActor::read(SOMEBODY, ReferenceChanges::empty(), Reader::new(bytes, numbers, LAYOUT))
}

fn write(actor: &ChangedActor, numbers: &mut FormNumbers) -> Vec<u8> {
    let mut writer = Writer::new(numbers);
    actor.write(&mut writer);
    writer.finish()
}

/// The bytes of how somebody moves, and the list of their forms.
pub fn movement_bytes(movement: &Movement) -> (Vec<u8>, FormNumbers) {
    let (bytes, numbers) = part_bytes(|actor| actor.movement = Some(Box::new(movement.clone())));
    let nobody = part_bytes(|_| {}).0;
    // One byte more says that there is a movement.
    let start = nobody.len() - BEHIND_CONDITION + 1;
    (bytes[start..start + bytes.len() - nobody.len()].to_vec(), numbers)
}

/// How somebody moves, from its bytes.
pub fn read_movement(bytes: &[u8], numbers: &FormNumbers) -> Movement {
    let nobody = part_bytes(|_| {}).0;
    let (condition, rest) = nobody.split_at(nobody.len() - BEHIND_CONDITION);
    let all = [&Made::NO_MIND.to_le_bytes()[..], &[0; 4], condition, &[1], bytes, &rest[1..]].concat();
    let actor = read(&all, numbers).unwrap_or_else(|error| panic!("the game wrote something else: {error}"));
    *actor.actor.expect("all of them is known").movement.expect("they move")
}

/// What stands for a form in the bytes of a save.
pub fn place_of(form: FormId, numbers: &mut FormNumbers) -> u32 {
    let mut writer = Writer::new(numbers);
    writer.form(form);
    writer.finish().iter().fold(0, |place, &byte| place << 8 | u32::from(byte))
}
