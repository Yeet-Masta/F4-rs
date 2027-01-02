//! Types for the classes of scripts that functions of the game take.

use f4_core::name::Name;
use f4_script::{Call, Class as _, Natives, Object, Value, value::Argument as _};

use super::{
    compiled::{self, Function},
    trap::Arrived,
    world::World,
};

/// A class that the game does not have.
enum Giver {}

impl f4_script::Class for Giver {
    const NAME: &'static str = "Giver";
}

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

        /// Functions of the class `Giver` that give what [`World::given`] says, as each of the classes.
        pub fn givers() -> Natives<World> {
            let mut natives = Natives::default();
            natives.class::<Giver>()$(
                .function(concat!("Give", stringify!($class)), |_: &mut Call<'_>, world: &mut World| {
                    world.given.first().copied().flatten().map(Object::<$class>::new)
                })
                .function(concat!("List", stringify!($class)), |_: &mut Call<'_>, world: &mut World| {
                    world.given.iter().map(|given| given.map(Object::<$class>::new)).collect::<Vec<_>>()
                })
            )*;
            natives
        }

        /// The script that declares them.
        pub fn giver() -> (String, Vec<u8>) {
            let declared = [$(
                concat!(stringify!($class), " Give", stringify!($class), "()"),
                concat!(stringify!($class), "[] List", stringify!($class), "()"),
            )*];
            let functions = declared.map(|signature| Function { is_native: true, ..Function::global(signature, "", "") });
            let states = vec![("", functions.into())];
            let class = compiled::Class { name: Giver::NAME, states, ..compiled::Class::default() };
            (Giver::NAME.to_lowercase(), class.file())
        }
    };
}
classes! {
    Action Activator ActiveMagicEffect Actor ActorBase ActorValue Alias Ammo Armor AssociationType CameraShot Cell Class
    CombatStyle
    Component EffectShader Enchantment EncounterZone Faction Form FormList Furniture GlobalVariable HeadPart Idle
    ImageSpaceModifier ImpactDataSet Ingredient InputEnableLayer InstanceNamingRules Key Keyword LeveledActor LeveledItem
    LeveledSpell Location LocationAlias LocationRefType MagicEffect Message MiscObject MusicType ObjectMod
    ObjectReference Outfit OutputModel Package Perk Potion Quest Race RefCollectionAlias ReferenceAlias Scene Scroll
    ShaderParticleGeometry Sound SoundCategory SoundCategorySnapshot Spell Terminal TextureSet Topic TopicInfo
    VisualEffect VoiceType Weapon Weather WorldSpace
}
