//! What forms of many types have in common, asked of any form.

use crate::{
    FormId, FormType, Forms, Link,
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    actor_value::ActorValue,
    body::BodyParts,
    camera::CameraShot,
    cell::Cell,
    class::Class,
    color::ColorForm,
    combat::EquipSlot,
    component::Component,
    destructible::Destructible,
    dialogue::Topic,
    effect::{AddonNode, ArtObject},
    equipment::{Ammo, Armor, Equipment, Weapon},
    explosion::{Explosion, Hazard},
    faction::Faction,
    furnishing::{AnimationObject, Container, Door, IdleMarker, MovableStatic, Static, StaticCollection},
    head::HeadPart,
    impact::Impact,
    item::{Book, Holotape, Item, ItemSounds, Key, MiscItem},
    keyword::Keyword,
    landscape::{Grass, Tree},
    leveled::LeveledCharacter,
    light::Light,
    list::FormList,
    magic::{Enchantment, Ingestible, Ingredient, Magic, MagicEffect, Spell},
    material::CoverMaterial,
    message::Message,
    model::Model,
    part::{Part, Recipe},
    perk::Perk,
    person::Person,
    projectile::Projectile,
    quest::Quest,
    race::Race,
    shader::EffectShader,
    sound::{Sound, SoundCategory},
    water::Water,
    world::World,
    world_location::WorldLocation,
};

/// What a form has that forms of other types have too.
///
/// What its type cannot have is missing, and so is what its record does not say, but for `keywords` and `sounds`: these
/// are there and empty. Types that share nothing with others have no flags here either.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parts<'a> {
    /// The flags of its record.
    pub flags: u32,
    /// The name that players see. That of a leveled list is for what it gives, and not here.
    pub title: Option<&'a str>,
    /// Its labels. Those that [all of its type](Forms::usual_keyword) have are not among them.
    pub keywords: Option<&'a [Link<Keyword>]>,
    /// What it looks like. For armor, this is how it lies around if a man drops it.
    pub model: Option<&'a Model>,
    /// How it breaks.
    pub destructible: Option<&'a Destructible>,
    /// What is heard when somebody takes it or puts it down.
    pub sounds: Option<ItemSounds>,
    /// What is heard when somebody makes it, or makes something of it.
    pub crafting_sound: Option<Link<Sound>>,
    /// Where it is worn or held.
    pub slot: Option<Link<EquipSlot>>,
    /// What stands for it in menus.
    pub menu_object: Option<FormId>,
}

/// A type of form that has some [`Parts`].
trait HasParts {
    fn parts(&self) -> Parts<'_>;
}

