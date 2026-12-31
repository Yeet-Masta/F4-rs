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
    activator::{Activator, Flora, Furniture, Terminal},
    actor_value::ActorValue,
    camera::{CameraPath, CameraShot, Zoom},
    class::Class,
    color::ColorForm,
    combat::{DamageType, EquipSlot},
    component::Component,
    dialogue::DialogueBranch,
    effect::{AddonNode, ArtObject, Debris, Precipitation, ReferenceEffect, Spline},
    equipment::{AimModel, Ammo, Armor, ArmorModel, Weapon},
    explosion::{Explosion, Hazard},
    faction::Faction,
    footstep::{Footstep, FootstepSet},
    furnishing::{AnimationObject, Container, Door, IdleMarker, MovableStatic, Static},
    global::Global,
    head::HeadPart,
    image::{ImageModifier, ImageSpace},
    impact::{Impact, ImpactSet},
    item::{Book, Holotape, Key, MiscItem},
    keyword::{Action, AttractionRule, Keyword, LocationRefType},
    landscape::{Grass, GroundTexture, Tree},
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    light::{GodRays, LensFlare, LightingTemplate},
    list::{DefaultObject, FormList, Outfit, ReferenceGroup},
    load_order::{ADD_ONS, Found, LoadOrder, Plugin},
    magic::{Enchantment, Ingestible, Ingredient, MagicEffect, Spell},
    material::{CoverMaterial, MaterialSwap, TextureSet},
    message::Message,
    movement::MovementType,
    part::{NamingRules, Part, Recipe},
    perk::Perk,
    person::Person,
    physics::{CollisionLayer, MaterialType},
    projectile::Projectile,
    race::Race,
    record::Texts,
    relationship::{Association, Relationship},
    shader::EffectShader,
    sky::Climate,
    sound::{PlacedSound, Sound, SoundCategory, SoundMapping, SoundOutput, SoundTags},
    store::{Stored, Table},
    transform::Transform,
    voice::VoiceType,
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
    check::<Keyword>(forms, last);
    check::<Action>(forms, last);
    check::<AttractionRule>(forms, last);
    check::<LocationRefType>(forms, last);
    check::<Global>(forms, last);
    check::<FormList>(forms, last);
    check::<Outfit>(forms, last);
    check::<Relationship>(forms, last);
    check::<Transform>(forms, last);
    check::<VoiceType>(forms, last);
    check::<ActorValue>(forms, last);
    check::<Association>(forms, last);
    check::<Class>(forms, last);
    check::<CollisionLayer>(forms, last);
    check::<ColorForm>(forms, last);
    check::<Component>(forms, last);
    check::<DamageType>(forms, last);
    check::<EquipSlot>(forms, last);
    check::<Faction>(forms, last);
    check::<MaterialType>(forms, last);
    check::<MovementType>(forms, last);
    check::<AddonNode>(forms, last);
    check::<ArtObject>(forms, last);
    check::<Debris>(forms, last);
    check::<Explosion>(forms, last);
    check::<Hazard>(forms, last);
    check::<Impact>(forms, last);
    check::<ImpactSet>(forms, last);
    check::<MaterialSwap>(forms, last);
    check::<Precipitation>(forms, last);
    check::<ReferenceEffect>(forms, last);
    check::<TextureSet>(forms, last);
    check::<CameraPath>(forms, last);
    check::<CameraShot>(forms, last);
    check::<EffectShader>(forms, last);
    check::<GodRays>(forms, last);
    check::<ImageModifier>(forms, last);
    check::<ImageSpace>(forms, last);
    check::<LensFlare>(forms, last);
    check::<LightingTemplate>(forms, last);
    check::<Projectile>(forms, last);
    check::<MiscItem>(forms, last);
    check::<Key>(forms, last);
    check::<Book>(forms, last);
    check::<Holotape>(forms, last);
    check::<Door>(forms, last);
    check::<Container>(forms, last);
    check::<MovableStatic>(forms, last);
    check::<Static>(forms, last);
    check::<MagicEffect>(forms, last);
    check::<Spell>(forms, last);
    check::<Enchantment>(forms, last);
    check::<LeveledItem>(forms, last);
    check::<LeveledCharacter>(forms, last);
    check::<LeveledSpell>(forms, last);
    check::<Person>(forms, last);
    check::<Race>(forms, last);
    check::<Perk>(forms, last);
    check::<Ingestible>(forms, last);
    check::<Ingredient>(forms, last);
    check::<Part>(forms, last);
    check::<NamingRules>(forms, last);
    check::<Recipe>(forms, last);
    check::<Ammo>(forms, last);
    check::<Weapon>(forms, last);
    check::<Armor>(forms, last);
    check::<ArmorModel>(forms, last);
    check::<Activator>(forms, last);
    check::<Flora>(forms, last);
    check::<Furniture>(forms, last);
    check::<Terminal>(forms, last);
    check::<Sound>(forms, last);
    check::<SoundCategory>(forms, last);
    check::<SoundOutput>(forms, last);
    check::<AimModel>(forms, last);
    check::<Spline>(forms, last);
    check::<SoundSnapshot>(forms, last);
    check::<Reverb>(forms, last);
    check::<AcousticSpace>(forms, last);
    check::<EffectChain>(forms, last);
    check::<Climate>(forms, last);
    check::<GroundTexture>(forms, last);
    check::<Grass>(forms, last);
    check::<Tree>(forms, last);
    check::<ReferenceGroup>(forms, last);
    check::<CoverMaterial>(forms, last);
    check::<IdleMarker>(forms, last);
    check::<HeadPart>(forms, last);
    check::<Message>(forms, last);
    check::<PlacedSound>(forms, last);
    check::<SoundMapping>(forms, last);
    check::<SoundTags>(forms, last);
    check::<Footstep>(forms, last);
    check::<FootstepSet>(forms, last);
    check::<DialogueBranch>(forms, last);
    check::<EncounterZone>(forms, last);
    check::<Zoom>(forms, last);
    check::<AnimationObject>(forms, last);
    check::<DefaultObject>(forms, last);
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
