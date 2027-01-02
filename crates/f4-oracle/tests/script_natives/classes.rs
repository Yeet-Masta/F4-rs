//! Types for the classes of scripts that functions of the game take.

use f4_core::name::Name;
use f4_script::{Object, Value, value::Argument as _};

use super::{trap::Arrived, world::World};

macro_rules! classes {
    ($($class:ident)*) => {
        $(
            enum $class {}

            impl f4_script::Class for $class {
                const NAME: &'static str = stringify!($class);
            }
        )*

        /// What a function of the port gets for a thing of the class with this name.
        pub fn thing(class: Name, value: Value, world: &World) -> Arrived {
            $(if class == Name::new(stringify!($class)) {
                let object = Option::<Object<$class>>::from_value(value, world);
                return Arrived::Thing(object.expect("the script gives an object").map(|object| object.handle));
            })*
            panic!("{class} is missing in the list")
        }
    };
}
classes! {
    Action Activator ActiveMagicEffect Actor ActorBase ActorValue Alias Ammo AssociationType CameraShot Cell CombatStyle
    Component EffectShader Enchantment EncounterZone Faction Form FormList Furniture GlobalVariable HeadPart Idle
    ImageSpaceModifier ImpactDataSet Ingredient InputEnableLayer InstanceNamingRules Keyword LeveledActor LeveledItem
    LeveledSpell Location LocationAlias LocationRefType MagicEffect Message MiscObject MusicType ObjectMod
    ObjectReference Outfit OutputModel Package Perk Potion Quest Race RefCollectionAlias ReferenceAlias Scene Scroll
    ShaderParticleGeometry Sound SoundCategory SoundCategorySnapshot Spell Terminal TextureSet Topic TopicInfo
    VisualEffect VoiceType Weapon Weather
}
