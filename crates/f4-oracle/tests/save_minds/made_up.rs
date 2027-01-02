//! Made-up people.
//!
//! Numbers are written at random, and read as somebody of a save. Where the reader does not know what a number stands
//! for, one that stands for something is put there, until all of it can be read. So every kind of thing comes up that a
//! save can have, and nobody has to write each of them down.

use std::{collections::HashMap, sync::LazyLock};

use f4_core::random::Random;
use f4_formats::Error;
use f4_forms::FormId;
use f4_save::{
    ChangedActor, ChangedReference, FormNumbers, Reader, ReferenceChanges, Writer,
    actor::{Attention, Fight, Mind, Movement, OnlyActor},
    reference::ChangedPlace,
};

/// The version of the layout that the last versions of the game write.
pub const LAYOUT: u8 = 68;
/// Somebody who is not the player.
pub const SOMEBODY: FormId = FormId(0x800);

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
    "MovementMessageBlocked",
    "MovementMessageFreezeDirection",
    "MovementMessageNewPath",
    "MovementMessagePathComplete",
    "MovementMessagePathFailed",
    "MovementMessagePlayIdle",
    "MovementMessageSetStaticPath",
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

/// Two messages that the original gives the length of their names, 19 and 29.
const BY_LENGTH: [u32; 2] = [0x13, 0x1d];
/// Two names that the original joins into the class of one message.
const FIGHT_WARP: [&str; 2] = ["CombatPathMovementMessageEvent", "CombatPathTeleportEvent"];
/// What announces a weapon in a hand. The name that the original makes it of is in the executable only.
const WEAPON_IN_HAND: u32 = 0x6241_c761;

