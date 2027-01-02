//! What the rest of the world says while something is used: the same to both sides.
//!
//! Each answer depends only on the question, who and what it is about, and the seed of the case.

use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_core::random::Random;
use f4_forms::{Any, FormId, Link, condition::Conditions, keyword::Keyword};
use f4_gameplay::{
    activate::{CellBehind, Fade, Surroundings, User},
    furnishings::opening::Movement,
};
use f4_world::{ActorKey, ReferenceKey, lock::Difficulty};

/// The seed of the case that runs now.
static SEED: AtomicU32 = AtomicU32::new(0);

/// What both sides can ask, with the numbers of what it is about.
#[derive(Clone, Copy, Debug)]
#[repr(u32)]
pub enum Question {
    HasLabel = 1,
    IsEmpty,
    HasDropped,
    HasItem,
    MayUse,
    CanPass,
    IsSeen,
    CellOwner,
    CellInterior,
    CellPublic,
    CellForPlayer,
    Level,
    CanPick,
    CanHack,
    LockedOut,
    InReach,
    TakenFromHere,
    IsFurniture,
    HasFreePlace,
    UsedByOthers,
    KnowsHow,
    Upright,
    CanModify,
    Featured,
    RadioOn,
    CanAddress,
    HarvestCount,
    Moves,
    Mind,
    Near,
    InCombat,
    Fading,
    AtFurniture,
    Seated,
    Interacting,
    Riding,
    ToldToTake,
    NoDoors,
    SitsDown,
}

pub fn begin(seed: u32) {
    SEED.store(seed, Ordering::Relaxed);
    log().clear();
}

/// A number below `count` that answers a question.
pub fn pick(question: Question, about: u32, more: u32, count: u32) -> u32 {
    let mut seed = SEED.load(Ordering::Relaxed);
    for part in [question as u32, about, more] {
        seed = (seed ^ part).wrapping_mul(0x9e37_79b1).rotate_left(13);
    }
    Random::new(seed).below(count)
}

/// Yes in one of `rarity` cases.
pub fn one_in(rarity: u32, question: Question, about: u32, more: u32) -> bool {
    pick(question, about, more, rarity) == 0
}

/// What the game did, in words that both sides use.
pub fn log() -> MutexGuard<'static, Vec<String>> {
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn level(place: u32) -> u16 {
    pick(Question::Level, place, 0, 60) as u16
}

pub fn harvest_count(who: u32, product: u32) -> f32 {
    [1.0, 1.25, 1.5, 2.0, 3.75][pick(Question::HarvestCount, who, product, 5) as usize]
}

/// How a thing moves: not at all as it cannot, or 0 to 2 for [`Movement`].
pub fn movement(thing: u32) -> Option<u32> {
    pick(Question::Moves, thing, 0, 6).checked_sub(3)
}

pub fn has_item(who: u32, item: u32) -> bool {
    one_in(2, Question::HasItem, who, item)
}

pub fn may_use(who: u32, thing: u32, needs_owner: bool) -> bool {
    one_in(2, Question::MayUse, who ^ thing.rotate_left(7), needs_owner.into())
}

pub fn can_pass(who: u32, thing: u32, is_using: bool) -> bool {
    one_in(4, Question::CanPass, who ^ thing.rotate_left(7), is_using.into())
}

pub fn has_label(thing: u32, label: u32) -> bool {
    one_in(4, Question::HasLabel, thing, label)
}

/// The fade of somebody as the game counts it.
pub fn fade(who: u32) -> u32 {
    pick(Question::Fading, who, 0, 12).saturating_sub(7)
}

/// Which of the things somebody is at: the one that is used, or another one, or none.
pub fn furniture(who: u32) -> Option<u32> {
    [None, None, Some(super::stage::THING), Some(super::stage::SEAT)]
        .get(pick(Question::AtFurniture, who, 0, 4) as usize)
        .copied()
        .flatten()
}

/// Gives our rules the same answers.
pub struct Answers {
    pub ids: HashMap<ReferenceKey, u32>,
    pub names: HashMap<u32, &'static str>,
    /// The name of the faction that owns a thing.
    pub owners: HashMap<u32, String>,
    pub bodies: HashMap<u32, ReferenceKey>,
    pub ash_piles: Vec<u32>,
}

impl Answers {
    pub fn id(&self, key: impl Into<ReferenceKey>) -> u32 {
        self.ids[&key.into()]
    }

    fn key(&self, id: u32) -> Option<ReferenceKey> {
        self.ids.iter().find(|(_, other)| **other == id).map(|(&key, _)| key)
    }
}

impl Surroundings for Answers {
    fn user(&self, who: ActorKey) -> User {
        let id = self.id(who);
        let fade = match fade(id) {
            1 => Some(Fade::In),
            2 => Some(Fade::Out),
            3 => Some(Fade::Arriving),
            4 => Some(Fade::Leaving),
            _ => None,
        };
        let has_mind = !one_in(12, Question::Mind, id, 0) || id == super::stage::PLAYER;
        let fade = fade.filter(|_| has_mind);
        User {
            has_mind,
            is_near: !one_in(4, Question::Near, id, 0),
            is_in_combat: one_in(3, Question::InCombat, id, 0),
            fade,
            furniture: furniture(id).and_then(|id| self.key(id)),
            is_seated: one_in(4, Question::Seated, id, 0),
            is_interacting: one_in(3, Question::Interacting, id, 0),
            is_riding: one_in(8, Question::Riding, id, 0),
            is_told_to_take: one_in(2, Question::ToldToTake, id, 0),
            cannot_open_doors: one_in(6, Question::NoDoors, id, 0),
        }
    }

