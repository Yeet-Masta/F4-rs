//! Types for the classes of scripts that functions here take and give.
//!
//! What each class can do stands in the file with its name.

use f4_script::Class;

macro_rules! classes {
    ($($(#[doc = $doc:literal])* $name:ident)*) => {$(
        $(#[doc = $doc])*
        #[derive(Debug)]
        pub enum $name {}

        impl Class for $name {
            const NAME: &'static str = stringify!($name);
        }
    )*};
}
classes! {
    /// `Scriptname Activator extends Form Native Hidden`
    Activator
    /// `Scriptname Actor extends ObjectReference Native Hidden`
    Actor
    /// `Scriptname Ammo extends Form Native Hidden`
    Ammo
    /// `Scriptname Component extends Form Native Hidden`
    Component
    /// `Scriptname EncounterZone extends Form Native Hidden`
    EncounterZone
    /// `Scriptname Form extends ScriptObject Native Hidden`
    Form
    /// `Scriptname FormList extends Form Native Hidden`
    FormList
    /// `Scriptname Furniture extends Activator Native Hidden`
    Furniture
    /// `Scriptname GlobalVariable extends Form Native Hidden`
    GlobalVariable
    /// `Scriptname InstanceNamingRules extends Form Native Hidden`
    InstanceNamingRules
    /// `Scriptname Keyword extends Form Native Hidden`
    Keyword
    /// `Scriptname LeveledActor extends Form Native Hidden`
    LeveledActor
    /// `Scriptname LeveledItem extends Form Native Hidden`
    LeveledItem
    /// `Scriptname LeveledSpell extends Form Native Hidden`
    LeveledSpell
    /// `Scriptname Location extends Form Native Hidden`
    Location
    /// `Scriptname Math Native Hidden`
    Math
    /// `Scriptname Message extends Form Native Hidden`
    Message
    /// `Scriptname MiscObject extends Form Native Hidden`
    MiscObject
    /// `Scriptname ObjectReference extends Form Native Hidden`
    ObjectReference
    /// `Scriptname Package extends Form Native Hidden`
    Package
    /// `Scriptname Quest extends Form Native Hidden`
    Quest
    /// `Scriptname Terminal extends Form Native Hidden`
    Terminal
    /// `Scriptname Topic extends Form Native Hidden`
    Topic
    /// `Scriptname TopicInfo extends Form Native Hidden`
    TopicInfo
    /// `Scriptname Utility Native Hidden`
    Utility
    /// `Scriptname Weapon extends Form Native Hidden`
    Weapon
}