pub fn checksum(name: &str) -> u32 {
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
            classes: CLASSES
                .iter()
                .map(|name| checksum(name))
                .chain(BY_LENGTH)
                .chain([WEAPON_IN_HAND, FIGHT_WARP.map(checksum).into_iter().fold(0, |all, one| all ^ one)])
                .collect(),
            numbers: plain_numbers(),
            known: HashMap::new(),
        }
    }

    /// Bytes of which many are 0, so that lists are short. None makes a float that is no number.
    fn bytes(&mut self, length: usize) -> Vec<u8> {
        const SOME: [u8; 12] = [1, 1, 2, 3, 4, 4, 5, 8, 0x0c, 0x3f, 0x41, 0xc4];
        let rarity = self.random.below(6) + 3;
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
                    return self.with_plain_texts(written);
                }
                Err(Error::Unread { position, .. }) => {
                    bytes.truncate(position);
                }
                Err(Error::Invalid { position, problem }) => {
                    if problem.starts_with("no form") {
                        // One of the first plugin, whatever its number is.
                        bytes[position - 3] = 0x40;
                    } else if problem.starts_with("something for errors") {
                        bytes[position - size_of::<u64>()..position].fill(0);
                    } else if let Some(count) = problem.strip_prefix("a list of ") {
                        self.shorten(&mut bytes, position, count.parse().ok()?);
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

    /// Somebody from their bytes, with texts that the game can read: without 0, which ends its texts, and shorter than
    /// the 1,008 bytes that it has room for while it reads them. Or nothing if that did not work out.
    ///
    /// Texts can be anywhere in somebody, many levels deep. So this finds them in the way in which Rust shows somebody,
    /// and then in the bytes.
    fn with_plain_texts(&self, mut bytes: Vec<u8>) -> Option<OnlyActor> {
        const LONGEST: usize = 1000;

        let mut actor = read(&bytes, &self.numbers).ok()?.actor?;
        loop {
            let texts = odd_texts(&actor, LONGEST);
            let Some(odd) = texts.first() else { return Some(actor) };
            let stored = [&(odd.len() as u16).to_le_bytes()[..], odd].concat();
            let plain: Vec<u8> = odd.iter().take(LONGEST).map(|byte| byte % 26 + b'a').collect();
            let plain = [&(plain.len() as u16).to_le_bytes()[..], &plain].concat();
            // Other bytes can be the same as those of a short text. Only behind the right ones is it gone.
            (bytes, actor) = bytes.windows(stored.len()).enumerate().filter(|(_, part)| *part == stored).find_map(
                |(start, _)| {
                    let bytes = [&bytes[..start], &plain, &bytes[start + stored.len()..]].concat();
                    let actor = read(&bytes, &self.numbers).ok()?.actor?;
                    (odd_texts(&actor, LONGEST).len() < texts.len()).then_some((bytes, actor))
                },
            )?;
        }
    }

    /// Lets the list whose count ends at `position` be a short one.
    fn shorten(&mut self, bytes: &mut [u8], position: usize, count: u32) {
        /// The size of a count of variable size, which its two lowest bits say.
        const SIZES: [usize; 3] = [1, 2, 4];

        let short = self.random.below(3);
        if bytes[..position].ends_with(&count.to_le_bytes()) {
            bytes[position - 4..position].copy_from_slice(&short.to_le_bytes());
            return;
        }
        for (kind, size) in (0..).zip(SIZES) {
            let count = (count << 2 | kind).to_le_bytes();
            if bytes[..position].ends_with(&count[..size]) {
                bytes[position - size..position].copy_from_slice(&(short << 2 | kind).to_le_bytes()[..size]);
                return;
            }
        }
    }

    /// Puts something in front of `position` with which one gets farther than where `what` was wrong.
    fn mend(&mut self, bytes: &mut [u8], position: usize, what: &str) -> Option<()> {
        /// So many things that were right in the same place before are enough to choose from.
        const ENOUGH: usize = 12;

        let start = self.random.below(self.classes.len() as u32) as usize;
        let classes = self.classes[start..].iter().chain(&self.classes[..start]);
        let small = [self.random.below(4), 3, 0].into_iter();
        let words = classes.copied().chain(small).flat_map(|word| [4, 1, 2].map(|length| (word, length)));
        let known = self.known.get(what).map_or(&[][..], |known| &known[..]);
        let is_known = known.len() >= ENOUGH || !known.is_empty() && self.random.below(2) == 0;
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

    /// Somebody whose bytes begin with one of the [fronts](front), and who is made up from there on.
    pub fn person(&mut self, front: &[u8]) -> OnlyActor {
        loop {
            if let Some(actor) = self.attempt(front) {
                return actor;
            }
        }
    }
}

/// The texts of somebody that are longer than `longest`, or that are not only of small letters.
fn odd_texts(actor: &OnlyActor, longest: usize) -> Vec<Vec<u8>> {
    let shown = format!("{actor:?}");
    // What is between quotes has no others, but for those with a backslash in front.
    let mut texts = Vec::new();
    let mut rest = shown.as_bytes().iter().copied();
    while rest.any(|byte| byte == b'"') {
        let mut text = Vec::new();
        while let Some(byte) = rest.next().filter(|&byte| byte != b'"') {
            text.push(if byte == b'\\' { escaped(&mut rest) } else { byte });
        }
        texts.push(text);
    }
    texts.retain(|text| text.len() > longest || !text.iter().all(u8::is_ascii_lowercase));
    texts
}

/// The byte that stands behind a backslash, as [`u8::escape_ascii`] writes it.
fn escaped(rest: &mut impl Iterator<Item = u8>) -> u8 {
    let digit = |byte: Option<u8>| byte.and_then(|byte| char::from(byte).to_digit(16)).expect("a digit") as u8;
    match rest.next().expect("something behind a backslash") {
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'x' => digit(rest.next()) << 4 | digit(rest.next()),
        itself => itself,
    }
}

/// Whether the kind of something is known with whose class `front` ends.
pub fn is_known(front: &[u8]) -> bool {
    let bytes = [front, &[0; 0x200]].concat();
    let class = u32::from_le_bytes(*front.last_chunk().expect("a class"));
    let Err(error) = read(&bytes, &FormNumbers::default()) else { return true };
    !error.to_string().contains(&format!("unknown kind {class:#x}"))
}

/// What saves have for somebody who does not think.
const NO_MIND: i32 = -1;

/// What a save has in front of a part that is made up. There is nothing to say of anything else in it.
pub mod front {
    use super::{BEHIND_CONDITION, NO_MIND, checksum, nobody};

    fn head(attention: i32) -> Vec<u8> {
        [attention.to_le_bytes(), [0; 4]].concat()
    }

    /// Up to how somebody is.
    fn condition() -> Vec<u8> {
        let nobody = [head(NO_MIND), nobody()].concat();
        nobody[..nobody.len() - BEHIND_CONDITION].to_vec()
    }

    /// What somebody thinks, at a level of attention in the numbers of saves.
    pub fn mind(attention: i32) -> Vec<u8> {
        head(attention)
    }

    /// How somebody moves.
    pub fn movement() -> Vec<u8> {
        [&condition()[..], &[1]].concat()
    }

    /// How somebody moves, with a message of a class.
    pub fn message(class: u32) -> Vec<u8> {
        [&movement()[..], &[1, 0, 0, 0], &class.to_le_bytes()].concat()
    }

    /// The same, with a message that has a request of a class.
    pub fn request(class: u32) -> Vec<u8> {
        /// Stands for the request where it comes up again.
        const NUMBER: [u8; 4] = [0, 0, 0, 7];
        [&message(checksum("MovementMessagePathComplete"))[..], &NUMBER, &class.to_le_bytes()].concat()
    }

    /// How somebody moves, with one of those who bring the work of helpers together.
    pub fn stage(kind: u8) -> Vec<u8> {
        /// No messages and no places, a kind, and seven switches.
        const BEFORE: [u8; 4 + 4 + 4 + 7] = [0; 19];
        [&movement()[..], &BEFORE, &[1, 0, 0, 0, kind]].concat()
    }

    /// How somebody moves, with a helper.
    pub fn helper(kind: u8) -> Vec<u8> {
        /// The same, and nobody who brings their work together.
        const BEFORE: [u8; 4 + 4 + 4 + 7 + 4] = [0; 23];
        [&movement()[..], &BEFORE, &[1, 0, 0, 0, kind]].concat()
    }

    /// How somebody fights.
    pub fn fight() -> Vec<u8> {
        // Neither moving nor with flags, but fighting.
        [&condition()[..], &[0, 0, 0, 0, 0, 1]].concat()
    }

    /// How somebody fights, with one thing in one of the first lists: what says where they aim and look, where they
    /// stay, and what chooses their target. The fifth list has what lasts as long as they fight.
    pub fn thing(list: usize, class: u32) -> Vec<u8> {
        /// Who fights whom, in which group, how they stand, five switches, a time and a timer.
        const BEFORE: [u8; 3 + 3 + 4 + 4 + 4 + 5 + 4 + 8] = [0; 35];
        /// What an empty list takes with what belongs to it: its length, and which one counts, or two numbers of things.
        const EMPTY: [usize; 4] = [1 + 4 + 4, 1 + 4, 1 + 4, 1 + 8 + 8];
        /// The number of a thing that is there as a whole.
        const NUMBER: [u8; 8] = [0x71, 0, 0, 0, 0, 0, 0, 0];

        let empty = vec![0; EMPTY[..list].iter().sum()];
        [&fight()[..], &BEFORE, &empty, &[1 << 2], &NUMBER, &class.to_le_bytes()].concat()
    }
}

/// How many bytes follow how somebody is, if there is nothing to say: not moving, no flags, not fighting, and what else
/// there is.
const BEHIND_CONDITION: usize = 1 + 4 + 1 + 4 + 4 + 4 + 3 + 1 + 4 + 1 + 3;

/// The bytes of somebody of whom there is nothing to say, without their level and flags.
fn nobody() -> Vec<u8> {
    static NOBODY: LazyLock<Vec<u8>> = LazyLock::new(|| part_bytes(|_| {}).0);
    NOBODY.clone()
}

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
    bytes.truncate(bytes.len() - nobody().len());
    (bytes, numbers)
}

/// What somebody thinks, from its bytes. Both sides have to end at the same place.
pub fn read_mind(attention: Attention, bytes: &[u8], numbers: &FormNumbers) -> Mind {
    let all = [&(attention as i32).to_le_bytes()[..], &[0; 4], bytes, &nobody()].concat();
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
    let nobody = nobody();
    // One byte more says that there is a movement.
    let start = nobody.len() - BEHIND_CONDITION + 1;
    (bytes[start..start + bytes.len() - nobody.len()].to_vec(), numbers)
}

/// How somebody moves, from its bytes.
pub fn read_movement(bytes: &[u8], numbers: &FormNumbers) -> Movement {
    let nobody = nobody();
    let (condition, rest) = nobody.split_at(nobody.len() - BEHIND_CONDITION);
    let all = [&NO_MIND.to_le_bytes()[..], &[0; 4], condition, &[1], bytes, &rest[1..]].concat();
    let actor = read(&all, numbers).unwrap_or_else(|error| panic!("the game wrote something else: {error}"));
    *actor.actor.expect("all of them is known").movement.expect("they move")
}

/// The bytes of how somebody fights, and the list of their forms.
pub fn fight_bytes(fight: &Fight) -> (Vec<u8>, FormNumbers) {
    let (bytes, numbers) = part_bytes(|actor| actor.fight = Some(Box::new(fight.clone())));
    let nobody = nobody().len();
    // No movement, flags, and a byte that says that there is a fight.
    let start = nobody - BEHIND_CONDITION + 1 + 4 + 1;
    (bytes[start..start + bytes.len() - nobody].to_vec(), numbers)
}

/// How somebody fights, from its bytes.
pub fn read_fight(bytes: &[u8], numbers: &FormNumbers) -> Fight {
    let nobody = nobody();
    let (front, rest) = (front::fight(), &nobody[nobody.len() - BEHIND_CONDITION + 1 + 4 + 1..]);
    let actor = read(&[&front[..], bytes, rest].concat(), numbers)
        .unwrap_or_else(|error| panic!("the game wrote something else: {error}"));
    *actor.actor.expect("all of them is known").fight.expect("they fight")
}

/// What stands for a form in the bytes of a save.
pub fn place_of(form: FormId, numbers: &mut FormNumbers) -> u32 {
    let mut writer = Writer::new(numbers);
    writer.form(form);
    writer.finish().iter().fold(0, |place, &byte| place << 8 | u32::from(byte))
}
