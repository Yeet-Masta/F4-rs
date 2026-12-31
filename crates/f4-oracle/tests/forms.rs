//! `f4_forms` with the plugins of the owner's `Data` folder.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use f4_core::name::Name;
use f4_formats::{
    plugin::{self, Fields, Item, Items, Tag},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    FormId, Forms,
    acoustics::{AcousticSpace, EffectChain, Reverb, SoundSnapshot},
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    actor_value::ActorValue,
    body::BodyParts,
    camera::{CameraPath, CameraShot, Zoom},
    class::Class,
    color::ColorForm,
    combat::{CombatStyle, DamageType, EquipSlot},
    component::Component,
    dialogue::{DialogueBranch, Topic},
    effect::{AddonNode, ArtObject, Debris, Precipitation, ReferenceEffect, Spline},
    equipment::{AimModel, Ammo, Armor, ArmorModel, Weapon},
    explosion::{Explosion, Hazard},
    faction::Faction,
    footstep::{Footstep, FootstepSet},
    furnishing::{AnimationObject, Container, Door, IdleMarker, MovableStatic, PackIn, Static, StaticCollection},
    global::Global,
    head::HeadPart,
    idle::Idle,
    image::{ImageModifier, ImageSpace},
    impact::{Impact, ImpactSet},
    item::{Book, Holotape, Key, MiscItem},
    keyword::{Action, AttractionRule, Keyword, LocationRefType},
    landscape::{Grass, GroundTexture, Tree},
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    light::{GodRays, LensFlare, Light, LightingTemplate},
    list::{DefaultObject, DefaultObjects, FormList, Outfit, ReferenceGroup},
    load_order::{ADD_ONS, Found, LoadOrder, Plugin},
    magic::{Enchantment, Ingestible, Ingredient, MagicEffect, Spell},
    material::{CoverMaterial, MaterialSwap, TextureSet},
    message::{LoadingScreen, Message},
    movement::MovementType,
    music::{MusicTrack, MusicType},
    part::{NamingRules, Part, Recipe},
    perk::Perk,
    person::Person,
    physics::{CollisionLayer, MaterialType},
    projectile::Projectile,
    race::Race,
    record::Texts,
    region::Region,
    relationship::{Association, Relationship},
    shader::EffectShader,
    sky::Climate,
    sound::{PlacedSound, Sound, SoundCategory, SoundMapping, SoundOutput, SoundTags},
    store::{Stored, Table},
    story::{StoryBranch, StoryEvent, StoryQuests},
    transform::Transform,
    voice::VoiceType,
    water::Water,
    weather::Weather,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_oracle::data;
use f4_platform::files::{Files, Settings};

/// The plugins of the owner in their order, and the contents of the files.
fn plugins() -> (LoadOrder, BTreeMap<String, Vec<u8>>) {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    (LoadOrder::new(found.collect(), &[], "").unwrap(), contents)
}

fn load(order: &LoadOrder, contents: &BTreeMap<String, Vec<u8>>) -> Forms {
    let mut files = Files::new(data::folder());
    files.add_all(&Settings::default(), &ADD_ONS, &[]).unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        let table = |extension, ends| {
            let name = plugin.name.trim_end_matches(".esm");
            let table = files.read(&format!("Strings/{name}_en.{extension}")).unwrap();
            StringTable::read(&table, ends).unwrap()
        };
        let texts = Texts {
            names: table("strings", TextEnds::Zero),
            descriptions: table("dlstrings", TextEnds::Size),
            speech: table("ilstrings", TextEnds::Size),
        };
        forms.load(plugin, &contents[&plugin.name], Some(&texts)).unwrap();
    }
    forms
}

/// The fields of the last record of each form, with the tag of the record.
type Last = HashMap<FormId, (Tag, Vec<(Tag, Vec<u8>)>)>;

fn find_last(items: Items<'_>, plugin: &Plugin, last: &mut Last) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if Forms::has_type(record.tag) => {
                let data = record.data().unwrap();
                let fields = Fields::new(&data).map(|field| field.map(|field| (field.tag, field.data.to_vec())));
                last.insert(plugin.form_id(record.id), (record.tag, fields.collect::<Result<_, _>>().unwrap()));
            }
            Item::Record(_) => {}
            Item::Group(group) => find_last(group.items, plugin, last),
        }
    }
}

