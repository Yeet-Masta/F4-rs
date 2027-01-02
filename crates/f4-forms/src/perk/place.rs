//! The places in the game that ask perks.

/// A place in the game that asks perks about something, such as the damage of a weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerkPlace {
    /// The name that the editor has for it.
    pub name: &'static str,
    /// What it asks for.
    pub question: Question,
    /// Who and what it is about. Each has its own list in [`PerkChange::conditions`](super::PerkChange::conditions).
    pub subjects: &'static [Subject],
}

/// What a place asks perks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// What they make of a number.
    Number,
    /// Items that somebody gets.
    Items,
    /// What else the player can do with an object.
    Choices,
    /// The spell that is cast.
    Spell,
    /// Variables of the movements that are set.
    GraphVariable,
    /// The text that the player sees.
    Text,
}

/// Who or what a place is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// Who has the perk.
    Owner,
    /// Who or what something is done to.
    Target,
    /// Who attacks the owner.
    Attacker,
    /// Who casts a spell on the owner.
    Caster,
    /// The weapon of the owner.
    Weapon,
    /// The weapon of who attacks.
    AttackerWeapon,
    /// Armor or another item.
    Item,
    /// A spell, or something else with magic effects.
    Spell,
    /// An enchantment.
    Enchantment,
    /// A door or container with a lock, or a terminal.
    LockedObject,
    /// A kind of damage.
    DamageType,
}

impl Subject {
    /// Whether all conditions of an entry can ask about it, whoever they are about: the thing that is used, and not the
    /// people.
    pub fn is_thing(self) -> bool {
        match self {
            Self::Owner | Self::Target | Self::Attacker | Self::Caster => false,
            Self::Weapon
            | Self::AttackerWeapon
            | Self::Item
            | Self::Spell
            | Self::Enchantment
            | Self::LockedObject
            | Self::DamageType => true,
        }
    }
}

impl PerkPlace {
    /// The place with this number, as in [`PerkChange::place`](super::PerkChange::place).
    pub fn new(number: u8) -> Option<&'static Self> {
        PLACES.get(usize::from(number))
    }

    /// Those of `subjects` that are [things](Subject::is_thing). They are in the order of [`Self::subjects`].
    pub fn things<'a, S>(&self, subjects: &'a [S]) -> impl Iterator<Item = &'a S> {
        self.subjects.iter().zip(subjects).filter(|(subject, _)| subject.is_thing()).map(|(_, given)| given)
    }
}

/// A place that asks for a number, as most do.
const fn number(name: &'static str, subjects: &'static [Subject]) -> PerkPlace {
    asks(Question::Number, name, subjects)
}

const fn asks(question: Question, name: &'static str, subjects: &'static [Subject]) -> PerkPlace {
    PerkPlace { name, question, subjects }
}

