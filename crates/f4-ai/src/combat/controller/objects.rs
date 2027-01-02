//! Things of a fight that several others hold on to, in saves.
//!
//! The first time that somebody who is saved has one of them, all of it is written there, with a number. After that only
//! the number is. What kind of thing it is stands there as a [`Class`].

use std::collections::{HashMap, HashSet};

use f4_core::crc::crc32;
use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};

use super::{AimKey, AreaKey, ClusterKey, KeptKey, PathKey, RequestKey, SelectorKey, ViewKey};
use crate::{
    combat::board::{CoverKey, SuppressionKey},
    packages::places::Space,
};

/// Something that saves write once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Thing {
    /// Says where somebody aims.
    Aim(AimKey),
    /// Says where somebody looks.
    View(ViewKey),
    /// Somebody stays in it.
    Area(AreaKey),
    /// Chooses a target.
    Selector(SelectorKey),
    /// A place behind cover.
    Cover(CoverKey),
    /// A way.
    Path(PathKey),
    /// Fighters of a group who are near each other.
    Cluster(ClusterKey),
    /// Something that lasts as long as its fighter.
    Kept(KeptKey),
    /// Covering fire.
    Suppression(SuppressionKey),
    /// What somebody wants another one to do.
    Request(RequestKey),
}

impl Thing {
    /// Whether several fighters can have it. Its number then counts in the whole save, and not for one fighter.
    fn is_shared(self) -> bool {
        match self {
            Self::Suppression(_) | Self::Request(_) => true,
            Self::Aim(_)
            | Self::View(_)
            | Self::Area(_)
            | Self::Selector(_)
            | Self::Cover(_)
            | Self::Path(_)
            | Self::Cluster(_)
            | Self::Kept(_) => false,
        }
    }
}

/// What saves have for a class of things: the checksum of its name in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Class(pub u32);

impl Class {
    /// The names of all classes that have one of their own. Ways and the use of magic have others, whose names are put
    /// together from those of their parts: their numbers are combined with exclusive or.
    pub const NAMES: [&str; 74] = [
        "CombatAcquireSearchDebugData",
        "CombatAimController",
        "CombatAnimatedPath",
        "CombatApproachTargetPathController",
        "CombatAreaHoldPosition",
        "CombatAreaReference",
        "CombatAreaShape",
        "CombatAreaStandard",
        "CombatChangePositionPathController",
        "CombatChargingSearch",
        "CombatCluster",
        "CombatCoverLocation",
        "CombatCoverSearch",
        "CombatCoverSearchDebugData",
        "CombatCoverSearchResult",
        "CombatCoveredPathDebugData",
        "CombatDisableActionController",
        "CombatDisableAimController",
        "CombatEnterCoverPathController",
        "CombatFindCoverPathSpeedController",
        "CombatFlankingSearch",
        "CombatFollowTargetPathController",
        "CombatInventoryItemGrenade",
        "CombatInventoryItemMelee",
        "CombatInventoryItemOneHandedBlock",
        "CombatInventoryItemRanged",
        "CombatInventoryItemShield",
        "CombatInventoryItemThrown",
        "CombatInventoryItemTorch",
        "CombatMagicCasterArmor",
        "CombatMagicCasterBoundItem",
        "CombatMagicCasterChameleon",
        "CombatMagicCasterCloak",
        "CombatMagicCasterDisarm",
        "CombatMagicCasterInvisibility",
        "CombatMagicCasterLight",
        "CombatMagicCasterOffensive",
        "CombatMagicCasterParalyze",
        "CombatMagicCasterReanimate",
        "CombatMagicCasterRestore",
        "CombatMagicCasterScript",
        "CombatMagicCasterStagger",
        "CombatMagicCasterSummon",
        "CombatMagicCasterTargetEffect",
        "CombatMagicCasterWard",
        "CombatMantlePathController",
        "CombatMatchTargetAimController",
        "CombatMeleeAimController",
        "CombatMeleeDebugData",
        "CombatMovementRequestFollowActor",
        "CombatPathingDebugData",
        "CombatPathingSearchArea",
        "CombatPathingTweener",
        "CombatPositionTracker",
        "CombatProjectileAimController",
        "CombatProjectileDebugData",
        "CombatSuppressiveFireBehavior",
        "CombatTargetLocation",
        "CombatTargetLocationSearch",
        "CombatTargetLocationSearchResult",
        "CombatTargetSelectorFixed",
        "CombatTargetSelectorPreferred",
        "CombatTargetSelectorRandom",
        "CombatTargetSelectorStandard",
        "CombatThreatExplosion",
        "CombatThreatLOF",
        "CombatThreatMelee",
        "CombatThreatProjectile",
        "CombatTrackTargetAimController",
        "CombatTunnelPathController",
        "CombatViewControllerGlance",
        "CombatViewControllerPath",
        "CombatViewControllerStandard",
        "DiveBombPathController",
    ];

    /// The class with a name, such as `CombatAreaStandard`. Upper and lower case make a difference.
    pub fn named(name: &str) -> Self {
        Self(crc32(0, name.bytes()))
    }
}

/// Knows all things of fights, and what is in the world.
///
/// Whoever owns the things implements it. The parts that save and load a fighter only pass it on.
pub trait Things {
    /// The number of a reference, or 0 if it is gone.
    fn id(&self, reference: ReferenceKey) -> FormId;