fn check<T: Stored>(forms: &Forms, last: &Last) {
    let table: &Table<T> = T::table(forms);
    let expected = last.iter().filter(|(_, (tag, _))| *tag == T::TAG);
    let built_in = Forms::default();
    let built_in = T::table(&built_in).into_iter().filter(|form| !last.contains_key(&form.id)).count();
    assert_eq!(table.len(), expected.clone().count() + built_in, "{}", T::TAG);
    for (id, (_, fields)) in expected {
        let form = table.get(*id).unwrap_or_else(|| panic!("{} {id} is missing", T::TAG));
        let name = fields.iter().find(|(tag, _)| *tag == Tag(*b"EDID"));
        let name = name.map(|(_, name)| Name::new(str::from_utf8(name).unwrap().trim_end_matches('\0')));
        assert_eq!((form.id, form.name), (*id, name));
    }
    println!("{} {}", T::TAG, table.len());
}

fn check_all(forms: &Forms, last: &Last) {
    macro_rules! check {
        ($($type:ident)*) => { $(check::<$type>(forms, last);)* };
    }
    check! {
        Topic

        World

        WorldLocation

        Region
        Weather
        StoryBranch StoryEvent StoryQuests Idle Water BodyParts DefaultObjects
        Keyword Action AttractionRule LocationRefType Global FormList Outfit Relationship Transform
        VoiceType ActorValue Association Class CollisionLayer ColorForm Component DamageType
        EquipSlot Faction MaterialType MovementType AddonNode ArtObject Debris Explosion Hazard
        Impact ImpactSet MaterialSwap Precipitation ReferenceEffect TextureSet CameraPath CameraShot
        EffectShader GodRays ImageModifier ImageSpace LensFlare LightingTemplate Projectile MiscItem
        Key Book Holotape Door Container MovableStatic Static MagicEffect Spell Enchantment
        LeveledItem LeveledCharacter LeveledSpell Person Race Perk Ingestible Ingredient Part
        NamingRules Recipe Ammo Weapon Armor ArmorModel Activator Flora Furniture Terminal Sound
        SoundCategory SoundOutput Light StaticCollection PackIn LoadingScreen CombatStyle MusicType
        MusicTrack TalkingActivator AimModel Spline SoundSnapshot Reverb AcousticSpace EffectChain
        Climate GroundTexture Grass Tree ReferenceGroup CoverMaterial IdleMarker HeadPart Message
        PlacedSound SoundMapping SoundTags Footstep FootstepSet DialogueBranch EncounterZone Zoom
        AnimationObject DefaultObject
    }
}

#[test]
#[ignore = "needs the game's files"]
fn all_forms_load() {
    let (order, contents) = plugins();
    let forms = load(&order, &contents);
    let mut problems = BTreeMap::new();
    for problem in &forms.problems {
        problems.entry(format!("{} {:?}", problem.record, problem.kind)).or_insert((0, problem.id)).0 += 1;
    }
    assert!(problems.is_empty(), "{problems:#?}");

    let mut last = Last::new();
    for plugin in order.plugins() {
        find_last(plugin::read(&contents[&plugin.name]).unwrap().1, plugin, &mut last);
    }
    check_all(&forms, &last);
    for form in &forms.globals {
        let (_, value) = last[&form.id].1.iter().find(|(tag, _)| *tag == Tag(*b"FLTV")).unwrap();
        assert_eq!(form.data.value.to_le_bytes(), value[..], "{form:?}");
    }
    for form in &forms.keywords {
        assert!(form.data.title.as_ref().is_none_or(|title| !title.is_empty()), "{form:?}");
        if let Some(rule) = form.data.attraction {
            assert!(forms.get(rule).is_some(), "{form:?}");
        }
        // Some share a name, and the last one has it.
        assert!(form.name.is_none_or(|name| forms.named(name).is_some()), "{form:?}");
    }
    println!("{} settings", forms.settings.len());
}