    fn name(&self, thing: ReferenceKey) -> String {
        self.names.get(&self.id(thing)).copied().unwrap_or_default().to_owned()
    }

    fn owner_name(&self, thing: ReferenceKey) -> Option<String> {
        self.owners.get(&self.id(thing)).cloned()
    }

    fn base_has_keyword(&self, base: FormId, _: Link<Keyword>) -> bool {
        self.ash_piles.contains(&base.0)
    }

    fn has_keyword(&self, thing: ReferenceKey, keyword: Link<Keyword>) -> bool {
        has_label(self.id(thing), keyword.id.0)
    }

    fn body_of(&self, ashes: ReferenceKey) -> Option<ReferenceKey> {
        self.bodies.get(&self.id(ashes)).copied()
    }

    fn is_empty(&self, thing: ReferenceKey) -> bool {
        one_in(2, Question::IsEmpty, self.id(thing), 0)
    }

    fn has_dropped_something(&self, body: ReferenceKey) -> bool {
        one_in(2, Question::HasDropped, self.id(body), 0)
    }

    fn has_item(&self, who: ActorKey, item: Link<Any>) -> bool {
        has_item(self.id(who), item.id.0)
    }

    fn may_use(&self, who: ActorKey, thing: ReferenceKey, needs_owner: bool) -> bool {
        may_use(self.id(who), self.id(thing), needs_owner)
    }

    fn can_pass_lock(&self, who: ActorKey, door: ReferenceKey, is_using: bool, is_moving: bool) -> bool {
        assert_eq!(is_using, is_moving);
        can_pass(self.id(who), self.id(door), is_using)
    }

    fn is_seen(&self, who: ActorKey) -> bool {
        one_in(2, Question::IsSeen, self.id(who), 0)
    }

    fn cell_behind(&self, door: ReferenceKey) -> Option<CellBehind> {
        let id = self.id(door);
        Some(CellBehind {
            has_owner: !one_in(3, Question::CellOwner, id, 0),
            is_interior: !one_in(4, Question::CellInterior, id, 0),
            is_public: one_in(3, Question::CellPublic, id, 0),
            is_for_player: one_in(3, Question::CellForPlayer, id, 0),
        })
    }

    fn place_behind(&self, _: ReferenceKey) -> String {
        super::stage::PLACE_BEHIND.to_owned()
    }

    fn level(&self, place: Option<ReferenceKey>) -> u16 {
        level(place.map_or(super::stage::PLAYER, |place| self.id(place)))
    }

    fn can_pick(&self, difficulty: Difficulty) -> bool {
        one_in(2, Question::CanPick, difficulty as u32, 0)
    }

    fn can_hack(&self, difficulty: Difficulty) -> bool {
        one_in(2, Question::CanHack, difficulty as u32, 0)
    }

    fn is_locked_out(&self, terminal: ReferenceKey) -> bool {
        one_in(4, Question::LockedOut, self.id(terminal), 0)
    }

    fn is_in_reach(&self, thing: ReferenceKey) -> bool {
        one_in(2, Question::InReach, self.id(thing), 0)
    }

    fn can_be_taken_from_here(&self, thing: ReferenceKey) -> bool {
        one_in(2, Question::TakenFromHere, self.id(thing), 0)
    }

    fn is_furniture(&self, thing: ReferenceKey) -> bool {
        one_in(2, Question::IsFurniture, self.id(thing), 0)
    }

    fn has_free_place(&self, furniture: ReferenceKey) -> bool {
        one_in(2, Question::HasFreePlace, self.id(furniture), 0)
    }

    fn is_used_by_others(&self, furniture: ReferenceKey, _: ActorKey) -> bool {
        one_in(3, Question::UsedByOthers, self.id(furniture), 0)
    }

    fn knows_how_to_use(&self, who: ActorKey, _: ReferenceKey) -> bool {
        !one_in(3, Question::KnowsHow, self.id(who), 0)
    }

    fn is_upright(&self, thing: ReferenceKey) -> bool {
        !one_in(3, Question::Upright, self.id(thing), 0)
    }

    fn conditions_hold(&self, conditions: &Conditions, _: ActorKey, _: ReferenceKey) -> bool {
        assert_eq!(*conditions, Conditions::default());
        true
    }

    fn has_something_to_modify(&self, workbench: ReferenceKey) -> bool {
        one_in(2, Question::CanModify, self.id(workbench), 0)
    }

    fn will_be_featured(&self, item: ReferenceKey) -> bool {
        one_in(2, Question::Featured, self.id(item), 0)
    }

    fn is_radio_on(&self, radio: ReferenceKey) -> bool {
        one_in(2, Question::RadioOn, self.id(radio), 0)
    }

    fn can_address(&self, thing: ReferenceKey) -> bool {
        one_in(2, Question::CanAddress, self.id(thing), 0)
    }

    fn harvest_count(&self, who: ActorKey, product: Link<Any>) -> f32 {
        harvest_count(self.id(who), product.id.0)
    }

    fn movement(&self, thing: ReferenceKey) -> Option<Movement> {
        movement(self.id(thing)).map(|number| match number {
            0 => Movement::Still,
            1 => Movement::Opening,
            _ => Movement::Closing,
        })
    }
}