    /// The reference with a number, if it is in the world.
    fn reference(&self, id: FormId) -> Option<ReferenceKey>;

    /// Somebody by their number.
    fn actor(&self, id: FormId) -> Option<ActorKey>;

    /// The room or the world with a number.
    fn space(&self, id: FormId) -> Option<Space>;

    /// What class a thing has.
    fn class(&self, thing: Thing) -> Class;

    /// Writes what is in a thing. Others that it holds on to go through `saved`.
    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>);

    /// Makes a thing of a class with nothing in it, if there is such a class.
    fn create(&mut self, class: Class) -> Option<Thing>;

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()>;
}

/// Stands beside the number of a thing that is written there as a whole. Numbers are even.
const IS_WHOLE: u64 = 1;
/// The number that stands for no thing.
const NOTHING: u64 = 0;

/// Which things a save has already.
#[derive(Clone, Debug, Default)]
pub struct Saved {
    numbers: HashMap<Thing, u64>,
    /// Those of which everything was written, and not only a number.
    whole: HashSet<Thing>,
    last: u64,
}

impl Saved {
    /// Begins with the next fighter, for whom things count as new that only one fighter can have.
    pub fn next_fighter(&mut self) {
        self.numbers.retain(|thing, _| thing.is_shared());
        self.whole.retain(|thing| thing.is_shared());
    }

    /// Writes which thing is meant, and all of it if the save does not have it yet.
    pub fn save(&mut self, thing: Option<Thing>, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        let Some(thing) = thing else { return writer.bytes(NOTHING.to_le_bytes()) };
        let number = self.number(thing);
        if !self.whole.insert(thing) {
            return writer.bytes(number.to_le_bytes());
        }
        writer.bytes((number | IS_WHOLE).to_le_bytes());
        writer.bytes(things.class(thing).0.to_le_bytes());
        things.save(thing, self, clock, writer);
    }

    /// Writes which thing is meant and its class, but nothing of what is in it. Somebody else writes that.
    pub fn save_mention(&mut self, thing: Option<Thing>, things: &dyn Things, writer: &mut Writer<'_>) {
        let Some(thing) = thing else { return writer.bytes(NOTHING.to_le_bytes()) };
        writer.bytes(self.number(thing).to_le_bytes());
        writer.bytes(things.class(thing).0.to_le_bytes());
    }

    fn number(&mut self, thing: Thing) -> u64 {
        *self.numbers.entry(thing).or_insert_with(|| {
            self.last += 2;
            self.last
        })
    }
}

/// Which things were read from a save already.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    own: HashMap<u64, Thing>,
    shared: HashMap<u64, Thing>,
}

/// Where the number of a thing counts.
#[derive(Clone, Copy)]
enum Scope {
    Fighter,
    Save,
}

impl Loaded {
    /// Begins with the next fighter.
    pub fn next_fighter(&mut self) {
        self.own.clear();
    }

    /// Reads what [`Saved::save`] wrote for a thing that only one fighter can have.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has a class that there is not.
    pub fn load(&mut self, things: &mut dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Option<Thing>> {
        self.load_in(Scope::Fighter, things, clock, reader)
    }

    /// Reads what [`Saved::save`] wrote for covering fire, or for what somebody wants others to do.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has a class that there is not.
    pub fn load_shared(
        &mut self,
        things: &mut dyn Things,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Thing>> {
        self.load_in(Scope::Save, things, clock, reader)
    }

    /// Reads what [`Saved::save_mention`] wrote for a thing that several fighters can have. It may have nothing in it
    /// yet.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has a class that there is not.
    pub fn load_mention(&mut self, things: &mut dyn Things, reader: &mut Reader<'_>) -> Result<Option<Thing>> {
        let number: u64 = reader.read()?;
        if number == NOTHING {
            return Ok(None);
        }
        let class = Class(reader.read()?);
        self.find_or_create(Scope::Save, number, class, things).map(Some)
    }

    fn load_in(
        &mut self,
        scope: Scope,
        things: &mut dyn Things,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Thing>> {
        let number: u64 = reader.read()?;
        if number & IS_WHOLE == 0 {
            return Ok(self.known(scope).get(&number).copied());
        }
        let class = Class(reader.read()?);
        let thing = self.find_or_create(scope, number & !IS_WHOLE, class, things)?;
        things.load(thing, self, clock, reader)?;
        Ok(Some(thing))
    }

    fn find_or_create(&mut self, scope: Scope, number: u64, class: Class, things: &mut dyn Things) -> Result<Thing> {
        let known = self.known(scope);
        if let Some(&thing) = known.get(&number) {
            return Ok(thing);
        }
        let thing = things.create(class).ok_or_else(|| Error::Invalid {
            // The reader of saves does not say where it is.
            position: 0,
            problem: format!("fights have nothing of the class {:#x}", class.0),
        })?;
        known.insert(number, thing);
        Ok(thing)
    }

    fn known(&mut self, scope: Scope) -> &mut HashMap<u64, Thing> {
        match scope {
            Scope::Fighter => &mut self.own,
            Scope::Save => &mut self.shared,
        }
    }
}
