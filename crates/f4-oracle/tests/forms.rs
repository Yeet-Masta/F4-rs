//! `f4_forms` with the plugins of the owner's `Data` folder.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use f4_core::name::Name;
use f4_formats::{
    plugin::{self, Fields, Item, Items, Record, Tag},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    Form, FormId, FormType, Forms,
    acoustics::{AcousticSpace, EffectChain, Reverb, SoundSnapshot},
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    actor_value::ActorValue,
    answer::Answer,
    body::BodyParts,
    camera::{CameraPath, CameraShot, Zoom},
    cell::Cell,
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
    navigation::NavigationMap,
    package::Package,
    part::{NamingRules, Part, Recipe},
    perk::Perk,
    person::Person,
    physics::{CollisionLayer, MaterialType},
    projectile::Projectile,
    quest::Quest,
    race::Race,
    record::Texts,
    region::Region,
    relationship::{Association, Relationship},
    scene::Scene,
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
use f4_oracle::{data, game::game, records::GameForm};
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
        Answer
        Scene
        Quest
        Package

        World Cell NavigationMap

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

/// Goes through the topics and their answers with the numbers that they have in the game.
fn each_answer(items: Items<'_>, plugin: &Plugin, use_record: &mut impl FnMut(FormId, &Record<'_>)) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if matches!(record.tag, Topic::TAG | Answer::TAG) => {
                use_record(plugin.form_id(record.id), &record);
            }
            Item::Record(_) => {}
            Item::Group(group) => each_answer(group.items, plugin, use_record),
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn answers_are_in_the_same_order() {
    /// Where the game has the topic that the next answers belong to.
    const LAST_TOPIC: usize = 0x1_459d_b480;

    let (order, contents) = plugins();
    let forms = load(&order, &contents);
    let mut topics: BTreeMap<FormId, GameForm> = BTreeMap::new();
    let mut answers: BTreeMap<FormId, GameForm> = BTreeMap::new();
    // The numbers that the answers have here, because the original counts all as those of the first plugin.
    let mut numbers = HashMap::new();
    let mut replaced = 0;
    for plugin in order.plugins() {
        let items = plugin::read(&contents[&plugin.name]).unwrap().1;
        each_answer(items, plugin, &mut |id, record| {
            if record.tag == Topic::TAG {
                let topic = topics.entry(id).or_insert_with(|| game().create_form(Topic::TAG).unwrap());
                // SAFETY: the place and type are those of the original, which never frees topics.
                unsafe { game().global::<usize>(LAST_TOPIC).write(topic.address) };
                return;
            }
            let data = record.data().unwrap();
            let previous = Fields::new(&data).map(Result::unwrap).find(|field| field.tag == Tag(*b"PNAM"));
            let mut number = |id: FormId| {
                let next = 0x800 + numbers.len() as u32;
                *numbers.entry(id).or_insert(next)
            };
            let place = previous.map_or(Vec::new(), |previous| {
                let previous = match u32::from_le_bytes(previous.data.try_into().unwrap()) {
                    0 => 0,
                    previous => number(plugin.form_id(previous)),
                };
                [b"PNAM\x04\0", &previous.to_le_bytes()[..]].concat()
            });
            if let Some(answer) = answers.get(&id) {
                game().load_form_again(answer, Answer::TAG, record.version, &place);
                replaced += 1;
            } else {
                let answer = game().load_form(Answer::TAG, record.version, &place);
                // SAFETY: all forms have their number there.
                unsafe { (answer.address as *mut u32).byte_add(0x14).write(number(id)) };
                answers.insert(id, answer);
            }
        });
    }
    println!("{} answers of {} topics, {replaced} replaced", answers.len(), topics.len());
    assert!(replaced > 0);

    for topic in &forms.topics {
        // SAFETY: the list of answers in `TESTopic`, and the number of each.
        let theirs: Vec<u32> = unsafe {
            let theirs = &topics[&topic.id];
            let list = GameForm { address: theirs.get(0x50) };
            let answer = |place| GameForm { address: list.get(place * 8) };
            (0..theirs.get::<u32>(0x60) as usize).map(|place| answer(place).get(0x14)).collect()
        };
        let ours: Vec<_> = topic.data.answers.iter().map(|answer| numbers[&answer.id]).collect();
        assert_eq!(ours, theirs, "{}", topic.id);
        for &answer in &topic.data.answers {
            assert_eq!(forms.get(answer).unwrap().data.topic, topic.id.link());
        }
    }
}

#[test]
#[ignore = "needs the game's files"]
fn cells_are_in_their_worlds() {
    let (order, contents) = plugins();
    let forms = load(&order, &contents);
    let (mut rooms, mut lands, mut always) = (0, 0, 0);
    for cell in &forms.cells {
        let world = cell.data.world.map(|world| forms.get(world).unwrap());
        let Some(position) = cell.data.position() else {
            assert!(world.is_none());
            rooms += 1;
            continue;
        };
        let world = world.unwrap();
        let link = if cell.flags & Cell::IS_PERSISTENT == 0 {
            lands += 1;
            world.data.cells.get(&position.map(|number| number as i16))
        } else {
            always += 1;
            world.data.persistent_cell.as_ref()
        };
        assert_eq!(link.map(|link| link.id), Some(cell.id));
    }
    println!("{rooms} rooms, {lands} squares of land, {always} for what is always there");
    let in_worlds = |world: &Form<World>| (world.data.cells.len(), usize::from(world.data.persistent_cell.is_some()));
    let count = forms.worlds.iter().map(in_worlds).fold((0, 0), |sum, world| (sum.0 + world.0, sum.1 + world.1));
    assert_eq!(count, (lands, always));
    assert!(rooms > 0 && lands > 0 && always > 0);
}