/// Lists the types, each with its table in [`Forms`] and the parts that it has.
macro_rules! parts {
    ($($table:ident: $type:ty => |$form:ident| $parts:expr;)*) => {
        $(impl HasParts for $type {
            fn parts(&self) -> Parts<'_> {
                let $form = self;
                $parts
            }
        })*

        impl Forms {
            /// What a form has that forms of other types have too, or nothing if there is no form with this number.
            pub fn parts(&self, id: FormId) -> Option<Parts<'_>> {
                Some(match self.type_of(id)? {
                    $(<$type>::TAG => {
                        let form = self.$table.get(id)?;
                        Parts { flags: form.flags, ..HasParts::parts(&form.data) }
                    })*
                    _ => Parts::default(),
                })
            }
        }
    };
}
parts! {
    activators: Activator => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    actor_values: ActorValue => |form| titled(&form.title);
    addon_nodes: AddonNode => |form| shaped(&form.model.model);
    ammo: Ammo => |form| item(&form.item);
    animation_objects: AnimationObject => |form| shaped(&form.model.model);
    armor: Armor => |form| Parts { model: Some(&form.models[0].model), ..equipment(&form.equipment) };
    art_objects: ArtObject => |form| Parts { keywords: Some(&form.keywords.0), ..shaped(&form.model.model) };
    body_parts: BodyParts => |form| shaped(&form.skeleton);
    books: Book => |form| Parts { menu_object: form.menu_model.map(|object| object.id), ..item(&form.item) };
    camera_shots: CameraShot => |form| shaped(&form.model);
    cells: Cell => |form| titled(&form.title);
    classes: Class => |form| titled(&form.title);
    colors: ColorForm => |form| titled(&form.title);
    components: Component => |form| Parts {
        crafting_sound: form.sound.map(|sound| Link::new(sound.id)),
        ..titled(&form.title)
    };
    containers: Container => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    cover_materials: CoverMaterial => |form| shaped(&form.model);
    doors: Door => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    effect_shaders: EffectShader => |form| shaped(&form.model);
    enchantments: Enchantment => |form| magic(&form.magic);
    explosions: Explosion => |form| Parts { model: Some(&form.model), ..titled(&form.title) };
    factions: Faction => |form| titled(&form.title);
    flora: Flora => |form| form.activator.parts();
    furniture: Furniture => |form| form.activator.parts();
    grasses: Grass => |form| shaped(&form.model);
    hazards: Hazard => |form| Parts { model: Some(&form.model), ..titled(&form.title) };
    head_parts: HeadPart => |form| Parts { model: Some(&form.model.model), ..titled(&form.title) };
    holotapes: Holotape => |form| Parts {
        title: form.title.as_deref(),
        model: Some(&form.model),
        sounds: Some(form.sounds),
        ..Parts::default()
    };
    idle_markers: IdleMarker => |form| Parts { keywords: Some(&form.keywords.0), ..shaped(&form.model) };
    impacts: Impact => |form| shaped(&form.model);
    ingestibles: Ingestible => |form| Parts {
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        sounds: Some(form.sounds),
        crafting_sound: form.crafting_sound,
        slot: form.slot,
        ..magic(&form.magic)
    };
    ingredients: Ingredient => |form| Parts {
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        sounds: Some(form.sounds),
        slot: form.slot,
        ..magic(&form.magic)
    };
    keys: Key => |form| item(&form.0.item);
    keywords: Keyword => |form| titled(&form.title);
    leveled_characters: LeveledCharacter => |form| shaped(&form.model.model);
    lights: Light => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    lists: FormList => |form| titled(&form.title);
    locations: WorldLocation => |form| Parts { keywords: Some(&form.keywords.0), ..titled(&form.title) };
    magic_effects: MagicEffect => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        menu_object: form.menu_object.map(|object| object.id),
        ..Parts::default()
    };
    messages: Message => |form| titled(&form.title);
    misc_items: MiscItem => |form| item(&form.item);
    movable_statics: MovableStatic => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        model: Some(&form.model.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    parts: Part => |form| Parts { model: Some(&form.model.model), ..titled(&form.title) };
    people: Person => |form| Parts {
        title: form.title.as_deref(),
        keywords: Some(&form.keywords.0),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    perks: Perk => |form| titled(&form.title);
    projectiles: Projectile => |form| Parts {
        title: form.title.as_deref(),
        model: Some(&form.model),
        destructible: form.destructible.as_ref(),
        ..Parts::default()
    };
    quests: Quest => |form| titled(&form.title);
    races: Race => |form| Parts { keywords: Some(&form.keywords.0), ..titled(&form.title) };
    recipes: Recipe => |form| Parts { sounds: Some(form.sounds), ..Parts::default() };
    sound_categories: SoundCategory => |form| titled(&form.title);
    spells: Spell => |form| Parts {
        slot: form.slot,
        menu_object: form.menu_object.map(|object| object.id),
        ..magic(&form.magic)
    };
    static_collections: StaticCollection => |form| Parts { model: Some(&form.model.model), ..titled(&form.title) };
    statics: Static => |form| Parts { model: Some(&form.model.model), ..titled(&form.title) };
    talking_activators: TalkingActivator => |form| form.activator.parts();
    terminals: Terminal => |form| form.furniture.parts();
    topics: Topic => |form| titled(&form.title);
    trees: Tree => |form| Parts { model: Some(&form.model.model), ..titled(&form.title) };
    waters: Water => |form| titled(&form.title);
    weapons: Weapon => |form| Parts { model: Some(&form.model.model), ..equipment(&form.equipment) };
    worlds: World => |form| titled(&form.title);
}

fn titled(title: &Option<String>) -> Parts<'_> {
    Parts { title: title.as_deref(), ..Parts::default() }
}

fn shaped(model: &Model) -> Parts<'_> {
    Parts { model: Some(model), ..Parts::default() }
}

fn magic(magic: &Magic) -> Parts<'_> {
    Parts { keywords: Some(&magic.keywords.0), ..titled(&magic.title) }
}

fn item(item: &Item) -> Parts<'_> {
    Parts {
        title: item.title.as_deref(),
        keywords: Some(&item.keywords.0),
        model: Some(&item.model.model),
        destructible: item.destructible.as_ref(),
        sounds: Some(item.sounds),
        ..Parts::default()
    }
}

fn equipment(equipment: &Equipment) -> Parts<'_> {
    Parts {
        title: equipment.title.as_deref(),
        keywords: Some(&equipment.keywords.0),
        destructible: equipment.destructible.as_ref(),
        sounds: Some(equipment.sounds),
        slot: equipment.slot,
        ..Parts::default()
    }
}
