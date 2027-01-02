//! What somebody knows of their weapons while they fight.

use f4_forms::FormId;

use super::held::Held;
use crate::{
    Reader, Writer,
    actor::mind::Timer,
    fields::{Field, Kinds, Result, class, fields, kinds},
};

fields! {
    /// What somebody could fight with, in the order of the file. Times are in seconds, distances in game units.
    pub struct Weapons {
        /// At which distances they want to be.
        pub ranges: Ranges,
        /// The kinds of things that they cannot use now, a bit for each.
        pub forbidden: u32,
        /// The places for weapons that are healthy, a bit for each.
        pub healthy_slots: u16,
        /// The places of what nobody may take out of their hands.
        pub fixed_slots: u16,
        /// Until they choose again.
        pub timer: Timer,
        /// The bits are those of the original: 1 says that something changed in what they have, 2 that they can walk.
        pub flags: u16,
        /// The items of each of the 7 categories of the original, the best ones first.
        pub by_category: Categories,
        /// The best items for any distance.
        pub wanted: ChosenItems,
        /// The best items for where the target is.
        pub current: ChosenItems,
        /// What is in their hands.
        pub equipped: Vec<EquippedItem>,
        /// Weapons that need bullets.
        pub guns: Vec<OwnedObject>,
        /// Bullets.
        pub ammo: Vec<FormId>,
        /// How many there are of each thing.
        pub counts: Vec<ObjectCount>,
        /// What nobody may take out of their hands.
        pub fixed: Vec<OwnedObject>,
    }

    /// At which distances somebody wants to be.
    pub struct Ranges {
        /// The greatest distance from which they can hurt the target.
        pub max: f32,
        /// The least and the greatest of the best distances.
        pub optimal: [f32; 2],
        /// How far both bodies reach.
        pub extent: f32,
        /// How far both bodies reach where they collide.
        pub collision_extent: f32,
        /// From where to where the target can hurt them.
        pub target: [f32; 2],
        /// The greatest distance of any of their weapons.
        pub farthest: f32,
        /// The greatest of the best distances of any of their weapons.
        pub farthest_optimal: f32,
        /// How far their weapon has to reach.
        pub needed: f32,
        /// What the best distance is multiplied with.
        pub factor: f32,
        /// How far they can see.
        pub sight: f32,
    }

    /// Items that fit together.
    pub struct ChosenItems {
        /// The items.
        pub items: Vec<Held<Item>>,
        /// The places that they take, a bit for each.
        pub slots: u16,
        /// How good they are together.
        pub score: f32,
        /// The greatest distance at which they can be used.
        pub max_range: f32,
        /// The best one.
        pub optimal_range: f32,
        /// The least one.
        pub least_range: f32,
    }

    /// Something in somebody's hands.
    pub struct EquippedItem {
        /// The item.
        pub item: Held<Item>,
        /// The moment since when.
        pub since: f32,
    }

    /// Something that somebody has.
    pub struct OwnedObject {
        /// What it is.
        pub form: FormId,
        /// Which of the stacks of it in their inventory, or [`u32::MAX`].
        pub stack: u32,
    }

    /// How many there are of something.
    pub struct ObjectCount {
        /// The thing.
        pub object: OwnedObject,
        /// How many.
        pub count: u32,
    }

    /// What all items have.
    pub struct ItemBasics {
        /// What it is.
        pub object: OwnedObject,
        /// How good it is.
        pub score: f32,
        /// The slot that it goes into.
        pub slot: FormId,
        /// The places that it takes, a bit for each.
        pub used_slots: u16,
        /// The places that it needs.
        pub required_slots: u16,
        /// Its category and what it is good for, in one number of the original: four bits each.
        pub marks: u32,
    }

    /// Something for those who are near.
    pub struct NearItem {
        /// What all items have.
        pub basics: ItemBasics,
        /// How far it reaches.
        pub reach: f32,
    }

    /// Something for those who are far away.
    pub struct FarItem {
        /// What all items have.
        pub basics: ItemBasics,
        /// Its bullets.
        pub ammo: FormId,
        /// How near and how far the target can be.
        pub range: [f32; 2],
        /// The best distance.
        pub optimal_range: f32,
    }

    /// Something with magic in it.
    pub struct MagicItem {
        /// What all items have.
        pub basics: ItemBasics,
        /// How near and how far the target can be.
        pub range: [f32; 2],
        /// How long it works.
        pub duration: f32,
        /// How much it does.
        pub magnitude: f32,
        /// What it costs.
        pub cost: f32,
        /// Which of its effects counts, or [`u32::MAX`].
        pub effect: u32,
    }
}

/// The items of each category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Categories(pub [Vec<Held<Item>>; 7]);

impl Field for Categories {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let mut categories = Self::default();
        for items in &mut categories.0 {
            *items = Field::read(reader)?;
        }
        Ok(categories)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.0.iter().for_each(|items| items.write(writer));
    }
}