/// All places, by their numbers. Some are left from earlier games, and nothing asks there.
static PLACES: [PerkPlace; 158] = {
    use Question::{Choices, GraphVariable, Items, Spell as SpellToCast, Text};
    use Subject::{
        Attacker, AttackerWeapon, Caster, DamageType, Enchantment, Item, LockedObject, Owner, Spell, Target, Weapon,
    };

    [
        number("Mod Breath Timer", &[Owner]),
        number("Mod My Critical Hit Chance", &[Owner, Weapon, Target]),
        number("Mod My Critical Hit Damage Mult", &[Owner, Weapon, Target]),
        number("Mod Mine Explode Chance", &[Owner, Item]),
        number("Mod Incoming Limb Damage", &[Owner, Attacker, AttackerWeapon]),
        number("Mod Book Actor Value Bonus", &[Owner]),
        number("Mod Recovered Health", &[Owner]),
        number("Set Should Attack", &[Owner, Attacker]),
        number("Mod Buy Prices", &[Owner, Target]),
        asks(Items, "Add Leveled List On Death", &[Owner, Target]),
        number("Set Max Carry Weight", &[Owner]),
        number("Mod Addiction Chance", &[Owner, Spell]),
        number("Mod Addiction Duration", &[Owner]),
        number("Mod Positive Chem Duration", &[Owner]),
        asks(Choices, "Activate", &[Owner, Target]),
        number("Ignore Running During Detection", &[Owner]),
        number("Ignore Broken Lock", &[Owner]),
        number("Mod Enemy Critical Hit Chance", &[Owner, Weapon, Target]),
        number("Mod Sneak Attack Mult", &[Owner, Weapon, Target]),
        number("Mod Max Placeable Mines", &[Owner]),
        number("Mod Bow Zoom", &[Owner, Weapon]),
        number("Mod Recover Arrow Chance", &[Owner]),
        number("Mod Exp", &[Owner, Weapon, Target]),
        number("Mod Telekinesis Distance", &[Owner]),
        number("Mod Telekinesis Damage Mult", &[Owner]),
        number("Mod Telekinesis Damage", &[Owner, Target]),
        number("Mod Bashing Damage", &[Owner, Target]),
        number("Mod Power Attack Action Points", &[Owner, Weapon]),
        number("Mod Power Attack Damage", &[Owner, Weapon, Target]),
        number("Mod Spell Magnitude", &[Owner, Spell, Target]),
        number("Mod Spell Duration", &[Owner, Spell, Target]),
        number("Mod Secondary Value Weight", &[Owner, Spell, Target]),
        number("Mod Armor Weight", &[Owner, Item]),
        number("Mod Incoming Stagger", &[Owner, Attacker]),
        number("Mod Target Stagger", &[Owner, Target]),
        number("Mod Weapon Attack Damage", &[Owner, Weapon, Target]),
        number("Mod Incoming Weapon Damage", &[Owner, Attacker, AttackerWeapon]),
        number("Mod Target Damage Resistance", &[Owner, Weapon, Target]),
        number("Mod Spell Cost", &[Owner, Spell]),
        number("Mod Percent Blocked", &[Owner]),
        number("Mod Shield Deflect Arrow Chance", &[Owner]),
        number("Mod Incoming Spell Magnitude", &[Owner, Spell]),
        number("Mod Incoming Spell Duration", &[Owner, Spell]),
        number("Mod Player Intimidation", &[Owner, Target]),
        number("Mod Ricochet Chance", &[Owner, Weapon, Target]),
        number("Mod Ricochet Damage", &[Owner, Weapon, Target]),
        number("Mod Bribe Amount", &[Owner, Target]),
        number("Mod Detection Light", &[Owner, Target]),
        number("Mod Detection Movement", &[Owner, Target]),
        number("Mod Scrap Reward Mult", &[Owner]),
        number("Set Sweep Attack", &[Owner, Weapon]),
        asks(SpellToCast, "Apply Combat Hit Spell", &[Owner, Weapon, Target]),
        asks(SpellToCast, "Apply Bashing Spell", &[Owner, Target]),
        asks(SpellToCast, "Apply Reanimate Spell", &[Owner, Spell, Target]),
        asks(GraphVariable, "Set Boolean Graph Variable", &[Owner]),
        number("Mod Spell Casting Sound Event", &[Owner, Spell]),
        number("Mod Pickpocket Chance", &[Owner, Target, Item]),
        number("Mod Detection Sneak Skill", &[Owner, Target]),
        number("Mod Falling Damage", &[Owner]),
        number("Mod Lockpick Sweet Spot", &[Owner, LockedObject]),
        number("Mod Sell Prices", &[Owner, Target]),
        number("Set Pickpocket Equipped Item", &[Owner, Target, Item]),
        number("Set Player Gate Lockpick", &[Owner]),
        number("Set Lockpick Starting Arc", &[Owner]),
        number("Set Progression Picking", &[Owner]),
        number("Set Lockpicks Unbreakable ", &[Owner]),
        number("Mod Alchemy Effectiveness", &[Owner]),
        asks(SpellToCast, "Apply Weapon Swing Spell", &[Owner, Attacker, AttackerWeapon]),
        number("Mod Commanded Actor Limit", &[Owner, Spell]),
        asks(SpellToCast, "Apply Sneaking Spell", &[Owner]),
        number("Mod Player Magic Slowdown", &[Owner, Spell]),
        number("Mod Ward Magicka Absorption Pct", &[Owner, Spell]),
        number("Mod Initial Ingredient Effects Learned", &[Owner, Spell]),
        number("Purify Alchemy Ingredients", &[Owner]),
        number("Set Filter Activation", &[Owner, Target]),
        number("Set Dual Cast", &[Owner, Spell]),
        number("Mod Outgoing Explosion Limb Damage", &[Owner, Target]),
        number("Mod Enchantment Power", &[Owner, Enchantment, Item]),
        number("Mod Soul Pct Captured to Weapon", &[Owner, Target, Item]),
        number("Mod VATS Attack Action Points", &[Owner, Weapon, Target]),
        number("Mod Reflect Damage Chance", &[Owner, Weapon, Target]),
        asks(Text, "Set Activate Label", &[Owner, Target]),
        number("Mod Kill Experience", &[Owner, Target]),
        number("Mod Poison Dose Count", &[Owner, Weapon, Spell]),
        number("Set Apply Placed Item", &[Owner, Target, Item]),
        number("Mod Armor Rating", &[Owner, Item]),
        number("Mod lockpicking crime chance", &[Owner, LockedObject]),
        number("Mod ingredients harvested", &[Owner, Item]),
        number("Mod Spell Range (Target Loc.)", &[Owner, Spell]),
        number("Mod Critical Charge Mult on Ricochet", &[Owner, Target]),
        number("Mod lockpicking key reward chance", &[Owner, LockedObject]),
        number("Mod Auto Lockpicking Chance", &[Owner, LockedObject]),
        number("Mod Auto Hacking Chance", &[Owner, LockedObject]),
        number("Mod Typed Weapon Attack Damage", &[Owner, Weapon, DamageType, Target]),
        number("Mod Typed Incoming Weapon Damage", &[Owner, Attacker, AttackerWeapon, DamageType]),
        number("Mod Charisma Challenge Chance", &[Owner, Target]),
        number("Mod Sprint AP Drain Rate", &[Owner]),
        number("Mod Drawn Weapon Weight Speed Effect", &[Owner]),
        number("Set Player Gate Hacking", &[Owner]),
        number("Mod Player Explosion Damage", &[Owner, Weapon]),
        number("Mod Player Explosion Scale", &[Owner]),
        number("Set Rads To Health Mult", &[Owner]),
        number("Mod Actor Scope Stability", &[Owner]),
        number("Mod Actor Grenade Speed Mult", &[Owner]),
        number("Mod Explosion Force", &[Owner]),
        number("Mod VATS Penetration Min Visibility", &[Owner, Weapon]),
        number("Mod Rads for Rad Health Max", &[Owner]),
        number("Mod VATS Player AP On Kill Chance", &[Owner, Weapon, Target]),
        number("Set VATS Fill Critical Bar On Hit", &[Owner, Weapon, Target]),
        number("Mod VATS Concentrated Fire Chance Bonus", &[Owner, Weapon, Target]),
        number("Mod VATS Critical Count", &[Owner]),
        number("Mod VATS Hold Em Steady Bonus", &[Owner, Weapon, Target]),
        number("Mod Typed Spell Magnitude", &[Owner, Target, Spell, DamageType]),
        number("Mod Typed Incoming Spell Magnitude", &[Owner, Caster, Spell, DamageType]),
        number("Set VATS Gun-Fu Num Targets For Crits", &[Owner, Weapon]),
        number("Mod Outgoing Limb Damage", &[Owner, Attacker, AttackerWeapon]),
        number("Mod Restore Action Cost Value", &[Owner]),
        number("Mod VATS Reload Action Points", &[Owner]),
        number("Mod Incoming Battery Damage", &[Owner, Attacker, AttackerWeapon]),
        number("Mod VATS Critical Charge", &[Owner]),
        number("Mod Exp Location", &[Owner]),
        number("Mod Exp Speech", &[Owner, Target]),
        number("Mod VATS Head Shot Chance", &[Owner, Weapon]),
        number("Mod VATS Hit Chance", &[Owner]),
        number("Mod Incoming Explosion Damage", &[Owner]),
        number("Mod Ammo Health Mult", &[Owner, Target]),
        number("Mod Hacking Guesses", &[Owner]),
        number("Mod Terminal Lockout Time", &[Owner]),
        number("Set Undetectable", &[Owner, Target]),
        number("Invest In Vendor", &[Owner, Target]),
        number("Mod Outgoing Limb Bash Damage", &[Owner, Weapon, Target]),
        number("Set Run While Over Encumbered", &[Owner]),
        number("Get Component Radar Distance", &[Owner]),
        number("Show Grenade Trajectory", &[Owner]),
        number("Mod Cone-of-fire Mult", &[Owner, Weapon]),
        number("Mod VATS Concentrated Fire Damage Mult", &[Owner]),
        asks(SpellToCast, "Apply Bloody Mess Spell", &[Owner, Weapon, Target]),
        number("Mod VATS Critical Fill Chance On Bank", &[Owner]),
        number("Mod VATS Critical Fill Chance On Use", &[Owner]),
        number("Set VATS Critical Fill On AP Reward", &[Owner]),
        number("Set VATS Critical Fill On Stranger", &[Owner]),
        number("Mod Gun Range Mult", &[Owner, Weapon]),
        number("Mod Scope Hold Breath AP Drain Mult", &[Owner]),
        number("Set Force Decapitate", &[Owner, Weapon, Target]),
        number("Mod VATS Shoot Explosive Damage Mult", &[Owner]),
        number("Mod Scrounger Fill Ammo Chance", &[Owner, Weapon]),
        number("Set Can Explode Pants", &[Owner, Target]),
        number("Set VATS Penetration Full Damage", &[Owner, Weapon]),
        number("Mod VATS Gun-Fu 2nd Target Dmg Mult", &[Owner, Weapon]),
        number("Mod VATS Gun-Fu 3rd Target Dmg Mult", &[Owner, Weapon]),
        number("Mod VATS Gun-Fu 4th+ Target Dmg Mult", &[Owner, Weapon]),
        number("Mod VATS Blitz Max Distance", &[Owner, Weapon]),
        number("Set VATS Blitz Max Dmg Mult", &[Owner, Weapon]),
        number("Mod VATS Blitz Dmg Bonus Dist", &[Owner, Weapon]),
        number("Mod Bash Critical Chance", &[Owner, Weapon]),
        asks(SpellToCast, "VATS Apply Paralyzing Palm Spell", &[Owner, Weapon, Target]),
        number("Mod Fatigue for Fatigue AP Max", &[Owner]),
        number("Set Fatigue to AP Mult", &[Owner]),
    ]
};