/// Something that somebody can fight with.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A thing.
    Thing(ThingItem),
    /// Magic, where it is, and what it does.
    Magic(Vessel, Caster, MagicItem),
}

kinds! {
    /// A thing that somebody can fight with.
    pub enum ThingItem: u32 {
        /// A weapon to strike with, or a fist.
        Melee(NearItem) = class("CombatInventoryItemMelee"),
        /// A shield.
        Shield(NearItem) = class("CombatInventoryItemShield"),
        /// A weapon to block with.
        OneHandedBlock(NearItem) = class("CombatInventoryItemOneHandedBlock"),
        /// A torch.
        Torch(NearItem) = class("CombatInventoryItemTorch"),
        /// A gun or a bow.
        Ranged(FarItem) = class("CombatInventoryItemRanged"),
        /// Something to throw.
        Thrown(FarItem) = class("CombatInventoryItemThrown"),
        /// A grenade.
        Grenade(FarItem) = class("CombatInventoryItemGrenade"),
    }
}

impl ThingItem {
    /// What it has as all items do.
    pub fn basics(&self) -> &ItemBasics {
        match self {
            Self::Melee(item) | Self::Shield(item) | Self::OneHandedBlock(item) | Self::Torch(item) => &item.basics,
            Self::Ranged(item) | Self::Thrown(item) | Self::Grenade(item) => &item.basics,
        }
    }
}

/// Declares an enum of which each variant has the name of a class of the original.
macro_rules! parts_of_magic {
    ($(#[$about:meta])* pub enum $name:ident { $($(#[$kind_about:meta])* $kind:ident = $class:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$kind_about])* $kind,)* }

        impl $name {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            /// The number that saves have for its class.
            fn number(self) -> u32 {
                match self { $(Self::$kind => const { class($class) },)* }
            }
        }
    };
}

parts_of_magic! {
    /// What has the magic in it.
    pub enum Vessel {
        /// Nothing: whoever knows the spell casts it.
        Spell = "CombatInventoryItemMagic",
        /// A staff.
        Staff = "CombatInventoryItemStaff",
        /// Something to drink or to take.
        Potion = "CombatInventoryItemPotion",
        /// Something that is used up with the spell.
        Scroll = "CombatInventoryItemScroll",
    }
}

parts_of_magic! {
    /// What magic is for in a fight.
    pub enum Caster {
        /// Protects like armor.
        Armor = "CombatMagicCasterArmor",
        /// Makes a weapon out of nothing.
        BoundItem = "CombatMagicCasterBoundItem",
        /// Makes somebody hard to see.
        Chameleon = "CombatMagicCasterChameleon",
        /// Hurts those who come near.
        Cloak = "CombatMagicCasterCloak",
        /// Makes others drop their weapons.
        Disarm = "CombatMagicCasterDisarm",
        /// Makes somebody invisible.
        Invisibility = "CombatMagicCasterInvisibility",
        /// Makes light.
        Light = "CombatMagicCasterLight",
        /// Hurts the target.
        Offensive = "CombatMagicCasterOffensive",
        /// Keeps the target from moving.
        Paralyze = "CombatMagicCasterParalyze",
        /// Lets the dead fight.
        Reanimate = "CombatMagicCasterReanimate",
        /// Heals.
        Restore = "CombatMagicCasterRestore",
        /// Does what a script says.
        Script = "CombatMagicCasterScript",
        /// Makes the target stagger.
        Stagger = "CombatMagicCasterStagger",
        /// Calls somebody who helps.
        Summon = "CombatMagicCasterSummon",
        /// Does something else to the target.
        TargetEffect = "CombatMagicCasterTargetEffect",
        /// Protects from magic.
        Ward = "CombatMagicCasterWard",
    }
}

/// The number that saves have for magic: those of the names of its parts and of what joins them.
fn magic_number(vessel: Vessel, caster: Caster) -> u32 {
    const JOINED: u32 = class("CombatInventoryItemMagicT");
    JOINED ^ vessel.number() ^ caster.number()
}

/// What magic has a number, if it is the number of magic.
fn magic_of_number(number: u32) -> Option<(Vessel, Caster)> {
    let mut all = Vessel::ALL.iter().flat_map(|&vessel| Caster::ALL.iter().map(move |&caster| (vessel, caster)));
    all.find(|&(vessel, caster)| magic_number(vessel, caster) == number)
}

impl Kinds for Item {
    type Number = u32;

    const NAME: &'static str = "Item";

    fn has(number: u32) -> bool {
        ThingItem::has(number) || magic_of_number(number).is_some()
    }
}

impl Field for Item {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number = Field::read(reader)?;
        Ok(match magic_of_number(number) {
            Some((vessel, caster)) => Self::Magic(vessel, caster, Field::read(reader)?),
            None => Self::Thing(ThingItem::read_contents(number, reader)?),
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Thing(thing) => thing.write(writer),
            Self::Magic(vessel, caster, item) => {
                magic_number(*vessel, *caster).write(writer);
                item.write(writer);
            }
        }
    }
}
