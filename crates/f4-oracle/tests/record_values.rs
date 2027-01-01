//! Lets the game's own code read records, and compares what it understands with the port.

use std::{
    array,
    cell::{self, RefCell},
    collections::{BTreeMap, BTreeSet, HashSet},
    ffi::{CStr, c_char, c_void},
    fs, mem, ptr,
    sync::{LazyLock, Mutex, Once, OnceLock},
};

use f4_core::{crc::crc32, name::Name, random::Random};
use f4_formats::archive::PathHash;
use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    acoustics::{AcousticSpace, EffectChain, Reverb, SoundEffect, SoundSnapshot},
    activator::{Activator, Flora, Furniture, MenuResult, RadioReceiver, TalkingActivator, Terminal},
    actor_value::ActorValue,
    alias::{Alias, AliasGifts, AliasKind, Fill},
    answer::{Answer, Response},
    body::{BodyPart, BodyParts, Breaking, HitReaction},
    camera::{CameraPath, CameraShot, Zoom},
    cell::{Cell, CellKind},
    class::{Class, Properties},
    color::{ColorForm, ColorLook},
    combat::{CombatStyle, DamageType, EquipSlot},
    component::Component,
    condition::{Comparison, Condition, Conditions, ParametersAre, Subject, Value},
    destructible::Destructible,
    dialogue::{DialogueBranch, Topic},
    effect::{AddonNode, ArtKind, ArtObject, Debris, Precipitation, ReferenceEffect, Spline},
    equipment::{AimModel, Ammo, Armor, ArmorModel, Equipment, Shooting, Weapon, WeaponSounds, WeaponStats},
    explosion::{Explosion, Hazard},
    faction::Faction,
    footstep::{Footstep, FootstepSet},
    furnishing::{
        AnimationObject, Container, Door, IdleAnimations, IdleMarker, MovableStatic, Placement, Static,
        StaticCollection,
    },
    global::Global,
    head::HeadPart,
    idle::Idle,
    image::{Focus, ImageLight, ImageModifier, ImageSpace, Keys},
    impact::Impact,
    item::{Book, ContainedItem, Content, Contents, Holotape, ItemSounds, Key, MiscItem, Teaches},
    keyword::{AttractionRule, Keyword, Keywords},
    land::{Land, Quarter},
    landscape::{Grass, GroundTexture, Tree},
    leveled::{Leveled, LeveledCharacter, LeveledItem, LeveledSpell},
    light::{AmbientLight, GodRays, LensFlare, Light, LightingTemplate, RoomLight},
    list::{DefaultObject, DefaultObjects, FormList, Outfit},
    load_order::{Plugin, Slot},
    location::{Location, Place},
    magic::{Enchantment, Ingestible, Ingredient, Magic, MagicEffect, Spell},
    material::{CoverMaterial, Decal, MaterialSwap, TextureSet},
    message::{LoadingModel, LoadingScreen, Message},
    model::{Model, ModelFiles, SwappedModel},
    movement::MovementType,
    music::{MusicFile, MusicTrack, MusicTrackKind, MusicType},
    navigation::{MeshInfo, Navigation, NavigationMap},
    navmesh::{self, EdgeKind, Grid, NavMesh, Triangle},
    package::{
        FlagChanges, InputValue, Package, PackageEvent, PackagePlace, PackageTarget, PlaceChoice, Procedure,
        ProcedureName, Step, StepKind, StepOrder, TargetChoice, TopicChoice,
    },
    part::{NamingRules, Part, Recipe},
    perk::{Operand, Perk, PerkChange, PerkEffect},
    person::{Attacks, Looks, Person, TintLook},
    physics::{CollisionLayer, MaterialType},
    placed::{Placed, PlacedGrenade, PlacedHazard, PlacedMissile, PlacedObject, PlacedPerson, Room, ShapeKind},
    projectile::Projectile,
    quest::{Quest, StageEntry, Target},
    race::{AnimationSet, Animations, BodyShapes, FaceRegion, Head, Race, RaceNumbers, TintChoice, TintFiles},
    record::Origin,
    region::{Region, RegionEntry, RegionEntryKind},
    relationship::{Association, Relationship},
    scene::{Action, ActionKind, Conversation, Line, Phase, Scene, SceneActor},
    shader::{EffectShader, Glow},
    sky::{Climate, ClimateWeather},
    sound::{AutomaticSound, PlacedSound, Sound, SoundCategory, SoundKind, SoundMapping, SoundOutput, SoundTags},
    story::{StoryBranch, StoryEvent, StoryNode, StoryQuests},
    template::{self, Modifications, Operation, Template},
    transform::Transform,
    voice::VoiceType,
    water::Water,
    weather::{CloudLayer, Weather, WeatherNumbers},
    world::{CellLevels, LargeReference, World},
    world_location::{UnloadedReference, WorldLocation},
    zone::EncounterZone,
};
use f4_oracle::{data, game::game, records::GameForm};
use f4_platform::files::in_folder;

/// Reads a record and leaves links as they are in it, as the game does at first.
fn read<T: FormType>(version: u16, data: &[u8], old: Option<&Form<T>>) -> Form<T> {
    with_origin(|origin| Form::read(&Record::new(T::TAG, 0x800, version, data), origin, old).unwrap().0)
}

/// Does something as if a record were in a plugin with the greatest number of others before it.
fn with_origin<R>(action: impl FnOnce(Origin<'_>) -> R) -> R {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    action(Origin { plugin: &plugin, texts: None })
}

/// Gives the records of the owner's plugins to `use_record`, except those in groups of types that are not `wanted`.
fn each_record(wanted: impl Fn(Tag) -> bool, mut use_record: impl FnMut(&Record<'_>)) {
    static CONTENTS: LazyLock<Vec<Vec<u8>>> =
        LazyLock::new(|| data::files("esm").into_iter().map(|path| fs::read(path).unwrap()).collect());

    fn visit(items: Items<'_>, wanted: &impl Fn(Tag) -> bool, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => use_record(&record),
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if !wanted(tag)) => {}
                Item::Group(group) => visit(group.items, wanted, use_record),
            }
        }
    }
    for contents in &*CONTENTS {
        visit(plugin::read(contents).unwrap().1, &wanted, &mut use_record);
    }
}

fn field(tag: Tag, value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], value].concat();
    };
    [&tag.0, &size.to_le_bytes()[..], value].concat()
}

/// Versions of the editor's format that some records are read differently for.
const VERSIONS: [u16; 8] = [20, 33, 34, 45, 70, 90, 100, 131];

/// How long a field is in a version, if that differs. With another length, the original damages the last number or
/// reads what is behind the field in memory.
fn size_in_version(record: Tag, field: Tag, version: u16, size: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"MOVT", b"SPED") => Some(match version {
            ..28 => 40,
            28..60 => 44,
            60..104 => 68,
            _ => 112,
        }),
        (b"FURN" | b"TERM", b"SNAM") => Some(size / 24 * (20 + has(0x7d, 4))),
        (b"FURN" | b"TERM", b"WBDT") => Some(if version < 0x4e { 2 } else { 1 }),
        (b"ACTI", b"RADR") => Some(9 + has(0x5c, 4) + has(0x79, 1)),
        (b"WEAP", b"DNAM") => {
            let old = if version < 0x57 { 4 } else { 0 };
            let bonus = if version < 0x6c { 4 } else { 1 };
            Some(115 + old + bonus + has(0x7b, 4) + has(0x67, 4) + has(0x69, 4) + has(0x57, 4))
        }
        (b"WEAP", b"CRDT") => Some(10 + has(0x75, 2)),
        (b"WEAP", b"FNAM") => Some(21 + has(0x50, 4) + has(0x55, 4) + has(0x66, 4) + has(0x7e, 8)),
        (b"ARMO", b"FNAM") => Some(4 + has(0x63, 4)),
        (b"PERK", b"EPF3") => Some(if (35..127).contains(&version) { 4 } else { 2 }),
        (b"NPC_" | b"RACE", b"ATKD") => Some(44),
        (b"RACE", b"DATA") => {
            let weights = if version < 109 { 8 } else { 24 };
            let unused = if version < 89 { 12 } else { 0 };
            let old = 106 + weights + unused;
            Some(old + has(124, 4) + has(83, 36) + has(96, 18) + has(118, 4) + has(98, 4) + has(101, 4))
        }
        (b"BNDS", b"DNAM") => Some(20 + has(131, 8)),
        (b"SOUN", b"REPT") => Some(8 + has(113, 1)),
        (b"RACE", b"TTEC") => Some(size / 14 * (10 + has(0x6e, 4))),
        (b"STAT", b"DNAM") => Some(8 + has(107, 8)),
        (b"QUST", b"INDX") => Some(if version > 23 { 4 } else { 2 }),
        (b"QUST", b"QSTA") => Some(8 + has(0x52, 4)),
        (b"INFO", b"TRDA") => {
            Some(8 + if version < 0x56 { 8 } else { 4 } + if version < 0x77 { 4 } else { 0 } + has(0x74, 8))
        }
        (b"WTHR", b"UNAM") => Some(12 + has(130, 12)),
        (b"BPTD", b"BPND") => Some(78 + has(95, 22) + has(100, 1)),
        (b"PROJ", b"DNAM") => Some(89 + has(64, 4)),
        (b"EFSH", b"DNAM") => Some(if version < 106 { 395 } else { 157 }),
        (b"EXPL", b"DATA") => Some(56 + has(70, 4) + has(91, 4) + has(97, 4) + has(112, 20)),
        _ => None,
    }
}

/// The first version of a record that the port reads all of.
fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"BOOK" => 62,
        b"WEAP" => 0x4e,
        // Another part of the test has older ones of these.
        b"OMOD" => 131,
        // Older ones have other numbers in `PKDT`.
        b"PACK" => 0x15,
        b"AMMO" => 62,
        b"MGEF" => 0x4e,
        b"NPC_" => 0x47,
        b"RACE" | b"BPTD" => 0x4e,
        b"WATR" => 120,
        b"SPEL" | b"ENCH" | b"ALCH" | b"INGR" => 22,
        _ => 0,
    }
}

/// The version and the fields of real records for [`compare`].
fn records_to_change<T: FormType>() -> Vec<(u16, Vec<u8>)> {
    let mut records = Vec::new();
    let placed = [PlacedObject::TAG, PlacedPerson::TAG, PlacedGrenade::TAG, PlacedMissile::TAG, PlacedHazard::TAG];
    let mut seen = BTreeMap::new();
    each_record(
        |tag| {
            tag == T::TAG
                || tag == Tag(*b"QUST")
                || (tag == World::TAG && [Cell::TAG, Land::TAG, Navigation::TAG].contains(&T::TAG))
                || ([Cell::TAG, World::TAG].contains(&tag) && placed.contains(&T::TAG))
        },
        |record| {
            if record.tag != T::TAG {
                return;
            }
            // Another test compares the scripts, which need a machine to run them.
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
            let fields: Vec<_> = fields.collect();
            // Another test has all of these. Here, the first ones with each field are enough, and a few more.
            if T::TAG == PlacedObject::TAG {
                let mut is_rare = |part: &plugin::Field<'_>| {
                    let count = seen.entry(part.tag.0).or_insert(0_u32);
                    *count += 1;
                    *count <= 60
                };
                if fields.iter().filter(|&part| is_rare(part)).count() == 0 && !seen[b"NAME"].is_multiple_of(128) {
                    return;
                }
            }
            records
                .push((record.version, fields.iter().flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>()));
        },
    );
    records
}

/// Lets the game and the port read all records of a type, and changed ones: of other versions, with other
/// numbers, and with fields that end too early. Each is read for a new form and for one that had another record.
/// `same` compares the results. `text` names the fields that keep their contents, and `rare`
/// short ones that few or none of the owner's records have.
fn compare<T: FormType>(
    text: &[&[u8; 4]],
    rare: &[&[u8; 4]],
    can_be_short: bool,
    mut same: impl FnMut(&Form<T>, &GameForm),
) {
    let text: Vec<_> = text.iter().map(|&&tag| Tag(tag)).chain([Tag(*b"EDID")]).collect();
    let load = |version, data: &[u8]| game().load_form(T::TAG, version, data);
    let least = least(T::TAG);
    let mut old = (read::<T>(131, &least, None), load(131, &least));
    if can_be_short {
        same(&old.0, &old.1);
    }
    let mut check = |version, data: &[u8]| {
        let new = load(version, data);
        same(&read(version, data, None), &new);
        old.0 = read(version, data, Some(&old.0));
        game().load_form_again(&old.1, T::TAG, version, data);
        same(&old.0, &old.1);
    };

    let mut random = Random::new(1);
    let mut count = 0;
    let records = records_to_change::<T>();
    let least_version = least_version(T::TAG);
    // Also the versions right before and after a change.
    let mut versions = VERSIONS.to_vec();
    let tags: BTreeSet<_> =
        records.iter().flat_map(|(_, data)| Fields::new(data).map(|part| part.unwrap().tag.0)).collect();
    for version in 1..=131 {
        let sizes = |version| tags.iter().map(move |&tag| size_in_version(T::TAG, Tag(tag), version, 24));
        if !sizes(version).eq(sizes(version - 1)) {
            versions.extend([version - 1, version]);
        }
    }
    // More changes for types with few records.
    let rounds = 1 + 200 / records.len();
    for (version, original) in &records {
        check(*version, original);
        // Of types with very many records, only some are changed.
        if records.len() > 40_000 && random.below(8) != 0 {
            count += 1;
            continue;
        }
        for change in (1..=2 + u32::from(can_be_short)).cycle().take(3 * rounds) {
            let version = versions[random.below(versions.len() as u32) as usize].max(least_version);
            let mut data = Vec::new();
            for part in Fields::new(original) {
                let part = part.unwrap();
                // Another part of the test has old meshes.
                if part.tag == Tag(*b"NVNM") && version < 0x80 {
                    continue;
                }
                let mut value = part.data.to_vec();
                if let Some(size) = size_in_version(T::TAG, part.tag, version, value.len()) {
                    value.resize(size, 0);
                }
                if !text.contains(&part.tag) {
                    value.chunks_mut(4).for_each(|part| {
                        let bits = match random.below(3) {
                            0 => random.below(20),
                            1 => random.below(300),
                            _ => random.number(),
                        };
                        part.copy_from_slice(&bits.to_le_bytes()[..part.len()]);
                    });
                    if change == 3 {
                        value.truncate(random.below(value.len() as u32 / 4 + 1) as usize * 4);
                    }
                }
                data.extend(field(part.tag, &value));
            }
            for tag in rare {
                // A field that is too long would lose its last byte.
                let size = match *tag {
                    b"MODD" => 1,
                    b"EAMT" | b"UNAM" => 2,
                    _ => 4,
                };
                data.extend(field(Tag(**tag), &random.number().to_le_bytes()[..size]));
            }
            check(version, &data);
            count += 1;
        }
        count += 1;
    }
    println!("{} {count}", T::TAG);
    assert_ne!(count, 0);
}

/// Compares a made-up record.
/// The shortest record that the original reads.
fn least(tag: Tag) -> Vec<u8> {
    match &tag.0 {
        // It refuses to read a lens without a number of pictures and an echo without its numbers.
        b"LENS" => field(Tag(*b"LFSP"), &[0; 4]),
        b"REVB" => field(Tag(*b"DATA"), &[0; 14]),
        // It refuses to place what is not one of anything.
        b"REFR" | b"ACHR" | b"PGRE" | b"PMIS" | b"PHZD" => field(Tag(*b"NAME"), &[7, 0, 0, 0]),
        _ => Vec::new(),
    }
}

fn compare_one<T: FormType>(version: u16, data: &[u8], same: impl Fn(&Form<T>, &GameForm)) {
    let theirs = game().load_form(T::TAG, version, data);
    let ours = read(version, data, None);
    same(&ours, &theirs);
    // Also what stays if a record without anything replaces it.
    let least = least(T::TAG);
    game().load_form_again(&theirs, T::TAG, version, &least);
    same(&read(version, &least, Some(&ours)), &theirs);
}

/// A link as the game has it before it looks for the form.
fn raw<T>(link: Option<Link<T>>) -> u64 {
    link.map_or(0, |link| link.id.0.into())
}

fn raw_all<T>(links: &[Option<Link<T>>]) -> Vec<u64> {
    links.iter().copied().map(raw).collect()
}

/// The text at this offset.
///
/// If the game had the same text before in other case, it uses that.
fn text(form: &GameForm, offset: usize) -> String {
    // SAFETY: the callers know that there is one.
    unsafe { game().text(form.address + offset) }
}

/// The text that the game shows if a form has none is empty.
fn shown(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn records_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<Global>(&[], &[], true, |ours, theirs| unsafe {
        assert_eq!(ours.data.value.to_bits(), theirs.get::<u32>(0x30), "{ours:?}");
    });
    compare::<Transform>(&[], &[], true, |ours, theirs| unsafe {
        let Transform { position, rotation, scale, zoom: [out, near] } = ours.data;
        let ours = [position.x, position.y, position.z, rotation.x, rotation.y, rotation.z, scale, out, near];
        assert_eq!(ours.map(f32::to_bits), theirs.get::<[u32; 9]>(0x20));
    });
    // Where the field is too short, the original has whatever was in memory.
    compare::<Relationship>(&[], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([raw(data.people[0]), raw(data.people[1]), raw(data.association)], theirs.get::<[u64; 3]>(0x20));
        assert_eq!(data.level | u32::from(data.is_secret) << 31, theirs.get::<u32>(0x38), "{ours:?}");
    });
    compare::<VoiceType>(&[], &[], true, |ours, theirs| unsafe {
        assert_eq!(ours.data.flags, theirs.get::<u8>(0x20), "{ours:?}");
    });
    compare::<AttractionRule>(&[], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([data.radius, data.min_delay, data.max_delay].map(f32::to_bits), theirs.get::<[u32; 3]>(0x20));
        assert_eq!([data.needs_sight, data.is_combat_target], theirs.get::<[u8; 2]>(0x2c).map(|value| value != 0));
    });
    compare::<FormList>(&[b"FULL"], &[], true, |ours, theirs| unsafe {
        assert_eq!(raw_all(&ours.data.forms), theirs.array::<u64>(0x20));
    });
    compare::<Outfit>(&[], &[], true, |ours, theirs| unsafe {
        assert_eq!(raw_all(&ours.data.items), theirs.array::<u64>(0x20));
    });
}

fn same_actor_value(ours: &ActorValue, theirs: &GameForm) {
    // SAFETY: the places and types are those of `ActorValueInfo`.
    unsafe {
        assert_eq!([shown(&ours.title), shown(&ours.abbreviation)], [0x28, 0x160].map(|at| text(theirs, at)));
        assert_eq!(ours.flags, theirs.get::<u32>(0x16c));
        // The original keeps numbers of kinds that do not exist.
        let kind = theirs.get::<u32>(0x170);
        assert_eq!(ours.kind as u32, if kind < 10 { kind } else { 8 });
        assert_eq!([ours.default.to_bits(), ours.order], [theirs.get::<u32>(0x184), theirs.get(0x188)]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn built_in_actor_values_are_the_same() {
    const OLD_NUMBER: usize = 0x1_4069_b3a0;
    let theirs = game().actor_values();
    let forms = Forms::default();
    assert_eq!(forms.actor_values.len(), theirs.len());
    for (ours, theirs) in forms.actor_values.iter().zip(&theirs) {
        // SAFETY: a form has its number here.
        assert_eq!(ours.id.0, unsafe { theirs.get::<u32>(0x14) });
        // SAFETY: an actor value has its name here.
        let name = unsafe { CStr::from_ptr(theirs.get(0x68)) };
        assert_eq!(ours.name, Some(Name::new(name.to_str().unwrap())));
        same_actor_value(&ours.data, theirs);
    }
    for number in (0..300).chain([u32::MAX]) {
        let game = game();
        let theirs = game.with_actor_values(|| {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(u32) -> usize>(OLD_NUMBER)(number) }
        });
        // SAFETY: as above.
        let theirs = (theirs != 0).then(|| unsafe { GameForm { address: theirs }.get::<u32>(0x14) });
        assert_eq!(ActorValue::from_old_number(number).map(|link| link.id.0), theirs, "{number}");
    }
}

/// Compares a condition with a `TESConditionItem`.
fn same_condition(ours: &Condition, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original.
    unsafe {
        let [value, _, reference, subject_data, function, _]: [u32; 6] = theirs.get(0x8);
        let [flags, subject]: [u8; 2] = theirs.get(0x30);
        assert_eq!(ours.function, function as u16, "{ours:?}");
        assert_eq!((raw(ours.reference), ours.subject_data), (reference.into(), subject_data));
        match ours.value {
            Value::Number(number) => assert_eq!((number.to_bits(), 0), (value, flags & 4)),
            Value::Global(link) => assert_eq!((raw(link), 4), (value.into(), flags & 4)),
        }
        assert_eq!((ours.or_next, ours.has_flag_16), (flags & 1 != 0, flags & 16 != 0));
        assert_eq!(ours.parameters_are == ParametersAre::Aliases, flags & 2 != 0);
        assert_eq!(ours.parameters_are == ParametersAre::PackageData, flags & 10 == 8);
        assert_eq!(ours.link_keyword.is_some(), subject == 4 && !matches!(subject_data, 0 | u32::MAX));
        assert_eq!(ours.subject == Subject::Unknown(subject), subject > 10);
        // The original turns old numbers of actor values into forms for some functions.
        let first = usize::from(ours.has_old_actor_values);
        for (index, ours) in ours.parameters.iter().enumerate().skip(first) {
            let theirs = theirs.get::<u64>(0x20 + 8 * index);
            match &ours.text {
                Some(ours) => assert!(ours.eq_ignore_ascii_case(&game().text(theirs as usize)), "{ours}"),
                // For functions that want text, a number means nothing.
                None => assert!(theirs == u64::from(ours.number) || theirs == 0, "{ours:?} {theirs:x}"),
            }
        }
    }
}

/// The conditions of a `TESCondition` at this offset.
fn conditions(form: &GameForm, offset: usize) -> Vec<GameForm> {
    // SAFETY: the callers know that there is one, which is a list with the next item first.
    let next = |address| unsafe { GameForm { address }.get::<usize>(0) };
    let next = |address| Some(next(address)).filter(|&item| item != 0);
    std::iter::successors(next(form.address + offset), |&item| next(item)).map(|address| GameForm { address }).collect()
}

fn same_conditions(ours: &Conditions, theirs: &[GameForm]) {
    assert_eq!(ours.0.len(), theirs.len());
    ours.0.iter().zip(theirs).for_each(|(ours, theirs)| same_condition(ours, theirs));
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn more_records_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<ActorValue>(&[b"FULL", b"ANAM", b"DESC"], &[], true, |ours, theirs| same_actor_value(&ours.data, theirs));
    compare::<Association>(&[b"MPRT", b"FPRT", b"MCHT", b"FCHT"], &[], true, |ours, theirs| unsafe {
        let Association { parent_titles: [father, mother], child_titles: [son, daughter], is_family } = &ours.data;
        assert_eq!([father, mother, son, daughter], [0x20, 0x28, 0x30, 0x38].map(|at| text(theirs, at)).each_ref());
        assert_eq!(*is_family, theirs.get::<u32>(0x40) & 1 != 0);
    });
    compare::<CollisionLayer>(&[b"MNAM", b"DESC", b"INTV", b"CNAM"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([data.index, u32::from_le_bytes(data.debug_color), data.flags], theirs.get::<[u32; 3]>(0x38),);
        assert!(data.name.eq_ignore_ascii_case(&text(theirs, 0x48)));
        assert_eq!(raw_all(&data.collides_with), theirs.array::<u64>(0x50));
    });
    compare::<ColorForm>(&[b"FULL", b"CTDA"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        let flags = theirs.get::<u32>(0x40);
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!(data.is_playable, flags & 1 != 0);
        let (look, in_palette) = match data.look {
            ColorLook::Color(bytes) => (u32::from_le_bytes(bytes), false),
            ColorLook::InPalette(place) => (place.to_bits(), true),
        };
        assert_eq!((look, in_palette), (theirs.get(0x30), flags & 2 != 0));
        same_conditions(&data.conditions, &conditions(theirs, 0x38));
    });
    compare::<Component>(&[b"FULL"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!((shown(&data.title), data.value), (&*text(theirs, 0x70), theirs.get(0x80)));
        assert_eq!([raw(data.sound), raw(data.scrap), raw(data.scrap_factor)], theirs.get::<[u64; 3]>(0x90));
    });
    compare::<DamageType>(&[], &[], true, |ours, theirs| unsafe {
        // For old records, the original fills the rest of the pointer with the highest bit. It is not used.
        let links = theirs.get::<[u64; 2]>(0x20).map(|link| link & 0xffff_ffff);
        assert_eq!([raw(ours.data.resistance), raw(ours.data.spell)], links);
    });
    compare::<EquipSlot>(&[], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(raw_all(&data.parents), theirs.array::<u64>(0x20));
        assert_eq!(data.uses_all_parents, theirs.get::<u32>(0x38) & 1 != 0);
        assert_eq!(raw(data.condition), theirs.get::<u64>(0x40));
    });
    compare::<MaterialType>(&[b"MNAM", b"ANAM"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([raw(data.parent), raw(data.impacts)], theirs.get::<[u64; 2]>(0x50));
        assert!(data.name.eq_ignore_ascii_case(&text(theirs, 0x60)));
        assert_eq!(shown(&data.breaking_model), text(theirs, 0x28));
        assert_eq!(data.color.to_array().map(f32::to_bits), theirs.get::<[u32; 3]>(0x6c));
        assert_eq!([data.buoyancy.to_bits(), data.flags], theirs.get::<[u32; 2]>(0x78));
    });
    compare::<MovementType>(&[b"MNAM"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert!(data.name.eq_ignore_ascii_case(&text(theirs, 0x20)));
        assert_eq!(data.speeds.map(|speeds| speeds.map(f32::to_bits)), theirs.get::<[[u32; 4]; 7]>(0x28));
        assert_eq!([data.float_height, data.flight_angle_gain].map(f32::to_bits), theirs.get::<[u32; 2]>(0x98));
    });
    // This gives a class the value of a setting and, for each skill, the property 0, before it reads the record.
    // It needs all forms. Records replace all of that.
    extern "win64" fn initialize_class(_: *mut c_void) {}
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_405a_3210, initialize_class as *const c_void) };
    compare::<Class>(&[b"FULL", b"DESC"], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!([data.services, data.bleedout.to_bits()], theirs.get::<[u32; 2]>(0x68));
        same_properties(&data.properties, theirs, 0x60);
    });
    compare::<Faction>(
        &[b"FULL", b"CTDA", b"CITC", b"MNAM", b"FNAM", b"INAM"],
        &[b"JAIL", b"WAIT", b"STOL", b"PLCN", b"JOUT"],
        true,
        same_faction,
    );
}

/// Compares a path with the `BSFixedString` at this offset. If the game had the same text before in other case, it
/// uses that.
fn same_path(ours: &Option<String>, theirs: &GameForm, offset: usize) {
    let theirs = text(theirs, offset);
    assert!(shown(ours).eq_ignore_ascii_case(&theirs), "{ours:?} {theirs}");
}

/// Compares a model with the `TESModel` at this offset.
fn same_model(ours: &Model, theirs: &GameForm, offset: usize) {
    same_path(&ours.path, theirs, offset + 8);
    // SAFETY: the places and types are those of `TESModel`.
    unsafe {
        assert_eq!(ours.flags, theirs.get::<u8>(offset + 0x2c));
        let ModelFiles { textures, colors, addons, materials } = &ours.files;
        let counts = [textures.len() as u32, *colors, addons.len() as u32, materials.len() as u32];
        assert_eq!(counts.map(|count| count as u8), theirs.get::<[u8; 4]>(offset + 0x28));
        let [their_textures, their_materials, their_addons] = theirs.get::<[usize; 3]>(offset + 0x10);
        for (ours, theirs) in [(textures, their_textures), (materials, their_materials)] {
            for (place, ours) in ours.iter().enumerate() {
                let theirs = GameForm { address: theirs }.get::<[u32; 3]>(place * 12);
                assert_eq!([ours.file, ours.extension, ours.folder], theirs);
            }
        }
        for (place, ours) in addons.iter().enumerate() {
            assert_eq!(*ours, GameForm { address: their_addons }.get::<u32>(place * 4));
        }
    }
}

/// Compares a model with the `BGSModelMaterialSwap` at this offset.
fn same_swapped_model(ours: &SwappedModel, theirs: &GameForm, offset: usize) {
    same_model(&ours.model, theirs, offset);
    let theirs_address = theirs.address;
    // SAFETY: the places and types are those of `BGSModelMaterialSwap`.
    let theirs = unsafe { (theirs.get(offset + 0x30), theirs.get(offset + 0x38)) };
    assert_eq!((raw(ours.swap), ours.color.unwrap_or(f32::MAX).to_bits()), theirs);
    // Here it is still a number, but the original takes it for an address when it clears the form.
    // SAFETY: nothing else uses the form now.
    unsafe { ((theirs_address + offset + 0x30) as *mut usize).write(0) };
}

/// Compares a decal with the `DecalData` at this address.
fn same_decal(ours: &Decal, address: usize) {
    let Decal { width, height, depth, shininess, parallax_scale, parallax_passes, flags, color } = ours;
    let numbers = [width[0], width[1], height[0], height[1], *depth, *shininess, *parallax_scale];
    // SAFETY: the callers know that there is one.
    let (their_numbers, bytes, their_color) = unsafe {
        let theirs = GameForm { address };
        (theirs.get::<[u32; 7]>(0), theirs.get::<[u8; 2]>(0x1c), theirs.get::<[u8; 4]>(0x20))
    };
    assert_eq!((numbers.map(f32::to_bits), [*parallax_passes, *flags], *color), (their_numbers, bytes, their_color));
}

/// Numbers that mean nothing count like that for silence.
fn sound_level(number: u32) -> u32 {
    if number < 5 { number } else { 2 }
}

const MODEL: [&[u8; 4]; 2] = [b"MODL", b"MODT"];

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn looks_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    // The original also looks for the textures among those that it shows.
    extern "win64" fn has_no_textures(_: *const c_void, _: *mut c_void) -> bool {
        false
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_41c9_6fb0, has_no_textures as *const c_void) };
    let textures = [b"TX00", b"TX01", b"TX02", b"TX03", b"TX04", b"TX05", b"TX06", b"TX07", b"MNAM"];
    compare::<TextureSet>(&textures, &[], true, |ours, theirs| unsafe {
        let TextureSet { textures, material, decal, is_dull, is_face, has_model_normals } = &ours.data;
        let ours = [
            &textures.color,
            &textures.normal,
            &textures.glow,
            &textures.height,
            &textures.environment,
            &textures.wrinkles,
            &textures.inner,
            &textures.shine,
        ];
        for (place, ours) in ours.into_iter().enumerate() {
            same_path(ours, theirs, 0x88 + 0x10 * place);
        }
        same_path(material, theirs, 0x78);
        let flags = theirs.get::<u16>(0x108);
        assert_eq!([*is_dull, *is_face, *has_model_normals], [1, 2, 4].map(|flag| flags & flag != 0));
        let theirs = theirs.get::<usize>(0x100);
        assert_eq!(decal.is_some(), theirs != 0);
        decal.iter().for_each(|decal| same_decal(decal, theirs));
    });
    let model = [b"MODL", b"MODT", b"KSIZ", b"KWDA"];
    compare::<ArtObject>(&model, &[b"MODS", b"MODC", b"MODD"], true, |ours, theirs| unsafe {
        same_swapped_model(&ours.data.model, theirs, 0x88);
        // Without a field for it, the original has any number.
        if let Some(kind) = ours.data.kind {
            let kinds = [ArtKind::Casting, ArtKind::Hit, ArtKind::Enchantment];
            assert_eq!(kinds.get(theirs.get::<u32>(0xc8) as usize), Some(&kind));
        }
    });
    compare::<AddonNode>(&MODEL, &[b"MODS", b"MODC"], true, |ours, theirs| unsafe {
        let AddonNode { model, index, sound, light, particle_limit, flags } = &ours.data;
        same_swapped_model(model, theirs, 0x68);
        assert_eq!([raw(*sound), raw(*light)], theirs.get::<[u64; 2]>(0xb0));
        assert_eq!((*index, *particle_limit, *flags), (theirs.get(0xa8), theirs.get(0xc0), theirs.get(0xc2)));
    });
    // Where fields are too short for some of these, the original has whatever was in memory.
    compare::<ReferenceEffect>(&[], &[], false, |ours, theirs| unsafe {
        let ReferenceEffect { art, shader, faces_target, is_on_camera, turns_with_object } = ours.data;
        assert_eq!([raw(art), raw(shader)], theirs.get::<[u64; 2]>(0x20));
        let flags = theirs.get::<u32>(0x30);
        assert_eq!([faces_target, is_on_camera, turns_with_object], [1, 2, 4].map(|flag| flags & flag != 0));
    });
    // For a link that is too short, the original takes the one before it.
    compare::<Impact>(&MODEL, &[b"NAM3"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        let direction = theirs.get::<u32>(0x54);
        assert_eq!(data.direction as u32, if direction < 3 { direction } else { 0 });
        let numbers = [data.duration, data.angle, data.radius].map(f32::to_bits);
        assert_eq!(numbers, [0x50, 0x58, 0x5c].map(|at| theirs.get::<u32>(at)));
        assert_eq!(data.sound_level as u32, sound_level(theirs.get(0x60)));
        assert_eq!((data.uses_decal_of_textures, data.result), (theirs.get::<u8>(0x64) & 1 != 0, theirs.get(0x65)));
        let [first, second] = data.sounds;
        let links = [raw(data.textures), raw(data.other_textures), raw(first), raw(second)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x68));
        assert_eq!([raw(data.explosion), raw(data.hazard)], theirs.get::<[u64; 2]>(0x88));
        same_decal(&data.decal, theirs.address + 0x98);
        assert_eq!(data.step_distance.to_bits(), theirs.get::<u32>(0xbc));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn effects_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_hazard = |ours: &Form<Hazard>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0xb8));
        let numbers = [data.radius, data.lifetime, data.image_radius, data.interval].map(f32::to_bits);
        let [radius, lifetime, image_radius, interval] = numbers;
        let numbers = [data.limit, radius, lifetime, image_radius, interval, data.flags];
        assert_eq!(numbers, theirs.get::<[u32; 6]>(0xc0));
        let links = [raw(data.spell), raw(data.light), raw(data.impacts), raw(data.sound)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0xd8));
        let numbers = [data.full_radius, data.taper_weight, data.taper_curve].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0xf8));
    };
    let empty = game().load_form(Hazard::TAG, 131, &[]);
    same_hazard(&read(131, &[], None), &empty);
    compare(&[b"FULL", b"MODL", b"MODT"], &[b"MNAM"], false, same_hazard);
    compare::<Explosion>(&[b"FULL", b"MODL", b"MODT"], &[b"EITM", b"EAMT", b"MNAM"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        assert_eq!((raw(data.enchantment), data.charge), (theirs.get(0xb0), theirs.get(0xba)));
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0xd0));
        let [first, second] = data.sounds;
        let links =
            [raw(data.light), raw(first), raw(second), raw(data.impacts), raw(data.placed), raw(data.projectile)];
        assert_eq!(links, theirs.get::<[u64; 6]>(0xd8));
        assert_eq!(data.throw.direction.map(f32::to_bits), theirs.get::<[u32; 3]>(0x108));
        assert_eq!((data.throw.spread.to_bits(), data.throw.count), (theirs.get(0x114), theirs.get(0x118)));
        let radius = [data.inner_radius, data.outer_radius, data.image_radius];
        let numbers = [data.force, data.damage, radius[0], radius[1], radius[2], data.vertical_offset];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 6]>(0x11c));
        assert_eq!([data.flags, data.sound_level as u32], [theirs.get(0x134), sound_level(theirs.get(0x138))]);
        assert_eq!((data.fade_delay.to_bits(), data.stagger), (theirs.get(0x13c), theirs.get(0x140)));
    });
    compare::<Debris>(&[b"DATA", b"MODT"], &[], true, |ours, theirs| unsafe {
        let theirs = list(theirs, 0x28);
        assert_eq!(ours.data.pieces.len(), theirs.len());
        for (ours, theirs) in ours.data.pieces.iter().zip(&theirs) {
            assert_eq!(ours.model, CStr::from_ptr(theirs.get(0x48)).to_str().unwrap());
            let ModelFiles { textures, colors, addons, materials } = &ours.files;
            for (ours, offset) in [(textures, 0), (materials, 0x18)] {
                let ours: Vec<_> = ours.iter().map(|hash| [hash.file, hash.extension, hash.folder]).collect();
                assert_eq!(ours, theirs.array::<[u32; 3]>(offset));
            }
            assert_eq!((addons, *colors as u8), (&theirs.array::<u32>(0x30), theirs.get(0x50)));
            assert_eq!((ours.percentage, ours.has_collision), (theirs.get(0x51), theirs.get::<u8>(0x52) & 1 != 0));
        }
    });
    compare::<Precipitation>(&[b"MNAM"], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_path(&data.material, theirs, 0x48);
        let theirs: Vec<_> = theirs.array::<[u32; 2]>(0x20).iter().map(|number| number[0]).collect();
        let [[width, height], [near, far]] = [data.size, data.middle];
        let numbers = [data.fall_speed, data.turn_speed, width, height, near, far, data.start_turn];
        assert_eq!(numbers.map(f32::to_bits), theirs[..7]);
        assert_eq!((data.pictures, data.is_snow), ([theirs[7], theirs[8]], theirs[9] == 1));
        assert_eq!([data.box_size, data.density.to_bits()], theirs[10..]);
    });
}

/// How something breaks. `offset` is that of the part of the form.
fn same_destructible(ours: &Option<Destructible>, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(offset + 8) };
        assert_eq!(ours.is_none(), theirs.address == 0);
        let Some(ours) = ours else { return };
        assert_eq!((ours.health, ours.stages.len() as u8, ours.flags), (theirs.get(0), theirs.get(4), theirs.get(5)));
        let pairs = GameForm { address: theirs.get(0x10) };
        let pairs = if pairs.address == 0 { Vec::new() } else { pairs.array::<[u64; 2]>(0) };
        let resistances: Vec<_> = ours.resistances.iter().map(|&(link, number)| (raw(Some(link)), number)).collect();
        assert_eq!(resistances, pairs.iter().map(|&[link, number]| (link, number as u32)).collect::<Vec<_>>());
        for (place, ours) in ours.stages.iter().enumerate() {
            let theirs = GameForm { address: GameForm { address: theirs.get(8) }.get(place * 8) };
            assert_eq!([ours.model_stage, ours.health, ours.flags], theirs.get::<[u8; 3]>(0));
            assert_eq!((ours.self_damage, raw(ours.explosion)), (theirs.get(4), theirs.get(8)));
            assert_eq!((raw(ours.debris), ours.debris_count), (theirs.get(0x10), theirs.get(0x18)));
            assert_eq!(shown(&ours.sequence), text(&theirs, 0x28));
            let model = theirs.get::<usize>(0x20);
            assert_eq!(ours.model.is_none(), model == 0);
            if let Some(ours) = &ours.model {
                same_swapped_model(ours, &GameForm { address: model }, 0);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn projectiles_and_shaders_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_projectile = |ours: &Form<Projectile>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_model(&data.model, theirs, 0x78);
        same_destructible(&data.destructible, theirs, 0xb0);
        same_model(&data.muzzle_model, theirs, 0x150);
        assert_eq!(data.flags, theirs.get::<u32>(0xc0));
        assert_eq!([data.gravity, data.speed, data.range].map(f32::to_bits), theirs.get::<[u32; 3]>(0xc4));
        assert_eq!([raw(data.light), raw(data.muzzle_light)], theirs.get::<[u64; 2]>(0xd0));
        assert_eq!([data.explosion_distance, data.explosion_time].map(f32::to_bits), theirs.get::<[u32; 2]>(0xe0));
        assert_eq!([raw(data.explosion), raw(data.sound)], theirs.get::<[u64; 2]>(0xe8));
        assert_eq!([data.muzzle_time, data.fade_time, data.force].map(f32::to_bits), theirs.get::<[u32; 3]>(0xf8));
        let links = [raw(data.countdown_sound), raw(data.deactivation_sound), raw(data.weapon)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x108));
        let numbers = [data.spread, data.radius, data.lifetime, data.relaunch_time].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 4]>(0x120));
        assert_eq!([raw(data.decal), raw(data.layer), raw(data.vats)], theirs.get::<[u64; 3]>(0x130));
        assert_eq!(data.tracer_interval, theirs.get::<u8>(0x148));
        assert_eq!(data.sound_level as u32, sound_level(theirs.get(0x180)));
    };
    let empty = game().load_form(Projectile::TAG, 131, &[]);
    same_projectile(&read(131, &[], None), &empty);
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM1", b"NAM2", b"DMDL", b"DMDT", b"DSTA"];
    compare(&texts, &[], false, same_projectile);

    // Too few projectiles break. These are all that breaks in other records, with one more stage that there is no
    // place for.
    let mut parts = HashSet::new();
    let tags = [b"DEST", b"DAMC", b"DSTD", b"DMDL", b"DMDT", b"DMDS", b"DMDC", b"DSTA", b"DSTF"];
    each_record(
        |tag| tags_that_break().contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| tags.contains(&&field.tag.0));
            parts.insert(fields.flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>());
        },
    );
    let mut old = (read(131, &[], None), empty);
    for part in &parts {
        let mut more = field(Tag(*b"DSTD"), &[1, 250, 2, 3, 4, 0, 0, 0, 5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0]);
        // Fields of the form again, as the stage is not there.
        more.extend(field(Tag(*b"MODL"), b"Other.nif\0"));
        more.extend(field(Tag(*b"DAMC"), &[1, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0]));
        // No other size counts.
        let wrong = field(Tag(*b"DEST"), &[9; 12]);
        // The end is not there, so the model is a field of the stage.
        let open = [&field(Tag(*b"DSTD"), &[0; 20])[..], &field(Tag(*b"MODL"), b"Third.nif\0")].concat();
        for (version, data) in [
            (131, part.clone()),
            (131, [&part[..], &more].concat()),
            (90, [&part[..], &more].concat()),
            // The original takes the number of the materials for their address when it removes the model.
            (131, if part.windows(4).any(|tag| tag == b"DMDS") { part.clone() } else { [&part[..], &wrong].concat() }),
            (131, [&part[..], &open].concat()),
        ] {
            let new = game().load_form(Projectile::TAG, version, &data);
            same_projectile(&read(version, &data, None), &new);
            old.0 = read(version, &data, Some(&old.0));
            game().load_form_again(&old.1, Projectile::TAG, version, &data);
            same_projectile(&old.0, &old.1);
        }
    }
    println!("{} ways to break", parts.len());
    assert!(parts.len() > 100);

    compare::<EffectShader>(&[b"MODL", b"MODT", b"ICON", b"NAM7", b"NAM8"], &[], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        for (ours, offset) in [(&data.texture, 0xf8), (&data.holes, 0x108), (&data.palette, 0x118)] {
            same_path(ours, theirs, offset + 8);
        }
        let glow = |glow: &Glow| {
            let Glow { fade_in, full_time, fade_out, lasting, pulse, pulse_frequency, full } = *glow;
            ([fade_in, full_time, fade_out, lasting, pulse, pulse_frequency].map(f32::to_bits), full.to_bits())
        };
        let [source, operation, destination] = data.blend;
        assert_eq!([source, operation, data.depth_test], theirs.get::<[u32; 3]>(0x50));
        assert_eq!(data.fill_colors[0], theirs.get::<[u8; 4]>(0x5c));
        assert_eq!(glow(&data.fill), (theirs.get(0x60), theirs.get(0xa0)));
        assert_eq!(data.texture_speed.map(f32::to_bits), theirs.get::<[u32; 2]>(0x78));
        assert_eq!((data.edge_falloff.to_bits(), data.edge_color), (theirs.get(0x80), theirs.get(0x84)));
        assert_eq!(glow(&data.edge), (theirs.get(0x88), theirs.get(0xa4)));
        assert_eq!(destination, theirs.get::<u32>(0xa8));
        assert_eq!(
            [data.hole_times, data.hole_sizes].map(|two| two.map(f32::to_bits)),
            theirs.get::<[[u32; 2]; 2]>(0xac)
        );
        assert_eq!(raw(data.sound), theirs.get::<u64>(0xc0));
        assert_eq!(data.fill_colors[1..], theirs.get::<[[u8; 4]; 2]>(0xc8));
        assert_eq!(
            [data.fill_scales, data.fill_times].map(|all| all.map(f32::to_bits)),
            theirs.get::<[[u32; 3]; 2]>(0xd0)
        );
        assert_eq!((data.flags, data.texture_scale.map(f32::to_bits)), (theirs.get(0xe8), theirs.get(0xec)));
        assert_eq!(data.bone_depth, theirs.get::<u8>(0xf4));
    });
}

/// The records that can say how something breaks.
fn tags_that_break() -> [Tag; 9] {
    [b"PROJ", b"MSTT", b"DOOR", b"FURN", b"ACTI", b"CONT", b"MISC", b"FLOR", b"TERM"].map(|&tag| Tag(tag))
}

/// Compares with the `BGSDirectionalAmbientLightingColors` there.
fn same_ambient(ours: &AmbientLight, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!(ours.colors, theirs.get::<[[[u8; 4]; 2]; 3]>(offset));
        assert_eq!((ours.shine, ours.fresnel.to_bits()), (theirs.get(offset + 0x18), theirs.get(offset + 0x1c)));
    }
}

/// Compares with the `INTERIOR_DATA` there.
fn same_room_light(light: &RoomLight, theirs: &GameForm, offset: usize) {
    let theirs = GameForm { address: theirs.address + offset };
    let fog = &light.fog;
    let real = |values: [f32; 2]| values.map(f32::to_bits);
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!([light.ambient_color, light.directional_color, fog.colors[0]], theirs.get::<[[u8; 4]; 3]>(0));
        assert_eq!(real(fog.distance), theirs.get::<[u32; 2]>(0xc));
        assert_eq!([light.direction, light.height], theirs.get::<[i32; 2]>(0x14));
        let numbers = [light.directional_fade, light.clip_distance, fog.power].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x1c));
        same_ambient(&light.ambient, &theirs, 0x28);
        assert_eq!((fog.colors[1], fog.limit.to_bits()), (theirs.get(0x48), theirs.get(0x4c)));
        assert_eq!((real(light.light_fade), light.inherited), (theirs.get(0x50), theirs.get(0x58)));
        assert_eq!((real(fog.border), fog.high_colors), (theirs.get(0x5c), theirs.get(0x64)));
        assert_eq!((fog.high_density.to_bits(), real(fog.color_scales)), (theirs.get(0x6c), theirs.get(0x70)));
        assert_eq!((real(fog.high_color_scales), real(fog.far_border)), (theirs.get(0x78), theirs.get(0x80)));
        assert_eq!(light.offset, theirs.get::<u32>(0x88));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn light_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<LightingTemplate>(&[], &[b"WGDR"], true, |ours, theirs| unsafe {
        let LightingTemplate { light, ambient, god_rays } = &ours.data;
        same_room_light(light, theirs, 0x20);
        assert_eq!(raw(*god_rays), theirs.get::<u64>(0xb0));
        same_ambient(ambient, theirs, 0xb8);
    });
    let same_rays = |ours: &Form<GodRays>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        let colors = [data.air, data.back, data.forward].map(|color| color.map(f32::to_bits));
        assert_eq!((colors, data.intensity.to_bits()), (theirs.get(0x20), theirs.get(0x44)));
        assert_eq!(data.scatter.map(f32::to_bits), theirs.get::<[u32; 3]>(0x48));
        assert_eq!([data.back_phase, data.forward_phase].map(f32::to_bits), theirs.get::<[u32; 2]>(0x54));
    };
    compare(&[], &[], false, same_rays);
    // Old records end earlier.
    for size in [0, 44, 56, 60] {
        let data = field(Tag(*b"DATA"), &(1..=size).collect::<Vec<u8>>());
        let theirs = game().load_form(GodRays::TAG, 131, if size == 0 { &[] } else { &data });
        same_rays(&read(131, if size == 0 { &[] } else { &data }, None), &theirs);
    }
    let same_lens = |ours: &Form<LensFlare>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!([data.fade_distance, data.color_influence].map(f32::to_bits), theirs.get::<[u32; 2]>(0x20));
        let sprites = theirs.array::<usize>(0x28);
        assert_eq!(data.sprites.len(), sprites.len());
        for (ours, &address) in data.sprites.iter().zip(&sprites) {
            let theirs = GameForm { address };
            same_path(&ours.texture, &theirs, 0x58);
            assert_eq!(ours.tint.map(f32::to_bits), theirs.get::<[u32; 3]>(0x10));
            let [width, height] = ours.size;
            let numbers = [width, height, ours.position, ours.angular_fade, ours.opacity].map(f32::to_bits);
            assert_eq!((numbers, ours.flags), (theirs.get(0x1c), theirs.get(0x30)));
        }
    };
    compare(&[b"FNAM", b"LFSP"], &[], false, same_lens);
    // No field of a picture must be there.
    let parts = [field(Tag(*b"DNAM"), b"Name\0"), field(Tag(*b"FNAM"), b"a.dds\0"), field(Tag(*b"LFSD"), &[1; 36])];
    let start = [field(Tag(*b"DNAM"), &[7; 4]), field(Tag(*b"LFSP"), &[3, 0, 0, 0])].concat();
    for order in [[0, 1, 2, 0, 1, 2, 0], [1, 2, 1, 2, 1, 2, 9], [0, 2, 0, 1, 1, 2, 9], [2, 2, 0, 9, 9, 9, 9]] {
        let parts: Vec<_> = order.iter().filter_map(|&part: &usize| parts.get(part)).flatten().copied().collect();
        let data = [&start[..], &parts].concat();
        let theirs = game().load_form(LensFlare::TAG, 131, &data);
        same_lens(&read(131, &data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn cameras_and_images_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<CameraShot>(&[b"MODL", b"MODT", b"CTDA", b"CIS1", b"CIS2"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        same_model(&data.model, theirs, 0x20);
        same_conditions(&data.conditions, &conditions(theirs, 0xa0));
        assert_eq!(raw(data.image_modifier), theirs.get::<u64>(0x58));
        assert_eq!([data.action, data.location, data.target, data.flags], theirs.get::<[u32; 4]>(0x60));
        assert_eq!(data.time_factors.map(f32::to_bits), theirs.get::<[u32; 3]>(0x70));
        assert_eq!(data.time.map(f32::to_bits), theirs.get::<[u32; 2]>(0x7c));
        let numbers = [data.target_between, data.near_distance, data.location_spring, data.target_spring];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 4]>(0x84));
        assert_eq!(data.rotation.map(f32::to_bits), theirs.get::<[u32; 3]>(0x94));
    });

    // The original also keeps a list of all paths, which is not there without the running game.
    extern "win64" fn is_in_no_list(_: *const c_void, _: *const c_void) -> i32 {
        -1
    }
    extern "win64" fn add_to_list(_: *mut c_void, _: *mut c_void) {}
    // SAFETY: the signatures are those of the original.
    unsafe {
        game().replace(0x1_401e_21a0, is_in_no_list as *const c_void);
        game().replace(0x1_404a_1f20, add_to_list as *const c_void);
    }
    compare::<CameraPath>(&[b"CTDA", b"CIS1", b"CIS2"], &[], true, |ours, theirs| unsafe {
        let data = &ours.data;
        same_conditions(&data.conditions, &conditions(theirs, 0x20));
        let shots: Vec<_> = list(theirs, 0x28).iter().map(|shot| shot.address as u64).collect();
        assert_eq!(data.shots.iter().map(|&shot| raw(Some(shot))).collect::<Vec<_>>(), shots);
        assert_eq!((data.flags, [raw(data.parent), raw(data.previous)]), (theirs.get(0x38), theirs.get(0x48)));
    });

    // The original also loads the texture.
    extern "win64" fn load_no_texture(_: *mut c_void, _: *const c_void) -> u32 {
        0
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_427d_b200, load_no_texture as *const c_void) };
    let same_image = |ours: &Form<ImageSpace>, theirs: &GameForm| unsafe {
        let ImageSpace { light, saturation, brightness, contrast, tint, focus, colors } = &ours.data;
        let ImageLight { adapt_speed, toe, bloom_threshold, bloom_scale, .. } = light;
        let [most, least] = light.exposure;
        let numbers = [
            [*adapt_speed, *toe, *bloom_threshold],
            [*bloom_scale, most, least],
            [light.sunlight_scale, light.sky_scale, light.average],
            [*saturation, *brightness, *contrast],
        ];
        assert_eq!(numbers.map(|three| three.map(f32::to_bits)), theirs.get::<[[u32; 3]; 4]>(0x20));
        assert_eq!(tint.map(f32::to_bits), theirs.get::<[u32; 4]>(0x50));
        let Focus { strength, distance, range, mode, vignette_radius, vignette_strength } = *focus;
        // The original leaves the mode as the memory was if the record does not say it.
        let mode = if mode == 0.0 { theirs.get(0x6c) } else { mode };
        let numbers = [strength, distance, range, mode, vignette_radius, vignette_strength];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 6]>(0x60));
        same_path(colors, theirs, 0x80);
    };
    let old: Vec<u8> = (0..56).collect();
    let old = field(Tag(*b"ENAM"), &old);
    for data in [&[][..], &old] {
        let theirs = game().load_form(ImageSpace::TAG, 20, data);
        same_image(&read(20, data, None), &theirs);
    }
    compare(&[b"TX00"], &[], false, same_image);
}

/// The keys that a form of the game has at `offset`, as numbers. Those of colors have five numbers and are one
/// number further in.
unsafe fn keys(theirs: &GameForm, offset: usize, is_color: bool) -> Vec<Vec<u32>> {
    // SAFETY: the caller has a form with keys there.
    unsafe {
        let [keys, size] = if is_color { [0x28, 5] } else { [0x20, 2] };
        let interpolator = GameForm { address: theirs.get(offset) };
        if interpolator.address == 0 {
            return Vec::new();
        }
        let data = GameForm { address: interpolator.get(keys) };
        let first = GameForm { address: data.get(0x18) };
        let key = |key| (0..size).map(|number| first.get((key * size + number) * 4)).collect();
        (0..data.get::<u32>(0x10) as usize).map(key).collect()
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn image_modifiers_mean_the_same() {
    let same = |ours: &Form<ImageModifier>, theirs: &GameForm| {
        let data = &ours.data;
        let bits = |ours: &Keys<f32>| ours.iter().map(|(time, value)| vec![time.to_bits(), value.to_bits()]).collect();
        // SAFETY, for all of these: the places and types are those of the original's classes.
        unsafe {
            assert_eq!((data.is_animated, data.duration.to_bits()), (theirs.get::<u8>(0x20) != 0, theirs.get(0x24)));
            for value in 0..ImageModifier::VALUES {
                for (ours, place) in [(&data.factors[value], 0), (&data.additions[value], 8)] {
                    let ours: Vec<_> = bits(ours);
                    assert_eq!(ours, keys(theirs, 0x120 + 16 * value + place, false), "{value} {place}");
                }
            }
            let (blur, focus) = (&data.radial_blur, &data.focus);
            for (ours, offset) in [
                (&data.blur, 0x270),
                (&data.double_vision, 0x278),
                (&blur.strength, 0x290),
                (&blur.ramp_up, 0x298),
                (&blur.start, 0x2a0),
                (&blur.ramp_down, 0x2a8),
                (&blur.down_start, 0x2b0),
                (&focus.strength, 0x2b8),
                (&focus.distance, 0x2c0),
                (&focus.range, 0x2c8),
                (&focus.vignette_radius, 0x2d0),
                (&focus.vignette_strength, 0x2d8),
                (&data.motion_blur, 0x2e0),
            ] {
                let ours: Vec<_> = bits(ours);
                assert_eq!(ours, keys(theirs, offset, false), "{offset:#x}");
            }
            for (ours, offset) in [(&data.tint, 0x280), (&data.fade, 0x288)] {
                let key = |(time, color): &(f32, [f32; 4])| {
                    [*time].iter().chain(color).map(|number| number.to_bits()).collect::<Vec<_>>()
                };
                assert_eq!(ours.iter().map(key).collect::<Vec<_>>(), keys(theirs, offset, true), "{offset:#x}");
            }
            assert_eq!(
                (blur.is_at_target, focus.is_at_target),
                (theirs.get::<u8>(0xe8) != 0, theirs.get::<u8>(0x100) != 0)
            );
            assert_eq!((blur.center.map(f32::to_bits), focus.mode), (theirs.get(0xec), theirs.get(0x101)));
        }
    };
    // The counts of keys stay, as the original trusts them.
    compare(&[b"DNAM"], &[], false, same);

    // Two keys that change nothing, and others like them.
    for (is_animated, count, value) in [(1, 1, 1.0), (1, 2, 1.0), (1, 2, 0.0), (0, 1, 1.0), (1, 3, 1.0)] {
        let start = [[is_animated, 0, 0, 0], [0, 0, 0, 64]];
        let counts = [[count, 0, 0, 0]; 61];
        let mut data = field(Tag(*b"DNAM"), [&start[..], &counts].concat().as_flattened());
        let numbers = |size: usize| {
            let number = |place| if place % size == 0 { 0.0 } else { value };
            (0..usize::from(count) * size).flat_map(|place| f32::to_le_bytes(number(place))).collect::<Vec<u8>>()
        };
        for tag in [b"\0IAD", b"@IAD", b"BNAM"] {
            data.extend(field(Tag(*tag), &numbers(2)));
        }
        let mut color = numbers(5);
        color.chunks_mut(20).for_each(|key| key[16..].fill(0));
        data.extend(field(Tag(*b"TNAM"), &color));
        let theirs = game().load_form(ImageModifier::TAG, 131, &data);
        same(&read(131, &data, None), &theirs);
    }
}

thread_local! {
    /// The address of the functions of labels.
    static FUNCTIONS: cell::Cell<usize> = const { cell::Cell::new(0) };
    /// Whether the game also takes labels for keywords.
    static ARE_LABELS_KEYWORDS: cell::Cell<bool> = const { cell::Cell::new(false) };
    /// The kinds and numbers of labels in the order in which the game asked for their places among those of a kind.
    static PLACES: RefCell<Vec<(i32, u32)>> = const { RefCell::new(Vec::new()) };
    /// The addresses of what the game finds for [`WEATHERS`] and the numbers behind them.
    static WEATHER_AND_GLOBAL: cell::Cell<Option<[usize; 2]>> = const { cell::Cell::new(None) };
    /// Stand-ins for labels, by their numbers. The game finds no forms in threads without them.
    static LABELS: RefCell<Option<BTreeMap<u32, Box<[u8; 0x1b0]>>>> = const { RefCell::new(None) };
    /// The numbers for which the game gets copies of other forms instead of labels.
    static OTHERS: RefCell<BTreeMap<u32, GameForm>> = const { RefCell::new(BTreeMap::new()) };
}

/// Lets the game find a label for each number in this thread, because it looks for them when it reads a record.
fn make_labels() {
    /// Stands in for `TESForm::GetFormByNumericID`.
    extern "win64" fn form_of_number(number: u32) -> *const u8 {
        // Other tests have none, and labels for these numbers.
        if let (Some(found), place @ (0 | 0x100)) =
            (WEATHER_AND_GLOBAL.get(), (number & 0xff_ff00).wrapping_sub(WEATHERS))
        {
            return found[place as usize / 0x100] as *const u8;
        }
        LABELS.with_borrow_mut(|labels| {
            let Some(labels) = labels.as_mut().filter(|_| number != 0) else { return ptr::null() };
            let label = labels.entry(number).or_insert_with(|| {
                let mut label = Box::new([0; 0x1b0]);
                if let Some(address) = OTHERS.with_borrow(|others| others.get(&number).map(|other| other.address)) {
                    // SAFETY: the forms there have at least this size.
                    *label = unsafe { GameForm { address }.get(0) };
                } else {
                    label[..8].copy_from_slice(&FUNCTIONS.get().to_le_bytes());
                    label[0x1a] = 4;
                }
                label[0x14..0x18].copy_from_slice(&number.to_le_bytes());
                label
            });
            label.as_ptr()
        })
    }
    /// Stands in for `BGSKeyword::GetIndexForTypedKeyword`.
    extern "win64" fn place_of_label(label: *const u8, kind: i32) -> u16 {
        if label.is_null() {
            return u16::MAX;
        }
        // SAFETY: the game passes labels, and all forms have their number there.
        let id = unsafe { label.add(0x14).cast::<u32>().read_unaligned() };
        PLACES.with_borrow_mut(|places| {
            let place = places.iter().position(|place| *place == (kind, id)).unwrap_or_else(|| {
                places.push((kind, id));
                places.len() - 1
            });
            place.try_into().unwrap()
        })
    }
    let label = game().load_form(Tag(*b"KYWD"), 131, &[]);
    // SAFETY: all forms begin with the address of their functions, by which the game tells their type.
    FUNCTIONS.set(unsafe { label.get(0) });
    LABELS.set(Some(BTreeMap::new()));
    // SAFETY: the signature is that of the original, which finds nothing without the list of all forms.
    unsafe { game().replace(0x1_4015_2c90, form_of_number as *const c_void) };
    // SAFETY: the same. There are no lists of labels either.
    unsafe { game().replace(0x1_4056_8ff0, place_of_label as *const c_void) };
}

/// Compares a label with the place that the game keeps for it.
fn same_place(ours: Option<Link<Keyword>>, kind: i32, place: u16) {
    let id = PLACES.with_borrow(|places| places.get(usize::from(place)).copied());
    // The game reads these as numbers of the first plugin.
    assert_eq!(ours.map(|link| (kind, link.id.0 & 0xff_ffff)), id);
}

/// Compares labels with a `BGSTypedKeywordValueArray` for labels of a kind.
fn same_places(ours: &[Option<Link<Keyword>>], kind: i32, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original.
    unsafe {
        assert_eq!(ours.len(), theirs.get::<u32>(offset + 8) as usize);
        let places = GameForm { address: theirs.get(offset) };
        ours.iter().enumerate().for_each(|(at, &label)| same_place(label, kind, places.get(at * 2)));
    }
}

/// The kind of labels of the places for parts.
const ATTACH_POINT: i32 = 2;

/// Compares labels with the `BGSKeywordForm` at this offset.
fn same_keywords(ours: &Keywords, theirs: &GameForm, offset: usize) {
    // SAFETY: the places and types are those of the original.
    let theirs: Vec<u32> = unsafe {
        let count = theirs.get::<u32>(offset + 0x18) as usize;
        let keywords = GameForm { address: theirs.get(offset + 0x10) };
        (0..count).map(|place| GameForm { address: keywords.get(place * 8) }.get(0x14)).collect()
    };
    // The game reads these as numbers of the first plugin.
    assert_eq!(ours.0.iter().map(|link| link.id.0 & 0xff_ffff).collect::<Vec<_>>(), theirs);
}

/// Compares an item with an object that has its last parts from `rest` on.
fn same_item(ours: &f4_forms::item::Item, theirs: &GameForm, rest: usize) {
    // SAFETY: the places and types are those of `TESObjectMISC` and `TESObjectBOOK`.
    unsafe {
        assert_eq!(shown(&ours.title), text(theirs, 0x70));
        same_swapped_model(&ours.model, theirs, 0x78);
        assert_eq!((ours.worth.price, ours.worth.weight.to_bits()), (theirs.get(0xd0), theirs.get(0xe0)));
        same_destructible(&ours.destructible, theirs, rest);
        let ItemSounds { pick_up, put_down } = ours.sounds;
        assert_eq!([raw(pick_up), raw(put_down)], theirs.get::<[u64; 2]>(rest + 0x30));
        same_keywords(&ours.keywords, theirs, rest + 0x40);
        assert_eq!(raw(ours.found_message), theirs.get::<u64>(rest + 0x68));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn items_mean_the_same() {
    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_misc = |ours: &MiscItem, theirs: &GameForm| unsafe {
        same_item(&ours.item, theirs, 0xe8);
        let components = GameForm { address: theirs.get(0x158) };
        let components = if components.address == 0 { Vec::new() } else { components.array::<[u64; 2]>(0) };
        let our_components: Vec<_> = ours.components.iter().map(|&(link, n)| [raw(Some(link)), n.into()]).collect();
        assert_eq!(our_components, components.iter().map(|&[link, n]| [link, n as u32 as u64]).collect::<Vec<_>>());
        let order = GameForm { address: theirs.get(0x160) };
        assert_eq!(ours.component_order.is_empty(), order.address == 0);
        for (place, &our_place) in ours.component_order.iter().enumerate() {
            // The game writes 0 over the last one if there are more of them than components.
            let is_last = place + 1 == ours.components.len();
            let theirs = order.get::<u8>(place);
            assert!(our_place == theirs || is_last && theirs == 0, "{place}: {our_place} {theirs}");
        }
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<MiscItem>(&texts, &[b"MODC"], false, |ours, theirs| same_misc(&ours.data, theirs));
    compare::<Key>(&texts, &[b"FIMD"], false, |ours, theirs| same_misc(&ours.data.0, theirs));

    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DESC", b"CNAM"];
    compare::<Book>(&texts, &[b"MODC"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_item(&data.item, theirs, 0x100);
        // The game keeps where a description is in the file, not the text.
        let (kind, link) = match data.teaches {
            Teaches::Nothing => (0, 0),
            Teaches::Spell(link) => (4, raw(link)),
            Teaches::Value(link) => (1, raw(link)),
            Teaches::Perk(link) => (16, raw(link)),
        };
        assert_eq!((data.flags, link), (theirs.get(0x170), theirs.get(0x178)));
        assert_eq!(data.flags & kind, kind);
        assert_eq!(data.text_offset, theirs.get::<[u32; 2]>(0x180));
        assert_eq!(raw(data.menu_model), theirs.get::<u64>(0x188));
    });

    let texts = [b"FULL", b"MODL", b"MODT", b"PNAM", b"DNAM"];
    let same_holotape = |ours: &Form<Holotape>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!((data.worth.weight.to_bits(), data.worth.price), (theirs.get(0x70), theirs.get(0x80)));
        same_model(&data.model, theirs, 0x88);
        assert_eq!(shown(&data.title), text(theirs, 0xc0));
        let ItemSounds { pick_up, put_down } = data.sounds;
        assert_eq!([raw(pick_up), raw(put_down)], theirs.get::<[u64; 2]>(0xe0));
        // The game reads the last two as numbers of the first plugin.
        let (kind, link, file) = match &data.content {
            Content::Sound(sound) => (0, raw(*sound), ""),
            Content::Scene(scene) => (1, raw(*scene) & 0xff_ffff, ""),
            Content::Program(file) => (2, 0, &**file),
            Content::Terminal(terminal) => (3, raw(*terminal) & 0xff_ffff, ""),
            Content::Unknown(kind) => (*kind, 0, ""),
        };
        assert_eq!((kind, link), (theirs.get(0x100), theirs.get(0xf8)));
        assert!(file.eq_ignore_ascii_case(&text(theirs, 0xf0)), "{file}");
    };
    compare::<Holotape>(&texts, &[], false, same_holotape);
    // Each kind with a number and a file.
    for kind in 0..6 {
        let data = [
            field(Tag(*b"DATA"), &[1; 8]),
            field(Tag(*b"DNAM"), &[kind]),
            field(Tag(*b"SNAM"), &[9, 9, 9, 0]),
            field(Tag(*b"PNAM"), b"Game.swf\0"),
        ];
        for data in [&data[..], &data[1..], &data[2..]].map(<[_]>::concat) {
            let theirs = game().load_form(Holotape::TAG, 131, &data);
            same_holotape(&read(131, &data, None), &theirs);
        }
    }
}

/// Compares the contents of something with those at an address of the game.
fn same_contents(ours: &Contents, address: usize) {
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let places = GameForm { address: theirs.get(8) };
        let items = (0..theirs.get::<u32>(0x10) as usize).map(|place| places.get::<usize>(place * 8));
        let mut items: Vec<_> = items
            .filter(|&address| address != 0)
            .map(|address| {
                let item = GameForm { address };
                let owner = GameForm { address: item.get(0x10) };
                let owner = (owner.address != 0).then(|| (owner.get(0), owner.get::<u32>(8), owner.get::<u32>(0x10)));
                (item.get::<u64>(8), item.get::<i32>(0), owner)
            })
            .collect();
        let owner = |item: &ContainedItem| {
            item.ownership.map(|owner| (raw(owner.owner), owner.condition, owner.health.to_bits()))
        };
        let our_items = ours.items.iter().map(|item| (raw(item.item), item.count, owner(item)));
        let mut ours: Vec<_> = our_items.collect();
        // If there are more items than the field before them says, the original puts the others in front.
        ours.sort();
        items.sort();
        assert_eq!(ours, items);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn furnishings_mean_the_same() {
    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"ONAM", b"CNAM"];
    compare::<Door>(&texts, &[b"BNAM", b"TNAM", b"TNAM", b"MODC", b"STCP"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_swapped_model(&data.model, theirs, 0x78);
        same_destructible(&data.destructible, theirs, 0xb8);
        same_keywords(&data.keywords, theirs, 0xd0);
        assert_eq!(raw(data.terminal), theirs.get::<u64>(0xf8));
        assert_eq!([shown(&data.open_text), shown(&data.close_text)], [text(theirs, 0x108), text(theirs, 0x110)]);
        let sounds = [raw(data.open_sound), raw(data.close_sound), raw(data.loop_sound)];
        assert_eq!(sounds, theirs.get::<[u64; 3]>(0x118));
        assert_eq!(data.flags, theirs.get::<u8>(0x130));
        assert_eq!(raw_all(&data.destinations), theirs.array::<u64>(0x138));
    });

    let same_container = |ours: &Form<Container>, theirs: &GameForm| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        same_contents(&data.contents, theirs.address + 0x68);
        assert_eq!(shown(&data.title), text(theirs, 0x88));
        same_swapped_model(&data.model, theirs, 0x90);
        assert_eq!((data.weight.to_bits(), data.flags), (theirs.get(0xd8), theirs.get(0x149)));
        same_destructible(&data.destructible, theirs, 0xe0);
        same_keywords(&data.keywords, theirs, 0xf8);
        assert_eq!(raw(data.location_type), theirs.get::<u64>(0x120));
        same_properties(&data.properties, theirs, 0x130);
        assert_eq!(raw(data.terminal), theirs.get::<u64>(0x140));
        let links = [raw(data.open_sound), raw(data.close_sound), raw(data.take_all_sound), raw(data.only)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x150));
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"COCT"];
    compare(&texts, &[b"MODC", b"STCP"], false, same_container);
    // Items with owners, of which the owner's containers have none.
    let item = |number: u8| field(Tag(*b"CNTO"), &[number, 0, 0, 0, 5, 0, 0, 0]);
    let owner = |number: u8| field(Tag(*b"COED"), &[number, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0x3f]);
    let data = [owner(1), item(2), owner(3), owner(4), item(5), item(6), owner(7)].concat();
    let theirs = game().load_form(Container::TAG, 131, &data);
    same_container(&read(131, &data, None), &theirs);

    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<MovableStatic>(&texts, &[b"MODC", b"STCP"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        same_swapped_model(&data.model, theirs, 0x68);
        same_properties(&data.properties, theirs, 0xb0);
        same_destructible(&data.destructible, theirs, 0xe8);
        same_keywords(&data.keywords, theirs, 0xf8);
        assert_eq!((raw(data.sound), data.flags), (theirs.get(0x118), theirs.get(0x120)));
    });
}

/// Compares the place of a mesh with a `BSPathingCell`.
fn same_mesh_place(ours: Option<navmesh::Place>, address: usize) {
    // The game puts the plugin's number in front at once, and here that is the first plugin.
    let number = |link| raw::<f4_forms::Any>(link) as u32 & 0xff_ffff;
    let ours = ours.map(|place| match place {
        navmesh::Place::World { world, x, y } => [number(Some(world)), (x as u32) << 16 | u32::from(y as u16)],
        navmesh::Place::Cell(cell) => [0, number(cell)],
    });
    // SAFETY: the place and type are those of the original's class.
    let theirs = (address != 0).then(|| unsafe { GameForm { address }.get::<[u32; 2]>(0x10) });
    assert_eq!(ours, theirs);
}

/// Compares a mesh with the one that is at an address of the game.
fn same_mesh(ours: &Option<Box<NavMesh>>, address: usize) {
    let Some(ours) = ours else { return assert_eq!(address, 0) };
    let theirs = GameForm { address };
    // The game puts the plugin's number in front at once, and here that is the first plugin.
    let number = |link| raw::<f4_forms::Any>(link) as u32 & 0xff_ffff;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_mesh_place(ours.place, theirs.get(0x208));
        let bits = |numbers: &[f32]| numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(ours.vertices.as_flattened()), theirs.array::<[u32; 3]>(0x38).as_flattened());

        /// A triangle as the original keeps it, with the last bytes that it does not use.
        type GameTriangle = ([[u16; 3]; 2], u32, u32, [u8; 4]);
        let triangles = ours.triangles.iter().map(|triangle| {
            let Triangle { vertices, neighbors, height, flags, traversal } = *triangle;
            ([vertices, neighbors], height.to_bits(), flags, traversal)
        });
        let game_triangles = theirs.array::<GameTriangle>(0x50).into_iter();
        assert!(triangles.eq(game_triangles.map(|(places, height, flags, rest)| (places, height, flags, rest[0]))));

        let links = ours.links.iter().map(|link| {
            let kind = match link.kind {
                EdgeKind::Portal => 0,
                EdgeKind::LedgeUp => 1,
                EdgeKind::LedgeDown => 2,
                EdgeKind::SwitchedPortal => 3,
                EdgeKind::Other(other) => other,
            };
            (kind, number(link.mesh), link.triangle, link.edge.unwrap_or(3))
        });
        let game_links = theirs.array::<(u32, u32, u16, [u8; 2])>(0x68).into_iter();
        assert!(links.eq(game_links.map(|(kind, mesh, triangle, rest)| (kind, mesh, triangle, rest[0]))));

        let doors = ours.doors.iter().map(|door| (door.triangle, number(door.door)));
        let game_doors = theirs.array::<(usize, u16, [u8; 6])>(0x80).into_iter().map(|(door, triangle, _)| {
            (triangle, if door == 0 { 0 } else { GameForm { address: door }.get::<u32>(0x10) })
        });
        assert!(doors.eq(game_doors));

        let covers = ours.covers.iter().map(|cover| (cover.vertices, cover.data));
        assert!(covers.eq(theirs.array::<([u16; 2], u32)>(0xb0)));
        let (entries, room) = (GameForm { address: theirs.get(0xc8 + 0x28) }, theirs.get::<u32>(0xc8 + 0xc) as usize);
        let places = (0..if entries.address == 0 { 0 } else { room }).filter_map(|place| {
            let is_used = entries.get::<usize>(place * 0x10 + 8) != 0;
            is_used.then(|| entries.get::<(u16, u16)>(place * 0x10))
        });
        assert_eq!(ours.cover_places, places.collect());

        let waypoints = ours.waypoints.iter().map(|point| (bits(&point.position), point.triangle, point.flags));
        let game_waypoints = theirs.array::<([u32; 3], u16, u16, u32)>(0x218).into_iter();
        assert!(waypoints.eq(game_waypoints.map(|(position, triangle, _, flags)| (
            position.to_vec(),
            triangle,
            flags
        ))));

        let Grid { size, square, min, max, triangles } = &ours.grid;
        assert_eq!(*size, theirs.get::<u32>(0xf8));
        assert_eq!(bits(&[&square[..], min, max].concat()), theirs.get::<[u32; 8]>(0xfc));
        let squares = GameForm { address: theirs.get(0x120) };
        assert_eq!(triangles.len(), (size * size) as usize);
        for (place, triangles) in triangles.iter().enumerate() {
            assert_eq!(*triangles, squares.array::<u16>(place * 0x18));
        }
    }
}

/// Writes a mesh as versions of the editor did. `version` is that of meshes, `record` that of the format.
fn write_mesh(mesh: &NavMesh, version: u32, record: u16) -> Vec<u8> {
    /// Adds how many there are, and all of them.
    fn list<T>(data: &mut Vec<u8>, items: &[T], mut write: impl FnMut(&mut Vec<u8>, &T)) {
        data.extend((items.len() as u32).to_le_bytes());
        items.iter().for_each(|item| write(data, item));
    }
    let mut data = Vec::new();
    let to = &mut data;
    to.extend(version.to_le_bytes());
    match mesh.place {
        None => to.extend(0u32.to_le_bytes()),
        Some(place) => {
            to.extend(0xa5e9_a03cu32.to_le_bytes());
            match place {
                navmesh::Place::World { world, x, y } => {
                    to.extend((raw(Some(world)) as u32).to_le_bytes());
                    to.extend((y as u16).to_le_bytes());
                    to.extend((x as u16).to_le_bytes());
                }
                navmesh::Place::Cell(cell) => {
                    to.extend(0u32.to_le_bytes());
                    to.extend((raw(cell) as u32).to_le_bytes());
                }
            }
        }
    }
    list(to, &mesh.vertices, |to, vertex| {
        vertex.iter().for_each(|side| to.extend(side.to_bits().to_le_bytes()));
    });
    list(to, &mesh.triangles, |to, triangle| {
        triangle.vertices.iter().chain(&triangle.neighbors).for_each(|&place| to.extend(place.to_le_bytes()));
        if record >= 0x3a {
            to.extend(triangle.height.to_bits().to_le_bytes());
            to.push(triangle.traversal);
        }
        to.extend(triangle.flags.to_le_bytes());
    });
    list(to, &mesh.links, |to, link| {
        to.extend(2u32.to_le_bytes());
        to.extend((raw(link.mesh) as u32).to_le_bytes());
        to.extend(link.triangle.to_le_bytes());
        if record >= 0x80 {
            to.push(link.edge.unwrap_or(3));
        }
    });
    list(to, &mesh.doors, |to, door| {
        to.extend(door.triangle.to_le_bytes());
        to.extend((0xe48b_73f3u32 * u32::from(door.door.is_some())).to_le_bytes());
        if let Some(door) = door.door {
            to.extend((raw(Some(door)) as u32).to_le_bytes());
        }
    });
    if version >= 13 {
        list(to, &mesh.covers, |to, cover| {
            cover.vertices.iter().for_each(|&place| to.extend(place.to_le_bytes()));
            to.extend(cover.data.to_le_bytes());
        });
        list(to, &mesh.cover_places.iter().collect::<Vec<_>>(), |to, (key, value)| {
            to.extend(key.to_le_bytes());
            to.extend(value.to_le_bytes());
        });
    } else {
        list(to, &[1u16, 2, 3], |to, &place| to.extend(place.to_le_bytes()));
    }
    if version >= 14 {
        list(to, &mesh.waypoints, |to, point| {
            point.position.iter().for_each(|side| to.extend(side.to_bits().to_le_bytes()));
            to.extend(point.triangle.to_le_bytes());
            to.extend(point.flags.to_le_bytes());
        });
    }
    to.extend(mesh.grid.size.to_le_bytes());
    for side in [&mesh.grid.square[..], &mesh.grid.min, &mesh.grid.max].concat() {
        to.extend(side.to_bits().to_le_bytes());
    }
    for square in &mesh.grid.triangles {
        list(to, square, |to, &place| to.extend(place.to_le_bytes()));
    }
    data
}

/// Tells the game how to make the cells and doors of meshes, as it does when it starts.
fn register_cells_and_doors() {
    static IS_DONE: Once = Once::new();
    IS_DONE.call_once(|| {
        /// Stands in for `atexit`: the game never ends here.
        extern "win64" fn at_exit(_: *const c_void) -> i32 {
            0
        }
        /// Stands in for `TESDataHandler::GetNextID`, which asks the current game for a number that is free.
        extern "win64" fn next_id(_: *const c_void) -> u32 {
            0xff00_0000
        }
        let mut game = game();
        // SAFETY: the signatures are those of the original.
        unsafe {
            game.replace(0x1_4293_6bcc, at_exit as *const c_void);
            game.replace(0x1_4011_5740, next_id as *const c_void);
        }
        for address in [0x1_42a6_54c0, 0x1_42a6_56f0] {
            // SAFETY: the signature is that of the original, which runs them once.
            unsafe { game.function::<unsafe extern "win64" fn()>(address)() };
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn statics_and_meshes_mean_the_same() {
    register_cells_and_doors();
    let same_static = |ours: &Form<Static>, theirs: &GameForm| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_swapped_model(&data.model, theirs, 0x68);
        same_properties(&data.properties, theirs, 0xb0);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            assert_eq!(raw(data.location_type), theirs.get::<u64>(0xc0));
            same_mesh(&data.navmesh, theirs.get(0xc8));
            assert_eq!(raw(data.cover_material), theirs.get::<u64>(0xd0));
            let numbers = [data.cover_angle, data.leaf_amplitude, data.leaf_frequency].map(f32::to_bits);
            assert_eq!(numbers, theirs.get::<[u32; 3]>(0xd8));
        }
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"NVNM"];
    compare(&texts, &[b"MODC", b"FTYP", b"STCP"], false, same_static);
    for (version, size) in [(131, 0), (106, 8), (107, 16)] {
        let data = field(Tag(*b"DNAM"), &[1; 16][..size]);
        let data = if size == 0 { &[] } else { &data[..] };
        let theirs = game().load_form(Static::TAG, version, data);
        same_static(&read(version, data, None), &theirs);
    }

    // Meshes of cells have more in them than those of objects.
    let mut place = 0;
    let mut meshes = Vec::new();
    each_record(
        |tag| [Tag(*b"CELL"), Tag(*b"WRLD")].contains(&tag),
        |record| {
            place += u32::from(record.tag == Tag(*b"NAVM"));
            if record.tag == Tag(*b"NAVM") && place.is_multiple_of(20) {
                let data = record.data().unwrap();
                let mut fields = Fields::new(&data).map(Result::unwrap);
                let mesh = fields.find(|part| part.tag == Tag(*b"NVNM"));
                // Longer ones would need another field that says so.
                meshes.extend(mesh.filter(|mesh| mesh.data.len() < 0x1_0000).map(|mesh| mesh.data.to_vec()));
            }
        },
    );
    let check = |version, mesh: &[u8]| {
        let data = field(Tag(*b"NVNM"), mesh);
        let ours = read(version, &data, None);
        let theirs = game().load_form(Static::TAG, version, &data);
        same_static(&ours, &theirs);
        ours.data.navmesh
    };
    let mut parts = [0; 6];
    for (place, data) in meshes.iter().enumerate() {
        let mut mesh = check(131, data).unwrap();
        let counts = [&mesh.links.len(), &mesh.doors.len(), &mesh.covers.len(), &mesh.cover_places.len()];
        for (all, count) in parts.iter_mut().zip(counts.into_iter().chain([&mesh.waypoints.len(), &1])) {
            *all += count;
        }
        if mesh.triangles.len() < 200 {
            // Other flags, some of which have another place in old versions.
            for (number, triangle) in mesh.triangles.iter_mut().enumerate() {
                triangle.flags ^= (number as u32) << 4 | (number as u32) << 12;
            }
            let (version, record) = (12 + place as u32 % 4, [0x30, 0x39, 0x3a, 0x7f, 0x80][place % 5]);
            assert!(check(record, &write_mesh(&mesh, version, record)).is_some());
        }
    }
    println!("{} meshes with {parts:?}", meshes.len());
    assert!(parts.iter().all(|&count| count > 0));
    let nowhere = NavMesh { place: None, ..NavMesh::default() };
    assert!(check(131, &write_mesh(&nowhere, 15, 131)).is_some());
}

/// Compares the ways to put an object together.
fn same_templates(ours: &[Template], theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let game_templates = theirs.array::<usize>(0x38);
        assert_eq!(ours.len(), game_templates.len());
        for (ours, address) in ours.iter().zip(game_templates) {
            let theirs = GameForm { address };
            assert_eq!(shown(&ours.title), text(&theirs, 8));
            assert_eq!(ours.parent.unwrap_or(0xffff), theirs.get::<u16>(0x30));
            let flags = u8::from(ours.is_default) | u8::from(ours.is_title_internal) << 1;
            let bytes = [ours.levels[0], ours.levels[1], ours.keywords.len() as u8];
            let bytes = [&bytes[..], &[ours.tier_start_level, ours.levels_per_tier, flags]].concat();
            assert_eq!(bytes, theirs.get::<[u8; 6]>(0x32));
            let keywords = GameForm { address: theirs.get(0x28) };
            for (place, &keyword) in ours.keywords.iter().enumerate() {
                assert_eq!(raw(keyword), keywords.get::<u64>(place * 8));
            }
            same_modifications(&ours.modifications, &GameForm { address: address + 0x10 });
        }
    }
}

/// Compares what a buffer of the game says about parts and changes.
fn same_modifications(ours: &Modifications, theirs: &GameForm) {
    // SAFETY: the callers know that such a buffer is there. After its items, it has the size of each of its two lists.
    let (attachments, changes) = unsafe {
        let items = GameForm { address: theirs.get(0) };
        let end = theirs.get::<u32>(8) as usize;
        let list = |number: u32| {
            if items.address == 0 {
                return 0..0;
            }
            let mut start = 0;
            for place in 0..2 {
                let head: u32 = items.get(end + place * 4);
                let size = (head & 0xff_ffff) as usize;
                match head >> 24 {
                    0xff => break,
                    id if id == number => return start..start + size,
                    _ => start += size,
                }
            }
            0..0
        };
        let attachments = list(0).step_by(0x10).map(|at| (items.get::<u64>(at), items.get::<[u8; 2]>(at + 8)));
        let changes = list(1).step_by(0x10);
        let changes =
            changes.map(|at| (items.get::<[u32; 2]>(at), items.get::<u32>(at + 8), items.get::<i16>(at + 12)));
        (attachments.collect::<Vec<_>>(), changes.collect::<Vec<_>>())
    };
    let ours_attached = ours.attachments.iter().map(|attachment| {
        let flags = u8::from(attachment.is_optional) | u8::from(attachment.is_exclusive) << 1;
        (raw(attachment.part), [attachment.index, flags])
    });
    assert_eq!(ours_attached.collect::<Vec<_>>(), attachments);
    assert_eq!(ours.changes.len(), changes.len());
    for (ours, (bits, what, step)) in ours.changes.iter().zip(changes) {
        let (kind, same_value) = match ours.value {
            template::Value::Int(range) => (0, range.map(|number| number as u32) == bits),
            template::Value::Float(range) => (1, range.map(f32::to_bits) == bits),
            template::Value::Bool(flags) => (2, flags == bits.map(|flag| flag != 0)),
            template::Value::Form(form) => (4, raw(form) == u64::from(bits[0])),
            template::Value::Enum(choice) => (5, choice == bits[0]),
            template::Value::Pair(form, number) => (6, [raw(form) as u32, number.to_bits()] == bits),
            template::Value::Other => (what >> 13, true),
        };
        assert!(same_value, "{ours:?} {bits:x?}");
        let operation = match ours.operation {
            Operation::Set => 0,
            Operation::Multiply => 1,
            Operation::Add => 2,
            Operation::Other => 3,
        };
        assert_eq!((u32::from(ours.property) | operation << 11 | kind << 13, ours.step), (what, step));
    }
}

/// Compares what all things have that can be used.
fn same_activator(ours: &Activator, theirs: &GameForm) {
    /// Finds the conditions, or nothing if there are none.
    const CONDITIONS: usize = 0x1_4032_8ad0;
    const USE_TEXT: usize = 0x1_4032_8ec0;
    const RADIO: usize = 0x1_4032_93b0;

    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_swapped_model(&ours.model, theirs, 0x78);
    same_destructible(&ours.destructible, theirs, 0xb8);
    same_keywords(&ours.keywords, theirs, 0xd0);
    same_properties(&ours.properties, theirs, 0xf8);
    // SAFETY: the places and types are those of the original's classes, and the signatures those of its functions.
    unsafe {
        assert_eq!([raw(ours.location_type)], theirs.get::<[u64; 1]>(0x108));
        assert_eq!([raw(ours.terminal)], theirs.get::<[u64; 1]>(0x118));
        same_mesh(&ours.navmesh, theirs.get(0x120));
        assert_eq!([raw(ours.loop_sound), raw(ours.use_sound), raw(ours.water)], theirs.get::<[u64; 3]>(0x128));
        assert_eq!(ours.flags, theirs.get::<u16>(0x140));

        let form = theirs.address;
        let list = game().function::<unsafe extern "win64" fn(usize) -> usize>(CONDITIONS)(form);
        let list = if list == 0 { Vec::new() } else { conditions(&GameForm { address: list }, 0) };
        same_conditions(&ours.conditions, &list);

        let mut found = 0usize;
        let has_text =
            game().function::<unsafe extern "win64" fn(usize, *mut usize) -> bool>(USE_TEXT)(form, &mut found);
        assert_eq!(ours.use_text.is_some(), has_text);
        assert_eq!(shown(&ours.use_text), text(&GameForm { address: (&raw const found).addr() }, 0));

        let mut radio = [0u32; 6];
        game().function::<unsafe extern "win64" fn(usize, *mut [u32; 6])>(RADIO)(form, &mut radio);
        let RadioReceiver { output, frequency, volume, is_on, is_clear } = ours.radio.unwrap_or_default();
        let flags = [is_on, is_clear].map(u8::from);
        let [on, clear, ..] = radio[4].to_le_bytes();
        let numbers = [raw(output) as u32, 0, frequency.to_bits(), volume.to_bits()];
        assert_eq!((numbers, flags), (*radio.first_chunk().unwrap(), [on != 0, clear != 0].map(u8::from)));
    }
}

/// Compares what all furniture has.
fn same_furniture(ours: &Furniture, theirs: &GameForm) {
    const CONTAINER: usize = 0x1_4031_5260;
    const IS_ENABLED: usize = 0x1_4031_5170;

    same_activator(&ours.activator, theirs);
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        // The game has a list for the entries of each marker, but there is never more than one.
        let entries = if ours.entries == 0 { Vec::new() } else { vec![[u32::MAX, ours.entries]] };
        assert_eq!(entries, theirs.array::<[u32; 2]>(0x148));
        same_places(&ours.attach_points, ATTACH_POINT, theirs, 0x168);
        assert_eq!((ours.workbench, ours.flags), (theirs.get(0x178), theirs.get(0x17c)));
        assert_eq!(raw(ours.associated), theirs.get::<u64>(0x180));
        for marker in 0..33 {
            let enabled =
                game().function::<unsafe extern "win64" fn(usize, u32) -> bool>(IS_ENABLED)(theirs.address, marker);
            assert_eq!(ours.is_marker_enabled(marker as usize), enabled);
        }
        let markers = ours.markers.iter().map(|marker| {
            (marker.position.map(f32::to_bits), raw(marker.keyword), marker.heading.to_bits(), marker.entries)
        });
        let game_markers = theirs.array::<([u32; 4], u64, u32, u32)>(0x188).into_iter();
        let game_markers =
            game_markers.map(|([x, y, z, _], keyword, heading, entries)| ([x, y, z], keyword, heading, entries));
        assert_eq!(markers.collect::<Vec<_>>(), game_markers.collect::<Vec<_>>());
        let container = game().function::<unsafe extern "win64" fn(usize) -> usize>(CONTAINER)(theirs.address);
        if container == 0 {
            assert!(ours.contents.items.is_empty());
        } else {
            same_contents(&ours.contents, container);
        }
    }
}

/// Compares what all forms have that can stand in the world.
fn same_object<T>(ours: &Form<T>, theirs: &GameForm) {
    same_templates(&ours.templates, theirs);
    same_sound_tags(ours, theirs, 0x60);
}

/// Compares the sounds of a form with the `BGSSoundTagComponent` at this offset.
fn same_sound_tags<T>(ours: &Form<T>, theirs: &GameForm, offset: usize) {
    const SOUND_TAGS: usize = 0x1_4005_5080;

    // SAFETY: the signature is that of the original.
    let tags =
        unsafe { game().function::<unsafe extern "win64" fn(usize) -> u64>(SOUND_TAGS)(theirs.address + offset) };
    assert_eq!(raw(ours.sound_tags), tags);
}

/// Fields of things that can be used in which not every value is allowed.
const USABLE_TEXTS: [&[u8; 4]; 14] = [
    b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"ATTX", b"RNAM", b"CTDA", b"CIS1", b"CIS2",
    b"CITC", b"NVNM",
];

#[test]
#[ignore = "needs the game's executable and files"]
fn usable_things_mean_the_same() {
    make_labels();
    register_cells_and_doors();
    compare::<Activator>(&USABLE_TEXTS, &[b"MODC", b"STCP"], false, |ours, theirs| {
        same_object(ours, theirs);
        same_activator(&ours.data, theirs);
    });
    for version in [0x5b, 0x5c, 0x78, 0x79] {
        let data = field(Tag(*b"RADR"), &[1; 14]);
        let theirs = game().load_form(Activator::TAG, version, &data);
        same_activator(&read::<Activator>(version, &data, None).data, &theirs);
    }
    compare::<Flora>(&USABLE_TEXTS, &[b"MODC", b"VNAM"], false, |ours, theirs| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_activator(&data.activator, theirs);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            assert_eq!([raw(data.harvest_sound), raw(data.product)], theirs.get::<[u64; 2]>(0x150));
            assert_eq!(data.chances, theirs.get::<[u8; 4]>(0x160));
        }
    });

    let same_furniture_form = |ours: &Form<Furniture>, theirs: &GameForm| {
        same_object(ours, theirs);
        same_furniture(&ours.data, theirs);
    };
    let templates = [b"OBTE", b"OBTS", b"OBTF", b"STOP", b"COCT", b"ENAM"];
    compare(&[&USABLE_TEXTS[..], &templates].concat(), &[b"MODC", b"FNMK"], false, same_furniture_form);

    // Weapons, armor and people have more templates.
    let mut templates = Vec::new();
    each_record(
        |tag| [Tag(*b"WEAP"), Tag(*b"ARMO"), Tag(*b"NPC_")].contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).skip_while(|part| part.tag != Tag(*b"OBTE"));
            let own = [b"OBTE", b"OBTF", b"FULL", b"OBTS"].map(|&tag| Tag(tag));
            let data: Vec<_> = fields.take_while(|part| own.contains(&part.tag)).collect();
            if !data.is_empty() {
                templates.push(data.into_iter().flat_map(|part| field(part.tag, part.data)).collect::<Vec<_>>());
            }
        },
    );
    let check = |version, data: &[u8]| {
        let theirs = game().load_form(Furniture::TAG, version, data);
        same_furniture_form(&read(version, data, None), &theirs);
    };
    let end = field(Tag(*b"STOP"), &[]);
    for (place, data) in templates.iter().enumerate() {
        let data = [data, &end[..]].concat();
        check(131, &data);
        check([0x2f, 0x30, 0x31, 0x3d, 0x3e, 0x57, 0x58, 0x5a, 0x5b][place % 9], &data);
    }
    println!("{} objects with templates", templates.len());
    assert_ne!(templates.len(), 0);
    // Each kind of change, and numbers that are too large.
    let mut random = Random::new(1);
    for kind in 0..64 {
        let step = [1.234, -2.5, 400.0, 1e9, -1e30, f32::NAN, 21_474_836.0][kind as usize % 7];
        let change = [kind, kind / 8, random.number(), random.number(), random.number(), step.to_bits()];
        let head = [0u32, 1].map(u32::to_le_bytes).concat();
        let rest = [&[3, 1, 9, 2, 7, 0, 1, 1, 5, 0, 0, 0, 4, 6][..], &change.map(u32::to_le_bytes).concat()].concat();
        let data = [field(Tag(*b"OBTE"), &[1, 0, 0, 0]), field(Tag(*b"OBTS"), &[head, rest].concat()), end.clone()];
        check(131, &data.concat());
    }
    // Fields that no furniture of the owner has.
    let place: Vec<u8> = [1.5f32, 2.5, 3.5, 4.5].into_iter().flat_map(f32::to_le_bytes).collect();
    let marker = [&place[..], &[8, 0, 0, 0, 6, 0, 0, 0]].concat();
    let parts = [
        field(Tag(*b"KNAM"), &[7, 0, 0, 0]),
        field(Tag(*b"RNAM"), &place),
        field(Tag(*b"SNAM"), &marker.repeat(3)),
        field(Tag(*b"ENAM"), &[1, 0, 0, 0]),
        field(Tag(*b"ENAM"), &[5, 0, 0, 0]),
        field(Tag(*b"NAM0"), &[3, 0, 0, 0]),
        field(Tag(*b"NAM0"), &[0; 4]),
        field(Tag(*b"FNAM"), &[3, 0]),
        field(Tag(*b"ENAM"), &[0xff; 4]),
        field(Tag(*b"FNMK"), &[9, 0, 0, 0]),
    ];
    for start in 0..parts.len() {
        for end in start + 1..=parts.len() {
            let data = parts[start..end].concat();
            // Markers of older versions are shorter, which another part of the test has.
            check(131, &data);
            if !(start..end).contains(&2) {
                check(0x24, &data);
                check(0x25, &data);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn terminals_mean_the_same() {
    make_labels();
    register_cells_and_doors();
    let same_terminal = |ours: &Form<Terminal>, theirs: &GameForm| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_furniture(&data.furniture, theirs);
        assert_eq!([shown(&data.header), shown(&data.welcome)], [text(theirs, 0x1d0), text(theirs, 0x1d8)]);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            let texts = GameForm { address: theirs.get(0x1a0) };
            assert_eq!(data.texts.len(), theirs.get::<u32>(0x1b0) as usize);
            for (place, ours) in data.texts.iter().enumerate() {
                let theirs = GameForm { address: texts.address + place * 0x10 };
                assert_eq!(ours.text, text(&theirs, 0));
                same_conditions(&ours.conditions, &self::conditions(&theirs, 8));
            }
            let entries = GameForm { address: theirs.get(0x1b8) };
            assert_eq!(data.entries.len(), theirs.get::<u32>(0x1c8) as usize);
            for (place, ours) in data.entries.iter().enumerate() {
                let theirs = GameForm { address: entries.address + place * 0x28 };
                assert_eq!([&ours.text, shown(&ours.response)], [text(&theirs, 0), text(&theirs, 8)]);
                same_conditions(&ours.conditions, &self::conditions(&theirs, 0x18));
                let (flags, result) = (theirs.get::<u8>(0x22), GameForm { address: theirs.get(0x10) });
                assert_eq!((ours.id.unwrap_or(0xffff), ours.flags), (theirs.get(0x20), flags & 3));
                let shown = |offset| if result.address == 0 { String::new() } else { text(&result, offset) };
                // The lowest of these bits counts.
                let kind = flags & 0x3c & (flags & 0x3c).wrapping_neg();
                match &ours.result {
                    MenuResult::Open(link) => {
                        assert!([4, 0x20].contains(&kind));
                        assert_eq!(raw(*link), result.address as u64);
                    }
                    MenuResult::Text(text) => assert_eq!((kind, text), (8, &shown(0))),
                    MenuResult::Image(path) => assert_eq!((kind, path), (0x10, &shown(8))),
                }
            }
        }
    };
    let own = [b"NAM0", b"WNAM", b"DESC", b"BTXT", b"BSIZ", b"ISIZ", b"ITXT", b"ANAM", b"UNAM", b"COCT"];
    compare(&[&USABLE_TEXTS[..], &own].concat(), &[b"MODC"], false, same_terminal);
    // Kinds of entries that no terminal of the owner has.
    for flags in 0..0x20 {
        let result = |tag: &[u8; 4], value: &[u8]| [field(Tag(*b"ANAM"), &[flags]), field(Tag(*tag), value)].concat();
        let results = [result(b"UNAM", b"Text\0"), result(b"TNAM", &[5, 0, 0, 0]), result(b"VNAM", b"Picture.dds\0")];
        for result in results.into_iter().chain([field(Tag(*b"ANAM"), &[flags]), Vec::new()]) {
            let condition = field(Tag(*b"CTDA"), &[0; 32]);
            let head = [&condition[..], &result, &field(Tag(*b"RNAM"), b"Nothing\0")].concat();
            let entry = [&field(Tag(*b"ITXT"), b"Entry\0")[..], &result, &condition].concat();
            let text = [field(Tag(*b"BTXT"), b"Body\0"), condition].concat();
            let data = [&head[..], &entry, &text, &entry].concat();
            let theirs = game().load_form(Terminal::TAG, 131, &data);
            same_terminal(&read(131, &data, None), &theirs);
        }
    }
}

/// The places in one of the original's classes of what weapons and armor have in common.
struct EquipmentPlaces {
    description: usize,
    destructible: usize,
    keywords: usize,
    sounds: usize,
    slot: usize,
    enchantment: usize,
    block: usize,
    naming_rules: usize,
    attach_points: usize,
    damage_types: usize,
    properties: usize,
}

/// Compares what weapons and armor have in common.
fn same_equipment(ours: &Equipment, theirs: &GameForm, places: &EquipmentPlaces) {
    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_destructible(&ours.destructible, theirs, places.destructible);
    same_keywords(&ours.keywords, theirs, places.keywords);
    same_properties(&ours.properties, theirs, places.properties);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        // The game keeps where a description is in the file, not the text.
        assert_eq!(ours.description.is_some(), theirs.get::<u32>(places.description + 0xc) != 0);
        assert_eq!([raw(ours.sounds.pick_up), raw(ours.sounds.put_down)], theirs.get::<[u64; 2]>(places.sounds));
        assert_eq!([raw(ours.slot)], theirs.get::<[u64; 1]>(places.slot));
        assert_eq!([raw(ours.enchantment)], theirs.get::<[u64; 1]>(places.enchantment));
        assert_eq!(ours.enchantment_amount, theirs.get::<u16>(places.enchantment + 0xa));
        assert_eq!([raw(ours.block_impacts), raw(ours.block_material)], theirs.get::<[u64; 2]>(places.block));
        assert_eq!([raw(ours.naming_rules)], theirs.get::<[u64; 1]>(places.naming_rules));
        same_places(&ours.attach_points, ATTACH_POINT, theirs, places.attach_points + 8);
        let address = theirs.get::<usize>(places.damage_types);
        let damage = if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) };
        let damage: Vec<_> = damage.into_iter().map(|[link, _, amount, _]| (link, amount)).collect();
        assert_eq!(ours.damage_types.iter().map(|(link, amount)| (link.id.0, *amount)).collect::<Vec<_>>(), damage);
    }
}

/// Compares a weapon.
fn same_weapon(ours: &Form<Weapon>, theirs: &GameForm) {
    const PLACES: EquipmentPlaces = EquipmentPlaces {
        description: 0x170,
        destructible: 0xe0,
        keywords: 0x150,
        sounds: 0x128,
        slot: 0xf8,
        enchantment: 0xd0,
        block: 0x140,
        naming_rules: 0x190,
        attach_points: 0x2e8,
        damage_types: 0x198 + 0xb0,
        properties: 0x198 + 0xb8,
    };
    const MELEE_SPEED: usize = 0x1_4034_d280;

    same_object(ours, theirs);
    let data = &ours.data;
    same_equipment(&data.equipment, theirs, &PLACES);
    same_swapped_model(&data.model, theirs, 0x78);
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        let first_person = theirs.get::<usize>(0x2d0);
        assert_eq!(data.first_person_model.is_some(), first_person != 0);
        if let Some(model) = &data.first_person_model {
            same_swapped_model(model, &GameForm { address: first_person }, 0);
        }
        assert_eq!([raw(data.base), raw(data.built_in_part)], theirs.get::<[u64; 2]>(0x2d8));
        let speed = game().function::<unsafe extern "win64" fn(usize) -> u32>(MELEE_SPEED)(theirs.address);
        assert_eq!(data.melee_speed, speed);

        let theirs = GameForm { address: theirs.address + 0x198 };
        let WeaponSounds { attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip } =
            data.noises;
        let sounds = [attack, attack_of_player, attack_loop, attack_fails, idle, equip, unequip, fast_equip];
        assert_eq!(sounds.map(raw), theirs.get::<[u64; 8]>(0x10));
        let WeaponStats { ammo, speed, reload_speed, reach, range, attack_delay, wear_factor, .. } = data.stats;
        let WeaponStats { out_of_range_factor, hit_behavior, skill, resistance, flags, capacity, .. } = data.stats;
        let WeaponStats { kind, secondary_damage, weight, price, damage, loudness, accuracy_bonus, .. } = data.stats;
        let WeaponStats { attack_seconds, rank, action_points, full_power_seconds, least_power, stagger, .. } =
            data.stats;
        let links = [raw(data.impacts), raw(data.ammo_for_others), raw(ammo)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x58));
        assert_eq!([raw(data.critical_effect)], theirs.get::<[u64; 1]>(0x78));
        assert_eq!([raw(data.aim), raw(data.zoom)], theirs.get::<[u64; 2]>(0x88));
        let numbers = [
            [attack_seconds, reload_speed, speed, reach, range[0], range[1]],
            [attack_delay, wear_factor, out_of_range_factor, secondary_damage, data.critical_charge_bonus, weight],
        ];
        assert_eq!(numbers.map(|row| row.map(f32::to_bits)), theirs.get::<[[u32; 6]; 2]>(0xc0));
        let numbers = [action_points, full_power_seconds, least_power];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 3]>(0xf4));
        assert_eq!(data.critical_factor.to_bits(), theirs.get::<u32>(0x104));
        assert_eq!([stagger, price, flags, loudness, hit_behavior], theirs.get::<[u32; 5]>(0x108));
        assert_eq!([raw(skill), raw(resistance)], theirs.get::<[u64; 2]>(0x120));
        assert_eq!([capacity, damage, rank], theirs.get::<[u16; 3]>(0x130));
        let kind = kind.map_or(-1, |kind| kind as i8);
        assert_eq!((accuracy_bonus, kind), (theirs.get(0x136), theirs.get(0x137)));

        let address = theirs.get::<usize>(0x98);
        let Some(shooting) = data.shooting else { return assert_eq!(address, 0) };
        let theirs = GameForm { address };
        let Shooting { shot_seconds, rumble, rumble_seconds, reload_seconds, bolt_seconds, .. } = shooting;
        let Shooting { aim_seconds, projectiles, projectile, rumble_pattern, rumble_period, .. } = shooting;
        assert_eq!([raw(projectile)], theirs.get::<[u64; 1]>(0));
        let seconds = [rumble_seconds, reload_seconds, bolt_seconds, aim_seconds];
        let numbers = [shot_seconds, rumble[0], rumble[1], seconds[0], seconds[1], seconds[2], seconds[3]];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 7]>(8));
        assert_eq!([rumble_period, rumble_pattern], theirs.get::<[u32; 2]>(0x24));
        assert_eq!(projectiles, theirs.get::<u8>(0x2c));
    }
}

/// Compares armor.
fn same_armor(ours: &Form<Armor>, theirs: &GameForm) {
    const PLACES: EquipmentPlaces = EquipmentPlaces {
        description: 0x228,
        destructible: 0xa0,
        keywords: 0x208,
        sounds: 0xb8,
        slot: 0x1d8,
        enchantment: 0x90,
        block: 0x1f8,
        naming_rules: 0x248,
        attach_points: 0x2c8,
        damage_types: 0x280,
        properties: 0x288,
    };

    same_object(ours, theirs);
    let data = &ours.data;
    same_equipment(&data.equipment, theirs, &PLACES);
    same_swapped_model(&data.models[0], theirs, 0xd0);
    same_swapped_model(&data.models[1], theirs, 0x110);
    same_model(&data.constraint_model, theirs, 0x1a0);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x80));
        assert_eq!(data.body_parts, theirs.get::<u32>(0x1e8));
        assert_eq!([raw(data.base)], theirs.get::<[u64; 1]>(0x2c0));
        assert_eq!([data.weight.to_bits()], theirs.get::<[u32; 1]>(0x290));
        assert_eq!([data.price, data.health, data.stagger], theirs.get::<[u32; 3]>(0x298));
        assert_eq!([data.rating, data.index], theirs.get::<[u16; 2]>(0x2a4));
        let worn = theirs.array::<(u16, u64)>(0x2a8);
        let ours: Vec<_> = data.worn.iter().map(|worn| (worn.index, raw(worn.model))).collect();
        assert_eq!(ours, worn);
    }
}

/// Compares what armor looks like on a body.
fn same_armor_model(ours: &Form<ArmorModel>, theirs: &GameForm) {
    let data = &ours.data;
    for (place, model) in data.models.iter().enumerate() {
        same_swapped_model(model, theirs, 0x50 + place * 0x40);
    }
    for (place, model) in data.first_person_models.iter().enumerate() {
        same_swapped_model(model, theirs, 0x150 + place * 0x40);
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x28));
        assert_eq!(data.body_parts, theirs.get::<u32>(0x38));
        assert_eq!([data.priorities, data.weights], theirs.get::<[[u8; 2]; 2]>(0x40));
        assert_eq!((data.loudness, data.weapon_distance.to_bits()), (theirs.get(0x46), theirs.get(0x48)));
        assert_eq!(data.skins.map(raw), theirs.get::<[u64; 2]>(0x1d0));
        assert_eq!(data.skin_swaps.map(raw), theirs.get::<[u64; 2]>(0x1e0));
        assert_eq!(raw_all(&data.other_races), theirs.array::<u64>(0x1f0));
        assert_eq!([raw(data.footsteps), raw(data.art)], theirs.get::<[u64; 2]>(0x208));
        for (place, scales) in data.bone_scales.iter().enumerate() {
            let map = GameForm { address: theirs.get(0x218 + place * 8) };
            let count = if map.address == 0 { 0 } else { map.get::<u32>(0xc) as usize };
            let entries = (0..count).map(|place| GameForm { address: map.get::<usize>(0x28) + place * 0x20 });
            let used = entries.filter(|entry| entry.get::<usize>(0x18) != 0);
            // The game keeps the letters as they were when it first saw the name.
            let mut game_scales: Vec<_> =
                used.map(|entry| (text(&entry, 0).to_lowercase(), entry.get::<[u32; 3]>(8))).collect();
            game_scales.sort();
            let mut scales: Vec<_> =
                scales.iter().map(|(bone, scale)| (bone.to_lowercase(), scale.map(f32::to_bits))).collect();
            scales.sort();
            assert_eq!(scales, game_scales);
        }
    }
}

/// Fields of weapons and armor in which not every value is allowed.
const EQUIPMENT_TEXTS: [&[u8; 4]; 19] = [
    b"FULL", b"DESC", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"MODL", b"MODT", b"MOD2", b"MO2T", b"MOD4", b"MO4T",
    b"BMCT", b"OBTE", b"OBTS", b"OBTF", b"STOP", b"MOD3", b"MO3T",
];

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_mean_the_same() {
    make_labels();
    let rare = [b"CNAM", b"SNAM", b"XNAM", b"NAM7", b"NAM8", b"NAM9", b"TNAM", b"VNAM", b"MASE", b"NNAM", b"BAMT"];
    let rare = [&rare[..], &[b"STCP", b"MODC", b"EAMT"]].concat();
    compare(&EQUIPMENT_TEXTS, &rare, false, same_weapon);
    let mut random = Random::new(1);
    for round in 0..2000 {
        // All versions that the port reads.
        let version = 0x4e + (round % 54) as u16;
        let numbers: Vec<u8> = (0..34).flat_map(|_| random.number().to_le_bytes()).collect();
        let mut stats = numbers[..size_in_version(Weapon::TAG, Tag(*b"DNAM"), version, 0).unwrap()].to_vec();
        // Its kind, of which there are few.
        stats[if version < 0x57 { 58 } else { 54 }] = (round % 20) as u8;
        let parts = [
            field(Tag(*b"DNAM"), &stats),
            field(Tag(*b"VNAM"), &(round % 9_u32).to_le_bytes()),
            field(Tag(*b"UNAM"), &numbers[..4]),
            field(Tag(*b"AVMG"), &numbers[..24]),
            field(Tag(*b"DAMA"), &numbers[..32]),
            field(Tag(*b"MOD4"), b"Weapon.nif\0"),
            field(Tag(*b"MO4S"), &numbers[4..8]),
            field(Tag(*b"MO4C"), &numbers[8..12]),
        ];
        let data = parts[random.below(8) as usize..].concat();
        let theirs = game().load_form(Weapon::TAG, version, &data);
        same_weapon(&read(version, &data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn armor_means_the_same() {
    make_labels();
    let texts = [&EQUIPMENT_TEXTS[..18], &[b"MO3T"]].concat();
    let texts: Vec<_> = texts.into_iter().filter(|tag| **tag != *b"MODL").collect();
    let rare = [b"TNAM", b"EAMT", b"BAMT", b"ETYP", b"STCP", b"MO2C", b"MO4C", b"MO2S", b"MO4S", b"BMDT"];
    compare(&texts, &rare, false, same_armor);
    // Ratings of versions right before and after a change, and numbers of models that are too short.
    for version in [67, 68] {
        let numbers = [field(Tag(*b"FNAM"), &[0x34, 0x12, 5, 0]), field(Tag(*b"INDX"), &[7, 0])].concat();
        let models =
            [field(Tag(*b"MODL"), &[1, 0, 0, 0]), field(Tag(*b"INDX"), &[]), field(Tag(*b"MODL"), &[2, 0, 0, 0])];
        let data = [numbers, models.concat()].concat();
        let theirs = game().load_form(Armor::TAG, version, &data);
        same_armor(&read(version, &data, None), &theirs);
    }
    let texts = [b"MOD2", b"MO2T", b"MOD3", b"MO3T", b"MOD4", b"MO4T", b"MOD5", b"MO5T", b"BSMP", b"BSMB"];
    let rare = [b"NAM0", b"NAM1", b"NAM2", b"NAM3", b"MO2C", b"MO3C", b"MO4C", b"MO5C", b"MO2S", b"MO3S", b"MO4S"];
    let rare = [&rare[..], &[b"MO5S"]].concat();
    compare(&texts, &rare, false, same_armor_model);
    let bone = |name: &[u8], scale: [f32; 3]| {
        let scale: Vec<u8> = scale.into_iter().flat_map(f32::to_le_bytes).collect();
        [field(Tag(*b"BSMB"), name), field(Tag(*b"BSMS"), &scale)].concat()
    };
    let bones = [bone(b"Head\0", [1.0, 2.0, 3.0]), bone(b"Arm\0", [4.0; 3]), bone(b"HEAD\0", [5.0; 3])].concat();
    let old = field(Tag(*b"DATA"), &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    let models = [2, 3, 4, 5].map(|place| field(Tag([b'M', b'O', b'0' + place, b'F']), &[place]));
    let sex = |sex: u32| field(Tag(*b"BSMP"), &sex.to_le_bytes());
    let data = [&bones[..], &sex(1), &bones, &old, &sex(0), &bone(b"Leg\0", [6.0; 3]), &models.concat()].concat();
    let theirs = game().load_form(ArmorModel::TAG, 131, &data);
    same_armor_model(&read(131, &data, None), &theirs);
}

/// Compares a part.
fn same_part(ours: &Form<Part>, theirs: &GameForm) {
    const GROUP: usize = 0x1_4004_6ed0;
    const LOOSE_ITEM: usize = 0x1_402f_1dd0;
    const ASSOCIATIONS: usize = 0x1_402f_3730;
    const TYPE: usize = 0x1_4015_37f0;

    let data = &ours.data;
    assert_eq!(shown(&data.title), text(theirs, 0x28));
    same_swapped_model(&data.model, theirs, 0x48);
    same_modifications(&data.modifications, &GameForm { address: theirs.address + 0x88 });
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0xa0);
    same_places(&data.fits, 4, theirs, 0xb0);
    // SAFETY: the places and types are those of the original's classes, and the signatures those of its functions.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x30 + 0xc) != 0);
        same_place(data.attach_point, ATTACH_POINT, theirs.get(0xc0));
        let target = data.target.unwrap_or(Tag(*b"NONE"));
        let target = game().function::<unsafe extern "win64" fn(u32) -> u32>(TYPE)(u32::from_le_bytes(target.0));
        let numbers = [target as u8, data.max_rank, data.more_levels_per_tier, data.priority as u8];
        assert_eq!(numbers, theirs.get::<[u8; 4]>(0xc2));
        let flags = u8::from(data.is_optional) | u8::from(data.is_exclusive) << 1;
        assert_eq!(flags, theirs.get::<u8>(0xc6));

        let find = |address| game().function::<unsafe extern "win64" fn(usize) -> usize>(address)(theirs.address);
        assert_eq!(raw(data.loose_item), find(LOOSE_ITEM) as u64);
        let associations = find(ASSOCIATIONS);
        if associations == 0 {
            assert!(data.associations.is_empty());
        } else {
            same_places(&data.associations, 5, &GameForm { address: associations }, 0);
        }
        let labels = LABELS.with_borrow(|labels| {
            let labels = labels.as_ref().unwrap().iter();
            labels.map(|(&id, label)| (id, label.as_ptr().addr())).collect::<Vec<_>>()
        });
        for &(link, group) in &data.attach_point_groups {
            let label = labels.iter().find(|(id, _)| *id == link.id.0 & 0xff_ffff).unwrap().1;
            let find = game().function::<unsafe extern "win64" fn(usize, usize) -> u32>(GROUP);
            assert_eq!(find(theirs.address + 0x98, label), group);
        }
    }
}

/// Compares the rules for a name.
fn same_naming_rules(ours: &Form<NamingRules>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(ours.data.object_type, theirs.get::<u32>(0x20));
        for place in 0..10 {
            let game_rules = GameForm { address: theirs.get(0x28 + place * 0x18) };
            let count = theirs.get::<u32>(0x28 + place * 0x18 + 0x10) as usize;
            let rules = ours.data.sets.get(place).map_or(&[][..], |rules| rules);
            assert_eq!(rules.len(), count);
            for (at, ours) in rules.iter().enumerate() {
                let theirs = GameForm { address: game_rules.address + at * 0x38 };
                assert_eq!(ours.text, text(&theirs, 0));
                same_keywords(&ours.keywords, &theirs, 8);
                let property = theirs.get::<u8>(0x2c);
                assert_eq!(ours.property.map_or(0xff, |rule| rule.property), property);
                if let Some(rule) = ours.property {
                    assert_eq!((rule.value.to_bits(), rule.comparison), (theirs.get(0x28), theirs.get(0x2d)));
                }
                assert_eq!(ours.order, theirs.get::<u16>(0x2e));
            }
        }
    }
}

/// Compares a recipe.
fn same_recipe(ours: &Form<Recipe>, theirs: &GameForm) {
    const ART: usize = 0x1_402e_7e30;

    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x28));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x38 + 0xc) != 0);
        let address = theirs.get::<usize>(0x50);
        let ingredients = if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) };
        let ingredients: Vec<_> = ingredients.into_iter().map(|[link, _, count, _]| (link, count)).collect();
        assert_eq!(data.ingredients.iter().map(|(link, n)| (link.id.0, *n)).collect::<Vec<_>>(), ingredients);
        same_conditions(&data.conditions, &conditions(theirs, 0x58));
        assert_eq!([raw(data.product), raw(data.workbench)], theirs.get::<[u64; 2]>(0x60));
        assert_eq!([data.count, data.priority], theirs.get::<[u16; 2]>(0x70));
        same_places(&data.categories, 9, theirs, 0x78);
        let art = game().function::<unsafe extern "win64" fn(usize) -> u64>(ART)(theirs.address);
        assert_eq!(raw(data.art), art);
    }
}

/// Compares ammunition.
fn same_ammo(ours: &Form<Ammo>, theirs: &GameForm) {
    same_object(ours, theirs);
    let Ammo { item, description, short_title, projectile, flags, damage, health, casing } = &ours.data;
    assert_eq!([shown(&item.title), shown(short_title)], [text(theirs, 0x70), text(theirs, 0x178)]);
    same_swapped_model(&item.model, theirs, 0x78);
    same_destructible(&item.destructible, theirs, 0xf0);
    same_keywords(&item.keywords, theirs, 0x130);
    same_model(casing, theirs, 0x180);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((item.worth.price, item.worth.weight.to_bits()), (theirs.get(0xe8), theirs.get(0x158)));
        assert_eq!([raw(item.sounds.pick_up), raw(item.sounds.put_down)], theirs.get::<[u64; 2]>(0x108));
        assert_eq!(description.is_some(), theirs.get::<u32>(0x118 + 0xc) != 0);
        assert_eq!([raw(*projectile)], theirs.get::<[u64; 1]>(0x160));
        assert_eq!((*health, *flags, damage.to_bits()), (theirs.get(0x168), theirs.get(0x16c), theirs.get(0x170)));
    }
}

/// Writes the main field of a part as an older version has it, with other numbers and places in groups.
fn older_part(data: &[u8], version: u16, random: &mut Random) -> Vec<u8> {
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut old = data[..14].to_vec();
    old[8] = random.below(4) as u8;
    old[9] = random.below(4) as u8;
    if version >= 0x5a {
        old.push(random.below(256) as u8);
    }
    if version >= 0x6b {
        old.push(random.below(256) as u8);
    }
    let points = number(20);
    old.extend(&data[16..24 + points * 4]);
    let groups = 24 + points * 4;
    let lists = groups + 4 + number(groups) * 8;
    // Some of the labels, some of them twice, with small numbers or none.
    let count = random.below(6);
    old.extend(count.to_le_bytes());
    for _ in 0..count {
        old.extend([0x100 + random.below(4), random.below(3)].map(u32::to_le_bytes).concat());
    }
    let changes = lists + number(0) * 7;
    old.extend(&data[lists..changes]);
    for change in data[changes..].as_chunks::<24>().0 {
        old.extend(&change[..if version >= 0x58 { 24 } else { 20 }]);
    }
    old
}

#[test]
#[ignore = "needs the game's executable and files"]
fn parts_and_ammo_mean_the_same() {
    make_labels();
    let texts = [b"FULL", b"DESC", b"MODL", b"MODT", b"DATA"];
    compare(&texts, &[b"MODC", b"ANAM", b"PNAM"], false, same_part);
    let mut random = Random::new(1);
    let mut groups = 0;
    each_record(
        |tag| tag == Part::TAG,
        |record| {
            let data = record.data().unwrap();
            let main = Fields::new(&data).map(Result::unwrap).find(|part| part.tag == Tag(*b"DATA")).unwrap();
            let version = 0x3f + random.below(131 - 0x3e) as u16;
            let main = older_part(main.data, version, &mut random);
            let data = [field(Tag(*b"DATA"), &main), field(Tag(*b"NAM1"), &[random.below(256) as u8])].concat();
            let ours: Form<Part> = read(version, &data, None);
            groups += ours.data.attach_point_groups.len();
            let theirs = game().load_form(Part::TAG, version, &data);
            same_part(&ours, &theirs);
        },
    );
    println!("{groups} places in groups");
    let texts = [b"FULL", b"DESC", b"MODL", b"MODT", b"ONAM", b"NAM1", b"NAM2", b"KSIZ"];
    compare(&texts, &[b"MODC", b"STCP"], false, same_ammo);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn names_and_recipes_mean_the_same() {
    make_labels();
    // The game makes room for as many rules as `VNAM` says, however many that are.
    compare(&[b"WNAM", b"KSIZ", b"VNAM"], &[], false, same_naming_rules);
    // Rules without a set, for properties, and in more sets than there is room for.
    let rule = |place: u8| {
        let parts = [
            field(Tag(*b"WNAM"), b"Name\0"),
            field(Tag(*b"XNAM"), &[1, 2, 3, 4, [place, 0, 0xff][usize::from(place) % 3], 6]),
        ];
        let more = [field(Tag(*b"XNAM"), &[7; 5]), field(Tag(*b"YNAM"), &[place, 1])];
        [parts, more].concat()[..usize::from(place) % 5].concat()
    };
    let sets = (0..13).map(|place| [field(Tag(*b"VNAM"), &[1, 0, 0, 0]), rule(place), rule(place + 3)].concat());
    let sets: Vec<_> = sets.filter(|set| set.windows(4).any(|tag| tag == b"WNAM")).collect();
    let data = [rule(4), sets.concat(), rule(4)].concat();
    let theirs = game().load_form(NamingRules::TAG, 131, &data);
    same_naming_rules(&read(131, &data, None), &theirs);
    compare(&[b"DESC", b"CTDA", b"CIS1", b"CIS2"], &[], false, same_recipe);
}

/// Lets the game find effects of magic for the numbers that magic has as effects.
fn make_effects() {
    make_labels();
    let effect = game().load_form(MagicEffect::TAG, 131, &[]);
    let types = [MagicEffect::TAG, Spell::TAG, Enchantment::TAG, Ingestible::TAG, Ingredient::TAG];
    each_record(
        |tag| types.contains(&tag),
        |record| {
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap);
            let effects = fields.filter(|part| [Tag(*b"EFID"), Tag(*b"ESCE")].contains(&part.tag));
            let numbers = effects.map(|part| u32::from_le_bytes(part.data.try_into().unwrap()) & 0xff_ffff);
            let numbers = numbers.map(|number| (number, GameForm { address: effect.address }));
            OTHERS.with_borrow_mut(|others| others.extend(numbers));
        },
    );
}

/// The number of a choice, or nothing if it has no meaning.
fn choice(number: u32, count: u32) -> Option<u32> {
    Some(number).filter(|&number| number < count)
}

/// The number of a form at an address in the game.
///
/// # Safety
///
/// There must be a form.
unsafe fn number_at(address: usize) -> u32 {
    // SAFETY: all forms have their number there.
    unsafe { GameForm { address }.get(0x14) }
}

/// Compares an effect of magic.
fn same_magic_effect(ours: &Form<MagicEffect>, theirs: &GameForm) {
    let data = &ours.data;
    assert_eq!([shown(&data.title), shown(&data.description)], [text(theirs, 0x28), text(theirs, 0x198)]);
    same_keywords(&data.keywords, theirs, 0x40);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.menu_object)], theirs.get::<[u64; 1]>(0x38));
        same_conditions(&data.conditions, &conditions(theirs, 0x1a8));
        let sounds = theirs.array::<[u64; 2]>(0x180).into_iter().map(|[event, sound]| (event as u32, sound));
        let our_sounds = data.sounds.iter().map(|&(event, sound)| (event, raw(sound)));
        assert_eq!(our_sounds.collect::<Vec<_>>(), sounds.collect::<Vec<_>>());
        let next = |node: &(usize, usize)| (node.1 != 0).then(|| GameForm { address: node.1 }.get(0));
        let counters = std::iter::successors(Some(theirs.get::<(usize, usize)>(0x170)), next);
        let counters: Vec<_> = counters.filter(|node| node.0 != 0).map(|node| number_at(node.0)).collect();
        assert_eq!(data.counters.iter().map(|link| link.id.0 & 0xff_ffff).collect::<Vec<_>>(), counters);

        let theirs = GameForm { address: theirs.address + 0x70 };
        assert_eq!((data.flags, data.base_cost.to_bits()), (theirs.get(0), theirs.get(4)));
        let links = [raw(data.associated), raw(data.skill), raw(data.resistance)];
        assert_eq!(links, theirs.get::<[u64; 3]>(8));
        assert_eq!((raw(data.light), data.taper_weight.to_bits()), (theirs.get(0x28), theirs.get(0x30)));
        assert_eq!([raw(data.hit_shader), raw(data.enchantment_shader)], theirs.get::<[u64; 2]>(0x38));
        assert_eq!([data.least_skill, data.spellmaking_area], theirs.get::<[u32; 2]>(0x48));
        let numbers = [data.spellmaking_seconds, data.taper_curve, data.taper_seconds, data.second_value_weight];
        assert_eq!(numbers.map(f32::to_bits), theirs.get::<[u32; 4]>(0x50));
        assert_eq!(data.archetype.map(|kind| kind as u32), choice(theirs.get(0x60), 50));
        let links = [raw(data.value), raw(data.projectile), raw(data.explosion)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x68));
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0x80), 3));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0x84), 5));
        let links = [raw(data.second_value), raw(data.casting_art), raw(data.hit_art), raw(data.impacts)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x88));
        assert_eq!((data.skill_factor.to_bits(), raw(data.dual_cast)), (theirs.get(0xa8), theirs.get(0xb0)));
        assert_eq!(data.dual_cast_scale.to_bits(), theirs.get::<u32>(0xb8));
        let links = [raw(data.enchantment_art), raw(data.hit_visuals), raw(data.enchantment_visuals)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0xc0));
        assert_eq!([raw(data.equip_ability), raw(data.image), raw(data.perk)], theirs.get::<[u64; 3]>(0xd8));
        let numbers = [data.loudness, data.ai_score.to_bits(), data.ai_delay.to_bits()];
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0xf0));
    }
}

/// Compares what all kinds of magic have.
fn same_magic(ours: &Magic, theirs: &GameForm) {
    assert_eq!(shown(&ours.title), text(theirs, 0x70));
    same_keywords(&ours.keywords, theirs, 0x78);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let effects = theirs.array::<usize>(0x98);
        assert_eq!(ours.effects.len(), effects.len());
        for (ours, address) in ours.effects.iter().zip(effects) {
            let theirs = GameForm { address };
            assert_eq!([ours.magnitude.to_bits(), ours.area, ours.duration], theirs.get::<[u32; 3]>(0));
            assert_eq!(ours.effect.id.0 & 0xff_ffff, number_at(theirs.get(0x10)));
            same_conditions(&ours.conditions, &conditions(&theirs, 0x20));
        }
    }
}

/// Compares a spell.
fn same_spell(ours: &Form<Spell>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0xd8));
        assert_eq!([raw(data.menu_object)], theirs.get::<[u64; 1]>(0xe8));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0xf0 + 0xc) != 0);
        assert_eq!((data.cost, data.flags), (theirs.get(0x108), theirs.get(0x10c)));
        assert_eq!(data.kind.map(|kind| kind as u32), choice(theirs.get(0x110), 14));
        assert_eq!(data.charge_seconds.to_bits(), theirs.get::<u32>(0x114));
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0x118), 3));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0x11c), 5));
        assert_eq!([data.cast_seconds, data.range].map(f32::to_bits), theirs.get::<[u32; 2]>(0x120));
        assert_eq!([raw(data.perk)], theirs.get::<[u64; 1]>(0x128));
    }
}

/// Compares an enchantment.
fn same_enchantment(ours: &Form<Enchantment>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((data.cost, data.flags), (theirs.get(0xd0), theirs.get(0xd4)));
        assert_eq!(data.casting.map(|casting| casting as u32), choice(theirs.get(0xd8), 3));
        assert_eq!(data.amount, theirs.get::<i32>(0xdc));
        assert_eq!(data.delivery.map(|delivery| delivery as u32), choice(theirs.get(0xe0), 5));
        assert_eq!(data.kind.map(|kind| kind as u32), choice(theirs.get(0xe4), 14));
        assert_eq!(data.charge_seconds.to_bits(), theirs.get::<u32>(0xe8));
        assert_eq!([raw(data.base), raw(data.fits)], theirs.get::<[u64; 2]>(0xf0));
    }
}

/// Compares food or a drug.
fn same_ingestible(ours: &Form<Ingestible>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    same_swapped_model(&data.model, theirs, 0xd0);
    same_destructible(&data.destructible, theirs, 0x158);
    assert_eq!(shown(&data.addiction_title), text(theirs, 0x1c8));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.weight.to_bits(), theirs.get::<u32>(0x140));
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0x150));
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x170));
        assert_eq!([raw(data.crafting_sound)], theirs.get::<[u64; 1]>(0x188));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x190 + 0xc) != 0);
        assert_eq!((data.price, data.flags), (theirs.get(0x1a8), theirs.get(0x1ac)));
        assert_eq!([raw(data.addiction)], theirs.get::<[u64; 1]>(0x1b0));
        assert_eq!(data.addiction_chance.to_bits(), theirs.get::<u32>(0x1b8));
        assert_eq!([raw(data.use_sound)], theirs.get::<[u64; 1]>(0x1c0));
    }
}

/// Compares an ingredient.
fn same_ingredient(ours: &Form<Ingredient>, theirs: &GameForm) {
    let data = &ours.data;
    same_object(ours, theirs);
    same_magic(&data.magic, theirs);
    same_swapped_model(&data.model, theirs, 0xd0);
    same_destructible(&data.destructible, theirs, 0x140);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((data.worth.price, data.worth.weight.to_bits()), (theirs.get(0x170), theirs.get(0x128)));
        assert_eq!([raw(data.slot)], theirs.get::<[u64; 1]>(0x138));
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x158));
        assert_eq!((data.cost, data.flags), (theirs.get(0x178), theirs.get(0x17c)));
    }
}

/// Fields of magic in which not every value is allowed.
const MAGIC_TEXTS: [&[u8; 4]; 12] =
    [b"FULL", b"DESC", b"DNAM", b"KSIZ", b"KWDA", b"EFID", b"CTDA", b"CIS1", b"CIS2", b"ESCE", b"MODL", b"MODT"];

#[test]
#[ignore = "needs the game's executable and files"]
fn magic_means_the_same() {
    make_effects();
    compare(&MAGIC_TEXTS, &[b"MDOB"], false, same_magic_effect);
    compare(&MAGIC_TEXTS, &[b"MDOB", b"STCP"], false, same_spell);
    compare(&MAGIC_TEXTS, &[b"STCP"], false, same_enchantment);
    compare(&MAGIC_TEXTS, &[b"ETYP", b"MODC", b"STCP"], false, same_ingestible);
    compare(&MAGIC_TEXTS, &[b"ETYP", b"MODC", b"MODS", b"STCP"], false, same_ingredient);

    // Sounds for the same event, some of them missing, and several effects that end.
    let effects = OTHERS.with_borrow(|effects| effects.keys().copied().collect::<Vec<_>>());
    let mut random = Random::new(1);
    for round in 0..200 {
        let sounds = (0..round % 7).flat_map(|_| [random.below(3), random.below(3)]).flat_map(u32::to_le_bytes);
        let mut data = field(Tag(*b"SNDD"), &sounds.collect::<Vec<_>>());
        for effect in &effects[round..][..round % 5] {
            data.extend(field(Tag(*b"ESCE"), &effect.to_le_bytes()));
        }
        let theirs = game().load_form(MagicEffect::TAG, 131, &data);
        same_magic_effect(&read(131, &data, None), &theirs);
    }
    // Nothing but the defaults.
    let theirs = [Enchantment::TAG, Ingestible::TAG, Ingredient::TAG].map(|tag| game().load_form(tag, 131, &[]));
    same_enchantment(&read(131, &[], None), &theirs[0]);
    same_ingestible(&read(131, &[], None), &theirs[1]);
    same_ingredient(&read(131, &[], None), &theirs[2]);
    // More effects than there is room for, and conditions before the first and after the last one.
    let condition = field(Tag(*b"CTDA"), &[0; 32]);
    let effect = |effect: &u32| [field(Tag(*b"EFID"), &effect.to_le_bytes()), field(Tag(*b"EFIT"), &[1; 12])].concat();
    for count in [0, 1, 254, 255, 256, 300] {
        let effects: Vec<_> = effects.iter().cycle().take(count).flat_map(effect).collect();
        let data = [&condition[..], &effects, &condition].concat();
        let theirs = game().load_form(Spell::TAG, 131, &data);
        same_spell(&read(131, &data, None), &theirs);
    }
}

/// Compares what a perk does where the game asks perks.
fn same_perk_change(ours: &PerkChange, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let [place, operation, count] = theirs.get::<[u8; 3]>(0x10);
        let our_operation = ours.operation.map(|operation| operation as u32);
        assert_eq!((ours.place, our_operation), (place, choice(operation.into(), 16)));
        assert_eq!(ours.conditions.len(), usize::from(count));
        let lists = GameForm { address: theirs.get(0x20) };
        for (index, ours) in ours.conditions.iter().enumerate() {
            same_conditions(ours, &conditions(&lists, index * 8));
        }
        let operand = GameForm { address: theirs.get(0x18) };
        let Some(ours_is) = &ours.operand else { return assert_eq!(operand.address, 0) };
        assert_eq!(ours.id, operand.get::<u16>(0x10));
        // Each kind has a function of its own that reads it.
        let functions = GameForm { address: operand.get(0) }.get::<[u64; 8]>(0);
        let reads = match ours_is {
            Operand::Number(number) => {
                assert_eq!(number.to_bits(), operand.get::<u32>(0x18));
                0x1_4056_2380
            }
            Operand::Range(from, to) => {
                assert_eq!([from, to].map(|number| number.to_bits()), operand.get::<[u32; 2]>(0x18));
                0x1_4056_2490
            }
            Operand::Items(items) => {
                assert_eq!([raw(*items)], operand.get::<[u64; 1]>(0x18));
                0x1_4056_2650
            }
            Operand::Choice { title, spell, flags } => {
                assert_eq!(shown(title), text(&operand, 0x18));
                assert_eq!((raw(*spell), *flags), (operand.get(0x20), operand.get(0x28)));
                0x1_4056_2990
            }
            Operand::Spell(spell) => {
                assert_eq!([raw(*spell)], operand.get::<[u64; 1]>(0x18));
                0x1_4056_2720
            }
            Operand::GraphVariable(name) => {
                let theirs = operand.get::<*const c_char>(0x18);
                let theirs = if theirs.is_null() { c"" } else { CStr::from_ptr(theirs) };
                assert_eq!(name.as_str(), theirs.to_str().unwrap());
                0x1_4056_2800
            }
            Operand::Text(shown_text) => {
                assert_eq!(shown(shown_text), text(&operand, 0x18));
                0x1_4056_28a0
            }
            Operand::ActorValue(value, factor) => {
                assert_eq!((raw(*value), factor.to_bits()), (operand.get(0x18), operand.get(0x20)));
                0x1_4056_2560
            }
        };
        assert!(functions.contains(&reads), "another kind");
    }
}

/// Compares a perk.
fn same_perk(ours: &Form<Perk>, theirs: &GameForm) {
    let data = &ours.data;
    assert_eq!([shown(&data.title), shown(&data.movie)], [text(theirs, 0x28), text(theirs, 0x90)]);
    same_conditions(&data.conditions, &conditions(theirs, 0x60));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x30 + 0xc) != 0);
        let [is_trait, level, ranks, is_playable, is_hidden] = theirs.get::<[u8; 5]>(0x58);
        assert_eq!((data.level, data.ranks), (level, ranks));
        let flags = [data.is_trait, data.is_playable, data.is_hidden];
        assert_eq!(flags, [is_trait, is_playable, is_hidden].map(|flag| flag != 0));
        assert_eq!([raw(data.next), raw(data.sound)], theirs.get::<[u64; 2]>(0x80));
        let entries = theirs.array::<usize>(0x68);
        assert_eq!(data.entries.len(), entries.len());
        for (ours, address) in data.entries.iter().zip(entries) {
            let theirs = GameForm { address };
            let kind = GameForm { address: theirs.get(0) }.get::<usize>(0x20);
            let kind = game().function::<extern "win64" fn(usize) -> u32>(kind)(address);
            assert_eq!([ours.rank, ours.priority], theirs.get::<[u8; 2]>(8));
            match &ours.effect {
                PerkEffect::Quest(quest, stage) => {
                    assert_eq!((kind, raw(*quest), *stage), (0, theirs.get(0x10), theirs.get(0x18)));
                }
                PerkEffect::Ability(ability) => assert_eq!((kind, raw(*ability)), (1, theirs.get(0x10))),
                PerkEffect::Change(change) => {
                    assert_eq!(kind, 2);
                    same_perk_change(change, &theirs);
                }
            }
        }
    }
}

/// A made-up perk as a version of the editor's format has it.
fn any_perk(version: u16, random: &mut Random) -> Vec<u8> {
    let numbers = |random: &mut Random, count: usize| (0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>();
    let condition = |random: &mut Random| {
        let mut value = [0; 32];
        value[4..8].copy_from_slice(&random.number().to_le_bytes());
        field(Tag(*b"CTDA"), &value)
    };
    let mut data = Vec::new();
    if random.below(4) != 0 {
        let size = 3 + random.below(3) as usize;
        data.extend(field(Tag(*b"DATA"), &numbers(random, size)));
    }
    if random.below(2) == 0 {
        data.extend(condition(random));
    }
    let count = random.below(12);
    for index in 0..count {
        let kind = random.below(3) as u8;
        data.extend(field(Tag(*b"PRKE"), &[kind, random.below(3) as u8, random.below(3) as u8]));
        match kind {
            0 => data.extend(field(Tag(*b"DATA"), &numbers(random, 6))),
            1 => data.extend(field(Tag(*b"DATA"), &numbers(random, 4))),
            _ => {
                let lists = random.below(4) as u8;
                data.extend(field(Tag(*b"DATA"), &[random.below(158) as u8, random.below(18) as u8, lists]));
                for _ in 0..if lists > 0 { random.below(4) } else { 0 } {
                    if random.below(3) != 0 {
                        data.extend(field(Tag(*b"PRKC"), &[random.below(lists.into()) as u8]));
                    }
                    data.extend(condition(random));
                }
                let operand = random.below(9) as u8;
                if operand != 0 {
                    data.extend(field(Tag(*b"EPFT"), &[operand]));
                    if random.below(2) == 0 {
                        data.extend(field(Tag(*b"EPFB"), &numbers(random, 2)));
                    }
                    if operand == 4 {
                        data.extend(field(Tag(*b"EPF2"), b"Open\0"));
                        let size = size_in_version(Perk::TAG, Tag(*b"EPF3"), version, 0).unwrap();
                        data.extend(field(Tag(*b"EPF3"), &numbers(random, size)));
                    }
                    let value = match operand {
                        2 | 8 => numbers(random, 8),
                        6 | 7 => b"bIsReady\0".to_vec(),
                        _ => numbers(random, 4),
                    };
                    if random.below(5) != 0 {
                        data.extend(field(Tag(*b"EPFD"), &value));
                    }
                }
            }
        }
        // Without this, the last one also gets what is meant for the perk.
        if index + 1 < count || random.below(4) != 0 {
            data.extend(field(Tag(*b"PRKF"), &[]));
        }
    }
    data.extend(field(Tag(*b"NNAM"), &numbers(random, 4)));
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn perks_mean_the_same() {
    make_labels();
    let texts: [&[u8; 4]; 14] = [
        b"FULL", b"DESC", b"DATA", b"PRKE", b"PRKC", b"CTDA", b"CIS1", b"CIS2", b"EPFT", b"EPFD", b"EPF2", b"FNAM",
        b"KSIZ", b"KWDA",
    ];
    compare(&texts, &[], false, same_perk);
    let mut random = Random::new(1);
    let old = game().load_form(Perk::TAG, 131, &[]);
    let mut ours = read::<Perk>(131, &[], None);
    same_perk(&ours, &old);
    for round in 0..4000 {
        let version = [20, 34, 35, 126, 127, 131][round % 6];
        let data = any_perk(version, &mut random);
        let theirs = game().load_form(Perk::TAG, version, &data);
        same_perk(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Perk::TAG, version, &data);
        same_perk(&ours, &old);
    }
}

/// Compares what all leveled lists have.
fn same_leveled(ours: &Leveled, theirs: &GameForm) {
    let theirs = GameForm { address: theirs.address + 0x68 };
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let [count, chance_of_none, flags, most] = theirs.get::<[u8; 4]>(0x29);
        assert_eq!([ours.chance_of_none, ours.flags, ours.most], [chance_of_none, flags, most]);
        assert_eq!([raw(ours.global_chance_of_none)], theirs.get::<[u64; 1]>(8));
        let special = game().function::<extern "win64" fn(usize) -> u64>(0x1_4015_b830)(theirs.address);
        assert_eq!(raw(ours.special_global), special);
        let keywords = GameForm { address: theirs.get(0x10) };
        let keywords = if keywords.address == 0 { Vec::new() } else { keywords.array::<[u64; 2]>(0) };
        let keywords: Vec<_> = keywords.into_iter().map(|[keyword, chance]| (keyword, chance as u32)).collect();
        let ours_are = ours.keywords.iter().map(|&(keyword, chance)| (raw(Some(keyword)), chance));
        assert_eq!(ours_are.collect::<Vec<_>>(), keywords);
        if ours.entries.len() > u8::MAX.into() {
            // Another test shows what the game does with so many.
            return;
        }
        assert_eq!(ours.entries.len(), usize::from(count));
        let entries = GameForm { address: theirs.get(0x18) };
        for (place, ours) in ours.entries.iter().enumerate() {
            let theirs = GameForm { address: entries.address + place * 0x18 };
            assert_eq!((raw(ours.form), ours.count, ours.level), (theirs.get(0), theirs.get(0x10), theirs.get(0x12)));
            assert_eq!(ours.chance_of_none, theirs.get::<u8>(0x14));
            let owner = GameForm { address: theirs.get(8) };
            let theirs = (owner.address != 0).then(|| (owner.get(0), owner.get(8), owner.get(0x10)));
            let ours = ours.ownership.map(|owner| (raw(owner.owner), owner.condition, owner.health.to_bits()));
            assert_eq!(ours, theirs);
        }
    }
}

/// Compares a leveled list of items.
fn same_leveled_item(ours: &Form<LeveledItem>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
    // SAFETY: the signature is that of the original.
    unsafe {
        let title = game().function::<extern "win64" fn(usize) -> *const c_char>(0x1_4031_c800)(theirs.address + 0x68);
        let title = if title.is_null() { c"" } else { CStr::from_ptr(title) };
        assert_eq!(shown(&ours.data.title), f4_formats::reader::text(title.to_bytes()));
    }
}

/// Compares a leveled list of people.
fn same_leveled_character(ours: &Form<LeveledCharacter>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
    same_swapped_model(&ours.data.model, theirs, 0x98);
}

/// Compares a leveled list of spells.
fn same_leveled_spell(ours: &Form<LeveledSpell>, theirs: &GameForm) {
    same_object(ours, theirs);
    same_leveled(&ours.data.list, theirs);
}

/// A made-up leveled list, some of whose entries have no form.
fn any_leveled(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    let count = random.below(12);
    for _ in 0..random.below(3) {
        data.extend(field(Tag(*b"LLCT"), &[(count + random.below(3)).saturating_sub(1) as u8]));
    }
    for index in 0..count {
        let form = if random.below(6) == 0 { 0 } else { 0x100 + index };
        let mut entry = Vec::new();
        entry.extend((random.below(4) as u16).to_le_bytes());
        entry.extend((random.below(4) as u16).to_le_bytes());
        entry.extend(form.to_le_bytes());
        entry.extend(random.number().to_le_bytes());
        data.extend(field(Tag(*b"LVLO"), &entry));
        for _ in 0..random.below(4).saturating_sub(1) {
            let owner: Vec<_> = (0..3).flat_map(|_| random.below(99).to_le_bytes()).collect();
            data.extend(field(Tag(*b"COED"), &owner));
        }
    }
    let globals = [Tag(*b"LVSG"), Tag(*b"LVLG")].map(|tag| (tag, random.below(3)));
    data.extend(globals.into_iter().filter(|(_, id)| *id != 0).flat_map(|(tag, id)| field(tag, &id.to_le_bytes())));
    data
}

#[test]
#[ignore = "needs the game's executable"]
fn too_many_places_of_components_do_no_harm() {
    make_labels();
    let data = [number_field(b"CVPA", &[1, 5, 2, 5]), field(Tag(*b"CDIX"), &[7, 8, 9])].concat();
    let theirs = game().load_form(MiscItem::TAG, 131, &data);
    // SAFETY: the places and types are those of the original's class.
    let order = unsafe { GameForm { address: theirs.get(0x160) }.get::<[u8; 2]>(0) };
    assert_eq!((order, read::<MiscItem>(131, &data, None).data.component_order), ([7, 0], vec![7, 8]));
}

#[test]
#[ignore = "needs the game's executable"]
fn leveled_lists_can_be_long() {
    make_labels();
    for (count, original) in [(255, 255), (256, 0), (300, 44)] {
        let entry = |form: u32| [&[1, 0, 0, 0], &form.to_le_bytes()[..], &[1, 0, 0, 0]].concat();
        let data: Vec<_> = (0..count).flat_map(|place| field(Tag(*b"LVLO"), &entry(0x100 + place))).collect();
        let theirs = game().load_form(LeveledSpell::TAG, 131, &data);
        let ours = read::<LeveledSpell>(131, &data, None).data.list.entries;
        // The game counts them in a byte, and begins anew when that is full.
        // SAFETY: the place and type are those of the original's class.
        assert_eq!((ours.len(), unsafe { theirs.get::<u8>(0x91) }), (count as usize, original));
        assert!(ours.iter().zip(0x100..).all(|(entry, form)| raw(entry.form) as u32 & 0xff_ffff == form));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn leveled_lists_mean_the_same() {
    make_labels();
    let texts: [&[u8; 4]; 4] = [b"ONAM", b"MODL", b"MODT", b"LLCT"];
    compare(&texts, &[b"STCP"], false, same_leveled_item);
    compare(&texts, &[b"MODC", b"MODS", b"STCP"], false, same_leveled_character);
    let mut random = Random::new(1);
    let old = game().load_form(LeveledSpell::TAG, 131, &[]);
    let mut ours = read::<LeveledSpell>(131, &[], None);
    same_leveled_spell(&ours, &old);
    for round in 0..2000 {
        let version = [68, 69, 93, 94, 131][round % 5];
        let data = any_leveled(&mut random);
        let theirs = game().load_form(LeveledSpell::TAG, version, &data);
        same_leveled_spell(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, LeveledSpell::TAG, version, &data);
        same_leveled_spell(&ours, &old);
        // Names, some of them empty, which do not count.
        let names = (0..random.below(4)).map(|_| if random.below(2) == 0 { &b"\0"[..] } else { b"Loot\0" });
        let data = [data, names.flat_map(|name| field(Tag(*b"ONAM"), name)).collect()].concat();
        let theirs = game().load_form(LeveledItem::TAG, version, &data);
        same_leveled_item(&read(version, &data, None), &theirs);
    }
}

/// The entries of a `BSTHashMap` in the game whose link to the next entry is at `next`.
///
/// # Safety
///
/// There must be one at the address.
unsafe fn map_entries(address: usize, next: usize) -> Vec<GameForm> {
    let map = GameForm { address };
    // SAFETY: the caller vouches for it. Only entries with a link are used.
    unsafe {
        let entries: usize = map.get(0x28);
        let count = if entries == 0 { 0 } else { map.get::<u32>(0xc) as usize };
        let all = (0..count).map(|place| GameForm { address: entries + place * (next + 8) });
        all.filter(|entry| entry.get::<usize>(next) != 0).collect()
    }
}

/// Compares attacks with the `BGSAttackDataMap` at an address, or with none.
fn same_attacks(ours: &Attacks, address: usize) {
    if address == 0 {
        return assert_eq!(*ours, Attacks::default());
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!([raw(ours.default_race)], GameForm { address }.get::<[u64; 1]>(0x40));
        let attack_of = |entry: GameForm| {
            let attack = GameForm { address: entry.get(8) };
            let data: [u32; 14] = attack.get(0x18);
            let slots: [u64; 2] = attack.get(0x50);
            (text(&attack, 0x10).to_lowercase(), data, slots)
        };
        let mut theirs: Vec<_> = map_entries(address + 0x10, 0x10).into_iter().map(attack_of).collect();
        let ours = ours.attacks.iter().map(|(name, attack)| {
            let number = f32::to_bits;
            let data = [
                number(attack.damage_factor),
                number(attack.chance),
                raw(attack.spell) as u32,
                0,
                attack.flags,
                number(attack.attack_angle),
                number(attack.strike_angle),
                attack.stagger as u32,
                raw(attack.kind) as u32,
                0,
                number(attack.knockdown),
                number(attack.recovery_seconds),
                number(attack.action_points_factor),
            ];
            (name.to_lowercase(), data, [raw(attack.weapon_slot), raw(attack.required_slot)])
        });
        let mut ours: Vec<_> = ours.collect();
        ours.sort();
        theirs.sort();
        // The last number is a gap.
        let theirs = theirs.into_iter().map(|(name, data, slots)| (name, data[..13].try_into().unwrap(), slots));
        assert_eq!(ours, theirs.collect::<Vec<_>>());
    }
}

/// Compares what a person looks like.
fn same_looks(ours: &Looks, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        let weight = ours.weight.map(f32::to_bits);
        assert_eq!((weight, ours.height.map(f32::to_bits)), (theirs.get(0x278), theirs.get(0x284)));
        let parts = GameForm { address: theirs.get(0x2d0) };
        let parts: Vec<u64> = (0..theirs.get::<u8>(0x2e8).into()).map(|place: usize| parts.get(place * 8)).collect();
        assert_eq!(raw_all(&ours.head_parts), parts);
        let head = GameForm { address: theirs.get(0x248) };
        let head = if head.address == 0 { [0; 3] } else { head.get::<[u64; 3]>(0) };
        assert_eq!([raw(ours.hair_color), raw(ours.beard_color), raw(ours.face)], head);
        assert_eq!(ours.body_tint, theirs.get::<[u8; 4]>(0x2ea));
        let map = |place, next| match theirs.get::<usize>(place) {
            0 => Vec::new(),
            address => map_entries(address, next),
        };
        let mut shapes: Vec<_> = map(0x2f8, 8).iter().map(|entry| entry.get::<[u32; 2]>(0)).collect();
        shapes.sort_unstable();
        let mut our_shapes: Vec<_> = ours.face_shapes.iter().map(|&(key, value)| [key, value.to_bits()]).collect();
        our_shapes.sort_unstable();
        assert_eq!(our_shapes, shapes);
        let mut bones: Vec<_> = map(0x2e0, 0x28).iter().map(|entry| entry.get::<[u32; 10]>(0)).collect();
        bones.sort_unstable();
        let our_bones = ours.face_bones.iter().map(|(key, shape)| {
            let numbers = [shape.position, shape.rotation, shape.scale].concat().into_iter().map(f32::to_bits);
            std::iter::once(*key).chain(numbers).collect::<Vec<_>>().try_into().unwrap()
        });
        let mut our_bones: Vec<[u32; 10]> = our_bones.collect();
        our_bones.sort_unstable();
        assert_eq!(our_bones, bones);
        let factor = game().function::<extern "win64" fn(usize) -> f32>(0x1_405b_4da0)(theirs.address);
        assert_eq!(ours.face_bones_factor.to_bits(), factor.to_bits());
        let regions = GameForm { address: theirs.get(0x2d8) };
        let regions = (regions.address != 0).then(|| regions.array::<u32>(0));
        assert_eq!(ours.body_shapes.map(|shapes| shapes.map(f32::to_bits).to_vec()), regions);
        let tints = GameForm { address: theirs.get(0x300) };
        let tints = if tints.address == 0 { Vec::new() } else { tints.array::<usize>(0) };
        assert_eq!(ours.tints.len(), tints.len());
        for (ours, address) in ours.tints.iter().zip(tints) {
            let theirs = GameForm { address };
            assert_eq!((ours.id, ours.strength), (theirs.get(0x10), theirs.get(0x12)));
            if let TintLook::Palette(color, id) = ours.look {
                assert_eq!((color, id), (theirs.get(0x18), theirs.get(0x1c)));
            }
        }
    }
}

/// Compares a person.
fn same_person(ours: &Form<Person>, theirs: &GameForm) {
    const ACTIVATE_TEXTS: usize = 0x1_4371_5398;

    let data = &ours.data;
    same_object(ours, theirs);
    assert_eq!([shown(&data.title), shown(&data.short_title)], [text(theirs, 0x128), text(theirs, 0x298)]);
    same_contents(&data.contents, theirs.address + 0xd0);
    same_destructible(&data.destructible, theirs, 0x138);
    same_keywords(&data.keywords, theirs, 0x158);
    same_properties(&data.properties, theirs, 0x1a8);
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0x228);
    same_looks(&data.looks, theirs);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_attacks(&data.attacks, theirs.get(0x180));
        let id: u32 = theirs.get(0x14);
        let texts = map_entries(ACTIVATE_TEXTS, 0x10);
        let entry = texts.into_iter().find(|entry| entry.get::<u32>(0) == id);
        assert_eq!(shown(&data.activate_text), entry.map(|entry| text(&entry, 8)).unwrap_or_default());

        let stats = &data.stats;
        assert_eq!(
            (stats.flags, stats.experience, stats.level),
            (theirs.get(0x70), theirs.get(0x74), theirs.get(0x76))
        );
        let numbers = [stats.least_level, stats.highest_level, stats.disposition, stats.from_templates];
        assert_eq!((numbers, stats.bleedout), (theirs.get(0x78), theirs.get(0x80)));
        assert_eq!([stats.health, stats.action_points], theirs.get::<[i16; 2]>(0x238));
        assert_eq!((stats.far_distance, stats.shown_weapons), (theirs.get(0x23c), theirs.get(0x23e)));

        assert_eq!([raw(data.death_items), raw(data.voice), raw(data.templates.base)], theirs.get::<[u64; 3]>(0x88));
        let parts = GameForm { address: theirs.get(0xa0) };
        let parts = (parts.address != 0).then(|| parts.get::<[u64; 13]>(0));
        assert_eq!(data.templates.parts.map(|parts| parts.map(raw)), parts);
        let legendary = [raw(data.templates.legendary_chance), raw(data.templates.legendary)];
        assert_eq!(legendary, theirs.get::<[u64; 2]>(0xa8));
        let factions = theirs.array::<(u64, i8)>(0xb8);
        let our_factions = data.factions.iter().map(|&(faction, rank)| (raw(Some(faction)), rank));
        assert_eq!(our_factions.collect::<Vec<_>>(), factions);

        let spells = GameForm { address: theirs.get(0xf0) };
        let spells: Vec<u64> = if spells.address == 0 {
            Vec::new()
        } else {
            let list = GameForm { address: spells.get(0) };
            (0..spells.get::<u32>(0x18) as usize).map(|place| list.get(place * 8)).collect()
        };
        assert_eq!(raw_all(&data.spells), spells);
        let behavior = &data.behavior;
        let bits = u32::from(behavior.aggression)
            | u32::from(behavior.confidence) << 2
            | u32::from(behavior.energy) << 5
            | u32::from(behavior.morality) << 13
            | u32::from(behavior.assistance) << 18
            | u32::from(behavior.has_radii) << 20;
        // Without the three bits that are not used.
        assert_eq!(bits, theirs.get::<u32>(0x100) & 0x1f_7fff & !(7 << 15), "{behavior:?}");
        assert_eq!(behavior.radii, theirs.get::<[u16; 3]>(0x104));
        assert_eq!(behavior.has_no_slow_approach, theirs.get::<u32>(0x10c) & 1 != 0);
        let next = |node: &(u64, usize)| (node.1 != 0).then(|| GameForm { address: node.1 }.get(0));
        let packages = std::iter::successors(Some(theirs.get::<(u64, usize)>(0x110)), next);
        let packages: Vec<_> = packages.map(|node| node.0).filter(|package| *package != 0).collect();
        assert_eq!(data.packages.iter().map(|package| raw(Some(*package))).collect::<Vec<_>>(), packages);

        assert_eq!([raw(data.skin)], theirs.get::<[u64; 1]>(0x150));
        let perks = GameForm { address: theirs.get(0x190) };
        let perks = (0..theirs.get::<u32>(0x198) as usize).map(|place| perks.get::<(u64, u8)>(place * 0x10));
        let our_perks = data.perks.iter().map(|&(perk, rank)| (raw(perk), rank));
        assert_eq!(our_perks.collect::<Vec<_>>(), perks.collect::<Vec<_>>());
        assert_eq!([raw(data.race)], theirs.get::<[u64; 1]>(0x1b8));
        let special = &data.special_packages;
        let lists =
            [special.spectator, special.sees_body, special.guard_warns, special.enters_combat, special.follower_order];
        assert_eq!(lists.map(raw), theirs.get::<[u64; 5]>(0x1c8));
        assert_eq!([raw(special.elevator), raw(special.default)], [theirs.get::<u64>(0x1f0), theirs.get(0x2c0)]);
        assert_eq!([raw(data.location_type), raw(data.terminal)], [theirs.get::<u64>(0x200), theirs.get(0x210)]);
        assert_eq!([raw(data.class), raw(data.gifts)], [theirs.get::<u64>(0x240), theirs.get(0x250)]);
        assert_eq!([raw(data.combat_style)], theirs.get::<[u64; 1]>(0x258));
        let clothes = [raw(data.far_skin), raw(data.power_armor), raw(data.outfit), raw(data.sleep_outfit)];
        assert_eq!(clothes, theirs.get::<[u64; 4]>(0x2a0));
        assert_eq!([raw(data.crime_faction)], theirs.get::<[u64; 1]>(0x2c8));

        assert_eq!(data.loudness, theirs.get::<u8>(0x2e9) & 0x7f);
        let sounds = theirs.get::<usize>(0x290);
        if let Some(ours) = &data.sounds {
            let theirs = GameForm { address: sounds & !1 };
            let loops: Vec<_> = ours.loops.iter().map(|sound| [raw(sound.sound), raw(sound.keyword)]).collect();
            assert_eq!(loops, theirs.array::<[u64; 2]>(0));
            assert_eq!(ours.stop_if_unconscious, theirs.get::<u8>(0x18) != 0);
        } else {
            assert_eq!(raw(data.sounds_of), sounds as u64);
        }
    }
}

/// Parts of a made-up person, with things that are there twice, in any order.
fn any_person(random: &mut Random) -> Vec<u8> {
    let few = |random: &mut Random| random.below(5).to_le_bytes();
    let any = |random: &mut Random, count: usize| (0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>();
    let small =
        |random: &mut Random| ([-2.0, -0.5, 0.0, 0.0, 0.0, 0.5, 3.0][random.below(7) as usize] as f32).to_le_bytes();
    let mut data = Vec::new();
    if random.below(2) == 0 {
        // Not the flag of own sounds, which needs them.
        let mut stats = any(random, 20);
        stats[1] &= 0xfe;
        data.extend(field(Tag(*b"ACBS"), &stats));
    }
    if random.below(2) == 0 {
        data.extend(field(Tag(*b"SPCT"), &few(random)));
    }
    for _ in 0..random.below(20) {
        match random.below(11) {
            0 => data.extend(field(Tag(*b"SPLO"), &few(random))),
            1 => {
                let rank = [0xff, 0, 1, 2][random.below(4) as usize];
                data.extend(field(Tag(*b"SNAM"), &[&few(random)[..], &[rank]].concat()));
            }
            2 => {
                data.extend(field(Tag(*b"CS2H"), &few(random)));
                for _ in 0..random.below(4) {
                    if random.below(2) == 0 {
                        data.extend(field(Tag(*b"CS2K"), &few(random)));
                    }
                    data.extend(field(Tag(*b"CS2D"), &few(random)));
                }
                data.extend(field(Tag(*b"CS2E"), &[]));
                data.extend(field(Tag(*b"CS2F"), &[random.below(2) as u8]));
            }
            3 => data.extend(field(Tag(*b"CSCR"), &few(random))),
            4 => {
                data.extend(field(Tag(*b"ATKD"), &any(random, 44)));
                data.extend(field(
                    Tag(*b"ATKE"),
                    [&b"attackA\0"[..], b"ATTACKa\0", b"attackB\0"][random.below(3) as usize],
                ));
                for tag in [Tag(*b"ATKW"), Tag(*b"ATKS")] {
                    if random.below(2) == 0 {
                        data.extend(field(tag, &few(random)));
                    }
                }
            }
            5 => {
                let kind = random.below(3) as u8;
                data.extend(field(Tag(*b"TETI"), &[&[kind, 0], &any(random, 2)[..]].concat()));
                if random.below(4) != 0 {
                    let count = if kind == 1 { 7 } else { 1 };
                    data.extend(field(Tag(*b"TEND"), &any(random, count)));
                }
            }
            6 => {
                let count = random.below(5) as usize;
                data.extend(field(Tag(*b"MSDK"), &(0..count).flat_map(|_| few(random)).collect::<Vec<_>>()));
                data.extend(field(Tag(*b"MSDV"), &any(random, count * 4)));
            }
            7 => data.extend(field(Tag(*b"MRSV"), &(0..5).flat_map(|_| small(random)).collect::<Vec<_>>())),
            8 => {
                data.extend(field(Tag(*b"FMRI"), &few(random)));
                let numbers =
                    (0..9).flat_map(|_| if random.below(6) == 0 { f32::MAX.to_le_bytes() } else { small(random) });
                data.extend(field(Tag(*b"FMRS"), &numbers.collect::<Vec<_>>()));
            }
            9 => data.extend(field([Tag(*b"NAM4"), Tag(*b"NAM6")][random.below(2) as usize], &small(random))),
            _ => data.extend(field(Tag(*b"NAM9"), &any(random, 76))),
        }
    }
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_mean_the_same() {
    /// The setting for heads that were made before. With them, the original leaves out most tints.
    const USES_MADE_HEADS: usize = 0x1_4373_3ce0;

    make_labels();
    // SAFETY: a byte, the value of a setting.
    unsafe { game().global::<u8>(USES_MADE_HEADS).write(0) };
    let texts: [&[u8; 4]; 25] = [
        b"FULL", b"SHRT", b"ATTX", b"KSIZ", b"KWDA", b"ATKE", b"DEST", b"DSTD", b"DSTF", b"OBTE", b"OBTS", b"OBTF",
        b"STOP", b"SPCT", b"PRKZ", b"CS2H", b"COCT", b"MSDK", b"TETI", b"TEND", b"APPR", b"CS2F", b"CS2E", b"DATA",
        b"MODT",
    ];
    // Not `ATKW` and `ATKS`: without an attack, the original writes them into the last one of another form.
    let rare: [&[u8; 4]; 10] =
        [b"BCLF", b"GNAM", b"SPOR", b"OCOR", b"GWOR", b"ECOR", b"FCPL", b"HEAD", b"ENAM", b"ATKR"];
    compare(&texts, &rare, false, same_person);
    let mut random = Random::new(1);
    let least = field(Tag(*b"PRPS"), &[0; 8]);
    let old = game().load_form(Person::TAG, 131, &least);
    let mut ours = read::<Person>(131, &least, None);
    same_person(&ours, &old);
    for round in 0..3000 {
        let version = [0x47, 86, 87, 131][round % 4];
        let data = [&least[..], &any_person(&mut random)].concat();
        let theirs = game().load_form(Person::TAG, version, &data);
        same_person(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Person::TAG, version, &data);
        same_person(&ours, &old);
    }
}

/// The address of a file as the original keeps it.
fn hash(path: &str) -> [u32; 3] {
    let PathHash { file, extension, folder } = PathHash::new(path);
    [file, extension, folder]
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn sounds_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_sound = |ours: &Form<Sound>, theirs: &GameForm| unsafe {
        let Sound { category, alternates, kind } = &ours.data;
        let theirs = GameForm { address: theirs.get(0x28) };
        if *kind == SoundKind::None {
            assert_eq!(theirs.address, 0);
            return;
        }
        assert_eq!((raw(*category), *alternates), (theirs.get(8), theirs.get(0x10)));
        match kind {
            SoundKind::None => unreachable!(),
            SoundKind::Files(ours) => {
                let files: Vec<_> = ours.files.iter().map(|file| hash(&in_folder(file, "sound\\"))).collect();
                assert_eq!(files, theirs.array::<[u32; 3]>(0x18));
                let playback = (ours.pitch, ours.pitch_variance, ours.priority, ours.attenuation_variance);
                assert_eq!(playback, (theirs.get(0x38), theirs.get(0x39), theirs.get(0x3a), theirs.get(0x3b)));
                assert_eq!((ours.attenuation, ours.flags), (theirs.get(0x3c), theirs.get(0x50)));
                assert_eq!(raw(ours.output), theirs.get::<u64>(0x48));
                let list = GameForm { address: theirs.get(0x40) };
                let theirs = if list.address == 0 { Vec::new() } else { conditions(&list, 0) };
                same_conditions(&ours.conditions, &theirs);
            }
            SoundKind::Together(ours) => {
                let mut ours: Vec<_> = ours.iter().map(|&sound| raw(Some(sound))).collect();
                ours.sort();
                let entries = GameForm { address: theirs.get(0x18 + 0x28) };
                let count = if entries.address == 0 { 0 } else { theirs.get::<u32>(0x18 + 0xc) as usize };
                let entries = (0..count).map(|entry| entries.get::<[u64; 2]>(entry * 16));
                let mut theirs: Vec<_> = entries.filter(|entry| entry[1] != 0).map(|entry| entry[0]).collect();
                theirs.sort();
                // The original also takes the number 0 for a sound.
                theirs.retain(|&sound| sound != 0);
                assert_eq!(ours, theirs);
            }
            SoundKind::Automatic(AutomaticSound { shot, rates, .. }) => {
                assert_eq!(raw(*shot), theirs.get::<u64>(0x18));
                let ours: Vec<_> =
                    rates.iter().map(|(rate, file)| (*rate, hash(&in_folder(file, "sound\\")))).collect();
                let theirs = theirs.array::<[u32; 4]>(0x20);
                let theirs: Vec<_> = theirs.iter().map(|&[rate, a, b, c]| (rate, [a, b, c])).collect();
                assert_eq!(ours, theirs);
            }
        }
    };
    // The kind stays.
    // The game makes room for as many events as `ITMC` says, however many that are.
    let texts = [b"CNAM", b"ANAM", b"FNAM", b"CTDA", b"CIS1", b"CIS2", b"ITMC"];
    compare(&texts, &[], false, same_sound);
    let kind = |name: &str| field(Tag(*b"CNAM"), &crc32(0, name.bytes()).to_le_bytes());
    let files = kind("BGSStandardSoundDef");
    // The original refuses to read a sound of another kind.
    let mut cases = vec![field(Tag(*b"GNAM"), &[1; 4])];
    // What each kind is without more fields, and with those of another.
    for name in ["BGSStandardSoundDef", "BGSCompoundSoundDef", "BGSAutoWeaponSoundDef"] {
        cases.push(kind(name));
        cases.push([kind(name), field(Tag(*b"SNAM"), &[7; 4]), field(Tag(*b"DNAM"), &[3; 4]), files.clone()].concat());
        cases.push([field(Tag(*b"GNAM"), &[9; 4]), kind(name), kind("Other")].concat());
    }
    // Each bit of the older field.
    cases.extend((0..32).map(|bit| [files.clone(), field(Tag(*b"FNAM"), &(1_u32 << bit | 3).to_le_bytes())].concat()));
    // The same sound twice, and none.
    let part = |number: u8| field(Tag(*b"DNAM"), &[number, 0, 0, 0]);
    cases.push([kind("BGSCompoundSoundDef"), part(3), part(5), part(3), part(0)].concat());
    // Rates without a file or a number, and fields that are not between their start and end.
    let rate = |number: u8| field(Tag(*b"INTV"), &[number, 0, 0, 0]);
    let [start, end] = [b"ITMS", b"ITME"].map(|tag| field(Tag(*tag), &[]));
    let file = |name: &[u8]| field(Tag(*b"FNAM"), name);
    let base = field(Tag(*b"BNAM"), &[6, 0, 0, 0]);
    cases.push(
        [
            [kind("BGSAutoWeaponSoundDef"), file(b"a.wav\0"), rate(1), base.clone()].concat(),
            [&start[..], &rate(2), &end].concat(),
            [&start[..], &file(b"b.wav\0"), &end].concat(),
            [&start[..], &file(b"c.wav\0"), &rate(3), &end, &rate(4), &file(b"d.wav\0")].concat(),
            [&start[..], &rate(0), &file(b"e.wav\0"), &end].concat(),
            [&start[..], &rate(5), &field(Tag(*b"BNAM"), &[8, 0, 0, 0]), &file(b"Data\\Sound\\f.wav\0"), &end].concat(),
        ]
        .concat(),
    );
    for data in &cases {
        let theirs = game().load_form(Sound::TAG, 131, data);
        same_sound(&read(131, data, None), &theirs);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn sound_categories_and_outputs_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<SoundCategory>(&[b"FULL"], &[b"CNAM", b"UNAM", b"SNAM"], true, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!([raw(data.parent), raw(data.slider)], theirs.get::<[u64; 2]>(0x38));
        assert_eq!(
            [data.compressed_volume.to_bits(), data.least_speed.to_bits()],
            [theirs.get::<u32>(0x54), theirs.get(0x5c)]
        );
        assert_eq!(data.flags, theirs.get::<u32>(0x60));
        assert_eq!([data.volume, data.default_slider], theirs.get::<[u16; 2]>(0x72));
    });

    compare::<SoundOutput>(&[], &[b"FNAM"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!(data.flags | u32::from(data.reverb) << 24, theirs.get::<u32>(0x40));
        assert_eq!((data.mode, data.attenuation), (theirs.get(0x44), theirs.get(0x48)));
        assert_eq!(raw(data.effects), theirs.get::<u64>(0x38));
        let [distance, speakers] = theirs.get::<[usize; 2]>(0x28).map(|address| GameForm { address });
        assert_eq!((data.distance.is_none(), data.speakers.is_none()), (distance.address == 0, speakers.address == 0));
        if let Some(ours) = &data.distance {
            let numbers = [ours.fade_in, ours.fade_out].map(|two| two.map(f32::to_bits));
            assert_eq!(numbers, distance.get::<[[u32; 2]; 2]>(8));
            assert_eq!([ours.fade_in_curve, ours.fade_out_curve], distance.get::<[[u8; 4]; 2]>(0x18));
        }
        if let Some(ours) = data.speakers {
            assert_eq!(ours, speakers.get::<[[u8; 8]; 3]>(0));
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn materials_are_swapped_the_same_way() {
    type Get<R> = unsafe extern "win64" fn(*const c_void, &usize, &mut usize) -> R;
    const NAME: usize = 0x1_41b4_1d40;
    const MATERIAL: usize = 0x1_402d_67e0;
    const COLOR: usize = 0x1_402d_6ad0;

    // Real materials for the patterns, some of which are only like a part of them.
    let mut materials = HashSet::new();
    each_record(
        |tag| tag == MaterialSwap::TAG,
        |record| {
            for field in Fields::new(&record.data().unwrap()) {
                let field = field.unwrap();
                if matches!(&field.tag.0, b"BNAM" | b"SNAM") && field.data.contains(&b'*') {
                    let path = String::from_utf8(field.data.to_vec()).unwrap();
                    materials.extend(["", "02", r"a\*"].map(|any| path.trim_end_matches('\0').replace('*', any)));
                }
            }
        },
    );
    let own = [
        ("a*b*c", "x*y*z"),
        ("*b", "x*y"),
        ("a*", "*x*"),
        ("*b*", "*"),
        ("a?", "x*"),
        ("a*b", "x*y*z*w"),
        ("a[bc]", "none"),
        ("a", "exact"),
        ("a**c", "**x"),
        ("*", "all*"),
    ];
    let texts = ["a", "ab", "AC", "abc", "aXbYc", "xab", "xaBcb", "abab", "", "b", "ac"];
    let own_records: Vec<_> = own
        .iter()
        .map(|(from, to)| {
            let [from, to] = [from, to].map(|text| [text.as_bytes(), &[0]].concat());
            [field(Tag(*b"BNAM"), &from), field(Tag(*b"SNAM"), &to)].concat()
        })
        .collect();

    let mut count = 0;
    let materials: Vec<_> = materials.iter().map(String::as_str).collect();
    let mut check = |ours: &MaterialSwap, theirs: &GameForm, materials: &[&str]| {
        // Locking the game for each material would take most of the time.
        let game = game();
        for &material in materials {
            // Which of some patterns counts depends on memory.
            let is_like =
                |from: &str| from.eq_ignore_ascii_case(material) || f4_core::wildcard::matches(material, from);
            if ours.swaps.iter().filter(|swap| is_like(&swap.from)).count() > 1 && ours.color(material).is_none() {
                continue;
            }
            let form = theirs.address as *const c_void;
            let text = std::ffi::CString::new(material).unwrap();
            let (mut name, mut to) = (0, 0);
            // SAFETY: the signatures are those of the original, for which a text is one pointer.
            let (is_found, to, color) = unsafe {
                game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(NAME)(&mut name, text.as_ptr());
                let is_found = game.function::<Get<bool>>(MATERIAL)(form, &name, &mut to);
                let color = game.function::<unsafe extern "win64" fn(*const c_void, &usize) -> f32>(COLOR)(form, &name);
                (is_found, game.text((&raw const to).addr()), color)
            };
            let swapped = ours.material(material);
            assert_eq!(swapped.is_some(), is_found, "{material} {ours:?}");
            // If the game had the same text before in other case, it uses that.
            assert!(swapped.unwrap_or_default().eq_ignore_ascii_case(&to), "{material} {to} {ours:?}");
            assert_eq!(ours.color(material).unwrap_or(f32::MAX).to_bits(), color.to_bits());
            count += 1;
        }
    };
    compare::<MaterialSwap>(&[b"BNAM", b"SNAM", b"FNAM"], &[], true, |ours, theirs| {
        let own: Vec<_> = ours.data.swaps.iter().map(|swap| &*swap.from).collect();
        check(&ours.data, theirs, &own);
        if ours.data.swaps.iter().any(|swap| swap.from.contains('*')) {
            check(&ours.data, theirs, &materials);
        }
    });
    let color = field(Tag(*b"CNAM"), &0.5f32.to_le_bytes());
    for record in &own_records {
        // The same material twice, fields in another order, and a pattern after another material.
        for record in [
            record.clone(),
            [&record[..], record].concat(),
            [&color[..], record].concat(),
            [&record[..], &color, record].concat(),
            [&record[..], &color, &own_records[7]].concat(),
        ] {
            let theirs = game().load_form(MaterialSwap::TAG, 131, &record);
            check(&read::<MaterialSwap>(131, &record, None).data, &theirs, &texts);
        }
    }
    println!("{count} materials");
}

/// Compares properties with those that a pointer at this offset leads to.
fn same_properties(ours: &Properties, theirs: &GameForm, offset: usize) {
    // SAFETY: the callers know that there is a pointer to an array, whose items have a form and a value.
    let theirs = unsafe {
        let address = theirs.get::<usize>(offset);
        if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) }
    };
    let ours: Vec<_> = ours.0.iter().map(|(link, value)| [link.id.0, 0, value.to_bits()]).collect();
    assert_eq!(ours, theirs.iter().map(|&[link, zero, value, _]| [link, zero, value]).collect::<Vec<_>>());
}

/// What the game does with the animations of a race: other races that share them, and folders.
#[derive(Debug, Default, PartialEq)]
struct GameAnimations {
    shared: Vec<[u32; 2]>,
    /// For each race and by each race.
    sets: Vec<([u32; 2], AnimationSet)>,
    /// The labels for the next one.
    keywords: Vec<Vec<u64>>,
}

static ANIMATIONS: Mutex<GameAnimations> =
    Mutex::new(GameAnimations { shared: Vec::new(), sets: Vec::new(), keywords: Vec::new() });

/// Makes the game tell the test about animations. It has no list of them, and no labels to look for.
fn watch_animations() {
    /// Pointers to texts, 32 of them and then where the next ones are.
    const PAGE: usize = 32;
    /// Gives the text of a `BSFixedString`. While the game runs, the test has the lock for it, so it calls this itself.
    static TEXT: OnceLock<unsafe extern "win64" fn(usize) -> *const c_char> = OnceLock::new();

    unsafe fn raw_text(address: usize) -> String {
        // SAFETY: the caller has a text there.
        unsafe { CStr::from_ptr(TEXT.get().unwrap()(address)) }.to_str().unwrap().to_owned()
    }

    extern "win64" fn add_keywords(_: usize, ids: usize, _: usize) {
        // SAFETY: a `BSScrapArray` of pointers, which are still numbers.
        let ids = unsafe {
            let ids = GameForm { address: ids };
            let first = GameForm { address: ids.get(8) };
            (0..ids.get::<u32>(0x18) as usize).map(|place| first.get(place * 8)).collect()
        };
        ANIMATIONS.lock().unwrap().keywords.push(ids);
    }
    extern "win64" fn clear(_: usize, _: u32) {
        let mut animations = ANIMATIONS.lock().unwrap();
        *animations = GameAnimations::default();
    }
    extern "win64" fn share(_: usize, race: u32, other: u32) -> bool {
        ANIMATIONS.lock().unwrap().shared.push([race, other]);
        true
    }
    extern "win64" fn add(
        _: usize,
        race: u32,
        by: u32,
        role: &u32,
        _: usize,
        _: usize,
        is_first_person: bool,
        behavior: usize,
        folders: usize,
    ) -> bool {
        // SAFETY: a text, and a list of texts in pages.
        let (behavior, folders) = unsafe {
            let folders = GameForm { address: folders };
            let mut page = GameForm { address: folders.get(8) };
            let names = (0..folders.get::<u32>(0x38) as usize).map(|place| {
                if place != 0 && place % PAGE == 0 {
                    page = GameForm { address: page.get(PAGE * 8) };
                }
                raw_text(page.address + place % PAGE * 8)
            });
            (raw_text(behavior), names.collect())
        };
        let mut animations = ANIMATIONS.lock().unwrap();
        let mut keywords = std::mem::take(&mut animations.keywords).into_iter().map(|ids| {
            let ids = ids.into_iter().map(|id| FormId(id as u32).link());
            ids.collect()
        });
        let (keywords, target_keywords) = (keywords.next().unwrap(), keywords.next().unwrap());
        let set = AnimationSet { behavior, role: *role as u16, is_first_person, keywords, target_keywords, folders };
        animations.sets.push(([race, by], set));
        true
    }

    let mut game = game();
    // SAFETY: the signatures are those of the original.
    unsafe {
        TEXT.get_or_init(|| game.function(0x1_401b_2e10));
        game.replace(0x1_4060_7ff0, add_keywords as *const c_void);
        game.replace(0x1_4003_0600, clear as *const c_void);
        game.replace(0x1_4003_0420, share as *const c_void);
        game.replace(0x1_4003_01e0, add as *const c_void);
    }
}

/// Compares what a tint can look like.
fn same_tint_choice(ours: &TintChoice, theirs: &GameForm) {
    assert_eq!(ours.title, text(theirs, 8));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_conditions(&ours.conditions, &conditions(theirs, 0x10));
        assert_eq!((u32::from(ours.slot), ours.id, ours.flags), (theirs.get(0x18), theirs.get(0x1c), theirs.get(0x1e)));
        match &ours.look {
            TintFiles::Mask { file, mixing } => {
                assert_eq!((file.to_lowercase(), *mixing), (text(theirs, 0x20).to_lowercase(), theirs.get(0x28)));
            }
            TintFiles::Palette { file, first, colors } => {
                assert_eq!((file.to_lowercase(), *first), (text(theirs, 0x20).to_lowercase(), theirs.get(0x28)));
                let theirs = theirs.array::<(u64, u32, u32, u16)>(0x30);
                let ours =
                    colors.iter().map(|color| (raw(color.color), color.strength.to_bits(), color.mixing, color.id));
                assert_eq!(ours.collect::<Vec<_>>(), theirs);
            }
            TintFiles::Textures { files, mixing, strength } => {
                let their_files = [0x20, 0x28, 0x30].map(|offset| text(theirs, offset).to_lowercase());
                assert_eq!(files.each_ref().map(|file| file.to_lowercase()), their_files);
                assert_eq!([*mixing, strength.to_bits()], theirs.get::<[u32; 2]>(0x38));
            }
        }
    }
}

/// Compares heads with the `FaceRelatedData` at an address, or with none.
fn same_head(ours: &Head, address: usize) {
    if address == 0 {
        return assert_eq!(*ours, Head::default());
    }
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's classes. Lists that nothing is in can be missing.
    unsafe {
        let list = |offset| {
            let address = theirs.get::<usize>(offset);
            if address == 0 { Vec::new() } else { GameForm { address }.array::<u64>(0) }
        };
        let raw_links = |links: Vec<FormId>| links.into_iter().map(|id| u64::from(id.0)).collect::<Vec<_>>();
        assert_eq!(raw_links(ours.faces.iter().map(|link| link.id).collect()), list(8));
        assert_eq!(raw_links(ours.presets.iter().map(|link| link.id).collect()), list(0x18));
        assert_eq!(raw_links(ours.hair_colors.iter().map(|link| link.id).collect()), list(0x20));
        assert_eq!(raw_links(ours.parts.iter().map(|link| link.id).collect()), list(0x30));
        assert_eq!([raw(ours.face), raw(ours.hair_color)], [theirs.get::<u64>(0x10), theirs.get(0x28)]);
        assert_eq!(ours.neck_scales.map(f32::to_bits), theirs.get::<[u32; 3]>(0x50));
        assert_eq!(ours.wrinkles.to_lowercase(), text(&theirs, 0x60).to_lowercase());

        let groups = list(0);
        assert_eq!(ours.tints.len(), groups.len());
        for (ours, group) in ours.tints.iter().zip(groups) {
            let theirs = GameForm { address: group as usize };
            assert_eq!((&ours.title, ours.place), (&text(&theirs, 0), theirs.get(0xc)));
            let choices = theirs.array::<usize>(0x10);
            assert_eq!(ours.choices.len(), choices.len());
            ours.choices.iter().zip(choices).for_each(|(ours, address)| same_tint_choice(ours, &GameForm { address }));
        }
        let groups = list(0x38);
        assert_eq!(ours.shapes.len(), groups.len());
        for (ours, group) in ours.shapes.iter().zip(groups) {
            let theirs = GameForm { address: group as usize };
            assert_eq!(ours.name.to_lowercase(), text(&theirs, 0).to_lowercase());
            assert_eq!((&ours.sliders, ours.mask), (&theirs.array(0x20), theirs.get(0x38)));
            let choices = GameForm { address: theirs.get(8) };
            assert_eq!(ours.choices.len(), theirs.get::<u32>(0x18) as usize);
            for (place, ours) in ours.choices.iter().enumerate() {
                let theirs = GameForm { address: choices.address + place * 0x20 };
                assert_eq!(ours.title, text(&theirs, 0));
                assert_eq!(ours.shape.to_lowercase(), text(&theirs, 8).to_lowercase());
                assert_eq!((raw(ours.textures), ours.is_playable), (theirs.get(0x10), theirs.get(0x18)));
                assert_eq!(ours.id, theirs.get::<u32>(0x1c));
            }
        }
        let regions = list(0x40).into_iter().map(|address| GameForm { address: address as usize });
        let regions: Vec<_> =
            regions.map(|region| FaceRegion { id: region.get(0x88), title: text(&region, 0x28) }).collect();
        assert_eq!(ours.regions, regions);
    }
}

/// The names and values of a map, in the order of the names.
fn sorted<T>(values: impl IntoIterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut values: Vec<_> = values.into_iter().map(|(name, value)| (name.to_lowercase(), value)).collect();
    values.sort_by(|(name, _), (other, _)| name.cmp(other));
    values
}

/// Compares animations with what the game did with them last.
fn same_animations(ours: &Animations, theirs: &GameForm) {
    // SAFETY: all forms have their number there.
    let id: u32 = unsafe { theirs.get(0x14) };
    let mut game = std::mem::take(&mut *ANIMATIONS.lock().unwrap());
    // Nothing to share with is nothing.
    game.shared.retain(|[_, other]| *other != 0);
    // The game reads this as a number of the first plugin.
    let shared = ours.shared_with.map(|race| race.id.0 & 0xff_ffff);
    assert_eq!(shared.map(|other| [id, other]).into_iter().collect::<Vec<_>>(), game.shared);
    let owner = if ours.are_for_other { shared.unwrap_or(0) } else { id };
    let lower = |mut set: AnimationSet| {
        set.behavior.make_ascii_lowercase();
        set.folders.iter_mut().for_each(|folder| folder.make_ascii_lowercase());
        set
    };
    let ours: Vec<_> = ours.sets.iter().map(|set| ([owner, id], lower(set.clone()))).collect();
    assert_eq!(ours, game.sets.into_iter().map(|(races, set)| (races, lower(set))).collect::<Vec<_>>());
}

fn same_race(ours: &Form<Race>, theirs: &GameForm) {
    const CHATTER_TIMES: usize = 0x1_4371_5fc0;

    let data = &ours.data;
    same_sound_tags(ours, theirs, 0x380);
    assert_eq!(shown(&data.title), text(theirs, 0x28));
    same_keywords(&data.keywords, theirs, 0x78);
    same_properties(&data.properties, theirs, 0xb0);
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0x390);
    for sex in 0..2 {
        same_path(&data.skeletons[sex], theirs, 0xc8 + sex * 0x30);
        same_path(&data.face_skeletons[sex], theirs, 0x128 + sex * 0x30);
        same_model(&data.bodies[sex], theirs, 0x288 + sex * 0x30);
        same_model(&data.behaviors[sex], theirs, 0x2e8 + sex * 0x30);
        same_path(&data.hair_colors[sex], theirs, 0x6c0 + sex * 0x10);
    }
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x3c) != 0);
        same_attacks(&data.attacks, theirs.get(0xa0));
        let spells = GameForm { address: theirs.get(0x50) };
        let spells: Vec<u64> = if spells.address == 0 {
            Vec::new()
        } else {
            let list = GameForm { address: spells.get(0) };
            (0..spells.get::<u32>(0x18) as usize).map(|place| list.get(place * 8)).collect()
        };
        assert_eq!(raw_all(&data.spells), spells);
        assert_eq!((raw(data.skin), data.body_parts), (theirs.get(0x60), theirs.get(0x70)));
        same_race_numbers(&data.numbers, theirs);

        assert_eq!(data.face_limits.map(f32::to_bits), theirs.get::<[u32; 2]>(0x280));
        assert_eq!(data.voices.map(raw), theirs.get::<[u64; 2]>(0x368));
        assert_eq!(raw(data.body_part_data), theirs.get::<u64>(0x378));
        let blood = [raw(data.blood), raw(data.lost_limb), raw(data.meat_cap), raw(data.meat_collar)];
        assert_eq!(blood, theirs.get::<[u64; 4]>(0x3a8));
        assert_eq!([raw(data.open_sound), raw(data.close_sound)], theirs.get::<[u64; 2]>(0x3c8));
        for (place, name) in data.part_names.iter().enumerate() {
            assert_eq!(name.to_lowercase(), text(theirs, 0x3d8 + place * 8).to_lowercase());
        }
        assert_eq!(data.part_values.map(raw), theirs.get::<[u64; 32]>(0x4d8));
        let slots = GameForm { address: theirs.get(0x5d8) };
        assert_eq!(data.slots.len(), theirs.get::<u32>(0x5e8) as usize);
        for (place, (slot, bone)) in data.slots.iter().enumerate() {
            assert_eq!(raw(*slot), slots.get::<u64>(place * 16));
            assert_eq!(bone.to_lowercase(), text(&slots, place * 16 + 8).to_lowercase());
        }
        assert_eq!((data.usable_weapons, raw(data.unarmed)), (theirs.get(0x5f0), theirs.get(0x5f8)));
        let races = [raw(data.face_race), raw(data.armor_race), raw(data.dialogue)];
        assert_eq!(races, theirs.get::<[u64; 3]>(0x600));
        let speeds: Vec<_> = data
            .speeds
            .iter()
            .map(|(kind, speeds)| (raw(*kind), speeds.map(|speeds| speeds.map(f32::to_bits))))
            .collect();
        assert_eq!(speeds, theirs.array::<(u64, [[u32; 4]; 7])>(0x618));
        let phonemes = GameForm { address: theirs.get(0x630) };
        let phonemes = (0..theirs.get::<u32>(0x640) as usize).map(|place| text(&phonemes, place * 8).to_lowercase());
        assert_eq!(
            data.phonemes.iter().map(|name| name.to_lowercase()).collect::<Vec<_>>(),
            phonemes.collect::<Vec<_>>()
        );
        let mut sliders: Vec<_> = map_entries(theirs.address + 0x648, 0x10)
            .into_iter()
            .map(|entry| {
                let slider = GameForm { address: entry.get(8) };
                assert_eq!(entry.get::<u32>(0), slider.get::<u32>(0x10));
                (entry.get::<u32>(0), [text(&slider, 0), text(&slider, 8)].map(|name| name.to_lowercase()))
            })
            .collect();
        sliders.sort_unstable();
        let mut our_sliders: Vec<_> =
            data.sliders.iter().map(|(id, names)| (*id, names.each_ref().map(|name| name.to_lowercase()))).collect();
        our_sliders.sort_unstable();
        assert_eq!(our_sliders, sliders);
        assert_eq!(data.movements.map(raw), theirs.get::<[u64; 4]>(0x678));

        for sex in 0..2 {
            same_head(&data.heads[sex], theirs.get(0x698 + sex * 8));
            let shapes = &data.body_shapes[sex];
            let address: usize = theirs.get(0x6a8 + sex * 8);
            if address == 0 {
                assert_eq!(*shapes, BodyShapes::default());
                continue;
            }
            let [scales, limits] = [0, 0x30].map(|map| map_entries(address + map, 0x10));
            let value = |entry: &GameForm| GameForm { address: entry.get(8) };
            let scales = scales.iter().map(|entry| (text(entry, 0), value(entry).get::<[[u32; 3]; 3]>(0)));
            let limits = limits.iter().map(|entry| (text(entry, 0), value(entry).get::<[u32; 4]>(0)));
            let ours =
                shapes.scales.iter().map(|(bone, value)| (bone.clone(), value.map(|part| part.map(f32::to_bits))));
            assert_eq!(sorted(ours), sorted(scales));
            let ours = shapes.limits.iter().map(|(bone, value)| (bone.clone(), value.map(f32::to_bits)));
            assert_eq!(sorted(ours), sorted(limits));
        }
        let times = map_entries(CHATTER_TIMES, 0x10).into_iter().find(|entry| entry.get::<usize>(0) == theirs.address);
        let times = times.map_or([0; 2], |entry| entry.get::<[u32; 2]>(8));
        assert_eq!(data.chatter_times.map(|time| (time + 0.0).to_bits()), times);
    }
    same_animations(&data.animations, theirs);
}

/// Compares the numbers of a race.
fn same_race_numbers(ours: &RaceNumbers, theirs: &GameForm) {
    let theirs = GameForm { address: theirs.address + 0x180 };
    let bits = |numbers: [f32; 3]| numbers.map(f32::to_bits);
    // SAFETY: the places and types are those of `RACE_DATA`.
    unsafe {
        assert_eq!((ours.heights.map(f32::to_bits), ours.weights.map(bits)), (theirs.get(0), theirs.get(8)));
        let [acceleration, deceleration] = [ours.acceleration, ours.deceleration].map(f32::to_bits);
        let [head, hair, beard, shield, body] =
            [ours.head, ours.hair, ours.beard, ours.shield, ours.body].map(i32::cast_unsigned);
        let mut numbers = vec![ours.flags, acceleration, deceleration, ours.size, head, hair, beard];
        numbers.extend([ours.injured_health.to_bits(), shield, body]);
        let turns = [ours.aim_tolerance, ours.flight_radius, ours.turn_acceleration, ours.turn_tolerance];
        numbers.extend(turns.map(f32::to_bits));
        numbers.push(ours.more_flags);
        numbers.extend([ours.mount_offset, ours.dismount_offset, ours.mount_camera_offset].map(bits).as_flattened());
        numbers.push(ours.pip_boy.cast_unsigned());
        assert_eq!(numbers, theirs.get::<[u32; 25]>(0x20));
        assert_eq!(ours.experience, theirs.get::<i16>(0x84));
        for (ours, offset) in [(&ours.crippled, 0x88), (&ours.dismembered, 0xa8), (&ours.exploded, 0xc8)] {
            let links = [raw(ours.explosion), raw(ours.debris), raw(ours.impacts)];
            assert_eq!(links, theirs.get::<[u64; 3]>(offset));
            assert_eq!(ours.debris_scale.to_bits(), theirs.get::<u32>(offset + 0x18));
            assert_eq!([ours.debris_count, ours.decal_count], theirs.get::<[u8; 2]>(offset + 0x1c));
        }
        assert_eq!(raw(ours.part_explosion), theirs.get::<u64>(0xe8));
        assert_eq!([ours.highest_pitch, ours.highest_roll].map(f32::to_bits), theirs.get::<[u32; 2]>(0xf0));
    }
}

fn few_bytes(random: &mut Random) -> [u8; 4] {
    random.below(5).to_le_bytes()
}

fn any_bytes(random: &mut Random, count: usize) -> Vec<u8> {
    (0..count).map(|_| random.below(256) as u8).collect()
}

fn any_name(random: &mut Random) -> &'static [u8] {
    [&b"First\0"[..], b"FIRST\0", b"Second\0", b"Third\0"][random.below(4) as usize]
}

/// A made-up group of tints.
fn any_tints(version: u16, random: &mut Random, add: &mut impl FnMut(&[u8; 4], &[u8])) {
    add(b"TTGP", any_name(random));
    for _ in 0..random.below(4) {
        let slot = random.below(24) as u16;
        add(b"TETI", &[slot.to_le_bytes(), [7, random.below(3) as u8]].concat());
        add(b"TTGP", any_name(random));
        add(b"TTEF", &any_bytes(random, 2));
        let files = if slot < 21 { 1 } else { 3 };
        (0..files).for_each(|_| add(b"TTET", any_name(random)));
        if (7..21).contains(&slot) {
            let size = if version < 0x6e { 10 } else { 14 };
            let colors = (0..random.below(4)).flat_map(|_| any_bytes(random, size)).collect::<Vec<_>>();
            add(b"TTEC", &colors);
        } else if random.below(2) == 0 {
            add(b"TTEB", &random.below(7).to_le_bytes());
        }
        if slot >= 7 && random.below(2) == 0 {
            add(b"TTED", &few_bytes(random));
        }
    }
    let place = few_bytes(random);
    add(b"TTGE", if random.below(4) == 0 { &[] } else { &place });
}

/// Parts of a made-up race, with things that are there twice, in any order.
fn any_race(version: u16, random: &mut Random) -> Vec<u8> {
    let mut has_limits = false;
    let mut data = Vec::new();
    let mut add = |tag: &[u8; 4], value: &[u8]| data.extend(field(Tag(*tag), value));

    for _ in 0..random.below(30) {
        match random.below(23) {
            0 => add([b"MNAM", b"FNAM"][random.below(2) as usize], &[]),
            1 => add([b"NAM0", b"NAM1", b"NAM3", b"NAM6"][random.below(4) as usize], &[]),
            2 => {
                add(b"HEAD", &few_bytes(random));
                add(b"MODL", any_name(random));
            }
            3 => add(
                [b"INAM", b"JNAM", b"HCLF"][random.below(3) as usize],
                &[few_bytes(random), few_bytes(random)].concat(),
            ),
            4 => {
                let tags = [b"FTSM", b"FTSF", b"DFTM", b"DFTF", b"AHCM", b"AHCF", b"RPRM", b"RPRF"];
                add(tags[random.below(8) as usize], &few_bytes(random));
            }
            5 => {
                let sex = random.below(2).to_le_bytes();
                add(b"XNAM", &[few_bytes(random), few_bytes(random), sex].concat());
            }
            6 => {
                add(b"QNAM", &few_bytes(random));
                add(b"ZNAM", any_name(random));
            }
            7 => {
                let size = [4, 8, 12][random.below(3) as usize];
                add(b"VTCK", &few_bytes(random).repeat(size / 4));
            }
            8 => {
                add(b"MTYP", &few_bytes(random));
                let numbers: Vec<_> = (0..28).flat_map(|_| (random.below(100) as f32).to_le_bytes()).collect();
                add(b"SPED", &numbers[..size_in_version(Tag(*b"MOVT"), Tag(*b"SPED"), version, 0).unwrap()]);
            }
            9 => add([b"NAM7", b"NAM8", b"RNAM", b"SNMV", b"QSTI"][random.below(5) as usize], &few_bytes(random)),
            10 => add(b"HLTX", any_name(random)),
            11 => {
                add(b"MPGN", any_name(random));
                add(b"MPGS", &any_bytes(random, 8));
            }
            12 => {
                add(b"MPPI", &few_bytes(random));
                add(b"MPPN", any_name(random));
                add(b"MPPM", any_name(random));
                add(b"MPPT", &few_bytes(random));
                if random.below(2) == 0 {
                    add(b"MPPF", &any_bytes(random, 1));
                }
            }
            13 => add(b"MPPK", &any_bytes(random, 2)),
            14 => {
                add(b"MSID", &few_bytes(random));
                add(b"MSM1", any_name(random));
            }
            15 => {
                add(b"FMRI", &few_bytes(random));
                add(b"FMRN", any_name(random));
            }
            16 => {
                has_limits = random.below(2) == 1;
                add(if has_limits { b"BMMP" } else { b"BSMP" }, &random.below(2).to_le_bytes());
            }
            17 => {
                add(b"BSMB", any_name(random));
                add(b"BSMS", &any_bytes(random, if has_limits { 16 } else { 36 }));
            }
            18 => add([b"PTOP", b"NTOP"][random.below(2) as usize], &(random.below(3) as f32).to_le_bytes()),
            19 => {
                add([b"SRAC", b"SADD"][random.below(2) as usize], &few_bytes(random));
            }
            20 => {
                (0..random.below(3)).for_each(|_| add(b"SAKD", &few_bytes(random)));
                (0..random.below(3)).for_each(|_| add(b"STKD", &few_bytes(random)));
                add(b"SGNM", any_name(random));
                // More than fit into a page.
                (0..random.below(40)).for_each(|_| add(b"SAPT", any_name(random)));
                add(b"SRAF", &[random.below(9) as u8, 0, random.below(4) as u8, 0]);
            }
            21 => {
                let mut numbers = any_bytes(random, 220);
                numbers.truncate(size_in_version(Race::TAG, Tag(*b"DATA"), version, 0).unwrap());
                add(b"DATA", &numbers);
                add(b"ANAM", [&b"Meshes\\body.nif\0"[..], b".nif\0", b"a\0"][random.below(3) as usize]);
            }
            _ => any_tints(version, random, &mut add),
        }
    }
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn races_mean_the_same() {
    make_labels();
    watch_animations();
    // Texts, counts of what follows, and numbers for which only some values are allowed.
    let texts: Vec<_> = [
        &b"FULLDESCKSIZKWDAANAMMODTMODLATKEATKTNAMEZNAMPHTNSGNMSAPTMPGNMPPMMPPNMSM0MSM1FMRNTETITTGP"[..],
        b"TTETBSMPBMMPBSMBHNAMHLTXWMAPSPCTAPPRMPPCCTDA",
    ]
    .concat()
    .as_chunks::<4>()
    .0
    .to_vec();
    compare(&texts.iter().collect::<Vec<_>>(), &[], false, same_race);

    let mut random = Random::new(1);
    let least = field(Tag(*b"PRPS"), &[0; 8]);
    let old = game().load_form(Race::TAG, 131, &least);
    let mut ours = read::<Race>(131, &least, None);
    same_race(&ours, &old);
    for round in 0..3000 {
        let version = [0x4e, 109, 110, 124, 131][round % 5];
        let data = [&least[..], &any_race(version, &mut random)].concat();
        let theirs = game().load_form(Race::TAG, version, &data);
        same_race(&read(version, &data, None), &theirs);
        ours = read(version, &data, Some(&ours));
        game().load_form_again(&old, Race::TAG, version, &data);
        same_race(&ours, &old);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn placed_sounds_and_mappings_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_placed = |ours: &Form<PlacedSound>, theirs: &GameForm| unsafe {
        let PlacedSound { sound, delays, can_overlap } = &ours.data;
        assert_eq!(raw(*sound), theirs.get::<u64>(0x68));
        assert_eq!((delays.map(f32::to_bits), *can_overlap), (theirs.get(0x70), theirs.get::<u8>(0x78) != 0));
    };
    compare::<PlacedSound>(&[], &[], true, same_placed);
    // Right before and after a change, with fields of the same length.
    for version in [112, 113] {
        let data = field(Tag(*b"REPT"), &[0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, 1]);
        let theirs = game().load_form(PlacedSound::TAG, version, &data);
        same_placed(&read(version, &data, None), &theirs);
    }
    let same_mapping = |ours: &Form<SoundMapping>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        let mut keywords: Vec<u64> =
            map_entries(theirs.address + 0x20, 8).into_iter().map(|entry| entry.get(0)).collect();
        keywords.sort_unstable();
        let mut our_keywords = raw_all(&data.keywords);
        our_keywords.sort_unstable();
        assert_eq!(our_keywords, keywords);
        let mut tails: Vec<(u32, u64)> =
            map_entries(theirs.address + 0x50, 0x10).into_iter().map(|entry| (entry.get(0), entry.get(8))).collect();
        tails.sort_unstable();
        let mut our_tails: Vec<_> = data.indoor_tails.iter().map(|&(kind, sound)| (kind, raw(sound))).collect();
        our_tails.sort_unstable();
        assert_eq!(our_tails, tails);
        let sounds = [raw(data.sound), raw(data.outdoor_tail), raw(data.vats_sound)];
        assert_eq!((sounds, data.vats_threshold.to_bits()), (theirs.get(0x80), theirs.get(0x98)));
    };
    compare::<SoundMapping>(&[], &[], true, same_mapping);
    let same_tags = |ours: &Form<SoundTags>, theirs: &GameForm| unsafe {
        let entries = map_entries(theirs.address + 0x20, 0x10);
        let theirs = entries.iter().map(|entry| (text(entry, 0), entry.get::<u64>(8)));
        assert_eq!(sorted(ours.data.sounds.iter().map(|(name, sound)| (name.clone(), raw(*sound)))), sorted(theirs));
    };
    compare::<SoundTags>(&[b"TNAM"], &[], false, same_tags);

    // Labels, kinds and names that are there twice.
    let part = |tag: &[u8; 4], numbers: &[u32], text: &[u8]| {
        field(Tag(*tag), &[numbers.iter().flat_map(|number| number.to_le_bytes()).collect(), text.to_vec()].concat())
    };
    let labels = [[5, 1], [6, 2], [5, 3], [0, 0], [6, 0]];
    let data =
        labels.map(|numbers| [part(b"KNAM", &numbers[..1], b""), part(b"RNAM", &numbers, b"")].concat()).concat();
    let theirs = game().load_form(SoundMapping::TAG, 131, &data);
    same_mapping(&read(131, &data, None), &theirs);
    let names =
        [(1, &b"SmallBark\0"[..]), (2, b"small\0"), (3, b"SMALLBARK\0"), (0, b"Small\0"), (4, b"\0"), (5, b"\0")];
    let data = names.map(|(sound, name)| part(b"TNAM", &[sound], name)).concat();
    let theirs = game().load_form(SoundTags::TAG, 131, &data);
    same_tags(&read(131, &data, None), &theirs);
    let branch = read::<DialogueBranch>(131, &part(b"QNAM", &[0x1234], b""), None);
    assert_eq!(raw(branch.data.quest), 0x1234);
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn small_records_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<Footstep>(&[b"ANAM"], &[], true, |ours, theirs| unsafe {
        assert_eq!(ours.data.tag.to_lowercase(), text(theirs, 0x20).to_lowercase());
        assert_eq!(raw(ours.data.impacts), theirs.get::<u64>(0x28));
    });
    compare::<FootstepSet>(&[b"XCNT"], &[], false, |ours, theirs| unsafe {
        for (place, steps) in ours.data.steps.iter().enumerate() {
            let steps: Vec<_> = steps.iter().map(|step| raw(Some(*step))).collect();
            assert_eq!(steps, theirs.array::<u64>(0x20 + place * 0x18));
        }
    });
    compare::<DialogueBranch>(&[], &[], true, |ours, theirs| unsafe {
        let DialogueBranch { quest, first_topic, flags, kind } = &ours.data;
        assert_eq!((*flags, *kind), (theirs.get(0x20), theirs.get(0x38)));
        // The original looks for the quest at once, and there is none.
        assert_eq!((0, raw(*first_topic)), (theirs.get::<u64>(0x28), theirs.get(0x30)), "{quest:?}");
    });
    let same_zone = |ours: &Form<EncounterZone>, theirs: &GameForm| unsafe {
        let EncounterZone { owner, location, owner_rank, least_level, flags, highest_level } = &ours.data;
        assert_eq!([raw(*owner), raw(*location)], theirs.get::<[u64; 2]>(0x20));
        let bytes = [owner_rank.cast_unsigned(), *least_level, *flags, highest_level.cast_unsigned()];
        assert_eq!(bytes, theirs.get::<[u8; 4]>(0x30));
    };
    compare::<EncounterZone>(&[], &[], true, same_zone);
    // Right before and after a change.
    for version in [38, 39] {
        let data = field(Tag(*b"DATA"), &[1, 0, 0, 0, 2, 0, 0, 0, 3, 4, 5, 6]);
        let theirs = game().load_form(EncounterZone::TAG, version, &data);
        same_zone(&read(version, &data, None), &theirs);
    }
    compare::<Zoom>(&[], &[], true, |ours, theirs| unsafe {
        let Zoom { factor, overlay, image, offset } = &ours.data;
        assert_eq!((factor.to_bits(), *overlay), (theirs.get(0x20), theirs.get(0x24)));
        assert_eq!((offset.map(f32::to_bits), raw(*image)), (theirs.get(0x2c), theirs.get(0x38)));
    });
    let same_object = |ours: &Form<AnimationObject>, theirs: &GameForm| {
        same_swapped_model(&ours.data.model, theirs, 0x20);
        assert_eq!(shown(&ours.data.unload_event).to_lowercase(), text(theirs, 0x68).to_lowercase());
    };
    compare::<AnimationObject>(&[b"MODL", b"MODT", b"BNAM"], &[b"MODD"], false, same_object);
    // An empty event does not replace another one.
    let data = [field(Tag(*b"BNAM"), b"Unload\0"), field(Tag(*b"BNAM"), b"\0")].concat();
    let theirs = game().load_form(AnimationObject::TAG, 131, &data);
    same_object(&read(131, &data, None), &theirs);
    compare::<DefaultObject>(&[], &[], true, |ours, theirs| unsafe {
        assert_eq!(raw(ours.data.form), theirs.get::<u64>(0x20));
    });
}

fn same_snapshot(ours: &Form<SoundSnapshot>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    let (mut volumes, priority): (Vec<(u64, u32)>, u8) = unsafe {
        let entries = map_entries(theirs.address + 0x20, 0x10);
        (entries.iter().map(|entry| (entry.get(0), entry.get(8))).collect(), theirs.get(0x50))
    };
    volumes.sort_unstable();
    let ours_with_bits = ours.data.volumes.iter().map(|&(category, volume)| (raw(category), volume.to_bits()));
    let mut our_volumes: Vec<_> = ours_with_bits.collect();
    our_volumes.sort_unstable();
    assert_eq!((our_volumes, ours.data.priority), (volumes, priority));
}

fn same_reverb(ours: &Form<Reverb>, theirs: &GameForm) {
    let ours = &ours.data;
    let loudness = [ours.filter, ours.high_filter, ours.reflections, ours.reverb];
    let others = [ours.high_decay, ours.reflection_delay, ours.reverb_delay, ours.diffusion, ours.density];
    // SAFETY: the places and types are those of `BGSReverbParameters`.
    unsafe {
        assert_eq!(([ours.decay_time, ours.high_frequency], ours.kind), (theirs.get(0x28), theirs.get(0x38)));
        assert_eq!((loudness, others), (theirs.get(0x2c), theirs.get(0x30)));
    }
}

fn same_effects(ours: &Form<EffectChain>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes. All effects take as much memory.
    let theirs: Vec<(usize, [u32; 4])> = unsafe {
        let effects = theirs.array::<usize>(0x28).into_iter().map(|address| GameForm { address });
        effects.map(|effect| (effect.get(0), effect.get(8))).collect()
    };
    assert_eq!(ours.data.effects.len(), theirs.len());
    for (ours, (class, numbers)) in ours.data.effects.iter().zip(theirs) {
        // The addresses are those of the classes' virtual functions.
        match *ours {
            SoundEffect::Overdrive { gain_before, gain_after, low_threshold, high_threshold } => {
                let ours = [gain_before, gain_after, low_threshold, high_threshold];
                assert_eq!((0x1_42e0_93d8, ours.map(f32::to_bits)), (class, numbers));
            }
            SoundEffect::Filter { frequency, sharpness, mode } => {
                let ours = [frequency.to_bits(), sharpness.to_bits(), mode];
                assert_eq!((0x1_42e0_9428, &ours[..]), (class, &numbers[..3]));
            }
            SoundEffect::Delay { wet, feedback, delay } => {
                assert_eq!((0x1_42e0_9478, &[wet.to_bits(), feedback.to_bits(), delay][..]), (class, &numbers[..3]));
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn acoustics_mean_the_same() {
    // For a field that is too short, the original takes what is behind it in memory.
    compare::<SoundSnapshot>(&[], &[], false, same_snapshot);
    compare::<Reverb>(&[], &[], false, same_reverb);
    compare::<AcousticSpace>(&[], &[], true, |ours, theirs| {
        let AcousticSpace { sound, region, reverb, weather_attenuation, is_interior } = &ours.data;
        // SAFETY: the places and types are those of `BGSAcousticSpace`.
        unsafe {
            assert_eq!([raw(*sound), raw(*region), raw(*reverb)], theirs.get::<[u64; 3]>(0x68));
            assert_eq!((*weather_attenuation, *is_interior), (theirs.get(0x80), theirs.get::<u8>(0x82) != 0));
        }
    });
    compare::<EffectChain>(&[b"KNAM"], &[], false, same_effects);

    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            let kinds = [0x8648_04be_u32, 0xef57_5f7f, 0x1883_7b4f, 5];
            if random.below(5) > 0 {
                data.extend(field(Tag(*b"KNAM"), &kinds[random.below(4) as usize].to_le_bytes()));
            }
            let size = [16, 20, 12, 24][random.below(4) as usize % (1 + random.below(4) as usize)];
            let mut value: Vec<u8> = (0..size / 4).flat_map(|_| random.number().to_le_bytes()).collect();
            value[..4].copy_from_slice(&u32::from(random.below(8) > 0).to_le_bytes());
            data.extend(field(Tag(*b"DNAM"), &value));
        }
        compare_one(131, &data, same_effects);

        // The same categories more than once, and numbers at the borders.
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            let number = random.number();
            data.extend(field(Tag(*b"CNAM"), &[random.below(4).to_le_bytes(), number.to_le_bytes()].concat()));
        }
        compare_one(131, &data, same_snapshot);
        let times = [0_u16, 19, 20, 21, 99, 100, 101, 19_999, 20_000, 20_001, 65_535];
        let mut data: Vec<u8> = (0..14).map(|_| random.below(256) as u8).collect();
        for place in [0, 2] {
            data[place..place + 2].copy_from_slice(&times[random.below(11) as usize].to_le_bytes());
        }
        let data = field(Tag(*b"DATA"), &data);
        compare_one(131, &data, same_reverb);
    }
}

/// The first of 256 numbers of forms that the game finds a weather for, and behind them of ones with a global.
const WEATHERS: u32 = 0xf1_2300;

/// Lets the game find a weather and a global in this thread, which it wants to have when it reads a climate.
fn make_weathers() {
    make_labels();
    let weather = game().load_form(Tag(*b"WTHR"), 131, &[]).address;
    let global = game().load_form(Global::TAG, 131, &[]).address;
    WEATHER_AND_GLOBAL.set(Some([weather, global]));
}

fn same_climate(ours: &Form<Climate>, theirs: &GameForm) {
    let ours = &ours.data;
    same_path(&ours.night_sky, theirs, 0x28);
    same_path(&ours.sun, theirs, 0x68);
    same_path(&ours.sun_glare, theirs, 0x78);
    let ([rise, risen], [set, gone]) = (ours.sunrise, ours.sunset);
    // SAFETY: the places and types are those of `TESClimate`.
    unsafe { assert_eq!([rise, risen, set, gone, ours.volatility, ours.moons], theirs.get::<[u8; 6]>(0x80)) };
    same_weathers(&ours.weathers, theirs, 0x50);
}

fn same_weathers(ours: &[ClimateWeather], theirs: &GameForm, offset: usize) {
    let is = |id: u32, kind: u32| id & 0xff_ff00 == WEATHERS + kind * 0x100;
    // The port keeps those that do not exist.
    let weathers = ours.iter().filter(|weather| is(weather.weather.id.0, 0));
    let weathers: Vec<_> = weathers.map(|ours| (ours.chance, is(raw(ours.chance_from) as u32, 1))).collect();
    // SAFETY: the places and types are those of `WeatherEntry`.
    let theirs =
        list(theirs, offset).into_iter().map(|theirs| unsafe { (theirs.get(8), theirs.get::<u64>(0x10) != 0) });
    assert_eq!(weathers, theirs.collect::<Vec<_>>());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn climates_mean_the_same() {
    make_weathers();
    compare::<Climate>(&[b"MODL", b"MODT", b"FNAM", b"GNAM"], &[], false, same_climate);
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..random.below(3) {
            let entries = (0..random.below(9)).flat_map(|_| {
                let kind = |random: &mut Random| WEATHERS + random.below(5) / 2 * 0x100 + random.below(256);
                [kind(&mut random), random.below(4), kind(&mut random)]
            });
            let mut value: Vec<u8> = entries.flat_map(u32::to_le_bytes).collect();
            // A part of another one.
            value.extend(vec![1; random.below(3) as usize * 4]);
            data.extend(field(Tag(*b"WLST"), &value));
        }
        compare_one(131, &data, same_climate);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn landscape_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<GroundTexture>(&[], &[], true, |ours, theirs| unsafe {
        let GroundTexture { textures, material, friction, restitution, specular_exponent, grasses } = &ours.data;
        assert_eq!([raw(*textures), raw(*material)], [theirs.get(0x20), theirs.get::<u64>(0x30)]);
        assert_eq!(([*friction, *restitution], *specular_exponent), (theirs.get(0x28), theirs.get(0x38)));
        let theirs: Vec<_> = list(theirs, 0x40).iter().map(|grass| grass.address as u32).collect();
        assert_eq!(grasses.iter().map(|grass| grass.id.0).collect::<Vec<_>>(), theirs);
    });
    compare::<Grass>(&[b"MODL", b"MODT"], &[], false, |ours, theirs| unsafe {
        let ours = &ours.data;
        same_model(&ours.model, theirs, 0x68);
        let [least, greatest] = ours.slopes;
        assert_eq!([ours.density, least, greatest], theirs.get::<[u8; 3]>(0x98));
        assert_eq!((ours.water_distance, ours.water), (theirs.get(0x9c), theirs.get(0xa0)));
        let ranges = [ours.position_range, ours.height_range, ours.color_range, ours.wave_period];
        assert_eq!((ranges.map(f32::to_bits), ours.flags), (theirs.get(0xa4), theirs.get(0xb4)));
    });
    let rare = [b"SNAM", b"PFIG", b"MODS", b"MODC", b"MODD"];
    let same_tree = |ours: &Form<Tree>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!(shown(&ours.title), text(theirs, 0xb0));
        same_swapped_model(&ours.model, theirs, 0x68);
        assert_eq!([raw(ours.harvest_sound), raw(ours.product)], theirs.get::<[u64; 2]>(0xc0));
        assert_eq!((ours.chances, ours.movement.numbers().map(f32::to_bits)), (theirs.get(0xd0), theirs.get(0xd8)));
    };
    compare::<Tree>(&[b"MODL", b"MODT"], &rare, false, same_tree);
    // Its numbers are only read if there are all of them.
    for size in [0, 44, 48, 52] {
        compare_one(131, &field(Tag(*b"CNAM"), &vec![1; size]), same_tree);
    }
    let same_cover = |ours: &Form<CoverMaterial>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        same_model(&ours.model, theirs, 0x20);
        let scales = [ours.falloff_scale, ours.falloff_bias, ours.noise_scale, ours.material_scale];
        assert_eq!((scales.map(f32::to_bits), ours.direction.map(f32::to_bits)), (theirs.get(0x58), theirs.get(0x68)));
        assert_eq!((ours.normal_dampener.to_bits(), ours.single_pass), (theirs.get(0x74), theirs.get(0x84)));
        assert_eq!(ours.color.map(f32::to_bits), theirs.get::<[u32; 3]>(0x78));
        let files = theirs.array::<[u64; 2]>(0xa0);
        assert_eq!(ours.properties.len(), files.len());
        for (ours, [address, size]) in ours.properties.iter().zip(files) {
            assert_eq!(**ours, *std::slice::from_raw_parts(address as *const u8, size as u32 as usize));
        }
    };
    compare::<CoverMaterial>(&[b"MODL", b"DNAM"], &[], false, same_cover);
    let files = [&b"One"[..], b"", b"Two"].map(|file| field(Tag(*b"DNAM"), file)).concat();
    compare_one(131, &files, same_cover);
}

fn same_head_part(ours: &Form<HeadPart>, theirs: &GameForm) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    same_swapped_model(&ours.model, theirs, 0x30);
    // SAFETY: the places and types are those of `BGSHeadPart`.
    unsafe {
        assert_eq!((ours.flags, ours.kind), (theirs.get(0x70), theirs.get(0x74)));
        assert_eq!(raw_all(&ours.extra_parts), theirs.array::<u64>(0x78));
        assert_eq!(raw(ours.textures), theirs.get::<u64>(0x90));
        assert_eq!([raw(ours.color), raw(ours.races)], theirs.get::<[u64; 2]>(0x158));
    }
    for (place, shape) in ours.shapes.iter().enumerate() {
        same_path(shape, theirs, 0xd0 + place * 0x30);
    }
    same_conditions(&ours.conditions, &conditions(theirs, 0x168));
}

fn same_message(ours: &Form<Message>, theirs: &GameForm) {
    let ours = &ours.data;
    let texts = [&ours.title, &ours.short_title, &ours.film].map(shown);
    assert_eq!(texts, [text(theirs, 0x28), text(theirs, 0x70), text(theirs, 0x68)]);
    // SAFETY: the places and types are those of `BGSMessage`.
    unsafe {
        assert_eq!(ours.text.is_some(), theirs.get::<u32>(0x3c) != 0);
        assert_eq!([raw(ours.icon), raw(ours.quest)], theirs.get::<[u64; 2]>(0x48));
        assert_eq!([ours.flags, ours.time], theirs.get::<[u32; 2]>(0x78));
    }
    let buttons = list(theirs, 0x58);
    assert_eq!(ours.buttons.len(), buttons.len());
    for (ours, theirs) in ours.buttons.iter().zip(&buttons) {
        assert_eq!(ours.text, text(theirs, 0));
        same_conditions(&ours.conditions, &conditions(theirs, 8));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn head_parts_messages_and_markers_mean_the_same() {
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM0", b"NAM1", b"CTDA", b"CIS1", b"CIS2"];
    compare::<HeadPart>(&texts, &[b"MODS", b"MODC", b"MODD", b"CNAM"], false, same_head_part);
    // The number of the last shape is forgotten when another record replaces the form.
    let shape = field(Tag(*b"NAM1"), b"Shape.tri\0");
    let data = [&field(Tag(*b"NAM0"), &[2, 0, 0, 0])[..], &shape].concat();
    let theirs = game().load_form(HeadPart::TAG, 131, &data);
    let ours = read(131, &data, None);
    same_head_part(&ours, &theirs);
    game().load_form_again(&theirs, HeadPart::TAG, 131, &shape);
    same_head_part(&read(131, &shape, Some(&ours)), &theirs);
    let texts = [b"FULL", b"DESC", b"NNAM", b"SNAM", b"ITXT", b"CTDA", b"CIS1", b"CIS2"];
    compare::<Message>(&texts, &[], false, same_message);
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_marker = |ours: &Form<IdleMarker>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        same_keywords(&ours.keywords, theirs, 0x68);
        same_model(&ours.model, theirs, 0x88);
        same_idles(&ours.animations, theirs.address + 0xb8);
        assert_eq!([raw(ours.archetype), raw(ours.flavor)], theirs.get::<[u64; 2]>(0xd8));
    };
    make_labels();
    let texts = [b"MODL", b"MODT", b"KSIZ", b"KWDA", b"IDLC"];
    compare::<IdleMarker>(&texts, &[b"PNAM"], false, same_marker);
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(5) {
            let count = random.below(3);
            let animations: Vec<u8> = (0..count).flat_map(|_| random.below(1000).to_le_bytes()).collect();
            data.extend(match random.below(3) {
                0 => field(Tag(*b"IDLC"), &[count as u8]),
                1 => field(Tag(*b"IDLC"), &(count + random.below(2) * 0x100).to_le_bytes()),
                _ => field(Tag(*b"IDLA"), &animations),
            });
        }
        compare_one(131, &data, same_marker);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn aim_models_and_splines_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<AimModel>(&[], &[], true, |ours, theirs| unsafe {
        let ours = &ours.data;
        let angles = [ours.least_angle, ours.greatest_angle, ours.angle_per_shot, ours.recovery];
        assert_eq!((angles.map(f32::to_bits), ours.recovery_delay), (theirs.get(0x20), theirs.get(0x30)));
        let springs = [ours.sneaking, ours.recoil_spring, ours.recoil_spring_aiming];
        let recoil = [ours.greatest_recoil, ours.least_recoil, ours.recoil_from_hip];
        assert_eq!((springs.map(f32::to_bits), recoil.map(f32::to_bits)), (theirs.get(0x34), theirs.get(0x40)));
        let last = [ours.recoil_arc, ours.recoil_arc_turn, ours.aiming, ours.stability];
        assert_eq!((ours.runaway_shots, last.map(f32::to_bits)), (theirs.get(0x4c), theirs.get(0x50)));
    });
    let same_spline = |ours: &Form<Spline>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!((ours.tiles.to_bits(), [ours.slices, ours.flags]), (theirs.get(0x68), theirs.get(0x6c)));
        let [red, green, blue] = ours.color;
        let numbers = [red, green, blue, ours.wind_sensibility, ours.flexibility].map(f32::to_bits);
        assert_eq!((numbers, raw(ours.textures)), (theirs.get(0x70), theirs.get(0x88)));
    };
    compare::<Spline>(&[], &[b"TNAM"], true, same_spline);
    // Right before and after a change, with fields of the same length. The original sets the last byte that it reads to
    // 0 if there are more.
    let mut numbers = [1; 28];
    numbers[19] = 0;
    for version in [130, 131] {
        compare_one(version, &field(Tag(*b"DNAM"), &numbers), same_spline);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn lights_mean_the_same() {
    const NAME: usize = 0x1_4015_99b0;

    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_light = |ours: &Form<Light>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        // Few lights have a name, so the game has a list of them.
        let name = game().function::<unsafe extern "win64" fn(usize) -> *const c_char>(NAME)(theirs.address);
        assert_eq!(shown(&ours.title), f4_formats::reader::text(CStr::from_ptr(name).to_bytes()));
        same_swapped_model(&ours.model, theirs, 0x68);
        same_destructible(&ours.destructible, theirs, 0xf0);
        same_properties(&ours.properties, theirs, 0x118);
        same_keywords(&ours.keywords, theirs, 0x128);
        assert_eq!((ours.weight.to_bits(), ours.value), (theirs.get(0xd8), theirs.get(0xe8)));
        let color = u32::from_le_bytes(ours.color);
        assert_eq!((ours.time, [ours.radius, color, ours.flags]), (theirs.get(0x148), theirs.get(0x14c)));
        let beam = [ours.falloff_exponent, ours.field_of_view, ours.near_distance];
        let flicker = [ours.flicker_rate, ours.flicker_strength, ours.flicker_movement];
        assert_eq!((beam.map(f32::to_bits), flicker.map(f32::to_bits)), (theirs.get(0x158), theirs.get(0x164)));
        let attenuation = [ours.attenuation_constant, ours.attenuation_scalar, ours.attenuation_exponent];
        let last = [ours.god_rays_near, ours.fade].map(f32::to_bits);
        assert_eq!((attenuation.map(f32::to_bits), last), (theirs.get(0x170), theirs.get(0x17c)));
        assert_eq!(raw(ours.sound), theirs.get::<u64>(0x188));
        same_path(&ours.gobo, theirs, 0x198);
        assert_eq!([raw(ours.lens_flare), raw(ours.god_rays)], theirs.get::<[u64; 2]>(0x1b0));
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM0", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<Light>(&texts, &[b"MODS", b"MODC", b"MODD", b"SNAM"], false, same_light);
    let mut random = Random::new(1);
    let borders = [0.0, -0.0, -1.0, 1.0, 0.5, -0.5, 1.5, 2.0, f32::NAN, f32::INFINITY, 90.0];
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..=random.below(2) {
            let mut numbers: Vec<u8> = (0..16).flat_map(|_| borders[random.below(11) as usize].to_le_bytes()).collect();
            // Older versions have less.
            numbers.truncate([48, 56, 60, 64][random.below(4) as usize]);
            data.extend(field(Tag(*b"DATA"), &numbers));
        }
        compare_one(131, &data, same_light);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn combat_styles_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of `TESCombatStyle`.
    compare::<CombatStyle>(&[], &[], true, |ours, theirs| unsafe {
        let ours = &ours.data;
        let same = |ours: Vec<f32>, offset: usize| {
            let theirs: Vec<u32> = (0..ours.len()).map(|place| theirs.get(offset + place * 4)).collect();
            assert_eq!(ours.into_iter().map(f32::to_bits).collect::<Vec<_>>(), theirs);
        };
        same(ours.general.numbers(), 0x20);
        same(ours.melee.numbers(), 0x50);
        same(vec![ours.accuracy], 0x78);
        let close = &ours.close;
        same(vec![close.circle, close.fallback, close.flank_distance, close.stalk_time, close.charge_distance], 0x7c);
        same(vec![close.flip_throw_chance, close.sprint_charge_chance, close.sideswipe_chance], 0x90);
        same(vec![close.disengage_chance], 0x9c);
        assert_eq!((close.most_throw_targets, close.flank_variance.to_bits()), (theirs.get(0xa0), theirs.get(0xa4)));
        same(ours.far.numbers(), 0xa8);
        same(vec![ours.cover_distance], 0xbc);
        same(ours.flight.numbers(), 0xc0);
        assert_eq!(ours.flags, theirs.get::<u32>(0xe0));
    });
}

fn same_music_track(ours: &Form<MusicTrack>, theirs: &GameForm) {
    let ours = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(0x30) };
        if ours.kind == MusicTrackKind::None {
            return assert_eq!(theirs.address, 0);
        }
        let list = GameForm { address: theirs.get(0x10) };
        let found = if list.address == 0 { Vec::new() } else { conditions(&list, 0) };
        same_conditions(&ours.conditions.list, &found);
        match &ours.kind {
            MusicTrackKind::None => unreachable!(),
            MusicTrackKind::File(MusicFile { file, finale, cues, repeated }) => {
                let hashes =
                    [file, finale].map(|file| file.as_ref().map_or([0; 3], |file| hash(&in_folder(file, "music\\"))));
                assert_eq!(hashes, theirs.get::<[[u32; 3]; 2]>(0x18));
                assert_eq!(*cues, theirs.array::<f32>(0x30));
                let part = GameForm { address: theirs.get(0x58) };
                assert_eq!(repeated.is_some(), part.address != 0);
                if let Some(ours) = repeated {
                    assert_eq!([ours.begin.to_bits(), ours.end.to_bits(), ours.count], part.get::<[u32; 3]>(0));
                }
            }
            MusicTrackKind::Palette { layers, duration, fade_out } => {
                for (place, layer) in layers.iter().enumerate() {
                    let layer: Vec<_> = layer.iter().map(|track| raw(Some(*track))).collect();
                    assert_eq!(layer, theirs.array::<u64>(0x18 + place * 0x18));
                }
                assert_eq!([duration.to_bits(), fade_out.to_bits()], theirs.get::<[u32; 2]>(0x6c));
            }
            MusicTrackKind::Silence(duration) => assert_eq!(duration.to_bits(), theirs.get::<u32>(0x18)),
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn music_means_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<MusicType>(&[], &[], true, |ours, theirs| unsafe {
        let MusicType { flags, priority, ducking, fade, tracks } = &ours.data;
        assert_eq!((*flags, *priority), (theirs.get(0x28), theirs.get(0x2c)));
        assert_eq!((*ducking, fade.to_bits()), (theirs.get(0x2e), theirs.get(0x30)));
        assert_eq!(raw_all(tracks), theirs.array::<u64>(0x50));
    });
    let texts = [b"CNAM", b"ANAM", b"BNAM", b"CITC", b"CTDA", b"CIS1", b"CIS2", b"SNAM", b"FNAM"];
    compare::<MusicTrack>(&texts, &[], false, same_music_track);
    let conditions = |count: u32, values: &[u8]| {
        let conditions = values.iter().flat_map(|value| {
            let mut condition = [0; 32];
            condition[4] = *value;
            field(Tag(*b"CTDA"), &condition)
        });
        [field(Tag(*b"CITC"), &count.to_le_bytes()), conditions.collect()].concat()
    };
    let kind = field(Tag(*b"CNAM"), &0xa1a9_c4d5_u32.to_le_bytes());
    for lists in [
        conditions(2, &[1, 2]),
        // More than it says.
        conditions(1, &[1, 2]),
        conditions(0, &[1]),
        // Only the last list counts.
        [conditions(2, &[1, 2]), conditions(1, &[3])].concat(),
        conditions(1, &[1])[10..].to_vec(),
    ] {
        compare_one(131, &[kind.clone(), lists].concat(), same_music_track);
    }
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let mut data = Vec::new();
        let kinds = [0x6ed7_e048_u32, 0x23f6_78c3, 0xa1a9_c4d5];
        data.extend(field(Tag(*b"CNAM"), &kinds[random.below(3) as usize].to_le_bytes()));
        for _ in 0..random.below(6) {
            let numbers: Vec<u8> = (0..random.below(6)).flat_map(|_| random.below(5).to_le_bytes()).collect();
            data.extend(match random.below(5) {
                // At most two borders between layers.
                0 => {
                    let layers: Vec<_> = (0..=random.below(3))
                        .map(|_| (0..random.below(3)).map(|_| 1 + random.below(9)).collect::<Vec<_>>())
                        .collect();
                    let tracks = layers.join(&0);
                    field(Tag(*b"SNAM"), &tracks.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>())
                }
                1 => field(Tag(*b"FNAM"), &numbers),
                2 => field(Tag(*b"LNAM"), &[random.below(9), 5, random.below(9)].map(u32::to_le_bytes).concat()),
                3 => field(Tag(*b"FLTV"), &random.below(9).to_le_bytes()),
                _ => field(Tag(*b"DNAM"), &random.below(9).to_le_bytes()),
            });
        }
        compare_one(131, &data, same_music_track);
    }
}

fn same_loading_screen(ours: &Form<LoadingScreen>, theirs: &GameForm) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.text), text(theirs, 0x30));
    same_conditions(&ours.conditions, &conditions(theirs, 0x20));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(0x28) };
        assert_eq!(ours.model.is_some(), theirs.address != 0);
        let Some(LoadingModel { object, rotation, camera_path, transform, zoom }) = &ours.model else { return };
        assert_eq!((raw(*object), *rotation), (theirs.get(0), theirs.get(8)));
        same_path(camera_path, &theirs, 0x18);
        assert_eq!((raw(*transform), zoom.map(f32::to_bits)), (theirs.get(0x40), theirs.get(0x48)));
    }
}

fn same_collection(ours: &Form<StaticCollection>, theirs: &GameForm) {
    let ours = &ours.data;
    same_swapped_model(&ours.model, theirs, 0x68);
    // SAFETY: the places and types are those of the original's classes.
    let theirs: BTreeMap<u64, Vec<[u32; 7]>> = unsafe {
        let map: usize = theirs.get(0xa8);
        let entries = if map == 0 { Vec::new() } else { map_entries(map, 0x10) };
        let placements = |entry: &GameForm| {
            // The list has the items themselves and not their addresses, the last one first.
            let first = Some(GameForm { address: entry.get(8) });
            let nodes = std::iter::successors(first, |node| {
                Some(GameForm { address: node.get(0x20) }).filter(|node| node.address != 0)
            });
            let mut placements: Vec<[u32; 7]> = nodes.map(|node| node.get(0)).collect();
            placements.reverse();
            placements
        };
        entries.iter().map(|entry| (entry.get(0), placements(entry))).collect()
    };
    let ours = ours.objects.iter().map(|(object, placements)| {
        let placements = placements.iter().map(|Placement { position: [x, y, z], angles: [a, b, c], scale }| {
            [x, y, z, a, b, c, scale].map(|number| number.to_bits())
        });
        (raw(Some(*object)), placements.collect())
    });
    assert_eq!(ours.collect::<BTreeMap<_, _>>(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn loading_screens_and_collections_mean_the_same() {
    let texts = [b"DESC", b"CTDA", b"CIS1", b"CIS2", b"MOD2"];
    compare::<LoadingScreen>(&texts, &[b"NNAM"], false, same_loading_screen);
    for data in [
        field(Tag(*b"MOD2"), b"Path.nif\0"),
        field(Tag(*b"MOD2"), b""),
        field(Tag(*b"ONAM"), &[1, 0, 2, 0]),
        field(Tag(*b"TNAM"), &[1; 4]),
        field(Tag(*b"ZNAM"), &[1; 8]),
    ] {
        compare_one(131, &data, same_loading_screen);
    }
    compare::<StaticCollection>(&[b"FULL", b"MODL", b"MODT"], &[b"MODD"], false, same_collection);
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(8) {
            data.extend(if random.below(2) == 0 {
                field(Tag(*b"ONAM"), &random.below(4).to_le_bytes())
            } else {
                let numbers = (0..random.below(20)).flat_map(|_| random.below(1000).to_le_bytes());
                field(Tag(*b"DATA"), &numbers.collect::<Vec<_>>())
            });
        }
        compare_one(131, &data, same_collection);
    }

    make_labels();
    register_cells_and_doors();
    // SAFETY: the places and types are those of the original's classes.
    compare::<TalkingActivator>(&USABLE_TEXTS, &[b"MODC"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        same_activator(&ours.data.activator, theirs);
        assert_eq!(raw(ours.data.voice), theirs.get::<u64>(0x150));
    });
}

fn same_story_node(ours: &StoryNode, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSStoryManagerNodeBase`.
    unsafe {
        assert_eq!([raw(ours.parent), raw(ours.previous)], theirs.get::<[u64; 2]>(0x28));
        assert_eq!([ours.most_quests, ours.flags], theirs.get::<[u32; 2]>(0x38));
    }
    same_conditions(&ours.conditions.list, &conditions(theirs, 0x40));
}

/// What a `BSTHashMap` from quests to numbers at this offset has.
fn quest_numbers(form: &GameForm, offset: usize) -> BTreeMap<u64, u32> {
    // SAFETY: the callers know that there is one.
    unsafe { map_entries(form.address + offset, 0x10) }
        .iter()
        // SAFETY: the quest and the number are at the front of each entry.
        .map(|entry| unsafe { (entry.get(0), entry.get(8)) })
        .collect()
}

fn same_story_quests(ours: &Form<StoryQuests>, theirs: &GameForm) {
    // The game takes the plugin of the form for these, and the test has none.
    let raw = |quest| raw(quest) & 0xff_ffff;
    let StoryQuests { node, quests_to_start, hours_until_reset, quests, .. } = &ours.data;
    same_story_node(node, theirs);
    // SAFETY: the places and types are those of `BGSStoryManagerQuestNode`.
    unsafe {
        let children: Vec<_> = quests.iter().map(|quest| raw(quest.quest)).collect();
        assert_eq!((children, *quests_to_start), (theirs.array::<u64>(0x48), theirs.get(0xc0)));
    }
    let flags = quests.iter().filter_map(|quest| Some((raw(quest.quest), quest.flags?)));
    assert_eq!(flags.collect::<BTreeMap<_, _>>(), quest_numbers(theirs, 0x60));
    let hours = quests.iter().map(|quest| (raw(quest.quest), quest.hours_until_reset));
    let hours = std::iter::once((0, *hours_until_reset)).chain(hours);
    let hours: BTreeMap<_, _> = hours.filter_map(|(quest, hours)| Some((quest, hours?.to_bits()))).collect();
    assert_eq!(hours, quest_numbers(theirs, 0x90));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn story_nodes_and_idles_mean_the_same() {
    let texts = [b"CTDA", b"CIS1", b"CIS2", b"CITC", b"QNAM"];
    compare::<StoryBranch>(&texts, &[], false, |ours, theirs| same_story_node(&ours.data.node, theirs));
    // The number of conditions twice, with one too many behind it.
    let [count, condition] = [(*b"CITC", 4), (*b"CTDA", 32)].map(|(tag, size)| {
        let mut value = vec![0; size];
        value[0] = 1;
        field(Tag(tag), &value)
    });
    let text = field(Tag(*b"CIS1"), b"text\0");
    let twice = [&count, &condition, &count, &condition, &condition, &text].map(Vec::as_slice).concat();
    compare_one::<StoryBranch>(131, &twice, |ours, theirs| same_story_node(&ours.data.node, theirs));
    // SAFETY: the event is there.
    compare::<StoryEvent>(&texts, &[], false, |ours, theirs| unsafe {
        same_story_node(&ours.data.node, theirs);
        assert_eq!(u64::from(u32::from_le_bytes(ours.data.event)), theirs.get::<u64>(0x60));
    });
    compare::<StoryQuests>(&texts, &[], false, same_story_quests);
    let mut random = Random::new(1);
    for _ in 0..3000 {
        let number = |tag, number: u32| field(Tag(tag), &number.to_le_bytes());
        let mut data = Vec::new();
        if random.below(2) == 0 {
            data.extend(number(*b"MNAM", random.below(5)));
        }
        if random.below(2) == 0 {
            data.extend(number(*b"HNAM", random.below(100)));
        }
        let quests = random.below(5);
        // Fewer than there are: the others are ignored.
        data.extend(number(*b"QNAM", random.below(quests + 1)));
        for _ in 0..quests {
            data.extend(number(*b"NNAM", 1 + random.below(3)));
            if random.below(2) == 0 {
                data.extend(number(*b"FNAM", random.below(4)));
            }
            if random.below(2) == 0 {
                data.extend(number(*b"RNAM", random.below(100)));
            }
        }
        compare_one(131, &data, same_story_quests);
    }

    // The game adds each animation to a list of all, which does not exist here.
    unsafe extern "win64" fn add_nothing(_: usize, _: usize) {}
    // SAFETY: this is `TESIdleManager::AddLoadedIdle`, with the same parameters.
    unsafe { game().replace(0x1_405a_a220, add_nothing as *const c_void) };
    let same_idle = |ours: &Form<Idle>, theirs: &GameForm| {
        let ours = &ours.data;
        same_conditions(&ours.conditions, &conditions(theirs, 0x20));
        // SAFETY: the places and types are those of `TESIdleForm`.
        unsafe {
            assert_eq!((ours.loops, ours.flags), (theirs.get(0x28), theirs.get(0x2a)));
            assert_eq!(ours.replay_delay, theirs.get::<u16>(0x2c));
            assert_eq!([raw(ours.parent), raw(ours.previous)], theirs.get::<[u64; 2]>(0x38));
        }
        same_path(&ours.behavior, theirs, 0x48);
        same_path(&ours.event, theirs, 0x50);
        same_path(&ours.animation, theirs, 0x58);
    };
    compare::<Idle>(&[b"CTDA", b"CIS1", b"CIS2", b"DNAM", b"ENAM", b"GNAM"], &[], false, same_idle);
    for tag in [b"DNAM", b"ENAM", b"GNAM"] {
        compare_one(131, &[field(Tag(*tag), b"One\0"), field(Tag(*tag), b"\0")].concat(), same_idle);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn water_means_the_same() {
    // SAFETY: the places and types are those of `TESWaterForm`.
    let same_water = |ours: &Form<Water>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        assert_eq!(shown(&ours.title), text(theirs, 0x28));
        for (place, texture) in ours.textures.iter().enumerate() {
            same_path(texture, theirs, 0x70 + place * 0x10);
        }
        assert_eq!([ours.opacity, ours.flags], theirs.get::<[u8; 2]>(0x98));
        assert_eq!([raw(ours.material), raw(ours.sound)], theirs.get::<[u64; 2]>(0xa0));
        assert_eq!(ours.weather_waters.map(raw), theirs.get::<[u64; 3]>(0x180));
        assert_eq!([raw(ours.drink_effect), raw(ours.touch_effect)], theirs.get::<[u64; 2]>(0x1c0));
        assert_eq!(raw(ours.image_space), theirs.get::<u64>(0x208));
        let velocities = [ours.velocity, ours.angular_velocity].map(|velocity| velocity.map(f32::to_bits));
        assert_eq!(velocities, theirs.get::<[[u32; 3]; 2]>(0x210));

        let look = &ours.look;
        let color = |color: [u8; 4]| f32::from_bits(u32::from_le_bytes(color));
        let numbers = [
            &[look.depth, color(look.shallow_color), color(look.deep_color), look.shallow_color_range][..],
            &[look.deep_color_range, look.shallow_alpha, look.deep_alpha, look.shallow_alpha_range],
            &[look.deep_alpha_range, color(look.underwater_color), look.underwater_amount, look.underwater_near],
            &[look.underwater_far, look.wave_strength, look.shallow_wave_falloff, look.deep_wave_falloff],
            &[look.reflection, look.fresnel, look.surface_effect_falloff, look.displacement_force],
            &[look.displacement_velocity, look.displacement_falloff, look.displacement_dampener],
            &[look.displacement_size, color(look.reflection_color), look.sun_specular_power],
            &[look.sun_specular_strength, look.sun_sparkle_power, look.sun_sparkle_strength, look.light_radius],
            &[look.light_brightness, look.shininess],
            &look.wind_directions,
            &look.wind_speeds,
            &look.amplitudes,
            &look.scales,
            &look.falloffs,
            &[look.silt_amount, color(look.light_silt_color), color(look.dark_silt_color)],
        ]
        .concat();
        assert_eq!(numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>(), theirs.get::<[u32; 50]>(0xb0));
        assert_eq!(look.has_reflections, theirs.get::<u8>(0x178) != 0);
    };
    compare::<Water>(&[b"FULL", b"NAM2", b"NAM3", b"NAM4"], &[], false, same_water);
    for data in [field(Tag(*b"DATA"), &[1; 201]), field(Tag(*b"DATA"), &[1; 2]), field(Tag(*b"TNAM"), &[1; 4])] {
        compare_one(131, &data, same_water);
    }
}

fn same_reaction(ours: &HitReaction, theirs: &GameForm, offset: usize) {
    same_path(&ours.first_bone, theirs, offset);
    same_path(&ours.last_bone, theirs, offset + 8);
    for (place, axis) in ["X", "Y", "Z"].iter().enumerate() {
        let name = ours.variables.as_ref().map(|start| format!("{start}{axis}Twist"));
        same_path(&name, theirs, offset + 0x10 + place * 8);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn body_parts_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_breaking = |ours: &Breaking, theirs: &GameForm, links: usize, impacts: usize, counts: [usize; 2]| unsafe {
        let Breaking { debris, debris_count, debris_scale, explosion, impacts: ours_impacts, decal_count } = ours;
        assert_eq!([raw(*debris), raw(*explosion)], theirs.get::<[u64; 2]>(links));
        assert_eq!(debris_scale.to_bits(), theirs.get::<u32>(links + 0x10));
        assert_eq!(raw(*ours_impacts), theirs.get::<u64>(impacts));
        assert_eq!([*debris_count, *decal_count], counts.map(|place| theirs.get::<u8>(place)));
    };
    let same_part = |ours: &BodyPart, theirs: &GameForm| unsafe {
        same_path(&ours.bone, theirs, 0);
        same_path(&ours.target, theirs, 8);
        same_path(&ours.reaction.variables, theirs, 0x10);
        same_reaction(&ours.reaction, theirs, 0x18);
        assert_eq!(shown(&ours.title), text(theirs, 0x40));
        same_path(&ours.gore, theirs, 0x48);
        same_model(&ours.debris, theirs, 0x50);
        let links = [raw(ours.torn_blood), raw(ours.blood_material), raw(ours.crippled_blood_material)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x128));
        let textures = [raw(ours.wound_textures), raw(ours.wound_border_textures)];
        assert_eq!(textures, theirs.get::<[u64; 2]>(0x140));

        let theirs = GameForm { address: theirs.address + 0x80 };
        let ours = &ours.numbers;
        assert_eq!(ours.damage.to_bits(), theirs.get::<u32>(0));
        same_breaking(&ours.exploding, &theirs, 8, 0x70, [0x9c, 0x9f]);
        same_breaking(&ours.tearing, &theirs, 0x20, 0x68, [0x9a, 0x9d]);
        same_breaking(&ours.crippling, &theirs, 0x38, 0x78, [0x9b, 0x9e]);
        let gore = [ours.gore_position, ours.gore_angles].map(|numbers| numbers.map(f32::to_bits));
        assert_eq!(gore, theirs.get::<[[u32; 3]; 2]>(0x4c));
        assert_eq!([raw(ours.actor_value), raw(ours.crippled_art)], theirs.get::<[u64; 2]>(0x80));
        assert_eq!(ours.debris_scale.to_bits(), theirs.get::<u32>(0x90));
        let small = [ours.flags, ours.kind, ours.health, ours.hit_chance, ours.explosion_chance];
        assert_eq!((small, ours.nonlethal_tear_chance), (theirs.get(0x94), theirs.get(0x99)));
        assert_eq!(ours.segment, theirs.get::<u8>(0xa0));
    };
    let same_body = |ours: &Form<BodyParts>, theirs: &GameForm| unsafe {
        let ours = &ours.data;
        same_model(&ours.skeleton, theirs, 0x20);
        same_reaction(&ours.reaction, theirs, 0x128);
        for (kind, address) in theirs.get::<[usize; 26]>(0x58).into_iter().enumerate() {
            let part = ours.parts.iter().find(|part| usize::from(part.numbers.kind) == kind);
            assert_eq!(part.is_some(), address != 0, "{kind}");
            if let Some(part) = part {
                same_part(part, &GameForm { address });
            }
        }
    };
    let texts = [b"MODL", b"MODT", b"BPTN", b"BPNN", b"BPNT", b"NAM1", b"NAM4", b"NAM5", b"ENAM", b"FNAM", b"DNAM"];
    compare::<BodyParts>(&texts, &[], false, same_body);
    let mut random = Random::new(1);
    for _ in 0..1000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            // Some have no name for players.
            if random.below(2) == 0 {
                data.extend(field(Tag(*b"BPTN"), &random.below(9).to_le_bytes()));
            }
            data.extend(field(Tag(*b"BPNN"), &[b'a' + random.below(9) as u8, 0]));
            data.extend(field(Tag(*b"BPNT"), &[b'a' + random.below(9) as u8, 0]));
            let mut numbers = [0; 101];
            numbers[60] = random.below(8) as u8;
            numbers[61] = random.below(5) as u8;
            data.extend(field(Tag(*b"BPND"), &numbers));
            for tag in [b"NAM1", b"NAM4", b"NAM5", b"ENAM", b"FNAM", b"DNAM"] {
                let name = [b'a' + random.below(9) as u8, 0];
                data.extend(field(Tag(*tag), if tag == b"NAM5" { &[] } else { &name }));
            }
        }
        compare_one(131, &data, same_body);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn default_objects_mean_the_same() {
    /// What each place of the game's list is for.
    const KEYS: usize = 0x1_436e_bc50;
    const COUNT: usize = 394;

    drop(game());
    // SAFETY: the game is there now. It has this many entries, each with four letters.
    let keys: Vec<[u8; 4]> =
        (0..COUNT).map(|place| unsafe { GameForm { address: KEYS + place * 0x20 }.get(0xc) }).collect();
    let same_objects = |ours: &Form<DefaultObjects>, theirs: &GameForm| {
        // SAFETY: the forms are there, in the same order.
        let theirs: [u64; COUNT] = unsafe { theirs.get(0x20) };
        for (key, form) in keys.iter().zip(theirs) {
            assert_eq!(raw(ours.data.forms.get(key).copied().flatten()), form, "{key:?}");
        }
    };
    compare::<DefaultObjects>(&[b"DNAM"], &[], false, same_objects);
    let mut random = Random::new(1);
    for _ in 0..300 {
        let entries = (0..random.below(300)).flat_map(|_| {
            // Some that the game does not know, and some that are there twice.
            let key = match random.below(10) {
                0 => *b"NONE",
                _ => keys[random.below(COUNT as u32) as usize],
            };
            [key, random.below(1000).to_le_bytes()].concat()
        });
        compare_one(131, &field(Tag(*b"DNAM"), &entries.collect::<Vec<_>>()), same_objects);
    }
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_weather(ours: &Form<Weather>, theirs: &GameForm) {
    // SAFETY, for all of these: the places and types are those of `TESWeather`.
    let same = |ours: &[f32], offset: usize| {
        let theirs: Vec<u32> = (0..ours.len()).map(|place| unsafe { theirs.get(offset + place * 4) }).collect();
        assert_eq!(ours.iter().map(|number| number.to_bits()).collect::<Vec<_>>(), theirs, "at {offset:x}");
    };
    let ours = &ours.data;
    assert_eq!(ours.clouds.len(), 32);
    for (place, CloudLayer { texture, speed, colors, alphas }) in ours.clouds.iter().enumerate() {
        same_path(texture, theirs, 0x30 + place * 0x10);
        unsafe {
            assert_eq!(*speed, [theirs.get::<u8>(0x248 + place), theirs.get::<u8>(0x228 + place)]);
            assert_eq!(*colors, theirs.get::<[[u8; 4]; 8]>(0x268 + place * 0x20));
        }
        same(alphas, 0x668 + place * 0x20);
    }
    let WeatherNumbers { wind_speed, old_cloud_speed: [first, second], transition, .. } = ours.numbers;
    let WeatherNumbers { sun_glare, sun_damage, precipitation, thunder, thunder_frequency, .. } = ours.numbers;
    let WeatherNumbers { flags, lightning, effect, wind_direction, wind_direction_range, .. } = ours.numbers;
    unsafe {
        assert_eq!((ours.hidden_clouds, ours.cloud_count), (theirs.get(0xa68), theirs.get(0xdf0)));
        let numbers = [wind_speed, first, second, transition, sun_glare, sun_damage];
        assert_eq!((numbers, precipitation, thunder), (theirs.get(0xa6c), theirs.get(0xa72), theirs.get(0xa74)));
        assert_eq!(([thunder_frequency, flags], lightning), (theirs.get(0xa76), theirs.get(0xa78)));
        let wind = [wind_direction, wind_direction_range, ours.numbers.wind_turbulence];
        assert_eq!((effect, wind), (theirs.get(0xa7b), theirs.get(0xa7d)));
        assert_eq!(ours.colors, theirs.get::<[[[u8; 4]; 8]; 19]>(0xac8));
    }
    let [day, night] = &ours.fog;
    let fog = [&day.distance[..], &night.distance, &[day.power, night.power, day.limit, night.limit], &day.border];
    let more_fog = [&night.border[..], &[day.high_density, night.high_density], &day.far_border, &night.far_border];
    same(&[fog.concat(), more_fog.concat()].concat(), 0xa80);
    same(ours.fog_color_scales.as_flattened(), 0xd28);
    same(&[ours.volatility, ours.visibility], 0xfb0);
    for (place, spell) in ours.spells.iter().enumerate() {
        let theirs = unsafe { (theirs.get(0xda8 + place * 0x10), theirs.get(0xdb0 + place * 0x10)) };
        assert_eq!((raw(spell.spell), spell.threshold.to_bits()), theirs);
    }
    for (place, light) in ours.ambient.iter().enumerate() {
        let mut colors = [[0; 4]; 7];
        colors[..6].copy_from_slice(light.colors.as_flattened());
        colors[6] = light.shine;
        assert_eq!(colors, unsafe { theirs.get::<[[u8; 4]; 7]>(0xe78 + place * 0x20) }, "light {place}");
        same(&[light.fresnel], 0xe94 + place * 0x20);
    }
    same_model(&ours.aurora, theirs, 0xf78);
    unsafe {
        assert_eq!(ours.image_spaces.map(raw), theirs.get::<[u64; 8]>(0xdf8));
        assert_eq!(ours.god_rays.map(raw), theirs.get::<[u64; 8]>(0xe38));
        assert_eq!(raw(ours.sun_flare), theirs.get::<u64>(0xfa8));
        assert_eq!([raw(ours.precipitation), raw(ours.effect)], theirs.get::<[u64; 2]>(0xfb8));
        assert_eq!(raw_all(&ours.sky_objects), theirs.array::<u64>(0xdd8));
        let sounds: Vec<(u64, u32)> = list(theirs, 0xdc8).iter().map(|sound| (sound.get(0), sound.get(8))).collect();
        assert_eq!(ours.sounds.iter().map(|sound| (raw(sound.sound), sound.kind)).collect::<Vec<_>>(), sounds);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weather_means_the_same() {
    let mut texts: Vec<[u8; 4]> = (b'0'..b'P').map(|layer| [layer, b'0', b'T', b'X']).collect();
    texts.extend([*b"MODL", *b"MODT"]);
    let texts: Vec<_> = texts.iter().collect();
    compare::<Weather>(&texts, &[], false, same_weather);
    let mut random = Random::new(1);
    let fields: [(&[u8; 4], &[usize]); 22] = [
        (b"NAM0", &[272, 544, 608]),
        (b"NAM1", &[4]),
        (b"NAM2", &[32]),
        (b"NAM3", &[32]),
        (b"NAM4", &[128]),
        (b"FNAM", &[32, 56, 72]),
        (b"DATA", &[17, 19, 20]),
        (b"DALC", &[32]),
        (b"ONAM", &[4, 32]),
        (b"QNAM", &[32]),
        (b"RNAM", &[32]),
        (b"PNAM", &[512, 1024]),
        (b"JNAM", &[512, 1024]),
        (b"IMSP", &[16, 32]),
        (b"WGDR", &[32]),
        (b"SNAM", &[8]),
        (b"TNAM", &[4]),
        (b"UNAM", &[24]),
        (b"ANAM", &[1]),
        (b"BNAM", &[1]),
        (b"00TX", &[1]),
        (b"ENAM", &[1]),
    ];
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(9) {
            let (tag, sizes) = fields[random.below(fields.len() as u32) as usize];
            let size = sizes[random.below(sizes.len() as u32) as usize];
            let mut value: Vec<u8> = (0..size).map(|_| random.below(256) as u8).collect();
            if size == 1 {
                value = vec![b'a' + random.below(26) as u8, 0];
            }
            if tag == b"JNAM" {
                // No processor says which one of two broken numbers their sum is.
                value.chunks_mut(4).for_each(|number| number[3] &= 0x3f);
            }
            data.extend(field(Tag(*tag), &value));
        }
        let version = if random.below(2) == 0 { 129 } else { 131 };
        compare_one(version, &data, same_weather);
    }
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_region(ours: &Form<Region>, theirs: &GameForm) {
    /// The functions that say whether an entry is of a kind, from 3 on.
    const IS_KIND: [usize; 5] = [0x1_4028_e260, 0x1_4028_e2a0, 0x1_4028_e2e0, 0x1_4028_e320, 0x1_4028_e360];

    let ours = &ours.data;
    // SAFETY, for all of these: the places and types are those of `TESRegion` and its parts, and the signature that of
    // the functions.
    unsafe {
        assert_eq!(raw(ours.world), theirs.get::<u64>(0x30));
        let numbers = [ours.distance_change, ours.occlusion_accuracy].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 2]>(0x4c));
    }

    let areas = list(&GameForm { address: unsafe { theirs.get(0x28) } }, 0);
    let areas = areas.iter().map(|area| unsafe {
        let mut corners: Vec<[u32; 2]> = list(area, 0).iter().map(|corner| corner.get(0)).collect();
        corners.reverse();
        (corners, area.get::<u32>(0x2c))
    });
    let bits = |corner: &[f32; 2]| corner.map(f32::to_bits);
    let ours_areas = ours.areas.iter().map(|area| (area.corners.iter().map(bits).collect(), area.fade_distance));
    assert_eq!(ours_areas.collect::<Vec<_>>(), areas.collect::<Vec<_>>());

    let mut entries = list(&GameForm { address: unsafe { theirs.get(0x20) } }, 0);
    entries.reverse();
    assert_eq!(ours.entries.len(), entries.len());
    for (RegionEntry { is_override, priority, kind }, theirs) in ours.entries.iter().zip(&entries) {
        unsafe { assert_eq!((*is_override, *priority), (theirs.get::<u8>(8) != 0, theirs.get(0xa))) };
        let is_kind = |kind: usize| unsafe {
            game().function::<unsafe extern "win64" fn(usize, usize) -> usize>(IS_KIND[kind - 3])(0, theirs.address)
                != 0
        };
        match kind {
            RegionEntryKind::Weather(weathers) => {
                assert!(is_kind(3));
                same_weathers(weathers, theirs, 0x10);
            }
            RegionEntryKind::Map(name) => {
                assert!(is_kind(4));
                assert_eq!(*name, text(theirs, 0x10));
            }
            RegionEntryKind::Landscape(shadow) => {
                assert!(is_kind(5));
                same_path(&Some(shadow.clone()), &GameForm { address: unsafe { theirs.get(0x10) } }, 8);
            }
            RegionEntryKind::Grass => assert!(is_kind(6)),
            RegionEntryKind::Sound { music, sounds } => unsafe {
                assert!(is_kind(7));
                assert_eq!(raw(*music), theirs.get::<u64>(0x10));
                let ours = sounds.iter().map(|sound| (raw(sound.sound), [sound.flags, sound.chance.to_bits()]));
                let theirs = theirs.array::<usize>(0x18).into_iter().map(|address| GameForm { address });
                let theirs = theirs.map(|sound| (sound.get(0), sound.get(8)));
                assert_eq!(ours.collect::<Vec<_>>(), theirs.collect::<Vec<_>>());
            },
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn regions_mean_the_same() {
    make_weathers();
    compare::<Region>(&[b"RDMP", b"RDAT", b"RPLD"], &[], false, same_region);
    let mut random = Random::new(1);
    for _ in 0..4000 {
        let mut data = Vec::new();
        for _ in 0..random.below(3) {
            data.extend(field(Tag(*b"RPLI"), &random.below(9).to_le_bytes()));
            // Few places, so that borders often cross or touch.
            let corners = (0..random.below(7) * 2).map(|_| random.below(12) as f32 * 0.7);
            data.extend(field(Tag(*b"RPLD"), &corners.flat_map(f32::to_le_bytes).collect::<Vec<_>>()));
        }
        for _ in 0..random.below(4) {
            let kind = 2 + random.below(6);
            let head = [kind as u8, 0, 0, 0, random.below(3) as u8, random.below(120) as u8, 1, 2];
            data.extend(field(Tag(*b"RDAT"), &head));
            for _ in 0..random.below(3) {
                let number = random.below(500);
                let weather = [WEATHERS + random.below(300), random.below(4), WEATHERS + 256 + random.below(300)];
                data.extend(match random.below(4) {
                    0 => field(Tag(*b"RDMO"), &number.to_le_bytes()),
                    1 => field(Tag(*b"RDSA"), &[number, 1, 2, 3, number, 4].map(u32::to_le_bytes).concat()),
                    2 => field(Tag(*b"RDWT"), &weather.map(u32::to_le_bytes).concat()),
                    _ => field(Tag(*b"ICON"), b"Ground.dds\0"),
                });
            }
        }
        for tag in [b"WNAM", b"RLDM", b"ANAM", b"RCLR"] {
            if random.below(2) == 0 {
                data.extend(field(Tag(*tag), &random.below(100).to_le_bytes()));
            }
        }
        compare_one(131, &data, same_region);
    }
}

/// Lets the game find people, kinds of references, worlds and references for the numbers that locations have for them,
/// and gives the numbers of each of these.
fn make_parts_of_locations() -> [BTreeSet<u32>; 4] {
    /// Stands in for `TESObjectREFR::GetHandle`, which counts who uses the reference.
    extern "win64" fn handle_of(reference: *const u8, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a reference and the place for a number.
        unsafe { handle.write(reference.add(0x14).cast::<u32>().read_unaligned()) };
        handle
    }

    make_labels();
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_4041_1410, handle_of as *const c_void) };
    // Those of the records, and some for made-up ones.
    let mut numbers = [1100, 1110, 1120, 1130].map(|first| (first..first + 10).collect::<BTreeSet<u32>>());
    each_record(
        |tag| tag == WorldLocation::TAG,
        |record| {
            let data = record.data().unwrap();
            for part in Fields::new(&data).map(Result::unwrap) {
                let (kind, size, offset) = match &part.tag.0 {
                    b"ACUN" | b"LCUN" => (0, 12, 0),
                    b"ACSR" | b"LCSR" => (1, 16, 0),
                    b"ACEC" | b"LCEC" | b"RCEC" => (2, part.data.len(), 0),
                    b"ACEP" | b"LCEP" => (3, 12, 4),
                    _ => continue,
                };
                let links = part.data.chunks_exact(size).map(|entry| &entry[offset..offset + 4]);
                numbers[kind].extend(links.map(|link| u32::from_le_bytes(link.try_into().unwrap()) & 0xff_ffff));
            }
        },
    );
    for (tag, numbers) in [b"NPC_", b"LCRT", b"WRLD", b"REFR"].into_iter().zip(&numbers) {
        let form = game().create_form(Tag(*tag)).unwrap();
        let forms = numbers.iter().map(|&number| (number, GameForm { address: form.address }));
        OTHERS.with_borrow_mut(|others| others.extend(forms));
    }
    numbers
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_world_location(ours: &Form<WorldLocation>, theirs: &GameForm, numbers: &[BTreeSet<u32>; 4]) {
    /// The maps of all locations for objects that are not there at first, and for those that come with others.
    const DISABLED: usize = 0x1_436e_8d10;
    const ENABLE_PARENTS: usize = 0x1_436e_8cb0;
    /// The place of a reference that has none.
    const NO_CELL: u32 = 0x7fff_7fff;

    let ours = &ours.data;
    // The game counts plugins, of which there is only one here. The port keeps those that do not exist.
    let number = |link: Option<Link<f4_forms::Any>>| raw(link) as u32 & 0xff_ffff;
    let [people, kinds, worlds, references] = numbers;
    let cell = |[x, y]: [i16; 2]| u32::from(x as u16) << 16 | u32::from(y as u16);
    let unloaded = |it: &UnloadedReference| {
        // That is what the game has if there is none.
        assert_ne!(it.cell.map(cell), Some(NO_CELL));
        [number(it.reference), number(it.parent), it.cell.map_or(NO_CELL, cell)]
    };
    // SAFETY, for all of these: the places and types are those of `BGSLocation` and its parts.
    unsafe {
        assert_eq!(shown(&ours.title), text(theirs, 0x28));
        // A made-up number can be that of something else.
        let mut keywords = ours.keywords.clone();
        keywords.0.retain(|link| numbers.iter().all(|numbers| !numbers.contains(&(link.id.0 & 0xff_ffff))));
        same_keywords(&keywords, theirs, 0x30);
        let links = [raw(ours.parent), raw(ours.crime_faction), raw(ours.music)];
        assert_eq!(links, theirs.get::<[u64; 3]>(0x50));
        let numbers = [raw(ours.marker) as u32, ours.radius.to_bits(), ours.actor_fade.to_bits()];
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x70));
        assert_eq!(raw(ours.horse_marker) as u32, theirs.get::<u32>(0x7c));

        let id = |address: usize| GameForm { address }.get::<u32>(0x14);
        let ours_references = ours.special_references.iter().filter(|it| kinds.contains(&(it.kind.id.0 & 0xff_ffff)));
        let ours_references = ours_references.map(|it| (it.kind.id.0 & 0xff_ffff, unloaded(&it.reference)));
        let theirs_references = theirs.array::<[usize; 3]>(0x80);
        let theirs_references = theirs_references.iter().map(|it| {
            let entry = GameForm { address: it.as_ptr().addr() };
            (id(it[0]), entry.get::<[u32; 3]>(8))
        });
        assert_eq!(ours_references.collect::<Vec<_>>(), theirs_references.collect::<Vec<_>>());

        let ours_people = ours.people.iter().filter(|it| people.contains(&(it.person.id.0 & 0xff_ffff)));
        let ours_people = ours_people.map(|it| (it.person.id.0 & 0xff_ffff, number(it.reference), raw(it.home)));
        let theirs_people = theirs.array::<[usize; 3]>(0x98).into_iter();
        let theirs_people = theirs_people.map(|[who, reference, home]| (id(who), reference as u32, home as u64));
        assert_eq!(ours_people.collect::<Vec<_>>(), theirs_people.collect::<Vec<_>>());
    }

    let mut belonging = BTreeMap::new();
    for change in &ours.cells {
        let world = number(change.world);
        if worlds.contains(&world) {
            belonging.extend(change.cells.iter().map(|&place| ((world, cell(place)), change.do_belong)));
        }
    }
    let changed: BTreeSet<_> = belonging.keys().map(|(world, _)| *world).collect();
    for world in changed {
        let address = LABELS.with_borrow(|labels| labels.as_ref().unwrap()[&world].as_ptr().addr());
        let theirs_cells: BTreeMap<u32, usize> =
            unsafe { map_entries(address + 0x118, 0x10).iter().map(|entry| (entry.get(0), entry.get(8))).collect() };
        for (&(_, place), &do_belong) in belonging.range((world, 0)..=(world, u32::MAX)) {
            assert_eq!(theirs_cells.get(&place), do_belong.then_some(&theirs.address));
        }
    }

    if !ours.disabled.is_empty() {
        let disabled: BTreeMap<u32, bool> =
            unsafe { map_entries(DISABLED, 8).iter().map(|entry| (entry.get(0), entry.get::<u8>(4) != 0)).collect() };
        assert!(ours.disabled.iter().all(|link| disabled[&(link.id.0 & 0xff_ffff)]));
    }
    let mut parents: BTreeMap<_, _> = BTreeMap::new();
    for it in &ours.enable_parents {
        if references.contains(&number(it.parent)) {
            parents.insert(number(it.reference), (number(it.parent), it.flags));
        }
    }
    if !parents.is_empty() {
        let theirs: BTreeMap<u32, (u32, u8)> = unsafe {
            let entries = map_entries(ENABLE_PARENTS, 0x10);
            entries.iter().map(|entry| (entry.get(0), (entry.get(4), entry.get(8)))).collect()
        };
        assert!(parents.iter().all(|(reference, parent)| theirs[reference] == *parent));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn locations_mean_the_same() {
    let numbers = make_parts_of_locations();
    let same = |ours: &Form<WorldLocation>, theirs: &GameForm| same_world_location(ours, theirs, &numbers);
    compare::<WorldLocation>(&[b"FULL", b"KSIZ"], &[b"FNAM", b"NAM0"], false, same);

    let mut random = Random::new(1);
    let mut parts = (read(131, &[], None), game().load_form(WorldLocation::TAG, 131, &[]));
    let tags = [b"ACUN", b"LCUN", b"RCUN", b"ACSR", b"LCSR", b"RCSR", b"ACEC", b"RCEC", b"LCID", b"LCEP", b"ACPR"];
    for _ in 0..3000 {
        let mut data = Vec::new();
        for _ in 0..random.below(9) {
            let tag = tags[random.below(tags.len() as u32) as usize];
            // Few numbers, so that they are often there again.
            let value = (0..random.below(5)).flat_map(|_| {
                let mut number = |first: u32| first + random.below(9);
                match tag {
                    b"ACUN" | b"LCUN" => vec![number(1098), number(0), number(0)],
                    b"RCUN" => vec![number(1098)],
                    b"ACSR" | b"LCSR" => vec![number(1110), number(1), number(0), number(0)],
                    b"RCSR" | b"LCID" => vec![number(1)],
                    b"ACEC" | b"RCEC" => vec![number(1118)],
                    b"LCEP" => vec![number(1), number(1128), number(0)],
                    _ => vec![number(1), number(1), number(1)],
                }
            });
            data.extend(field(Tag(*tag), &value.flat_map(u32::to_le_bytes).collect::<Vec<_>>()));
        }
        compare_one(131, &data, same);
        if random.below(9) == 0 {
            parts = (read(131, &data, None), game().load_form(WorldLocation::TAG, 131, &data));
        }
        let number = random.below(1000).to_le_bytes();
        data.extend(field(Tag(*[b"PNAM", b"RNAM", b"MNAM"][random.below(3) as usize]), &number));
        parts.0 = load_part(&parts.0, &parts.1, 0x1_4037_eb00, 131, &data);
        same(&parts.0, &parts.1);
    }
}

/// Changes a part of a form in the port, and in the game with the `LoadPartial` at this address.
fn load_part<T: FormType>(
    ours: &Form<T>,
    theirs: &GameForm,
    load_partial: usize,
    version: u16,
    data: &[u8],
) -> Form<T> {
    let game = game();
    let record = Record::new(T::TAG, 0x800, version, data);
    // SAFETY: the signature is that of the original.
    game.with_record(&record, |plugin| unsafe {
        let load = game.function::<unsafe extern "win64" fn(usize, *mut c_void) -> bool>(load_partial);
        assert!(load(theirs.address, plugin));
    });
    with_origin(|origin| ours.read_part(&record, origin).unwrap().unwrap().0)
}

/// Gives what the game finds in the first plugin and what other plugins changed.
fn persistent_references(form: &GameForm, data: &[u8]) -> Vec<[u32; 3]> {
    const LOAD: usize = 0x1_4037_f3d0;

    let list = GameForm { address: Box::leak(Box::new([0_u64; 3])).as_mut_ptr().expose_provenance() };
    let game = game();
    // SAFETY: the signature is that of the original, and three zeros are an empty array.
    game.with_record(&Record::new(WorldLocation::TAG, 0x800, 131, data), |_| unsafe {
        game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(LOAD)(form.address, list.address);
    });
    drop(game);
    // SAFETY: the type is that of `UnloadedRefData`.
    unsafe { list.array(0) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn locations_have_the_same_references() {
    /// Stands in for `TESFile::GetThreadSafeFile`, which opens the plugin again.
    extern "win64" fn same_plugin(plugin: *const u8, _: u32) -> *const u8 {
        plugin
    }
    /// Stands in for `TESFile::FindForm`. The test has the plugin at the record.
    extern "win64" fn is_there(_: *const u8, _: *const u8) -> bool {
        true
    }

    make_labels();
    // SAFETY: the signatures are those of the originals.
    unsafe {
        game().replace(0x1_4013_22b0, same_plugin as *const c_void);
        game().replace(0x1_4013_0a20, is_there as *const c_void);
    }
    let same = |ours: &Form<WorldLocation>, theirs: Vec<[u32; 3]>| {
        let number = |link: Option<Link<f4_forms::Any>>| raw(link) as u32 & 0xff_ffff;
        let ours = ours.data.persistent_references().map(|it| {
            let [x, y] = it.cell.unwrap_or([i16::MAX; 2]).map(|number| u32::from(number as u16));
            [number(it.reference), number(it.parent), x << 16 | y]
        });
        // The game has empty places for those that another plugin took away.
        let theirs = theirs.into_iter().filter(|entry| entry[0] != 0);
        assert_eq!(ours.collect::<Vec<_>>(), theirs.collect::<Vec<_>>());
    };
    each_record(
        |tag| tag == WorldLocation::TAG,
        |record| {
            let data = record.data().unwrap();
            let theirs = game().load_form(WorldLocation::TAG, 131, &data);
            same(&read(131, &data, None), persistent_references(&theirs, &data));
        },
    );

    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut entries = |tag, size| {
            let numbers = (0..random.below(9) * size).map(|_| 1 + random.below(12));
            field(Tag(tag), &numbers.collect::<Vec<_>>().into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>())
        };
        let first = entries(*b"LCPR", 3);
        let mut ours = read::<WorldLocation>(131, &first, None);
        let theirs = game().load_form(WorldLocation::TAG, 131, &first);
        for _ in 0..2 {
            let other = [entries(*b"LCPR", 3), entries(*b"ACPR", 3), entries(*b"RCPR", 1)].concat();
            ours = read(131, &other, Some(&ours));
            game().load_form_again(&theirs, WorldLocation::TAG, 131, &other);
            same(&ours, persistent_references(&theirs, &first));
        }
    }
}

#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn same_world(ours: &Form<World>, theirs: &GameForm) {
    let ours = &ours.data;
    let number = |[x, y]: [i16; 2]| u32::from(x as u16) << 16 | u32::from(y as u16);
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    same_path(&ours.map_image, theirs, 0x38);
    same_path(&ours.tree_shadows, theirs, 0x240);
    same_path(&ours.water_environment, theirs, 0x250);
    // SAFETY, for all of these: the places and types are those of `TESWorldSpace` and its parts.
    unsafe {
        assert_eq!(raw(ours.climate), theirs.get::<u64>(0x80));
        assert_eq!((ours.flags, ours.parent_uses), (theirs.get(0x88), theirs.get(0x8a)));
        assert_eq!(ours.center, theirs.get::<[i16; 2]>(0x8e));
        let links = [raw(ours.parent), raw(ours.lighting), raw(ours.water), raw(ours.far_water)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x188));
        assert_eq!(ours.far_water_height.to_bits(), theirs.get::<u32>(0x1a8));
        let map = &ours.map;
        assert_eq!(map.size, theirs.get::<[u32; 2]>(0x1ac));
        assert_eq!([map.north_west, map.south_east], theirs.get::<[[i16; 2]; 2]>(0x1b4));
        let numbers = [map.scale, map.offset.x, map.offset.y, map.offset.z].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 4]>(0x1bc));
        assert_eq!(raw(ours.music), theirs.get::<u64>(0x1d0));
        assert_eq!(ours.bounds.map(|place| place.map(f32::to_bits)), theirs.get::<[[u32; 2]; 2]>(0x1d8));
        let numbers = [ours.land_height, ours.water_height, ours.distance_change].map(f32::to_bits);
        assert_eq!(numbers, theirs.get::<[u32; 3]>(0x218));
        assert_eq!([raw(ours.encounter_zone), raw(ours.location)], theirs.get::<[u64; 2]>(0x228));

        let theirs_references = map_entries(theirs.address + 0x258, 0x10).into_iter().map(|entry| {
            let references = GameForm { address: entry.get(8) }.array::<[u32; 2]>(0);
            (entry.get::<u32>(0), references)
        });
        let ours_references = ours.large_references.iter().map(|(&cell, references)| {
            let entry = |it: &LargeReference| [raw(it.reference) as u32 & 0xff_ffff, number(it.cell)];
            (number(cell), references.iter().map(entry).collect::<Vec<_>>())
        });
        assert_eq!(ours_references.collect::<BTreeMap<_, _>>(), theirs_references.collect::<BTreeMap<_, _>>());

        let address: usize = theirs.get(0x2c0);
        assert_eq!(ours.levels.is_some(), address != 0);
        if let Some(CellLevels { first, size, levels }) = &ours.levels {
            assert_eq!((*first, *size), theirs.get::<([i8; 2], [u8; 2])>(0x2bc));
            let theirs = GameForm { address };
            assert!(levels.iter().enumerate().all(|(place, level)| theirs.get::<u8>(place) == *level));
        }
        assert_eq!(ours.max_heights.is_some(), theirs.get::<usize>(0x2c8) != 0);
    }
}

/// Compares how high the game says that the highest thing at a place is.
fn same_height(ours: &Form<World>, theirs: &GameForm, place: [f32; 2]) {
    const HEIGHT_AT: usize = 0x1_4049_7320;
    const CELL: f32 = 4096.0;

    let mut height = f32::NAN;
    // SAFETY: the signature is that of the original. A world without cells looks at its own heights only.
    let is_there = unsafe {
        let height_at =
            game().function::<unsafe extern "win64" fn(usize, *const [f32; 3], *mut f32) -> bool>(HEIGHT_AT);
        // For places below 0, the game takes the other half of the cell.
        let [x, y] = place
            .map(|place| if place < 0.0 { (place / CELL).floor().mul_add(2.0, 1.0) * CELL - place } else { place });
        height_at(theirs.address, &[x, y, 0.0], &mut height)
    };
    let found = ours.data.max_heights.as_ref().and_then(|heights| heights.at(place));
    // It also says that there is a height for cells that it does not know, but gives none.
    assert_eq!(found, Some(height).filter(|height| is_there && !height.is_nan()), "{place:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn worlds_mean_the_same() {
    // The setting `bDisableLargeRefs`, with which the game forgets the large references of a world. It is on by default.
    // SAFETY: a byte that only worlds use.
    unsafe { game().global::<u8>(0x1_436e_b258).write(0) };
    compare::<World>(&[b"FULL", b"RNAM", b"ICON", b"XWEM", b"WLEV", b"MHDT"], &[b"XEZN", b"LTMP"], false, same_world);

    // With a parent or none, but without what it takes from that.
    for parent in [0, 7] {
        compare_one(131, &field(Tag(*b"WNAM"), &u32::to_le_bytes(parent)), same_world);
    }
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(6) {
            // Few cells and objects, so that they are often there again.
            let count = random.below(5);
            let mut value = vec![random.below(3), count];
            value.extend((0..(count + random.below(2)) * 2).map(|_| random.below(4)));
            data.extend(field(Tag(*b"RNAM"), &value.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()));
            let place = [random.below(9), random.below(9)].map(|place| place as f32 - 4.0);
            let tag = [b"NAM0", b"NAM9"][random.below(2) as usize];
            data.extend(field(Tag(*tag), &place.map(f32::to_le_bytes).concat()));
            let [width, height] = [random.below(4), random.below(4)];
            let first = [random.below(9) as i16 - 4, random.below(9) as i16 - 4];
            let last = [first[0] + width as i16, first[1] + height as i16];
            let mut value = [first[0], first[1], last[0], last[1]].map(i16::to_le_bytes).concat();
            value.extend((0..(width + 1) * (height + 1) * 4).map(|_| random.below(256) as u8));
            data.extend(field(Tag(*b"MHDT"), &value));
            data.extend(field(Tag(*b"WLEV"), &[first[0] as u8, 2, width as u8, height as u8]));
            let count = (width * height).saturating_sub(random.below(3) / 2);
            data.extend(field(Tag(*b"WLEV"), &(0..count).map(|_| random.below(256) as u8).collect::<Vec<_>>()));
        }
        compare_one(131, &data, same_world);

        let (mut ours, theirs) = (read::<World>(131, &data, None), game().load_form(World::TAG, 131, &data));
        for _ in 0..9 {
            same_height(&ours, &theirs, [0, 1].map(|_| (random.below(80_000) as f32 - 40_000.0) * 0.7));
        }
        // A part of another record.
        let mut data = field(Tag(*b"WNAM"), &[1, 0, 0, 0]);
        for tag in [b"NAM0", b"NAM9"] {
            let place = [random.below(20), random.below(20)].map(|place| place as f32 - 10.0);
            data.extend(field(Tag(*tag), &place.map(f32::to_le_bytes).concat()));
        }
        ours = load_part(&ours, &theirs, 0x1_4049_1780, 131, &data);
        same_world(&ours, &theirs);
    }
}

/// Lets the game find a quest for the numbers that topics have for theirs, and gives these numbers.
fn make_quests() -> BTreeSet<u32> {
    make_labels();
    let mut numbers = BTreeSet::new();
    each_record(
        |tag| tag == Topic::TAG || tag == Tag(*b"QUST"),
        |record| {
            if record.tag == Topic::TAG {
                let data = record.data().unwrap();
                let quests = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag == Tag(*b"QNAM"));
                numbers.extend(quests.map(|part| u32::from_le_bytes(part.data.try_into().unwrap()) & 0xff_ffff));
            }
        },
    );
    let quest = game().create_form(Tag(*b"QUST")).unwrap();
    let quests = numbers.iter().map(|&number| (number, GameForm { address: quest.address }));
    OTHERS.with_borrow_mut(|others| others.extend(quests));
    numbers
}

/// The letters of all occasions.
static OCCASIONS: LazyLock<[[u8; 4]; 125]> = LazyLock::new(|| {
    /// Where the game says for each occasion what group it is in, and what letters it has. Each entry has 40 bytes.
    const PLACE: usize = 0x1_4371_6438;
    let occasions = game().global::<[u32; 10]>(PLACE);
    // SAFETY: the place and type are those of `TopicSubtypeData`.
    array::from_fn(|place| unsafe { occasions.add(place).read() }[1].to_le_bytes())
});

/// The number of the occasion with these letters. The one behind the last stands for none.
fn occasion(letters: [u8; 4]) -> u32 {
    OCCASIONS.iter().position(|other| *other == letters).unwrap_or(OCCASIONS.len()) as u32
}

fn same_topic(ours: &Form<Topic>, theirs: &GameForm, quests: &BTreeSet<u32>) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    // SAFETY: the places and types are those of `TESTopic`.
    unsafe {
        // Without an occasion, the number of the field `DATA` stays. All records of the game have one.
        if ours.occasion != Topic::CUSTOM {
            assert_eq!(occasion(ours.occasion.0), u32::from(theirs.get::<u16>(0x32)));
        }
        let numbers = u32::from(ours.priority) << 24 | u32::from(ours.journal_index);
        assert_eq!((ours.flags, numbers), (theirs.get(0x30), theirs.get(0x34)));
        assert_eq!(raw(ours.branch), theirs.get::<u64>(0x38));
        // The port keeps a quest that does not exist.
        let quest = Some(raw(ours.quest) as u32 & 0xff_ffff).filter(|quest| quests.contains(quest));
        let address: usize = theirs.get(0x40);
        assert_eq!(quest, (address != 0).then(|| GameForm { address }.get(0x14)));
        assert_eq!(raw(ours.occasion_label), theirs.get::<u64>(0x48));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn topics_mean_the_same() {
    let _turn = TOPICS.lock();
    let quests = make_quests();
    // With a great number in `TIFC`, the game would take gigabytes of memory for as many infos.
    compare::<Topic>(&[b"FULL", b"SNAM", b"TIFC"], &[b"XIDX"], false, |ours, theirs| same_topic(ours, theirs, &quests));
    // All real ones have a priority.
    compare_one(131, &[], |ours, theirs| same_topic(ours, theirs, &quests));
    for priority in [f32::NAN, -5.0, 0.0, 0.9, 1.0, 1.9, 99.9, 100.0, 100.1, 254.0, 300.0] {
        let data = field(Tag(*b"PNAM"), &priority.to_le_bytes());
        compare_one(131, &data, |ours, theirs| same_topic(ours, theirs, &quests));
    }
}

/// The items of a `BSSimpleList` at this offset, which are pointers.
fn list(form: &GameForm, offset: usize) -> Vec<GameForm> {
    let mut items = Vec::new();
    let mut place = form.address + offset;
    while place != 0 {
        // SAFETY: each part of the list has an item and the address of the next part.
        let [item, next]: [usize; 2] = unsafe { GameForm { address: place }.get(0) };
        items.extend((item != 0).then_some(GameForm { address: item }));
        place = next;
    }
    items
}

fn same_faction(ours: &Form<Faction>, theirs: &GameForm) {
    let Faction { title, flags, reactions, ranks, crime, vendor } = &ours.data;
    assert_eq!(shown(title), text(theirs, 0x28));

    let their_reactions = list(theirs, 0x38);
    assert_eq!(reactions.len(), their_reactions.len());
    for (ours, theirs) in reactions.iter().zip(&their_reactions) {
        // SAFETY: the places and types are those of `GROUP_REACTION`.
        let theirs = unsafe { (theirs.get::<u64>(0), theirs.get::<[i32; 2]>(8)) };
        assert_eq!((raw(ours.to), [ours.reaction, ours.in_fight]), theirs);
    }
    let their_ranks = list(theirs, 0xe0);
    assert_eq!(ranks.len(), their_ranks.len());
    for (ours, theirs) in ranks.iter().zip(&their_ranks) {
        let ours = [shown(&ours.titles[0]), shown(&ours.titles[1]), shown(&ours.insignia)];
        assert_eq!(ours, [0, 8, 0x18].map(|at| text(theirs, at)));
    }

    // SAFETY: the places and types are those of `TESFaction`.
    unsafe {
        assert_eq!(*flags, theirs.get::<u32>(0x58));
        let links = [crime.jail, crime.waiting_place, crime.stolen_things, crime.prisoners_things].map(raw);
        assert_eq!(links, theirs.get::<[u64; 4]>(0x60));
        assert_eq!([raw(crime.group), raw(crime.jail_outfit)], theirs.get::<[u64; 2]>(0x80));
        let values = &crime.values;
        assert_eq!([values.arrests, values.attacks_on_sight], theirs.get::<[u8; 2]>(0x90).map(|value| value != 0));
        let fines = [values.murder, values.assault, values.trespass, values.pickpocket];
        assert_eq!((fines, values.escape), (theirs.get::<[u16; 4]>(0x92), theirs.get::<u16>(0xa0)));
        assert_eq!(values.steal_factor.to_bits(), theirs.get::<u32>(0x9c));

        assert_eq!((vendor.hours, vendor.radius), (theirs.get::<[u16; 2]>(0xa8), theirs.get::<u32>(0xac)));
        let flags = [vendor.buys_stolen, vendor.list_is_exceptions, vendor.buys_owned];
        assert_eq!(flags, theirs.get::<[u8; 3]>(0xb0).map(|value| value != 0));
        assert_eq!([raw(vendor.list), raw(vendor.container)], theirs.get::<[u64; 2]>(0xc8));
        match (&vendor.location, theirs.get::<usize>(0xb8)) {
            (None, 0) => {}
            (Some(ours), address) if address != 0 => same_location(ours, &GameForm { address }),
            (ours, theirs) => panic!("{ours:?} is not {theirs:x}"),
        }
        let address = theirs.get::<usize>(0xc0);
        let conditions = if address == 0 { Vec::new() } else { conditions(&GameForm { address }, 0) };
        same_conditions(&vendor.conditions, &conditions);
    }
}

/// Compares a place with a `PackageLocation`.
fn same_location(ours: &Location, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original.
    let (kind, numbers, object) =
        unsafe { (theirs.get::<u8>(8), theirs.get::<[u32; 2]>(0xc), theirs.get::<u64>(0x18)) };
    assert_eq!([ours.radius, ours.collection_index], numbers);
    let object = object as u32;
    let (our_kind, our_object) = match ours.place {
        Place::Reference(link) => (0, raw(link) as u32),
        Place::Cell(link) => (1, raw(link) as u32),
        Place::Current => (2, 0),
        Place::Editor => (3, 0),
        Place::Object(link) => (4, raw(link) as u32),
        Place::ObjectType(number) => (5, number),
        Place::Linked(link) => (6, raw(link) as u32),
        Place::ReferenceAlias(number) => (8, number),
        Place::LocationAlias(number) => (9, number),
        Place::Interrupt(number) => (10, number),
        Place::PackageData(number) => (11, number.into()),
        Place::Itself => (12, 0),
        Place::EditorCell => (13, 0),
        Place::Collection(number) => (14, number),
        Place::None => {
            assert!(!matches!(kind, 0..=6 | 8..=14), "{kind}");
            return;
        }
    };
    let object = if kind == 11 { object & 0xff } else { object };
    assert_eq!((our_kind, our_object), (kind, object));
}

/// All conditions of the owner's plugins, each once, with the version of the record.
fn all_conditions() -> HashSet<(u16, Vec<u8>)> {
    let mut found = HashSet::new();
    // Nothing in cells and worlds has conditions, and these have most of the records.
    let wanted = |tag: Tag| ![*b"CELL", *b"WRLD"].contains(&tag.0);
    each_record(wanted, |record| {
        let data = record.data().unwrap();
        let mut last: Option<Vec<u8>> = None;
        for part in Fields::new(&data) {
            let part = part.unwrap();
            match &part.tag.0 {
                b"CTDA" => {
                    found.extend(last.replace(field(part.tag, part.data)).map(|last| (record.version, last)));
                }
                b"CIS1" | b"CIS2" => last.as_mut().unwrap().extend(field(part.tag, part.data)),
                _ => {}
            }
        }
        found.extend(last.map(|last| (record.version, last)));
    });
    found
}

#[test]
#[ignore = "needs the game's executable and files"]
fn conditions_mean_the_same() {
    let found = all_conditions();
    println!("{} conditions", found.len());
    let mut by_version: BTreeMap<u16, Vec<Vec<u8>>> = BTreeMap::new();
    found.into_iter().for_each(|(version, data)| by_version.entry(version).or_default().push(data));
    let mut texts = 0;
    for (version, conditions_of_version) in by_version {
        // Many in one record take less time.
        for data in conditions_of_version.chunks(100) {
            let record = data.concat();
            let theirs = conditions(&game().load_form(ColorForm::TAG, version, &record), 0x38);
            let ours = read::<ColorForm>(version, &record, None).data.conditions;
            assert_eq!(ours.0.len(), data.len());
            same_conditions(&ours, &theirs);
            texts +=
                ours.0.iter().flat_map(|ours| &ours.parameters).filter(|parameter| parameter.text.is_some()).count();
        }
    }
    println!("{texts} texts");
    assert_ne!(texts, 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn conditions_are_joined_the_same_way() {
    const HOLD: usize = 0x1_4072_b6b0;
    const IS_TRUE: usize = 0x1_4072_c530;
    const COMPARE: usize = 0x1_4072_b050;

    /// Says that a condition is true if its function has an odd number.
    extern "win64" fn is_true(condition: *const c_void, _: *const c_void) -> bool {
        let condition = GameForm { address: condition.addr() };
        // SAFETY: the original passes a condition, which has the number of its function here.
        unsafe { condition.get::<u16>(0x18) % 2 == 1 }
    }

    let mut game = game();
    // SAFETY: the signature is that of the original.
    unsafe { game.replace(IS_TRUE, is_true as *const c_void) };
    for count in 0..=5 {
        for bits in 0..1_u32 << (2 * count) {
            let mut data = Vec::new();
            for index in 0..count {
                let mut condition = [0; 32];
                condition[0] = (bits >> (2 * index) & 1) as u8;
                condition[8] = (bits >> (2 * index + 1) & 1) as u8;
                data.extend(field(Tag(*b"CTDA"), &condition));
            }
            let ours = read::<ColorForm>(131, &data, None).data.conditions;
            let theirs = game.load_form(ColorForm::TAG, 131, &data);
            // SAFETY: the signature is that of the original. It reads what is asked about, which is all zeros.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(usize, *mut u64, *const u64) -> bool>(HOLD)(
                    theirs.address + 0x38,
                    [0; 32].as_mut_ptr(),
                    [0; 2].as_ptr(),
                )
            };
            assert_eq!(ours.hold(|condition| condition.function % 2 == 1), theirs, "{ours:?}");
        }
    }

    let numbers = [-1.0, -0.0, 0.0, 1.0, 2.5, f32::INFINITY, f32::NAN];
    for kind in 0..8_u8 {
        for (left, right) in numbers.iter().flat_map(|&left| numbers.map(|right| (left, right))) {
            let mut condition = [0; 32];
            condition[0] = kind << 5;
            let ours = read::<ColorForm>(131, &field(Tag(*b"CTDA"), &condition), None).data.conditions;
            let ours = ours.0[0].comparison;
            // SAFETY: the signature is that of the original.
            let theirs = unsafe {
                game.function::<unsafe extern "win64" fn(i32, f32, f32) -> bool>(COMPARE)(kind.into(), left, right)
            };
            assert_eq!(ours.holds(left, right), theirs, "{left} {ours:?} {right}");
            assert_eq!(ours == Comparison::Always, kind > 5);
        }
    }
}

/// Where the game has the topic that the next answers belong to.
const LAST_TOPIC: usize = 0x1_459d_b480;

/// For the tests that change it.
static TOPICS: Mutex<()> = Mutex::new(());

fn same_answer(ours: &Form<Answer>, theirs: &GameForm) {
    /// Asks the game for something that it does not keep in the form itself.
    fn ask<T>(form: usize, function: usize) -> T {
        // SAFETY: the callers give functions of the type of that form, and what these return.
        unsafe { game().function::<unsafe extern "win64" fn(usize) -> T>(function)(form) }
    }

    let form = theirs.address;
    let ours = &ours.data;
    // SAFETY: the places and types are those of `TESTopicInfo` and `TESResponse`.
    unsafe {
        assert_eq!((raw(ours.reset_global), raw(ours.same_as)), theirs.get(0x28));
        same_conditions(&ours.conditions, &conditions(theirs, 0x38));
        assert_eq!(ours.subtitle_priority, theirs.get::<u8>(0x42));
        assert_eq!([ours.flags, ours.reset_time], theirs.get::<[u16; 2]>(0x44));
        let next = |address: usize| (address != 0).then_some(GameForm { address });
        let responses: Vec<_> = std::iter::successors(next(theirs.get(0x48)), |form| next(form.get(0x8))).collect();
        assert_eq!(ours.responses.len(), responses.len());
        for (ours, theirs) in ours.responses.iter().zip(&responses) {
            same_response(ours, theirs);
        }
        let mut stages = [0u16; 2];
        let [begin, end] = &mut stages;
        let read_stages = game().function::<unsafe extern "win64" fn(usize, &mut u16, &mut u16)>(0x1_4062_2ec0);
        read_stages(form, begin, end);
        assert_eq!(ours.quest_stages, stages);
        // The original would look at the group and at the other answer as well.
        if ours.group.is_none() || ours.prompt.as_ref().is_some_and(|prompt| !prompt.is_empty()) {
            let prompt = CStr::from_ptr(ask(form, 0x1_4062_1f00));
            assert_eq!(ours.prompt.as_deref().unwrap_or_default(), f4_formats::reader::text(prompt.to_bytes()));
        }
        if ours.flags & Answer::HAS_OUTPUT != 0 {
            assert_eq!(raw(ours.output), ask::<u64>(form, 0x1_4062_2bf0));
        }
        let name: *const c_char = ask(form, 0x1_4062_1620);
        let name = (!name.is_null()).then(|| f4_formats::reader::text(CStr::from_ptr(name).to_bytes()));
        assert_eq!(ours.file_name.as_deref(), name.as_deref());
    }
    assert_eq!(ours.forced_alias.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4062_1840));
    assert_eq!(raw(ours.speaker), ask::<u64>(form, 0x1_4062_21e0));
    assert_eq!((ours.challenge, ours.greet_distance), (ask(form, 0x1_4062_1a60), ask(form, 0x1_4062_2400)));
    assert_eq!((raw(ours.scene), ours.scene_phase), (ask::<u64>(form, 0x1_4062_2620), ask(form, 0x1_4062_26d0)));
    assert_eq!(raw(ours.group), ask::<u64>(form, 0x1_4062_1400));

    fn same_response(ours: &Response, theirs: &GameForm) {
        let form = theirs.address;
        assert_eq!(ours.text, text(theirs, 0));
        // SAFETY: the places and types are those of `TESResponse`.
        unsafe {
            assert_eq!(ours.percentage, theirs.get::<u16>(0x10));
            let [number, shows_emotion]: [u8; 2] = theirs.get(0x12);
            assert_eq!((ours.number, ours.shows_emotion), (number, shows_emotion != 0));
            let face = PLACES.with_borrow(|places| places.get(usize::from(theirs.get::<u16>(0x14))).copied());
            assert_eq!(ours.face.map(|link| (15, link.id.0)), face);
        }
        assert_eq!(raw(ours.sound), ask::<u64>(form, 0x1_4061_2ac0));
        assert_eq!(raw(ours.speaker_idle), ask::<u64>(form, 0x1_4061_2680));
        assert_eq!(raw(ours.listener_idle), ask::<u64>(form, 0x1_4061_28a0));
        assert_eq!(raw(ours.camera_path), ask::<u64>(form, 0x1_4061_2d40));
        assert_eq!(ours.camera_target.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4061_2f60));
        assert_eq!(ours.camera_location.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4061_3180));
        assert_eq!(ours.stops_with_scene, ask::<bool>(form, 0x1_4061_33a0));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn answers_mean_the_same() {
    let _turn = TOPICS.lock();
    make_labels();
    let topic = game().create_form(Topic::TAG).unwrap();
    // SAFETY: the place and type are those of the original, which never frees topics.
    unsafe { game().global::<usize>(LAST_TOPIC).write(topic.address) };
    let texts = [b"CTDA", b"CIS1", b"CIS2", b"NAM1", b"NAM2", b"NAM3", b"NAM4", b"NAM0", b"RNAM", b"IOVR"];
    compare::<Answer>(&texts, &[], false, |ours, theirs| {
        same_answer(ours, theirs);
        // Another test compares the order. Here, the topic would only become long.
        // SAFETY: the number of answers in `TESTopic`.
        unsafe { (topic.address as *mut u32).byte_add(0x60).write(0) };
    });
    // No scene takes the part away as well, and that can also come first.
    for order in [[*b"TSCE", *b"INTV", *b"TSCE"], [*b"INTV", *b"TSCE", *b"INTV"]] {
        for scene in [0, 7] {
            let parts = order.iter().zip([5, 3, scene]).map(|(&tag, value)| field(Tag(tag), &u32::to_le_bytes(value)));
            compare_one(131, &parts.collect::<Vec<_>>().concat(), same_answer);
        }
    }
    // Groups are different.
    let parts =
        [[0u16, 0], [0x100, 0], [0x200, 0], [0x4000, 7], [0x6300, 7]].map(|part| part.map(u16::to_le_bytes).concat());
    for flags in [0, 0x40] {
        for part in &parts {
            for global in [0, 7] {
                let data = [field(Tag(*b"ENAM"), part), field(Tag(*b"MODQ"), &u32::to_le_bytes(global))].concat();
                let theirs = game().load_form_with(Answer::TAG, flags, 131, &data);
                let mut record = Record::new(Answer::TAG, 0x800, 131, &data);
                record.flags = flags;
                same_answer(&with_origin(|origin| Form::read(&record, origin, None).unwrap().0), &theirs);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn faces_of_answers_can_be_of_any_plugin() {
    let _turn = TOPICS.lock();
    make_labels();
    let topic = game().create_form(Topic::TAG).unwrap();
    // SAFETY: the place and type are those of the original, which never frees topics.
    unsafe { game().global::<usize>(LAST_TOPIC).write(topic.address) };
    // The plugin is the sixth one and builds on the first. This face is its own.
    let data = field(Tag(*b"TRDA"), &[&0x0100_0007_u32.to_le_bytes()[..], &[0; 16]].concat());
    let theirs = game().load_form(Answer::TAG, 131, &data);
    let header = plugin::Header::default();
    let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(5), masters: vec![Slot::Normal(0)] };
    let record = Record::new(Answer::TAG, 0x800, 131, &data);
    let ours = Form::<Answer>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0;
    assert_eq!(ours.data.responses[0].face.map(|face| face.id), Some(FormId(0x0500_0007)));
    // The game looks for the number of the file.
    // SAFETY: the places and types are those of `TESTopicInfo` and `TESResponse`.
    let place = unsafe { GameForm { address: theirs.get(0x48) }.get::<u16>(0x14) };
    let face = PLACES.with_borrow(|places| places[usize::from(place)]);
    assert_eq!(face, (15, 0x0100_0007));
}

/// Finds what the game keeps for something in a map from pointers.
///
/// # Safety
///
/// There must be such a map at the address, and its values must have up to 8 bytes.
unsafe fn in_map(map: usize, key: usize) -> Option<GameForm> {
    let address = game().global::<u8>(map).addr();
    // SAFETY: the caller vouches for it.
    let entries = unsafe { map_entries(address, 0x10) };
    // SAFETY: each entry begins with the pointer.
    entries.into_iter().find(|entry| unsafe { entry.get::<usize>(0) } == key)
}

/// Compares with a `BGSIdleCollection`.
fn same_idles(ours: &IdleAnimations, address: usize) {
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        let count = theirs.get::<u8>(9);
        assert_eq!((ours.flags, ours.list.len()), (theirs.get(8), count.into()));
        let list = GameForm { address: theirs.get(0x10) };
        let list: Vec<u64> = (0..count).map(|place| list.get(usize::from(place) * 8)).collect();
        assert_eq!((raw_all(&ours.list), ours.wait.to_bits()), (list, theirs.get(0x18)));
    }
}

fn same_scene(ours: &Form<Scene>, theirs: &GameForm) {
    /// Where the game keeps what most scenes do not have: a map from scenes to these.
    const MAX_FOVS: usize = 0x1_4371_46b8;
    const CAMERA_DISTANCES: usize = 0x1_4371_4658;
    const KEYWORDS: usize = 0x1_4371_46e8;

    let form = theirs.address;
    let ours = &ours.data;
    // SAFETY: the places and types are those of `BGSScene`.
    unsafe {
        assert_eq!((raw(ours.quest), raw(ours.template)), theirs.get(0xa8));
        assert_eq!(ours.flags, theirs.get::<u32>(0xb8));
        same_conditions(&ours.conditions, &conditions(theirs, 0xc0));
        let actors = [0x48, 0x60, 0x78].map(|place| theirs.array::<u32>(place));
        let ours_of = |part: fn(&SceneActor) -> u32| ours.actors.iter().map(part).collect::<Vec<_>>();
        assert_eq!(
            [ours_of(|actor| actor.alias), ours_of(|actor| actor.flags), ours_of(|actor| actor.progression)],
            actors
        );
        let phases = theirs.array::<usize>(0x30);
        assert_eq!(ours.phases.len(), phases.len());
        ours.phases.iter().zip(phases).for_each(|(ours, address)| same_phase(ours, &GameForm { address }));
        let actions = theirs.array::<usize>(0x90);
        assert_eq!(ours.actions.len(), actions.len());
        ours.actions.iter().zip(actions).for_each(|(ours, address)| same_action(ours, &GameForm { address }));

        for (ours, map) in [(ours.max_fov, MAX_FOVS), (ours.camera_distance, CAMERA_DISTANCES)] {
            let theirs = in_map(map, form).map_or(0.0, |entry| entry.get::<f32>(8));
            assert_eq!(ours.to_bits(), theirs.to_bits());
        }
        let distance = game().function::<unsafe extern "win64" fn(usize) -> f32>(0x1_402c_9910)(form);
        assert_eq!(ours.max_distance.to_bits(), distance.to_bits());
        match in_map(KEYWORDS, form) {
            Some(entry) => same_keywords(&ours.keywords, &GameForm { address: entry.get(8) }, 0),
            None => assert!(ours.keywords.0.is_empty()),
        }
        assert_eq!(ours.quest_stages, stages(form, 0x1_4058_cbf0));
    }
}

/// Asks the game for two stages with a function of a scene or a phase.
///
/// # Safety
///
/// The function must be for what is at the address.
unsafe fn stages(address: usize, function: usize) -> [u16; 2] {
    let [mut begin, mut end] = [0; 2];
    // SAFETY: the signature is that of the original.
    let read = unsafe { game().function::<unsafe extern "win64" fn(usize, &mut u16, &mut u16)>(function) };
    // SAFETY: the caller vouches for it.
    unsafe { read(address, &mut begin, &mut end) };
    [begin, end]
}

fn same_phase(ours: &Phase, theirs: &GameForm) {
    same_conditions(&ours.start, &conditions(theirs, 0));
    same_conditions(&ours.completion, &conditions(theirs, 8));
    // SAFETY: the places and types are those of `BGSScenePhase`.
    unsafe {
        assert_eq!(ours.flags, theirs.get::<u16>(0x10));
        assert_eq!(ours.quest_stages, stages(theirs.address, 0x1_4059_f1d0));
    }
}

fn same_action(ours: &Action, theirs: &GameForm) {
    /// Compares four lines with the topics and labels at two places.
    fn same_lines(ours: &[Line; 4], theirs: &GameForm, topics: usize, occasions: usize) {
        // SAFETY: the callers know that there are four of each.
        let theirs: [[u64; 4]; 2] = unsafe { [theirs.get(topics), theirs.get(occasions)] };
        assert_eq!([ours.map(|line| raw(line.topic)), ours.map(|line| raw(line.occasion))], theirs);
    }
    fn same_conversation(ours: &Conversation, theirs: &GameForm) {
        same_lines(&ours.lines, theirs, 0x20, 0x40);
        // SAFETY: the places and types are those of `BGSSceneActionConversationBase`.
        unsafe {
            assert_eq!(raw(ours.output), theirs.get::<u64>(0x60));
            assert_eq!(ours.head_targets, theirs.array::<u32>(0x68));
        }
    }

    // SAFETY: the places and types are those of `BGSSceneAction` and the classes made from it.
    unsafe {
        assert_eq!((ours.actor, ours.flags), (theirs.get(0x8), theirs.get(0x10)));
        assert_eq!([ours.first_phase, ours.last_phase], theirs.get::<[u16; 2]>(0xc));
        assert_eq!(ours.number, theirs.get::<u32>(0x18) & 0x3fff_ffff);
        match &ours.kind {
            ActionKind::Speech(speech) => {
                assert_eq!((raw(speech.line.topic), raw(speech.line.occasion)), (theirs.get(0x20), theirs.get(0x58)));
                let times = [speech.max_loop_time, speech.min_loop_time].map(f32::to_bits);
                assert_eq!(times, theirs.get::<[u32; 2]>(0x28));
                assert_eq!(speech.head_targets, theirs.array::<u32>(0x30));
                assert_eq!((raw(speech.face), raw(speech.output)), (theirs.get(0x50), theirs.get(0x60)));
                for (ours, function) in [(speech.max_fov, 0x1_4059_56d0), (speech.fov_change_rate, 0x1_4059_5620)] {
                    let theirs = game().function::<unsafe extern "win64" fn(usize) -> f32>(function)(theirs.address);
                    assert_eq!(ours.to_bits(), theirs.to_bits());
                }
            }
            ActionKind::Packages(packages) => {
                assert_eq!(raw_all(packages), theirs.array::<u64>(0x28));
            }
            ActionKind::Timer(timer) => {
                let times = [timer.max_seconds, timer.min_seconds].map(f32::to_bits);
                assert_eq!(times, theirs.get::<[u32; 2]>(0x20));
                let stage = game().function::<unsafe extern "win64" fn(usize) -> u16>(0x1_4059_cfe0)(theirs.address);
                assert_eq!(timer.quest_stage, stage);
            }
            ActionKind::PlayerChoice { player, target, replies } => {
                same_conversation(player, theirs);
                assert_eq!(*target, theirs.get::<u32>(0x90));
                same_lines(replies, theirs, 0x98, 0xb8);
            }
            ActionKind::StartScenes { scenes, greets_after } => {
                assert_eq!(*greets_after, theirs.get::<bool>(0x42));
                let theirs = theirs.array::<usize>(0x20);
                assert_eq!(scenes.len(), theirs.len());
                for (ours, address) in scenes.iter().zip(theirs) {
                    let theirs = GameForm { address };
                    assert_eq!((raw(Some(ours.scene)), ours.first_phase), (theirs.get(0), theirs.get(8)));
                    same_conditions(&ours.conditions.list, &conditions(&theirs, 0x18));
                }
            }
            ActionKind::Replies(conversation) => same_conversation(conversation, theirs),
            ActionKind::Radio(radio) => {
                let ours = [raw(radio.line.topic), raw(radio.sound), raw(radio.output), raw(radio.line.occasion)];
                assert_eq!(ours, theirs.get::<[u64; 4]>(0x20));
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scenes_mean_the_same() {
    make_labels();
    // The game makes room for as many conditions and labels as `CITC` and `KSIZ` say.
    let texts = [b"ANAM", b"CITC", b"CTDA", b"CIS1", b"CIS2", b"KSIZ", b"NAM0", b"NNAM", b"SSPN"];
    compare::<Scene>(&texts, &[], false, same_scene);
    // Somebody about whom the record says nothing else.
    compare_one(131, &field(Tag(*b"ALID"), &[3, 0, 0, 0]), same_scene);

    let number = |tag: &[u8; 4], number: u32| field(Tag(*tag), &number.to_le_bytes());
    // What stays if a record without anything replaces it.
    let numbers = [b"PNAM", b"TNAM", b"FNAM", b"SCQS"].map(|tag| number(tag, 5));
    let distances = [b"CRIS", b"CNAM", b"ACTV"].map(|tag| number(tag, f32::to_bits(30.0)));
    compare_one(131, &[numbers.concat(), distances.concat()].concat(), same_scene);

    // Each kind of action without anything of its own, and with fields that few or no real ones have.
    for kind in 0..=6u16 {
        let action = |fields: &[Vec<u8>]| {
            let begin = [field(Tag(*b"ANAM"), &kind.to_le_bytes()), number(b"ENAM", 2)].concat();
            [begin, fields.concat(), field(Tag(*b"ANAM"), &[])].concat()
        };
        compare_one(131, &action(&[]), same_scene);
        let targets = |tag: &[u8; 4]| [number(tag, 5), field(Tag(*tag), &[])];
        match kind {
            0 => compare_one(131, &action(&targets(b"HTID")), same_scene),
            3 | 5 => {
                for version in [0x41, 0x42] {
                    compare_one(version, &action(&[number(b"DTID", 5)]), same_scene);
                }
                compare_one(131, &action(&targets(b"DTID")), same_scene);
            }
            4 => {
                for tag in [b"INTT", b"ACTV"] {
                    let phase = field(Tag(*tag), &[6, 0]);
                    compare_one(131, &action(&[number(b"STSC", 5), phase]), same_scene);
                }
            }
            _ => {}
        }
    }
}

fn same_quest(ours: &Form<Quest>, theirs: &GameForm) {
    fn same_entry(ours: &StageEntry, theirs: &GameForm) {
        same_conditions(&ours.conditions, &conditions(theirs, 0));
        // SAFETY: the places and types are those of `TESQuestStageItem`. It keeps where the text is, not the text.
        unsafe {
            assert_eq!(raw(ours.next_quest), theirs.get::<u64>(0x8));
            assert_eq!((ours.flags, ours.text.is_some()), (theirs.get(0x14), theirs.get(0x16)));
        }
    }
    fn same_target(ours: &Target, theirs: &GameForm) {
        same_conditions(&ours.conditions, &conditions(theirs, 8));
        // SAFETY: the places and types are those of `TESQuestTarget`.
        unsafe {
            assert_eq!((ours.flags, ours.alias), (theirs.get(0), theirs.get(0x10)));
            assert_eq!(raw(ours.keyword), theirs.get::<u64>(0x18));
        }
    }

    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x30));
    assert!(shown(&ours.animation).eq_ignore_ascii_case(&text(theirs, 0xe8)));
    same_conditions(&ours.conditions, &conditions(theirs, 0x190));
    same_conditions(&ours.event_conditions, &conditions(theirs, 0x198));
    // SAFETY: the places and types are those of `TESQuest` and what belongs to it.
    unsafe {
        assert_eq!((raw(ours.location), raw(ours.experience)), theirs.get(0xd8));
        assert_eq!((ours.delay.to_bits(), ours.flags), (theirs.get(0xf0), theirs.get(0xf4)));
        assert_eq!([ours.priority, ours.kind], theirs.get::<[u8; 2]>(0xf6));
        assert_eq!(ours.event.map_or(u32::MAX, u32::from_le_bytes), theirs.get::<u32>(0xf8));

        assert_ne!(ours.event, Some([0xff; 4]), "that is none");

        let stages = theirs.array::<usize>(0x100);
        assert_eq!(ours.stages.len(), stages.len());
        for (ours, address) in ours.stages.iter().zip(stages) {
            let theirs = GameForm { address };
            assert_eq!((ours.number, ours.flags), (theirs.get(0x18), theirs.get(0x1a)));
            let entries = theirs.array::<usize>(0);
            assert_eq!(ours.entries.len(), entries.len());
            ours.entries.iter().zip(entries).for_each(|(ours, address)| same_entry(ours, &GameForm { address }));
        }

        let objectives = theirs.array::<usize>(0x118);
        assert_eq!(ours.objectives.len(), objectives.len());
        for (ours, address) in ours.objectives.iter().zip(objectives) {
            let theirs = GameForm { address };
            assert_eq!(shown(&ours.text), text(&theirs, 0));
            assert_eq!((ours.number, ours.flags), (theirs.get(0x1c), theirs.get(0x20)));
            assert_eq!(ours.targets.len(), theirs.get::<u32>(0x18) as usize);
            let targets = GameForm { address: theirs.get(0x10) };
            for (place, ours) in ours.targets.iter().enumerate() {
                same_target(ours, &GameForm { address: targets.get(place * 8) });
            }
        }

        let globals: usize = theirs.get(0x2a8);
        let globals = if globals == 0 { Vec::new() } else { GameForm { address: globals }.array::<u64>(0) };
        assert_eq!(ours.text_globals.iter().map(|&global| raw(Some(global))).collect::<Vec<_>>(), globals);

        let aliases = theirs.array::<usize>(0x70);
        assert_eq!(ours.aliases.len(), aliases.len());
        ours.aliases.iter().zip(aliases).for_each(|(ours, address)| same_alias(ours, &GameForm { address }));
    }
}

fn same_alias(ours: &Alias, theirs: &GameForm) {
    /// Where the game keeps what most aliases do not have: maps from aliases to these.
    const ADDED_TO: usize = 0x1_4371_4130;

    assert!(shown(&ours.name).eq_ignore_ascii_case(&text(theirs, 8)));
    // SAFETY: the places and types are those of `BGSBaseAlias` and the classes made from it.
    unsafe {
        assert_eq!([ours.number, ours.flags], theirs.get::<[u32; 2]>(0x18));
        let added_to = in_map(ADDED_TO, theirs.address).map(|entry| entry.get::<u32>(8));
        assert_eq!(ours.added_to, added_to);
        let list: usize = theirs.get(0x40);
        let list = if list == 0 { Vec::new() } else { conditions(&GameForm { address: list }, 0) };
        same_conditions(ours.conditions.as_ref().unwrap_or(&Conditions::default()), &list);
    }
    if ours.kind == AliasKind::Location {
        assert_eq!(ours.gifts, AliasGifts::default());
        return same_place_fill(&ours.fill, theirs);
    }
    if let AliasKind::References(most) = ours.kind {
        // SAFETY: only the class for several has this.
        assert_eq!(most, unsafe { theirs.get::<u8>(0x48) });
    }
    same_fill(&ours.fill, theirs);
    same_gifts(&ours.gifts, theirs.address);
}

/// Compares how a `BGSRefAlias` is chosen.
fn same_fill(ours: &Fill, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSRefAlias::GenericFillData`.
    let (kind, data): (u16, [u64; 3]) = unsafe { (theirs.get(0x20), theirs.get(0x28)) };
    let number = |letters| u64::from(u32::from_le_bytes(letters));
    // What the game would not look at may be from before.
    let (our_kind, our_data) = match *ours {
        Fill::Conditions { closest_to } => (0, vec![closest_to.unwrap_or(u32::MAX).into()]),
        // The game looks for the form at once, and the test has none.
        Fill::Forced(_) => (1, Vec::new()),
        Fill::FromAlias { alias, filter } => {
            assert_eq!(alias, data[0] as u32);
            (2, vec![data[0], raw(filter)])
        }
        Fill::FromEvent { event, data } => (3, vec![number(event), number(data)]),
        Fill::Created { object, at, level } => (4, vec![raw(object), at.into(), level.into()]),
        Fill::External { quest, alias } => (5, vec![raw(quest), alias.into()]),
        Fill::Unique(person) => (6, vec![raw(person)]),
        Fill::Near { alias, kind } => (7, vec![alias.into(), kind.into()]),
    };
    assert_eq!((our_kind, &our_data[..]), (kind, &data[..our_data.len()]));
}

/// Compares how a `BGSLocAlias` is chosen.
fn same_place_fill(ours: &Fill, theirs: &GameForm) {
    // SAFETY: the places and types are those of `BGSLocAlias`.
    unsafe {
        let kind = match *ours {
            Fill::Conditions { closest_to } => {
                assert_eq!(closest_to.unwrap_or(u32::MAX), theirs.get::<u32>(0x58));
                0
            }
            Fill::Forced(place) => {
                assert_eq!(raw(place), theirs.get::<u64>(0x28));
                1
            }
            Fill::FromAlias { alias, filter } => {
                assert_eq!((raw(filter), alias), (theirs.get(0x30), theirs.get(0x48)));
                2
            }
            Fill::FromEvent { event, data } => {
                assert_eq!([event, data], theirs.get::<[[u8; 4]; 2]>(0x4c));
                3
            }
            Fill::External { quest, alias } => {
                assert_eq!((raw(quest), alias), (theirs.get(0x38), theirs.get(0x54)));
                4
            }
            _ => panic!("{ours:?}"),
        };
        assert_eq!(kind, theirs.get::<u16>(0x20));
    }
}

fn same_gifts(ours: &AliasGifts, alias: usize) {
    const CONTENTS: usize = 0x1_4371_4190;
    const SPELLS: usize = 0x1_4371_41c0;
    const FACTIONS: usize = 0x1_4371_41f0;
    const PACKAGES: usize = 0x1_4371_4220;
    const KEYWORDS: usize = 0x1_4371_4250;
    const NAMES: usize = 0x1_4371_4280;
    const SPECIAL_PACKAGES: usize = 0x1_4371_42b0;
    const LINKS: usize = 0x1_4371_42e0;
    const DEATH_ITEMS: usize = 0x1_4057_e010;
    const VOICE: usize = 0x1_4057_e080;

    // SAFETY: these are such maps, with pointers to values of these classes. Both functions are for aliases.
    unsafe {
        let find = |map| in_map(map, alias).map(|entry| GameForm { address: entry.get(8) });
        let list = |map| find(map).map_or(Vec::new(), |list| list.array::<u64>(0));
        assert_eq!(raw_all(&ours.spells), list(SPELLS));
        assert_eq!(raw_all(&ours.factions), list(FACTIONS));
        assert_eq!(raw_all(&ours.packages), list(PACKAGES));
        let links = find(LINKS).map_or(Vec::new(), |list| list.array::<(u64, u32)>(0));
        assert_eq!(ours.links.iter().map(|&(label, alias)| (raw(label), alias)).collect::<Vec<_>>(), links);
        assert_eq!(raw(ours.name), find(NAMES).map_or(0, |name| name.address as u64));
        match find(CONTENTS) {
            Some(contents) => same_contents(&ours.contents, contents.address),
            None => assert!(ours.contents.items.is_empty()),
        }
        match find(KEYWORDS) {
            Some(keywords) => same_keywords(&ours.keywords, &keywords, 0),
            None => assert!(ours.keywords.0.is_empty()),
        }
        let special = &ours.special_packages;
        let lists = [
            special.spectator,
            special.sees_body,
            special.guard_warns,
            special.enters_combat,
            special.follower_order,
            special.elevator,
        ];
        assert_eq!(lists.map(raw), find(SPECIAL_PACKAGES).map_or([0; 6], |lists| lists.get::<[u64; 6]>(8)));
        for (ours, function) in [(raw(ours.death_items), DEATH_ITEMS), (raw(ours.voice), VOICE)] {
            let theirs = game().function::<unsafe extern "win64" fn(usize) -> u64>(function)(alias);
            assert_eq!(ours, theirs);
        }
    }
}

/// Quests of a kind that the files do not have, with their versions.
fn unusual_quests() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], data: &[u8]| field(Tag(*tag), data);
    let number = |tag: &[u8; 4], number: u32| part(tag, &number.to_le_bytes());
    let condition = |value: f32| {
        let mut data = [0; 32];
        data[4..8].copy_from_slice(&value.to_le_bytes());
        part(b"CTDA", &data)
    };
    let end = part(b"ALED", &[]);
    let objective = |place: u16, text: &[u8]| [part(b"QOBJ", &place.to_le_bytes()), part(b"NNAM", text)].concat();
    let cases = vec![
        (131, vec![part(b"DNAM", &[0xff; 12]), number(b"QTGL", 0), number(b"QTGL", 5), number(b"QTGL", 5)]),
        (131, vec![part(b"DATA", &[0xfe, 7, 0, 0, 0, 0, 0x80, 0x3f, 9, 1, 0, 0]), number(b"ENAM", u32::MAX)]),
        // Stages of old records have shorter numbers.
        (23, vec![part(b"INDX", &[7, 3]), part(b"QSDT", &[1]), number(b"NAM0", 5), condition(1.0)]),
        // Conditions belong to the last entry, also behind a stage without one and behind the mark for events.
        (
            131,
            vec![
                condition(1.0),
                part(b"INDX", &[1, 0, 2, 0]),
                part(b"QSDT", &[1]),
                part(b"CNAM", b"text\0"),
                part(b"NEXT", &[]),
                condition(2.0),
                part(b"INDX", &[2, 0, 4, 0]),
                condition(3.0),
            ],
        ),
        // Then to the last target, with which stages end.
        (
            131,
            vec![
                part(b"INDX", &[1, 0, 2, 0]),
                part(b"QSDT", &[1]),
                objective(3, b"three\0"),
                condition(1.0),
                part(b"QSTA", &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]),
                part(b"CNAM", b"text\0"),
                part(b"NEXT", &[]),
                condition(2.0),
            ],
        ),
        // An objective for a target that has none, and a target without a label.
        (0x51, vec![part(b"QSTA", &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]), objective(2, b"two\0")]),
        // Numbers of objectives in any order, twice, and with four bytes. A flag behind the text is for nothing.
        (
            131,
            vec![
                objective(5, b"a\0"),
                objective(2, b"b\0"),
                objective(9, b"c\0"),
                objective(5, b"d\0"),
                objective(2, b"e\0"),
                [number(b"QOBJ", 0x1_0005), number(b"FNAM", 3), part(b"NNAM", b"f\0"), number(b"FNAM", 9)].concat(),
                objective(5, b"g\0"),
                objective(9, b"h\0"),
            ],
        ),
        // Aliases of old records have flags on their own.
        (131, vec![number(b"ALST", 1), part(b"BNAM", &[]), part(b"QNAM", &[]), end.clone()]),
        (131, vec![number(b"ALST", 1), part(b"FNAM", &[1, 2]), part(b"ONAM", &[]), end.clone()]),
        (131, vec![number(b"ALLS", 1), part(b"BNAM", &[]), part(b"ONAM", &[]), end.clone()]),
        (131, vec![number(b"ALLS", 1), part(b"FNAM", &[1, 2]), end.clone()]),
        // What an alias has if fields say that there is nothing.
        (
            131,
            vec![number(b"ALST", 1), number(b"ALFI", u32::MAX), number(b"ALCC", u32::MAX), condition(1.0), end.clone()],
        ),
        (131, vec![number(b"ALLS", 1), number(b"ALFA", 2), number(b"KNAM", 5), end.clone()]),
        (131, vec![number(b"ALST", 1), number(b"ALFA", 2), number(b"ALRT", 5), number(b"ALDN", 0), end.clone()]),
        // Fields that say that there is nothing do not take away what was there.
        (
            131,
            vec![
                number(b"ALST", 1),
                [number(b"ALFI", 3), number(b"ALFI", u32::MAX), number(b"ALDN", 5), number(b"ALDN", 0)].concat(),
                end.clone(),
            ],
        ),
        // An event without what it is about, and another quest without the number of its alias.
        (131, vec![number(b"ALST", 1), number(b"ALFE", 5), end.clone()]),
        (131, vec![number(b"ALLS", 1), number(b"ALFE", 5), end.clone()]),
        (131, vec![number(b"ALST", 1), number(b"ALEQ", 5), end.clone()]),
        (131, vec![number(b"ALLS", 1), number(b"ALEQ", 5), end.clone()]),
        // Two aliases, with something behind them.
        (
            131,
            vec![
                number(b"ALCS", 1),
                part(b"ALMI", &[7]),
                number(b"ALST", 1),
                [number(b"ALSP", 5), number(b"ALSP", 5), number(b"ALFC", 5), number(b"ALFC", 5)].concat(),
                [number(b"ALPC", 5), number(b"ALPC", 5), part(b"ALLA", &[5; 20])].concat(),
                end.clone(),
                number(b"ALLS", 2),
                end,
                number(b"LNAM", 5),
            ],
        ),
    ];
    cases.into_iter().map(|(version, fields): (u16, Vec<Vec<u8>>)| (version, fields.concat())).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn quests_mean_the_same() {
    /// Stands in for `BGSStoryEventManager::GetEventIndex` and `GetEventMemberIndex`, because the test has no events.
    extern "win64" fn event(_: *const c_void, event: u32) -> u32 {
        event
    }
    extern "win64" fn member(_: *const c_void, _: u32, member: u32) -> u32 {
        member
    }

    make_labels();
    // SAFETY: the signatures are those of the original.
    unsafe {
        game().replace(0x1_407e_d270, event as *const c_void);
        game().replace(0x1_407e_d300, member as *const c_void);
    }
    let texts =
        [b"FULL", b"FLTR", b"NAM2", b"CNAM", b"NNAM", b"SNAM", b"ALID", b"CTDA", b"CIS1", b"CIS2", b"KSIZ", b"COCT"];
    compare::<Quest>(&texts, &[], false, same_quest);

    for (version, fields) in unusual_quests() {
        compare_one(version, &fields, same_quest);
    }

    // A record for a part leaves the quest as it is. The original only notes the file.
    let data = |number: u8| {
        let fields: [(_, &[u8]); 4] =
            [(b"DNAM", &[number; 12]), (b"QOBJ", &[number, 0]), (b"NNAM", b"text\0"), (b"LNAM", &[number, 0, 0, 0])];
        fields.map(|(tag, data)| field(Tag(*tag), data)).concat()
    };
    let theirs = game().load_form(Tag(*b"QUST"), 131, &data(1));
    let ours = read(131, &data(1), None);
    same_quest(&load_part(&ours, &theirs, 0x1_405d_5560, 131, &data(2)), &theirs);
}

/// The function at this place of the table that a C++ object begins with.
///
/// # Safety
///
/// It must be such an object, whose table has so many functions.
unsafe fn method(object: &GameForm, place: usize) -> usize {
    // SAFETY: the caller vouches for it.
    unsafe { GameForm { address: object.get(0) }.get(place * 8) }
}

/// The name of its type that an object tells with the function at this place of its table.
///
/// # Safety
///
/// There must be such a function there.
unsafe fn type_name(object: &GameForm, place: usize) -> String {
    // SAFETY: the caller vouches for it.
    unsafe {
        let name = method(object, place);
        let name = game().function::<unsafe extern "win64" fn(usize) -> usize>(name)(object.address);
        game().text(name)
    }
}

fn same_package(ours: &Form<Package>, theirs: &GameForm) {
    let ours = &ours.data;
    same_conditions(&ours.conditions, &conditions(theirs, 0x60));
    let schedule = &ours.schedule;
    // SAFETY: the places and types are those of `TESPackage` and `TESCustomPackageData`.
    unsafe {
        assert_eq!((ours.flags, [ours.kind, ours.interrupt, ours.speed as i8]), (theirs.get(0x20), theirs.get(0x24)));
        assert_eq!([ours.behavior, ours.kind_flags], theirs.get::<[u16; 2]>(0x28));
        let [place, target] = theirs.get::<[u64; 2]>(0x38);
        assert_eq!(place, 0, "only older ones have a place here");
        assert!(target == 0 || ours.kind == 0, "nor a target, but for this kind the original makes an empty one");
        let days = [schedule.month, schedule.day_of_week, schedule.date, schedule.hour, schedule.minute];
        assert_eq!((days, schedule.minutes), (theirs.get(0x50), theirs.get(0x58)));
        assert_eq!((raw(ours.combat_style), raw(ours.quest)), theirs.get(0x68));
        match theirs.get(0x48) {
            0 => assert_eq!(ours.animations, None),
            address => same_idles(ours.animations.as_ref().unwrap(), address),
        }
        for (place, event) in [&ours.begin, &ours.end, &ours.change].into_iter().enumerate() {
            let PackageEvent { animation, topic } = event;
            let theirs = GameForm { address: theirs.address + 0x78 + place * 0x18 };
            assert_eq!(raw(*animation), theirs.get::<u64>(0));
            same_topic_choice(topic, theirs.get(0xc));
        }

        let theirs = GameForm { address: theirs.get(0x30) };
        assert_eq!((raw(ours.based_on), ours.version), (theirs.get(0x30), theirs.get(0x38)));
        assert_eq!((ours.inputs.len(), ours.next_input), (theirs.get::<u16>(0x18).into(), theirs.get(0x1a)));
        let [values, numbers] = theirs.get::<[usize; 2]>(8).map(|address| GameForm { address });
        for (place, input) in ours.inputs.iter().enumerate() {
            assert_eq!(input.number, numbers.get::<u8>(place));
            same_input(&input.value, &GameForm { address: values.get(place * 8) });
        }
        match theirs.get(0x20) {
            0 => assert_eq!(ours.procedures, None),
            address => same_step(ours.procedures.as_ref().unwrap(), &GameForm { address }),
        }
        let names: usize = theirs.get(0x28);
        let names = if names == 0 { Vec::new() } else { GameForm { address: names }.array::<[u64; 2]>(8) };
        assert_eq!(ours.input_names.len(), names.len());
        for (ours, theirs) in ours.input_names.iter().zip(&names) {
            assert!(shown(&ours.name).eq_ignore_ascii_case(&game().text((&raw const *theirs).addr())));
            assert_eq!((u64::from(ours.input), ours.is_public), (theirs[1] & 0xff, theirs[1] >> 8 & 0xff != 0));
        }
    }
}

/// Lets the game keep the letters of an occasion instead of looking for it, in this thread.
fn keep_letters_of_occasions() {
    /// `TESTopic_GetDialogueSubtypeFrom4CC`.
    const OCCASION: usize = 0x1_4061_95b0;
    static REPLACED: Once = Once::new();
    thread_local! {
        static KEEPS_LETTERS: cell::Cell<bool> = const { cell::Cell::new(false) };
    }
    /// Small numbers would be those of occasions, one of which stands for none.
    extern "win64" fn stand_in(letters: u32) -> u32 {
        if KEEPS_LETTERS.get() { !letters } else { occasion(letters.to_le_bytes()) }
    }

    KEEPS_LETTERS.set(true);
    REPLACED.call_once(|| {
        // The stand-in must not be the first to need them, as the game is in use then.
        let occasions = LazyLock::force(&OCCASIONS);
        let mut game = game();
        // SAFETY: the signature is that of the original.
        unsafe {
            let original = game.function::<unsafe extern "win64" fn(u32) -> u32>(OCCASION);
            for &letters in occasions.iter().chain([b"none"]) {
                assert_eq!(original(u32::from_le_bytes(letters)), occasion(letters));
            }
            game.replace(OCCASION, stand_in as *const c_void);
        }
    });
}

fn same_topic_choice(ours: &TopicChoice, theirs: [u32; 2]) {
    // The original puts topics into the load order at once, and the test has none.
    match *ours {
        TopicChoice::Topic(topic) => assert_eq!([0, raw(topic) as u32 & 0xff_ffff], [theirs[0], theirs[1] & 0xff_ffff]),
        TopicChoice::Occasion(letters) => {
            assert_ne!(theirs[0], 0);
            // The test has something else in place of the function that looks for it.
            assert_eq!(letters, (!theirs[1]).to_le_bytes());
        }
    }
}

fn same_input(ours: &InputValue, theirs: &GameForm) {
    /// Where the function that tells the type is in the table of `IPackageData`.
    const TYPE_NAME: usize = 11;
    // SAFETY: the places and types are those of the classes made from `IPackageData`. Some have another base in front,
    // which does not count here.
    unsafe {
        let name = match *ours {
            InputValue::Bool(value) => {
                assert_eq!(value, theirs.get::<u64>(8) & 2 != 0);
                "Bool"
            }
            InputValue::Int(value) => {
                assert_eq!(value, theirs.get::<i32>(0x10));
                "Int"
            }
            InputValue::Float(value) => {
                assert_eq!(value.to_bits(), theirs.get::<u32>(0x10));
                "Float"
            }
            InputValue::Place(place) => {
                same_package_place(&place, &GameForm { address: theirs.get(0x10) });
                "Location"
            }
            InputValue::Reference(target) => {
                same_package_target(&target, &GameForm { address: theirs.get(0x10) });
                "SingleRef"
            }
            InputValue::Target(target) => {
                same_package_target(&target, &GameForm { address: theirs.get(0x10) });
                "TargetSelector"
            }
            InputValue::Topic(topic) => {
                same_topic_choice(&topic, theirs.get(0x10));
                "Topic"
            }
            InputValue::Objects(distance) => {
                assert_eq!(distance.to_bits(), theirs.get::<u32>(0x30));
                "ObjectList"
            }
        };
        assert_eq!(name, type_name(theirs, TYPE_NAME));
    }
}

fn same_package_place(ours: &PackagePlace, theirs: &GameForm) {
    let (kind, value) = match ours.at {
        PlaceChoice::Reference(link) => (0, raw(link)),
        PlaceChoice::Cell(link) => (1, raw(link)),
        PlaceChoice::Here => (2, 0),
        PlaceChoice::Start => (3, 0),
        PlaceChoice::Object(link) => (4, raw(link)),
        PlaceChoice::Kind(kind) => (5, kind.into()),
        PlaceChoice::Linked(link) => (6, raw(link)),
        PlaceChoice::First => (7, 0),
        PlaceChoice::Alias(alias) => (8, alias.into()),
        PlaceChoice::PlaceAlias(alias) => (9, alias.into()),
        PlaceChoice::Interrupt(what) => (10, what.into()),
        PlaceChoice::Input(input) => (11, input.into()),
        PlaceChoice::Myself => (12, 0),
        PlaceChoice::StartCell => (13, 0),
        PlaceChoice::Aliases(alias) => (14, alias.into()),
        PlaceChoice::Nowhere => (15, 0),
    };
    // SAFETY: the places and types are those of `PackageLocation`.
    unsafe {
        assert_eq!((kind, [ours.radius, ours.place_in_collection]), (theirs.get::<u8>(8).min(15), theirs.get(0xc)));
        // The original writes only as much as the kind has.
        let size = match kind {
            7 | 15 => return,
            11 => 0xff,
            0 | 5 | 8 | 9 | 10 | 14 => u32::MAX.into(),
            _ => u64::MAX,
        };
        assert_eq!(value, theirs.get::<u64>(0x18) & size);
    }
}

fn same_package_target(ours: &PackageTarget, theirs: &GameForm) {
    let (kind, value) = match ours.who {
        TargetChoice::Reference(link) => (0, raw(link)),
        TargetChoice::Object(link) => (1, raw(link)),
        TargetChoice::Kind(kind) => (2, kind.into()),
        TargetChoice::Linked(link) => (3, raw(link)),
        TargetChoice::Alias(alias) => (4, alias.into()),
        TargetChoice::Interrupt(what) => (5, what.into()),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Keyword(link) => (7, raw(link)),
        TargetChoice::Aliases(alias) => (8, alias.into()),
        TargetChoice::Nobody => (9, 0),
    };
    // SAFETY: the places and types are those of `PackageTarget`.
    unsafe {
        assert_eq!((kind, ours.value), (theirs.get::<u8>(0).min(9), theirs.get(0x10)));
        let size = match kind {
            9 => return,
            2 | 4 | 5 | 8 => u32::MAX.into(),
            _ => u64::MAX,
        };
        assert_eq!(value, theirs.get::<u64>(8) & size);
    }
}

fn same_step(ours: &Step, theirs: &GameForm) {
    /// Where the function that tells the type is in the table of `IProcedureTreeItem`.
    const TYPE_NAME: usize = 6;
    same_conditions(&ours.conditions.list, &conditions(theirs, 8));
    // SAFETY: the places and types are those of the classes made from `IProcedureTreeItem`.
    unsafe {
        let name = type_name(theirs, TYPE_NAME);
        let steps = match &ours.what {
            StepKind::Procedure(procedure) => {
                assert_eq!(name, "Procedure");
                return same_procedure(procedure, &GameForm { address: theirs.get(0x10) });
            }
            StepKind::Steps(steps) => steps,
        };
        assert_eq!(name, format!("{:?}", steps.order));
        assert_eq!(steps.flags, theirs.get::<u32>(0x28));
        let changes = if steps.order == StepOrder::Simultaneous { theirs.get(0x30) } else { 0 };
        same_changes(steps.changes.as_ref(), changes);
        let children = theirs.array::<usize>(0x10);
        assert_eq!(steps.steps.len(), children.len());
        steps.steps.iter().zip(children).for_each(|(ours, address)| same_step(ours, &GameForm { address }));
    }
}

/// Compares with a `BGSProcedureBase`.
fn same_procedure(ours: &Procedure, theirs: &GameForm) {
    /// Where the function that tells how many inputs there are is in its table.
    const INPUTS: usize = 17;
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!(theirs.get::<usize>(0), procedure_class(ours.name.unwrap()));
        let inputs = method(theirs, INPUTS);
        let inputs = game().function::<unsafe extern "win64" fn(usize) -> u32>(inputs)(theirs.address);
        assert_eq!(ours.inputs.len(), inputs as usize);
        let our_inputs: Vec<u8> = ours.inputs.iter().map(|input| input.unwrap_or(u8::MAX)).collect();
        let their_inputs: Vec<u8> = theirs.array::<[u8; 8]>(8).iter().map(|input| input[0]).collect();
        assert_eq!(our_inputs, their_inputs);
        assert_eq!(ours.flags, theirs.get::<u32>(0x28));
        same_changes(ours.changes.as_ref(), theirs.get(0x30));
    }
}

/// Compares with a `BGSPackageFlagOverrides`, if there is one.
fn same_changes(ours: Option<&FlagChanges>, address: usize) {
    if address == 0 {
        return assert_eq!(ours, None);
    }
    let theirs = GameForm { address };
    let ours = ours.unwrap();
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!([ours.set, ours.unset], theirs.get::<[u32; 2]>(0));
        assert_eq!([ours.set_behavior, ours.unset_behavior], theirs.get::<[u16; 2]>(8));
        assert_eq!(ours.speed, theirs.get::<u8>(0xc));
    }
}

/// The table of functions that the game's objects for this procedure begin with.
fn procedure_class(name: ProcedureName) -> usize {
    static CLASSES: OnceLock<Vec<usize>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        let class = |name: &ProcedureName| {
            let data = [
                field(Tag(*b"PKCU"), &[0; 12]),
                field(Tag(*b"XNAM"), &[0]),
                field(Tag(*b"ANAM"), b"Procedure\0"),
                field(Tag(*b"CITC"), &[0; 4]),
                field(Tag(*b"PNAM"), format!("{name:?}\0").as_bytes()),
            ];
            let form = game().load_form(Tag(*b"PACK"), 131, &data.concat());
            // SAFETY: the package has data, that a step, and that a procedure, which begins with the table.
            unsafe {
                [0x30, 0x20, 0x10, 0].into_iter().fold(form.address, |address, offset| GameForm { address }.get(offset))
            }
        };
        ProcedureName::ALL.iter().map(class).collect()
    });
    classes[name as usize]
}

/// The fields of a step with a procedure that has so many inputs.
fn procedure(kind: &str, inputs: u8) -> Vec<u8> {
    let mut data = field(Tag(*b"ANAM"), b"Procedure\0");
    data.extend(field(Tag(*b"CITC"), &[0; 4]));
    data.extend(field(Tag(*b"PNAM"), format!("{kind}\0").as_bytes()));
    data.extend(field(Tag(*b"FNAM"), &[1, 0, 0, 0]));
    data.extend((0..inputs).flat_map(|input| field(Tag(*b"PKC2"), &[input])));
    data
}

/// Packages of a kind that the files do not have, with their versions.
fn unusual_packages() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], data: &[u8]| field(Tag(*tag), data);
    let numbers = |tag: &[u8; 4], numbers: &[u32]| {
        part(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
    };
    let name = |tag: &[u8; 4], name: &str| part(tag, format!("{name}\0").as_bytes());
    let condition = numbers(b"CTDA", &[0; 8]);
    let changes = |number: u8| part(b"PFO2", &[number; 16]);
    // So many inputs and what it is based on.
    let begin = |inputs, based_on| numbers(b"PKCU", &[inputs, based_on, 1]);
    let steps = |order: &str, count| {
        [name(b"ANAM", order), numbers(b"CITC", &[0]), numbers(b"PRCB", &[count, count + 5])].concat()
    };
    let cases = vec![
        // Inputs without numbers, or with some, and without the number for the next one. Also without a value.
        (131, vec![begin(3, 0), name(b"ANAM", "Bool"), name(b"ANAM", "Topic"), name(b"ANAM", "Location")]),
        (
            131,
            vec![
                begin(2, 0),
                [name(b"ANAM", "Int"), numbers(b"CNAM", &[7]), name(b"ANAM", "Topic"), numbers(b"PDTO", &[0, 5])]
                    .concat(),
                part(b"UNAM", &[9]),
                procedure("Sit", 1),
            ],
        ),
        // Then a combat style, not a value. Also for one that is based on another, and one that has no inputs.
        (131, vec![begin(1, 5), name(b"ANAM", "Int"), part(b"XNAM", &[3]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(0, 5), part(b"XNAM", &[3]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(0, 0), part(b"XNAM", &[3]), procedure("Wait", 2), numbers(b"CNAM", &[7])]),
        // Steps in steps. Changes of flags are those of the last procedure, or else of the steps around it that end there.
        (
            131,
            vec![
                begin(0, 0),
                part(b"XNAM", &[0]),
                [steps("Simultaneous", 3), steps("Sequence", 2), steps("Simultaneous", 1), procedure("Sit", 1)]
                    .concat(),
                [changes(1), changes(2), procedure("Wait", 2), changes(3)].concat(),
                [steps("Stacked", 0), steps("Random", 1), procedure("Travel", 8), changes(5), changes(6)].concat(),
            ],
        ),
        (
            131,
            vec![
                begin(0, 0),
                part(b"XNAM", &[0]),
                [steps("Simultaneous", 2), steps("Simultaneous", 1), procedure("Sit", 1), changes(1), changes(2)]
                    .concat(),
                [procedure("Sit", 1), changes(3), changes(4)].concat(),
            ],
        ),
        (
            131,
            vec![
                [begin(0, 0), part(b"XNAM", &[0]), steps("Simultaneous", 1), steps("Simultaneous", 1)].concat(),
                [procedure("Sit", 1), changes(1), changes(2), changes(3)].concat(),
            ],
        ),
        // Steps after changes that do not belong to the last one, and after all.
        (
            131,
            vec![
                [begin(0, 0), part(b"XNAM", &[0]), steps("Simultaneous", 3), procedure("Sit", 1), changes(1)].concat(),
                [changes(2), procedure("Wait", 2), changes(3)].concat(),
            ],
        ),
        (131, vec![begin(0, 0), part(b"XNAM", &[0]), procedure("Sit", 1), procedure("Wait", 2), condition.clone()]),
        // Fewer inputs than there should be, with more numbers, or with two values.
        (131, vec![begin(3, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(3, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), procedure("Sit", 1)]),
        (131, vec![begin(1, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), part(b"UNAM", &[5]), name(b"BNAM", "name")]),
        (131, vec![begin(1, 5), name(b"ANAM", "Int"), numbers(b"CNAM", &[7]), numbers(b"CNAM", &[8])]),
        // Steps of one that is based on another.
        (131, vec![begin(0, 5), part(b"XNAM", &[0]), procedure("Sit", 1), part(b"UNAM", &[4])]),
        // Conditions of steps, of which only so many count, and those of the package.
        (
            131,
            vec![
                condition.clone(),
                begin(0, 0),
                part(b"XNAM", &[0]),
                [name(b"ANAM", "Sequence"), numbers(b"CITC", &[2]), condition.clone(), condition.clone()].concat(),
                numbers(b"PRCB", &[1, 0]),
                [name(b"ANAM", "Procedure"), numbers(b"CITC", &[1]), condition.clone(), name(b"PNAM", "Done")].concat(),
                [part(b"UNAM", &[1]), name(b"BNAM", "name"), numbers(b"PNAM", &[2]), part(b"UNAM", &[2])].concat(),
                [numbers(b"PNAM", &[1]), condition.clone(), numbers(b"QNAM", &[5])].concat(),
            ],
        ),
        // What happens at a moment, and what comes behind it.
        (
            131,
            vec![
                [part(b"POBA", &[]), numbers(b"INAM", &[5]), numbers(b"PDTO", &[0, 6]), numbers(b"CNAM", &[7])]
                    .concat(),
                [part(b"POCA", &[]), numbers(b"PDTO", &[1, 0x4141_4141]), numbers(b"QNAM", &[8])].concat(),
                [part(b"POEA", &[]), numbers(b"INAM", &[9]), numbers(b"PDTO", &[1, 0x4141_4142])].concat(),
            ],
        ),
        (0x79, vec![part(b"PSDT", &[0xff, 3, 2, 1, 0, 0, 0, 0, 9, 0, 0, 0])]),
        (0x7a, vec![part(b"PSDT", &[0xff, 3, 2, 1, 0, 0, 0, 0, 9, 0, 0, 0])]),
        (131, vec![part(b"IDLF", &[1]), part(b"IDLC", &[2]), numbers(b"IDLA", &[5, 6]), numbers(b"IDLT", &[7])]),
        (131, vec![part(b"IDLC", &[3]), numbers(b"IDLA", &[5, 6])]),
    ];
    cases.into_iter().map(|(version, fields): (u16, Vec<Vec<u8>>)| (version, fields.concat())).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn packages_mean_the_same() {
    /// Tells the game's classes of what packages consist of. The game does it when it starts.
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;

    make_labels();
    keep_letters_of_occasions();
    // SAFETY: the signature is that of the original.
    unsafe {
        game().function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
    }
    let texts = [b"ANAM", b"PNAM", b"BNAM", b"PKCU", b"PRCB", b"CITC", b"CTDA", b"CIS1", b"CIS2", b"IDLC"];
    compare::<Package>(&texts, &[], false, same_package);
    for (version, data) in unusual_packages() {
        compare_one(version, &data, same_package);
    }
    // Every procedure with too few and too many inputs.
    let begin = [field(Tag(*b"PKCU"), &[0; 12]), field(Tag(*b"XNAM"), &[0])].concat();
    for kind in ProcedureName::ALL {
        for inputs in [0, 1, 25] {
            compare_one(131, &[begin.clone(), procedure(&format!("{kind:?}"), inputs)].concat(), same_package);
        }
    }
}

/// What the game has in an `ExtraDataList` by the number of its kind.
fn extra_data(list: usize, kind: u8) -> Option<GameForm> {
    const GET_BY_TYPE: usize = 0x1_4004_36a0;
    // SAFETY: the signature is that of the original.
    let address = unsafe { game().function::<unsafe extern "win64" fn(usize, u8) -> usize>(GET_BY_TYPE)(list, kind) };
    (address != 0).then_some(GameForm { address })
}

fn same_extra_data_of_cell(data: &Cell, list: usize) {
    let extra = |kind| extra_data(list, kind);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let links: [(u8, u64); 9] = [
            (3, raw(data.water)),
            (7, raw(data.music)),
            (8, raw(data.sky_region)),
            (0x56, raw(data.image_space)),
            (0x70, raw(data.encounter_zone)),
            (0x76, raw(data.god_rays)),
            (0x7d, raw(data.acoustic_space)),
            (0xa3, raw(data.lock_list)),
            (0x89, raw(data.location)),
        ];
        for (kind, link) in links {
            assert_eq!(extra(kind).map_or(0, |extra| extra.get::<u64>(0x18)), link, "{kind:#x}");
        }
        assert_eq!(data.owner_rank, extra(0x23).map(|extra| extra.get(0x18)));
        // For old records, it already gave the owner the place of the plugin, which is the first one.
        let owner = data.owner.as_ref().map(|owner| {
            let id = owner.owner.map_or(0, |link| link.id.0 & 0xff_ffff);
            (id, owner.reference, owner.is_no_crime)
        });
        let theirs =
            extra(0x21).map(|extra| (extra.get::<u32>(0x18) & 0xff_ffff, extra.get(0x20), extra.get::<u8>(0x24) != 0));
        assert_eq!(owner, theirs);
        let view = data.far_view.as_ref().map(|view| (raw(view.world), view.offset.to_array().map(f32::to_bits)));
        assert_eq!(view, extra(0xca).map(|extra| (extra.get(0x18), extra.get(0x20))));

        let mut regions = Vec::new();
        let mut next = extra(4).map_or(0, |extra| extra.get::<usize>(0x18) + 8);
        while next != 0 {
            let node = GameForm { address: next };
            regions.extend(Some(node.get::<u64>(0)).filter(|&region| region != 0));
            next = node.get(8);
        }
        // It already gave these the place of the plugin, which is the first one.
        let ours: Vec<_> = data.regions.iter().map(|&region| raw(Some(region)) & 0xff_ffff).collect();
        assert_eq!(ours, regions);

        let currents = extra(0xaa).map_or_else(Vec::new, |extra| {
            let array = GameForm { address: extra.get(0x20) };
            let list = GameForm { address: array.get(0) };
            (0..array.get::<u32>(0xc) as usize).map(|place| list.get::<[u32; 4]>(place * 16)).collect()
        });
        let ours: Vec<_> = data.currents.iter().map(|current| current.to_array().map(f32::to_bits)).collect();
        assert_eq!(ours, currents);

        // The number 0 is no object.
        let seen = extra(0x15).map_or_else(Vec::new, |extra| map_entries(extra.address + 0x18, 8));
        let seen: BTreeSet<u32> = seen.iter().map(|entry| entry.get(0)).filter(|&id| id != 0).collect();
        assert!(data.visibility.references.iter().map(|link| link.id.0).eq(seen));
        let combined = extra(0xc5);
        let entries = combined.as_ref().map_or_else(Vec::new, |extra| map_entries(extra.address + 0x18, 8));
        let theirs: BTreeMap<u32, u32> =
            entries.iter().map(|entry| (entry.get(0), entry.get(4))).filter(|&(id, _)| id != 0).collect();
        // It already gave these the place of the plugin, which is the first one.
        let ours = data.combined.references.iter().map(|(link, &mesh)| (link.id.0 & 0xff_ffff, mesh));
        assert!(ours.filter(|&(id, _)| id != 0).collect::<BTreeMap<_, _>>() == theirs);
        assert_eq!(data.combined.meshes, combined.map_or_else(Vec::new, |extra| extra.array::<u32>(0x48)));
    }
}

fn same_cell(ours: &Form<Cell>, theirs: &GameForm) {
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(shown(&data.title), text(theirs, 0x28));
        assert_eq!((data.flags, data.water_height.to_bits()), (theirs.get(0x40), theirs.get(0x60)));
        assert_eq!([data.visibility.date, data.combined.date], theirs.get::<[u16; 2]>(0xec));
        assert_eq!(raw(data.lighting), theirs.get::<u64>(0xd8));
        let kind = GameForm { address: theirs.get(0x50) };
        match &data.kind {
            None => assert_eq!(kind.address, 0),
            Some(CellKind::Room(light)) => same_room_light(light, &kind, 0),
            Some(CellKind::Land(land)) => {
                assert_eq!((land.position, land.hidden_quarters), (kind.get(0), kind.get(0x24)));
                let west_south = land.position.map(|place| (place.wrapping_mul(4096) as f32).to_bits());
                assert_eq!(west_south, kind.get::<[u32; 2]>(0x1c));
                let heights = GameForm { address: kind.get(8) };
                assert_eq!(land.heights.is_some(), heights.address != 0);
                if let Some(ours) = &land.heights {
                    let steps: Vec<u8> = (0..ours.steps.len()).map(|place| heights.get(4 + place)).collect();
                    assert_eq!((ours.lowest.to_bits(), &ours.steps), (heights.get(0), &steps));
                    assert_eq!(ours.highest().to_bits(), kind.get::<u32>(0x18));
                }
                let bits = kind.get::<usize>(0x10);
                assert_eq!(land.visible_land.is_some(), bits != 0);
                if let Some(ours) = &land.visible_land {
                    let bits = GameForm { address: GameForm { address: bits }.get(0) };
                    let count = bits.get::<u32>(0x10);
                    let words = if count > 1 {
                        GameForm { address: bits.get(8) }
                    } else {
                        GameForm { address: bits.address + 8 }
                    };
                    let words: Vec<u32> = (0..count as usize).map(|place| words.get(place * 4)).collect();
                    assert!(ours.chunks(4).eq(words.iter().map(|word| word.to_le_bytes())), "{ours:?} {words:?}");
                }
            }
        }
        same_extra_data_of_cell(data, theirs.get(0x48));
        let other = Some(theirs.get::<u32>(0xe8)).filter(|&cell| cell != 0 && cell != u32::MAX);
        assert_eq!(data.visibility.cell.map(|cell| cell.id.0), other);
    }
}

/// Cells such as the files do not have.
fn unusual_cells() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let numbers = |tag: &[u8; 4], values: &[u32]| {
        field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
    };
    let reals = |tag: &[u8; 4], values: &[f32]| {
        field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
    };
    let current = |speed: &[f32]| reals(b"XWCU", &[speed, &vec![0.0; 12 - speed.len()]].concat());
    let light = |length: usize| part(b"XCLL", &(0..length as u8).collect::<Vec<_>>());
    let place = numbers(b"XCLC", &[-5_i32 as u32, 7, 0x1234_5678]);
    let mut cases = vec![
        // Without flags, and with some that change.
        (131, [light(136), place.clone(), numbers(b"LNAM", &[3])].concat()),
        (131, [part(b"DATA", &[0]), place.clone(), part(b"DATA", &[1, 0]), light(136)].concat()),
        (131, [part(b"DATA", &[0x40]), light(136), place.clone()].concat()),
        (131, [part(b"DATA", &[0x51, 0xff]), place.clone(), light(140), numbers(b"LNAM", &[3])].concat()),
        (131, [part(b"DATA", &[1]), light(92), numbers(b"TVDT", &[5])].concat()),
        (131, [part(b"DATA", &[1]), part(b"XCLL", &[0; 136])].concat()),
        // Heights and bits, also twice.
        (131, [part(b"DATA", &[2, 0]), part(b"MHDT", &[0, 0, 0x80, 0x3f, 1, 200, 3])].concat()),
        (131, [part(b"DATA", &[2, 0]), reals(b"MHDT", &[-9.5]), numbers(b"TVDT", &[1, 2, 3])].concat()),
        (131, [part(b"DATA", &[2, 0]), numbers(b"TVDT", &[1, 2, 3]), numbers(b"TVDT", &[4])].concat()),
        // Owners and ranks of old and new records.
        (0x53, [numbers(b"XOWN", &[7, 8, 9]), numbers(b"XRNK", &[4])].concat()),
        (
            0x53,
            [numbers(b"XOWN", &[7]), numbers(b"XOWN", &[0]), numbers(b"XRNK", &[4]), numbers(b"XRNK", &[u32::MAX])]
                .concat(),
        ),
        (0x54, [numbers(b"XOWN", &[0, 8, 0x100])].concat()),
        (0x54, [numbers(b"XOWN", &[7, 8, 0x102])].concat()),
        // Regions, of which some do not exist.
        (131, numbers(b"XCLR", &[7, 0, 9, 7])),
        (131, [numbers(b"XCLR", &[7]), part(b"XCLR", &[1, 0, 0, 0, 2])].concat()),
        // Currents, one of which is too slow, and none.
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0009, 0.0, 0.0, -0.0009])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0, 0.0, 0.0, -0.001])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[0.0, 0.0, 0.0, 0.0, f32::NAN])].concat()),
        (131, [numbers(b"XWCN", &[3]), current(&[1.0]), current(&[2.0]), numbers(b"XCLW", &[0])].concat()),
        (131, [numbers(b"XWCN", &[0]), numbers(b"XCIM", &[5]), numbers(b"XCMO", &[5])].concat()),
        // Two worlds that are seen.
        (131, [numbers(b"XILW", &[5, 6, 7, 8]), numbers(b"XILW", &[9, 10, 11, 12])].concat()),
        // The other cell, and none.
        (131, [numbers(b"RVIS", &[5]), numbers(b"RVIS", &[u32::MAX])].concat()),
        // Meshes, before there were numbers of them for each object and after.
        (0x71, numbers(b"XCRI", &[2, 3, 100, 101, 7, 8, 9])),
        (0x72, numbers(b"XCRI", &[2, 4, 100, 101, 7, 100, 8, 101])),
        (0x72, numbers(b"XCRI", &[1, 2, 100, 7, 100, 8, 101, 9, 102])),
        (
            0x72,
            [numbers(b"XCRI", &[1, 4, 100, 7, 1, 7, 2]), numbers(b"XCRI", &[0, 2, 9, 3]), numbers(b"XPRI", &[4, 5, 4])]
                .concat(),
        ),
        (131, [numbers(b"XPRI", &[4, 5, 4]), numbers(b"XPRI", &[6]), part(b"XPRI", &[]), part(b"XCRI", &[])].concat()),
    ];
    for height in [0.4, 0.5, -0.4, -0.5, -1.7, 12.5, 1e9, -1e9, 2.2e9, -2.2e9, f32::MAX, f32::MIN, f32::NAN] {
        cases.push((131, reals(b"XCLW", &[height])));
    }
    cases
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cells_mean_the_same() {
    // The game looks for regions among those that it has. This says that all exist, and that their number is where they
    // are.
    extern "win64" fn find_region(_: *mut c_void, id: u32) -> usize {
        id as usize
    }
    // SAFETY: the signature is that of the original.
    unsafe { game().replace(0x1_4029_26b0, find_region as *const c_void) };
    for (version, data) in unusual_cells() {
        compare_one(version, &data, same_cell);
    }
    let texts = [b"FULL", b"DATA", b"MHDT", b"XCRI", b"XWCN", b"XWCU"];
    compare::<Cell>(&texts, &[b"XRNK", b"XILL", b"XCIM", b"XGDR"], false, same_cell);
}

thread_local! {
    /// How many shapes for collisions the last land had.
    static SHAPES: cell::Cell<usize> = const { cell::Cell::new(0) };
}

/// The middle between the lowest and the highest point for the game, which overlooks points that are higher than all
/// others if they are lower than those before them, such as the first one.
fn original_base(points: &[f32]) -> f32 {
    let [mut lowest, mut highest] = [f32::MAX, f32::MIN];
    for &point in points {
        if point < lowest {
            lowest = point;
        } else if point > highest {
            highest = point;
        }
    }
    (highest + lowest) * 0.5
}

#[test]
fn the_first_point_of_land_can_be_the_highest() {
    let mut changes = vec![0; Land::POINTS];
    (changes[0], changes[1], changes[Land::WIDTH]) = (5, -1_i8 as u8, -1_i8 as u8);
    let heights = [&[0; 4][..], &changes].concat();
    let data = [number_field(b"DATA", &[1]), field(Tag(*b"VHGT"), &heights)].concat();
    let heights = read::<Land>(131, &data, None).data.heights.unwrap();
    assert_eq!((heights.points[0], heights.base, original_base(&heights.points)), (40.0, 36.0, 32.0));
}

/// Compares land, and lets the game forget the details, which are large.
fn same_land(ours: &Form<Land>, theirs: &GameForm) {
    const CLEAR: usize = 0x1_4039_cfc0;
    const POINTS: usize = Quarter::POINTS;
    /// Bits that the game itself changes when it loads land.
    const NOT_IN_RECORDS: u32 = 0x408;
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.flags, theirs.get::<u32>(0x28) & !NOT_IN_RECORDS);
        assert_eq!(data.collision.len(), SHAPES.take());
        let details = GameForm { address: theirs.get(0x40) };
        let heights = details.get::<[[f32; POINTS]; 4]>(0x20);
        let amounts = details.get::<[[[u8; Quarter::LAYERS]; POINTS]; 4]>(0x1230);
        let colors = details.get::<[[[u8; 3]; POINTS]; 4]>(0x4860);
        let normals = details.get::<[[[i8; 3]; POINTS]; 4]>(0x55ec);
        // Without heights, this is what the game says if there is no world.
        const LOWEST: f32 = -2048.0;
        let base = data.heights.as_ref().map_or(0.0, |heights| original_base(&heights.points));
        for (number, quarter) in data.quarters.iter().enumerate() {
            let points: [usize; POINTS] = array::from_fn(|point| Land::point(number, point));
            let ours = points.map(|place| data.heights.as_ref().map_or(LOWEST, |heights| heights.points[place] - base));
            assert!(ours.map(f32::to_bits) == heights[number].map(f32::to_bits), "heights of {number}");
            let ours = points.map(|place| data.normals.as_ref().map_or([0, 0, 127], |normals| normals[place]));
            assert!(ours == normals[number], "normals of {number}");
            let ours = points.map(|place| data.colors.as_ref().map_or([255; 3], |colors| colors[place]));
            assert!(ours == colors[number], "colors of {number}");
            let mut ours = [[0; Quarter::LAYERS]; POINTS];
            for (place, layer) in quarter.layers.iter().enumerate() {
                if let Some(layer) = layer {
                    ours.iter_mut().zip(*layer.amounts).for_each(|(point, amount)| point[place] = amount);
                }
            }
            assert!(ours == amounts[number], "amounts of {number}");
            let same = |link: Option<Link<GroundTexture>>, label: usize| {
                let id = if label == 0 { 0 } else { GameForm { address: label }.get::<u32>(0x14) };
                assert_eq!(link.map_or(0, |link| link.id.0 & 0xff_ffff), id);
            };
            same(quarter.texture, details.get(0x63c0 + number * 8));
            for (place, layer) in quarter.layers.iter().enumerate() {
                let texture = layer.as_ref().and_then(|layer| layer.texture);
                same(texture, details.get(0x63e0 + (number * Quarter::LAYERS + place) * 8));
            }
        }
        if data.heights.is_some() {
            assert_eq!(base.to_bits(), details.get::<u32>(0x6568));
        }
        game().function::<unsafe extern "win64" fn(usize)>(CLEAR)(theirs.address);
    }
}

/// Land such as the files do not have.
fn unusual_land() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let flags = |flags: u32| part(b"DATA", &flags.to_le_bytes());
    let ground = |tag, id: u32, quarter: u8, layer: u16| {
        part(tag, &[&id.to_le_bytes()[..], &[quarter, 9], &layer.to_le_bytes()].concat())
    };
    let amounts = |amounts: &[(u16, f32)]| {
        let amounts =
            amounts.iter().map(|(point, amount)| [&point.to_le_bytes()[..], &[7, 7], &amount.to_le_bytes()].concat());
        part(b"VTXT", &amounts.collect::<Vec<_>>().concat())
    };
    let heights = |first: f32, change: fn(usize) -> i8| {
        let changes = (0..Land::POINTS).map(|place| change(place) as u8).collect::<Vec<_>>();
        part(b"VHGT", &[&first.to_le_bytes()[..], &changes, &[1, 2, 3]].concat())
    };
    let bytes =
        |tag, step: usize| part(tag, &(0..Land::POINTS * 3).map(|place| (place * step) as u8).collect::<Vec<_>>());
    let strange = [0.0, 0.5, 1.0, 1.01, 50.0, 300.0, -1.0, 1e12, 1e25, f32::INFINITY, f32::NAN, 0.999];
    let strange: Vec<_> = strange
        .into_iter()
        .zip([0, 16, 17, 288, 289, 5, 6, 7, 8, 9, 10, 11])
        .map(|(amount, point)| (point, amount))
        .collect();
    vec![
        // Heights and colors with and without the bits for them.
        (131, [flags(1), heights(3.7, |_| 0), bytes(b"VNML", 7), bytes(b"VCLR", 3)].concat()),
        (131, [flags(2), heights(3.7, |_| 0), bytes(b"VNML", 7), bytes(b"VCLR", 3)].concat()),
        (131, [flags(0x40b), heights(-9.3, |_| -1), bytes(b"VNML", 5), bytes(b"VCLR", 11)].concat()),
        // The first point is the highest one.
        (131, [flags(1), heights(100.0, |place| if place == 0 { 5 } else { -1 })].concat()),
        (131, [flags(1), heights(-0.5, |place| (place % 7) as i8 - 3)].concat()),
        // Ground with strange amounts, twice for the same layer, and for the default ground.
        (
            131,
            [ground(b"ATXT", 7, 1, 11), amounts(&strange), ground(b"ATXT", 8, 1, 11), amounts(&[(3, 0.25)])].concat(),
        ),
        (
            131,
            [ground(b"ATXT", 0, 3, 0), amounts(&strange), ground(b"BTXT", 9, 2, 0xffff), ground(b"BTXT", 5, 0, 0)]
                .concat(),
        ),
        // Amounts without ground right before them.
        (131, [amounts(&strange), ground(b"ATXT", 7, 1, 1), amounts(&[(3, 0.25)]), amounts(&[(4, 0.25)])].concat()),
        (131, [part(b"MPCD", &[1, 2, 3]), part(b"MPCD", &[4])].concat()),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn land_means_the_same() {
    extern "win64" fn yes() -> bool {
        true
    }
    extern "win64" fn no_place(_: *mut c_void, x: &mut i32, y: &mut i32) {
        [*x, *y] = [0; 2];
    }
    /// Stands in for what gives shapes to the physics engine.
    extern "win64" fn read_shape(_: *mut c_void, _: *mut c_void) {
        SHAPES.set(SHAPES.get() + 1);
    }
    /// Stands in for what loads the textures of the default ground.
    extern "win64" fn load_no_ground(_: *mut c_void, _: i32, _: *mut c_void) {}
    /// Stands in for what the game does with too many layers, which needs the ground itself.
    extern "win64" fn adjust(_: *mut c_void) {}

    make_labels();
    // The game only takes numbers of ground.
    let ground = game().load_form(GroundTexture::TAG, 131, &[]);
    // SAFETY: all forms begin with the address of their functions, by which the game tells their type.
    FUNCTIONS.set(unsafe { ground.get(0) });
    // SAFETY: the signatures are those of the original. Only land needs these: the first says that a cell is about to
    // be shown, and the second would look for the place of that cell.
    unsafe {
        game().replace(0x1_403b_e920, yes as *const c_void);
        game().replace(0x1_403b_1080, no_place as *const c_void);
        game().replace(0x1_4005_cb90, read_shape as *const c_void);
        game().replace(0x1_4039_ddc0, adjust as *const c_void);
        game().replace(0x1_403a_b460, load_no_ground as *const c_void);
    }
    for (version, data) in unusual_land() {
        compare_one(version, &data, same_land);
    }
    // The other test, for unread fields, only has what the port loads at the start.
    each_record(
        |tag| tag == World::TAG,
        |record| {
            if record.tag == Land::TAG {
                let unread = with_origin(|origin| Form::<Land>::read(record, origin, None).unwrap().1);
                assert_eq!(unread, []);
            }
        },
    );
    // Random heights would not be numbers.
    let texts = [b"ATXT", b"BTXT", b"MPCD", b"VHGT"];
    compare::<Land>(&texts, &[], false, same_land);
}

fn same_navigation(ours: &Form<Navigation>, theirs: &GameForm) {
    const CUTS: usize = 0x28 + 0x138;
    // Without a field for the mesh, the game leaves parts of it unset.
    if ours.data.mesh.is_some() {
        same_mesh(&ours.data.mesh, theirs.address);
    }
    let ours = ours.data.cuts.iter().map(|(object, triangles)| (object.id.0 & 0xff_ffff, triangles.clone()));
    // SAFETY: the places and types are those of the original's classes.
    let theirs = unsafe {
        let entries = map_entries(theirs.address + CUTS, 0x10);
        let cuts = entries.iter().map(|cut| (cut.get(0), GameForm { address: cut.get(8) }.array::<u16>(0)));
        cuts.collect::<BTreeMap<u32, _>>()
    };
    assert_eq!(ours.collect::<BTreeMap<_, _>>(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn navigation_means_the_same() {
    extern "win64" fn no_map(_: *mut c_void) -> usize {
        0
    }
    // SAFETY: the signature is that of the original. Without the map of all meshes, each stands for itself.
    unsafe { game().replace(0x1_400f_de70, no_map as *const c_void) };
    let cuts = |cuts: &[(u32, &[u16])]| {
        let cuts = cuts.iter().map(|(object, triangles)| {
            let triangles: Vec<_> = triangles.iter().flat_map(|triangle| triangle.to_le_bytes()).collect();
            [&object.to_le_bytes()[..], &(triangles.len() as u16 / 2).to_le_bytes(), &triangles].concat()
        });
        field(Tag(*b"MNAM"), &cuts.collect::<Vec<_>>().concat())
    };
    // An object without triangles, one that comes twice, and a second list.
    let twice = cuts(&[(5, &[1, 2, 3]), (6, &[]), (5, &[4]), (7, &[9; 300])]);
    for data in [twice.clone(), [twice.clone(), cuts(&[(8, &[1])])].concat(), [twice, cuts(&[])].concat()] {
        compare_one(131, &data, same_navigation);
    }
    let mut count = 0;
    each_record(
        |tag| [Cell::TAG, World::TAG].contains(&tag),
        |record| {
            if record.tag == Navigation::TAG {
                let (ours, unread) = with_origin(|origin| Form::<Navigation>::read(record, origin, None).unwrap());
                assert_eq!(unread, []);
                count += 1;
                // The game leaves out deleted ones. Another test has meshes such as these in many versions.
                if !ours.is_deleted() {
                    compare_one(record.version, &record.data().unwrap(), same_navigation);
                }
            }
        },
    );
    println!("{count} meshes");
    assert_ne!(count, 0);
}

fn same_navigation_map(ours: &Form<NavigationMap>, theirs: &GameForm) {
    let data = &ours.data;
    let number = |link: Option<Link<Navigation>>| link.map_or(0, |link| link.id.0 & 0xff_ffff);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.is_old, theirs.get::<u8>(0x78) != 0);
        let entries = map_entries(theirs.address + 0x98, 0x10);
        assert_eq!(data.meshes.len(), entries.len());
        let theirs_by_number: BTreeMap<u32, usize> = entries.iter().map(|entry| (entry.get(0), entry.get(8))).collect();
        for (&mesh, ours) in &data.meshes {
            let theirs = GameForm { address: theirs_by_number[&number(Some(mesh))] };
            assert_eq!(theirs.get::<u32>(0), number(Some(mesh)));
            same_mesh_info(ours, &theirs);
        }
        // The original's lists have the infos and not the numbers, and no list for ways that cannot be used.
        let id = |info: usize| GameForm { address: info }.get::<u32>(0);
        let paths = data.paths.iter().map(|path| path.iter().map(|&mesh| number(Some(mesh))).collect::<Vec<_>>());
        let game_paths = theirs.array::<usize>(0x30).into_iter().map(|path| {
            let path = if path == 0 { Vec::new() } else { GameForm { address: path }.array(0) };
            path.into_iter().map(id).collect::<Vec<_>>()
        });
        assert!(paths.eq(game_paths));
        let places: BTreeMap<u32, u32> =
            data.path_places.iter().map(|(&mesh, &place)| (number(Some(mesh)), place)).collect();
        let game_places = map_entries(theirs.address + 0x48, 0x10);
        // The original also has a number for no mesh.
        let game_places = game_places.iter().filter(|entry| entry.get::<usize>(0) != 0);
        assert_eq!(places, game_places.map(|entry| (id(entry.get(0)), entry.get(8))).collect());
    }
}

/// Compares with a `NavMeshInfo`.
fn same_mesh_info(ours: &MeshInfo, theirs: &GameForm) {
    let real = |numbers: [f32; 3]| numbers.map(f32::to_bits);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((real(ours.position), ours.preferred.to_bits()), (theirs.get(4), theirs.get(0x3c)));
        assert_eq!(ours.flags, theirs.get::<u8>(0x5a));
        let (doors, beside) = (GameForm { address: theirs.get(0x10) }, GameForm { address: theirs.get(0x18) });
        let [door_count, beside_count] = theirs.get::<[u16; 2]>(0x38).map(usize::from);
        let numbers = ours.neighbors.iter().chain(&ours.preferred_neighbors);
        let numbers = numbers.map(|link| link.map_or(0, |link| link.id.0 & 0xff_ffff));
        assert!(numbers.eq((0..beside_count).map(|place| beside.get::<u32>(place * 4))));
        assert_eq!(ours.neighbors.len(), usize::from(theirs.get::<u16>(0x58)));
        let numbers = ours.doors.iter().map(|link| link.map_or(0, |link| link.id.0 & 0xff_ffff));
        assert!(numbers.eq((0..door_count).map(|place| {
            let door = doors.get::<usize>(place * 8);
            if door == 0 { 0 } else { GameForm { address: door }.get::<u32>(0x10) }
        })));
        same_mesh_place(ours.place, theirs.get(0x50));
        let border = GameForm { address: theirs.get(0x48) };
        assert_eq!(ours.border.is_some(), border.address != 0);
        if let Some(ours) = &ours.border {
            assert_eq!(ours.corners.map(real), border.get::<[[u32; 3]; 2]>(0));
            let [triangles, vertices] = border.get::<[u8; 2]>(0x28).map(usize::from);
            let list = |address, count| {
                let list = GameForm { address };
                (0..count).map(|place| list.get::<[u8; 3]>(place * 3)).collect::<Vec<_>>()
            };
            assert_eq!(ours.triangles, list(border.get(0x18), triangles));
            assert_eq!(ours.vertices, list(border.get(0x20), vertices));
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn navigation_maps_mean_the_same() {
    let part = |tag: &[u8; 4], numbers: &[u32]| {
        field(Tag(*tag), &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
    };
    // One mesh with no cell, neighbors 7 and 8, and 9 as a preferred one, with and without a border.
    let info = |mesh: u32, border: &[u8]| {
        let numbers = [mesh, 0x123, 0, 0, 0, 0, 2, 7, 8, 1, 9, 0].map(u32::to_le_bytes);
        field(Tag(*b"NVMI"), &[numbers.as_flattened(), border, &[0; 4]].concat())
    };
    let border = |size: f32, count: u32| {
        let corners = [-size, 0.0, 1.0, size, 0.5, 1.0].map(f32::to_le_bytes);
        let triangles: Vec<_> = (0..count as u16 * 3).flat_map(|place| place.wrapping_mul(90).to_le_bytes()).collect();
        let vertices = (0..count * 3).flat_map(|place| (place as f32 / 7.0 - 2.0).to_le_bytes());
        let count = count.to_le_bytes();
        [&[1], corners.as_flattened(), &count, &triangles, &count, &vertices.collect::<Vec<_>>()].concat()
    };
    let nothing = [0];
    let two = [info(5, &nothing), info(6, &border(100.0, 9))].concat();
    let cases = [
        [part(b"NVER", &[4]), part(b"NVER", &[15]), two.clone()].concat(),
        [part(b"NVER", &[5]), info(5, &border(0.3, 300)), info(5, &nothing)].concat(),
        [info(5, &nothing), info(5, &border(3.0, 255))].concat(),
        info(5, &border(3.0, 300)),
        // Ways with a mesh that nobody knows, and other ways that replace them.
        [two.clone(), part(b"NVPP", &[2, 3, 5, 77, 6, 0, 2, 6, 1, 77, 2])].concat(),
        [two, part(b"NVPP", &[1, 1, 5, 1, 5, 0]), part(b"NVPP", &[1, 2, 6, 6, 1, 6, 3])].concat(),
    ];
    for data in cases {
        compare_one(131, &data, same_navigation_map);
    }
    let mut counts = [0; 3];
    each_record(
        |tag| tag == NavigationMap::TAG,
        |record| {
            let data = record.data().unwrap();
            compare_one(record.version, &data, same_navigation_map);
            let ours = read::<NavigationMap>(record.version, &data, None).data;
            let borders = ours.meshes.values().filter(|info| info.border.is_some()).count();
            counts
                .iter_mut()
                .zip([ours.meshes.len(), borders, ours.paths.len()])
                .for_each(|(all, count)| *all += count);
        },
    );
    println!("{counts:?} meshes, borders and ways");
    assert!(counts.iter().all(|&count| count > 0));
}

/// The items of a `BSSimpleList` of numbers at this address.
fn number_list(mut address: usize) -> Vec<u32> {
    let mut items = Vec::new();
    while address != 0 {
        let part = GameForm { address };
        // SAFETY: each part of the list has an item and the address of the next part.
        unsafe {
            items.extend(Some(part.get::<u32>(0)).filter(|&item| item != 0));
            address = part.get(8);
        }
    }
    items
}

fn same_placed<const TAG: u32>(ours: &Form<Placed<TAG>>, theirs: &GameForm) {
    const HAS_ATTACHED: u16 = 4;
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let base = theirs.get::<usize>(0xe0);
        let base = if base == 0 { 0 } else { GameForm { address: base }.get::<u32>(0x14) };
        assert_eq!(raw(data.base) as u32 & 0xff_ffff, base & 0xff_ffff);
        // The original does not place what is not one of anything.
        if data.base.is_some() {
            let place = [data.angle, data.position].map(|vector| vector.to_array().map(f32::to_bits));
            assert_eq!(place, [0xc0, 0xd0].map(|at| theirs.get::<[u32; 3]>(at)));
        }
        assert_eq!(data.scale, theirs.get::<u16>(0x108));
        assert_eq!(data.has_attached, theirs.get::<u16>(0x18) & HAS_ATTACHED != 0);
        same_numbers_of_placed(data, theirs.get(0x100));
        same_links_of_placed(data, theirs.get(0x100));
        same_looks_of_placed(data, theirs.get(0x100));
    }
}

fn same_numbers_of_placed<const TAG: u32>(data: &Placed<TAG>, list: usize) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let number = |kind| extra_data(list, kind).map(|extra| extra.get::<u32>(0x18));
        assert_eq!(data.actions, number(0xd).map_or(1, |actions| actions as u8));
        assert_eq!(data.count, number(0x24).map(|count| count as u16));
        assert_eq!(data.health.map(f32::to_bits), number(0x25));
        assert_eq!(data.ammo, number(0x6a));
        assert_eq!(data.radius.map(f32::to_bits), number(0x59));
        assert_eq!(data.owner_rank.map(|rank| rank as u32), number(0x23));
        assert_eq!(data.level_choice, number(0x1e));
        assert_eq!(data.look_weight.map(f32::to_bits), number(0x94));
        // The game takes the weight for the cost too, if no cost follows.
        let [ours, weight] = [data.favor_cost, data.look_weight].map(|number| number.map(f32::to_bits));
        let theirs = number(0x97);
        assert!(theirs == ours || theirs.is_some() && theirs == weight, "{ours:?} {theirs:?}");
        assert_eq!(data.is_ignored_by_sandbox, number(0x7c).is_some());
        assert_eq!(data.alpha_cutoff, extra_data(list, 0x9a).map(|extra| extra.get(0x18)));
        let owner = data
            .owner
            .as_ref()
            .map(|owner| (owner.owner.map_or(0, |link| link.id.0 & 0xff_ffff), owner.reference, owner.is_no_crime));
        let theirs = extra_data(list, 0x21);
        let theirs =
            theirs.map(|extra| (extra.get::<u32>(0x18) & 0xff_ffff, extra.get(0x20), extra.get::<u8>(0x24) != 0));
        assert_eq!(owner, theirs);
        let currents = extra_data(list, 0xaa).map_or_else(Vec::new, |extra| {
            let array = GameForm { address: extra.get(0x20) };
            let list = GameForm { address: array.get(0) };
            (0..array.get::<u32>(0xc) as usize).map(|place| list.get::<[u32; 4]>(place * 16)).collect()
        });
        assert!(data.currents.iter().map(|current| current.to_array().map(f32::to_bits)).eq(currents));
        let velocity = data.current_velocity;
        let velocity =
            velocity.map(|velocity| [velocity.angular, velocity.linear].map(|part| part.to_array().map(f32::to_bits)));
        assert_eq!(velocity, extra_data(list, 0xab).map(|extra| extra.get(0x58)));
    }
}

fn same_links_of_placed<const TAG: u32>(data: &Placed<TAG>, extra_list: usize) {
    let extra = |kind| extra_data(extra_list, kind);
    let low = |link: Option<Link<f4_forms::Any>>| raw(link) as u32;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let links = [
            (0x70, raw(data.encounter_zone)),
            (0x90, raw(data.item_list)),
            (0x89, raw(data.location)),
            (0xa8, raw(data.teleport_name)),
            (0x60, raw(data.multi_bound)),
            (0xb9, raw(data.material_swap)),
            (0x63, raw(data.emittance)),
        ];
        for (kind, link) in links {
            assert_eq!(link, extra(kind).map_or(0, |extra| extra.get::<u64>(0x18)), "{kind:#x}");
        }
        for (kind, link) in [(0x43, data.spawn_container), (0xac, data.attached_to), (0xbc, data.acoustic_parent)] {
            assert_eq!(low(link), extra(kind).map_or(0, |extra| extra.get::<u32>(0x18)), "{kind:#x}");
        }
        let part = |kind| extra(kind).map(|extra| GameForm { address: extra.get(0x18) });
        let lock = data.lock.map(|lock| (lock.level, raw(lock.key), lock.flags));
        assert_eq!(lock, part(0x2a).map(|lock| (lock.get(0), lock.get(8), lock.get(0x10))));
        let teleport = data.teleport.as_ref().map(|teleport| {
            let place = [teleport.position, teleport.angle].map(|vector| vector.to_array().map(f32::to_bits));
            (raw(teleport.cell), low(teleport.door), place, teleport.flags)
        });
        let theirs =
            part(0x2b).map(|teleport| (teleport.get(0), teleport.get(8), teleport.get(0xc), teleport.get(0x24)));
        assert_eq!(teleport, theirs);
        let portal = data.mesh_portal.map(|portal| (raw(portal.mesh), portal.triangle));
        assert_eq!(portal, extra(0x57).map(|extra| (extra.get(0x18), extra.get(0x20))));
        let marker = part(0x2c);
        let ours = data.marker.as_ref();
        assert_eq!(
            ours.map(|marker| (shown(&marker.name).to_owned(), marker.flags, marker.flags, marker.kind)),
            marker.map(|marker| (text(&marker, 8), marker.get(0x10), marker.get(0x11), marker.get(0x12)))
        );
        let linked = extra(0x50).map_or((Vec::new(), false), |extra| {
            const IS_INSIDE: u32 = 1 << 31;
            let items = if extra.get::<u32>(0x18) & IS_INSIDE != 0 { extra.address + 0x20 } else { extra.get(0x20) };
            let items = GameForm { address: items };
            let id = |keyword: usize| if keyword == 0 { 0 } else { GameForm { address: keyword }.get::<u32>(0x14) };
            let items = (0..extra.get::<u32>(0x30) as usize).map(|place| {
                let [keyword, object] = items.get::<[usize; 2]>(place * 0x10);
                (id(keyword) & 0xff_ffff, object as u32)
            });
            (items.collect(), extra.get::<u8>(0x38) != 0)
        });
        let ours = data.linked.iter().map(|link| (raw(link.keyword) as u32 & 0xff_ffff, low(link.object)));
        assert_eq!((ours.collect(), data.is_linked_for_now), linked);
        let power = extra(0xd0).map_or_else(Vec::new, |extra| extra.array::<[u32; 2]>(0x18));
        assert!(data.power_links.iter().map(|link| [low(link.object), link.kind]).eq(power));
        let grids = extra(0xbf).map_or_else(Vec::new, |extra| extra.array::<usize>(0x20));
        let grids = grids.into_iter().map(|address| {
            let grid = GameForm { address };
            let nodes = grid.array::<[u32; 3]>(0x30);
            nodes[..grid.get::<u32>(0x48) as usize].to_vec()
        });
        let ours = data.power_grids.iter();
        let ours =
            ours.map(|grid| grid.iter().map(|node| [node.object, node.other, node.wire].map(low)).collect::<Vec<_>>());
        assert_eq!(ours.collect::<Vec<_>>(), grids.collect::<Vec<_>>());
        // It adds 0 too, and takes it out later.
        let types = extra(0x8b).map_or_else(Vec::new, |extra| extra.array::<u64>(0x18));
        assert!(
            data.location_types.iter().map(|&kind| raw(Some(kind))).eq(types.into_iter().filter(|&kind| kind != 0))
        );
        let parent = data.enable_parent.map(|parent| (low(Some(parent.object)), parent.flags));
        assert_eq!(parent, extra(0x36).map(|extra| (extra.get(0x1c), extra.get(0x18))));
        let parents = data.activate_parents.as_ref().map(|activate| {
            let parents = activate.parents.iter().map(|&(object, delay)| (low(object), delay.to_bits()));
            (activate.flags, parents.collect::<Vec<_>>())
        });
        let theirs = extra(0x52).map(|extra| {
            let parents = list(&extra, 0x20);
            (extra.get(0x18), parents.iter().map(|parent| (parent.get(0), parent.get(4))).collect())
        });
        assert_eq!(parents, theirs);
        let patrol = part(0x6b);
        assert_eq!(data.patrol.is_some(), patrol.is_some());
        if let (Some(ours), Some(theirs)) = (&data.patrol, patrol) {
            assert_eq!((ours.time.to_bits(), raw(ours.action.animation)), (theirs.get(0), theirs.get(8)));
            same_topic_choice(&ours.action.topic, theirs.get(0x14));
        }
        let room = data.room.as_ref().map(|room| {
            let Room { flags, image_space, lighting, rooms } = &**room;
            (*flags, raw(*lighting), raw(*image_space), rooms.iter().map(|&room| low(Some(room))).collect())
        });
        let theirs = part(0x77);
        let theirs =
            theirs.map(|room| (room.get(0x20), room.get(0x28), room.get(0x30), number_list(room.address + 0x10)));
        assert_eq!(room, theirs);
        assert_eq!(data.portal.map(|rooms| rooms.map(low)), part(0x73).map(|rooms| rooms.get(0)));
        assert_eq!(data.occlusion_planes.map(|planes| planes.map(low)), part(0x72).map(|planes| planes.get(0)));
    }
}

fn same_looks_of_placed<const TAG: u32>(data: &Placed<TAG>, list: usize) {
    let bits = |vector: glam::Vec3| vector.to_array().map(f32::to_bits);
    let extra = |kind| extra_data(list, kind);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let part = |kind| extra(kind).map(|extra| GameForm { address: extra.get(0x18) });
        let ragdoll = data.ragdoll.as_ref().map(|ragdoll| {
            let bones = ragdoll.bones.iter().map(|bone| (bone.number, [bits(bone.position), bits(bone.angle)]));
            (bones.collect::<Vec<_>>(), bits(ragdoll.angle))
        });
        let theirs = part(0x14).map(|ragdoll| {
            let bones = GameForm { address: ragdoll.get(8) };
            let bones =
                (0..ragdoll.get::<u8>(0).into()).map(|place| (bones.get(place * 0x1c), bones.get(place * 0x1c + 4)));
            (bones.collect(), ragdoll.get(0x10))
        });
        assert_eq!(ragdoll, theirs);
        let shape = data.shape.as_ref().map(|shape| {
            let kind = match shape.kind {
                ShapeKind::Box => 1,
                ShapeKind::Sphere => 2,
                ShapeKind::Plane => 3,
                ShapeKind::Line => 4,
                ShapeKind::Ellipsoid => 5,
            };
            (kind, bits(shape.size), shape.color.to_array().map(f32::to_bits))
        });
        assert_eq!(shape, part(0x67).map(|shape| (shape.get::<u32>(8), shape.get(0xc), shape.get(0x18))));
        assert_eq!(data.collision_layer, part(0x6e).map(|layer| layer.get(0)));
        assert_eq!(data.half_extents.map(bits), part(0x5f).map(|size| size.get(0)));
        let light = data.light.as_ref().map(|light| {
            [light.field_of_view, light.fade, light.end_distance, light.shadow_bias, light.near_clip, light.air]
        });
        assert_eq!(light.map(|light| light.map(f32::to_bits)), extra(0x91).map(|extra| extra.get(0x18)));
        let scale = data.decal_scale.map(|scale| scale.to_array().map(f32::to_bits));
        assert_eq!(scale, extra(0xbe).map(|extra| extra.get(0x18)));
        let wire = data
            .wire
            .as_ref()
            .map(|wire| ([wire.slack, wire.thickness].map(f32::to_bits), bits(wire.half_extents), wire.is_loose));
        let theirs = extra(0xb4).map(|extra| (extra.get(0x18), extra.get(0x20), extra.get::<u8>(0x2c) != 0));
        assert_eq!(wire, theirs);
        let radio = data.radio.as_ref();
        let radio = radio
            .map(|radio| ([radio.frequency, radio.weak_from, radio.weak_to].map(f32::to_bits), radio.is_everywhere));
        assert_eq!(radio, extra(0x64).map(|extra| (extra.get(0x18), extra.get::<u8>(0x24) != 0)));
    }
}

/// Stands in for what lets the game read placed things in this test.
fn prepare_for_placed() {
    /// What the game's casts did before.
    static CAST: OnceLock<usize> = OnceLock::new();
    type Cast = unsafe extern "win64" fn(*mut c_void, i32, *const c_void, *const c_void, i32) -> *mut c_void;

    /// Takes labels for keywords too, and not only for things.
    unsafe extern "win64" fn cast(
        object: *mut c_void,
        offset: i32,
        source: *const c_void,
        target: *const c_void,
        is_reference: i32,
    ) -> *mut c_void {
        const KEYWORD: usize = 0x1_436c_df48;
        // SAFETY: the test only finds labels, and this has the signature of what it stands in for.
        unsafe {
            if ARE_LABELS_KEYWORDS.get() && target.addr() == KEYWORD {
                return object;
            }
            mem::transmute::<usize, Cast>(CAST.get().copied().unwrap())(object, offset, source, target, is_reference)
        }
    }
    extern "win64" fn nothing(_: *mut c_void) {}
    /// Stands in for what makes models for shapes. Its first function would remove one.
    unsafe extern "win64" fn make_shape(kind: u32, size: &[u32; 3], color: &[u32; 4]) -> *const c_void {
        static FUNCTIONS: [extern "win64" fn(*mut c_void); 1] = [nothing];
        if !(1..=5).contains(&kind) {
            return ptr::null();
        }
        let mut shape = [0_u32; 10];
        let functions = (&raw const FUNCTIONS).addr();
        [shape[0], shape[1]] = [functions as u32, (functions >> 32) as u32];
        shape[2] = kind;
        shape[3..6].copy_from_slice(size);
        shape[6..].copy_from_slice(color);
        let shape: Box<[u64]> =
            shape.as_chunks::<2>().0.iter().map(|&[low, high]| u64::from(high) << 32 | u64::from(low)).collect();
        Box::leak(shape).as_ptr().cast()
    }

    make_labels();
    keep_letters_of_occasions();
    ARE_LABELS_KEYWORDS.set(true);
    // The game only places things.
    let thing = game().load_form(Tag(*b"MISC"), 131, &[]);
    // SAFETY: all forms begin with the address of their functions, and the other addresses are those of functions with
    // these signatures.
    unsafe {
        FUNCTIONS.set(thing.get(0));
        // The game has the address of the function that casts here.
        let place = game().global::<usize>(0x1_42c1_8050);
        CAST.get_or_init(|| *place);
        *place = cast as *const c_void as usize;
        game().replace(0x1_401b_bc00, make_shape as *const c_void);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn placed_things_mean_the_same() {
    prepare_for_placed();
    let mut old: Option<(Form<PlacedObject>, GameForm)> = None;
    let mut count = 0;
    each_record(
        |tag| [Cell::TAG, World::TAG].contains(&tag),
        |record| {
            fn unread<const TAG: u32>(record: &Record<'_>) -> Vec<Tag> {
                with_origin(|origin| Form::<Placed<TAG>>::read(record, origin, None).unwrap().1)
            }
            let unread = match record.tag {
                PlacedObject::TAG => unread::<{ u32::from_le_bytes(*b"REFR") }>(record),
                PlacedPerson::TAG => unread::<{ u32::from_le_bytes(*b"ACHR") }>(record),
                PlacedGrenade::TAG => unread::<{ u32::from_le_bytes(*b"PGRE") }>(record),
                PlacedMissile::TAG => unread::<{ u32::from_le_bytes(*b"PMIS") }>(record),
                PlacedHazard::TAG => unread::<{ u32::from_le_bytes(*b"PHZD") }>(record),
                _ => return,
            };
            assert_eq!(unread, []);
            if record.tag != PlacedObject::TAG {
                return;
            }
            count += 1;
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
            let data = fields.flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>();
            let new = match old.take() {
                // All of them with a form of their own would need too much memory.
                Some((ours, theirs)) if count % 16 != 0 => {
                    game().load_form_again(&theirs, record.tag, record.version, &data);
                    (read(record.version, &data, Some(&ours)), theirs)
                }
                _ => (read(record.version, &data, None), game().load_form(record.tag, record.version, &data)),
            };
            same_placed(&new.0, &new.1);
            old = Some(new);
        },
    );
    println!("{count} things");
    assert_ne!(count, 0);
}

fn number_field(tag: &[u8; 4], values: &[u32]) -> Vec<u8> {
    field(Tag(*tag), &values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>())
}

fn real_field(tag: &[u8; 4], values: &[f32]) -> Vec<u8> {
    number_field(tag, &values.iter().map(|value| value.to_bits()).collect::<Vec<_>>())
}

/// Records for what no real one has.
fn unusual_placed_things() -> Vec<(u16, Vec<Vec<u8>>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let (numbers, reals) = (number_field, real_field);
    let radius = |radius: f32| reals(b"XRDS", &[radius]);
    let current = reals(b"XWCU", &[[1.0, 2.0, 3.0].as_slice(), &[0.0; 9]].concat());
    vec![
        // Actions, in both orders, and the usual one.
        (131, vec![numbers(b"XACT", &[0]), part(b"ONAM", &[])]),
        (131, vec![part(b"ONAM", &[]), numbers(b"XACT", &[1])]),
        (131, vec![part(b"ONAM", &[]), numbers(b"XACT", &[0x204])]),
        (131, vec![numbers(b"XACT", &[1]), part(b"ONAM", &[]), part(b"ONAM", &[])]),
        // Numbers that say what is so without them, after others.
        (131, vec![numbers(b"XCNT", &[5]), numbers(b"XCNT", &[1]), reals(b"XHLT", &[0.5]), reals(b"XHLT", &[-1.0])]),
        (131, vec![numbers(b"XAMC", &[5]), numbers(b"XAMC", &[0]), radius(5.0), radius(0.0)]),
        (
            131,
            vec![numbers(b"XRNK", &[5]), numbers(b"XRNK", &[u32::MAX]), numbers(b"XLCM", &[2]), numbers(b"XLCM", &[4])],
        ),
        (
            131,
            vec![numbers(b"XESP", &[5, 1]), numbers(b"XESP", &[0, 1]), numbers(b"XMSP", &[5]), numbers(b"XMSP", &[0])],
        ),
        (131, vec![reals(b"XHTW", &[0.5]), reals(b"XFVC", &[5.0])]),
        (131, vec![reals(b"XFVC", &[5.0]), reals(b"XHTW", &[0.5])]),
        (131, vec![reals(b"XHTW", &[0.5]), reals(b"XHTW", &[1.0]), reals(b"XFVC", &[5.0]), reals(b"XFVC", &[0.0])]),
        (131, vec![reals(b"XLIG", &[1.0, 2.0]), reals(b"XLIG", &[0.0, 0.0, 0.0, 1.0])]),
        (131, vec![reals(b"XSCL", &[0.004_999]), numbers(b"XIS2", &[]), numbers(b"XATP", &[])]),
        (131, vec![reals(b"XSCL", &[-1.235])]),
        // The field after these does not count.
        (131, vec![numbers(b"XCZC", &[5]), radius(5.0), numbers(b"XCNT", &[5])]),
        (131, vec![numbers(b"XCZR", &[5]), numbers(b"XCZA", &[5]), radius(5.0)]),
        // Markers that lack something.
        (131, vec![part(b"XMRK", &[]), part(b"FULL", b"a\0"), part(b"TNAM", &[1, 2]), radius(5.0)]),
        (131, vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"TNAM", &[1, 2]), radius(5.0)]),
        (
            131,
            vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"FULL", b"a\0"), radius(5.0), numbers(b"XCNT", &[5])],
        ),
        (131, vec![part(b"XMRK", &[]), radius(5.0), numbers(b"XCNT", &[5])]),
        (131, vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"FNAM", &[4]), part(b"FULL", b"a\0")]),
        // Bodies whose bones do not fit.
        (131, vec![reals(b"XRGB", &[1.0, 2.0, 3.0]), part(b"XRGD", &[7; 0x1c * 2 + 1])]),
        (131, vec![part(b"XRGD", &[7; 0x1c * 2]), reals(b"XRGB", &[1.0, 2.0, 3.0]), part(b"XRGD", &[8; 0x1c])]),
        // Water that does not flow, and that does.
        (131, vec![numbers(b"XWCN", &[3]), current, numbers(b"XWCN", &[3]), numbers(b"XWCU", &[0; 12]), radius(5.0)]),
        (131, vec![numbers(b"XWCN", &[0]), radius(5.0), radius(6.0)]),
        (131, vec![reals(b"XCVL", &[0.0; 3]), reals(b"XCVR", &[0.0, 0.0, 1.0]), reals(b"XCVL", &[1.0, 2.0, 3.0])]),
        (131, vec![reals(b"XCVL", &[1.0, 2.0, 3.0]), reals(b"XCVL", &[0.0; 3])]),
        (0x82, vec![reals(b"XBSD", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]), numbers(b"XTRI", &[5])]),
        (0x82, vec![numbers(b"XBSD", &[1, 2, 3, 4, 5, 6, 7, 1])]),
        (131, vec![numbers(b"XBSD", &[1, 2, 3, 4, 5, 1]), numbers(b"XBSD", &[1])]),
        (131, vec![numbers(b"XBSD", &[1])]),
        (131, vec![numbers(b"XPRM", &[1, 2, 3, 4, 5, 6, 7, 5]), numbers(b"XPRM", &[1, 2, 3, 4, 5, 6, 7, 6])]),
        (131, vec![reals(b"XPDD", &[1.0, 2.0]), reals(b"XMBO", &[1.0, 2.0, 3.0]), numbers(b"XRDO", &[1, 2, 3, 1])]),
    ]
}

/// The same for what things have to do with others.
fn unusual_links_of_placed_things() -> Vec<(u16, Vec<Vec<u8>>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let (numbers, reals) = (number_field, real_field);
    let radius = |radius: f32| reals(b"XRDS", &[radius]);
    vec![
        // What people do where they stop, also twice. The original cannot read a topic in the old way.
        (
            131,
            vec![
                reals(b"XPRD", &[2.0]),
                part(b"XPPA", &[]),
                numbers(b"INAM", &[5]),
                numbers(b"TNAM", &[0]),
                radius(5.0),
            ],
        ),
        (
            131,
            vec![
                reals(b"XPRD", &[2.0]),
                part(b"XPPA", &[]),
                radius(5.0),
                numbers(b"PDTO", &[1, 6]),
                reals(b"XPRD", &[3.0]),
            ],
        ),
        (
            131,
            vec![
                [reals(b"XPRD", &[2.0]), part(b"XPPA", &[]), numbers(b"INAM", &[5]), numbers(b"PDTO", &[0, 6])]
                    .concat(),
                [part(b"XPPA", &[]), numbers(b"PDTO", &[0, 0])].concat(),
            ],
        ),
        // Links: the same keyword twice, no keyword, and nothing to link to.
        (131, vec![numbers(b"XLKR", &[5, 6]), numbers(b"XLKR", &[7]), numbers(b"XLKR", &[5, 8]), part(b"XLKT", &[])]),
        (
            131,
            vec![
                numbers(b"XLKR", &[5, 0]),
                numbers(b"XLKR", &[7, 8]),
                numbers(b"XLKR", &[7, 0]),
                numbers(b"XLKR", &[0, 5]),
            ],
        ),
        (131, vec![part(b"XLKT", &[]), numbers(b"XLKR", &[5, 0])]),
        (
            131,
            vec![
                numbers(b"XLRT", &[5, 6, 5]),
                numbers(b"XLRT", &[6, 7]),
                numbers(b"XPLK", &[5, 6]),
                numbers(b"XPLK", &[7]),
            ],
        ),
        (
            131,
            vec![
                [numbers(b"XWPG", &[2]), numbers(b"XWPN", &[5, 6, 7]), numbers(b"XWPN", &[8, 9, 10])].concat(),
                [numbers(b"XWPG", &[3]), numbers(b"XWPN", &[11, 12, 13])].concat(),
            ],
        ),
        (
            131,
            vec![
                numbers(b"XNDP", &[5, 6]),
                numbers(b"XNDP", &[7, 8]),
                numbers(b"XPOD", &[5, 6]),
                numbers(b"XORD", &[1, 2, 3, 4]),
            ],
        ),
        (
            131,
            vec![part(b"XAPD", &[3]), numbers(b"XAPR", &[5, 6]), numbers(b"XAPR", &[7, 8]), numbers(b"XAPD", &[0x102])],
        ),
        (0x53, vec![numbers(b"XOWN", &[5])]),
        (0x53, vec![numbers(b"XOWN", &[5]), numbers(b"XOWN", &[0])]),
        (131, vec![numbers(b"XOWN", &[5, 6, 1]), numbers(b"XOWN", &[0, 0, 0])]),
        // Rooms, with all that they can have.
        (
            131,
            vec![
                numbers(b"XRMR", &[0x5_c002]),
                numbers(&[b'L'; 4], &[5]),
                numbers(b"INAM", &[6]),
                numbers(b"XRMR", &[9]),
                numbers(b"XLRM", &[7]),
                numbers(b"XLRM", &[8]),
                radius(5.0),
            ],
        ),
        (131, vec![numbers(b"XRMR", &[0x4001]), numbers(b"INAM", &[6]), numbers(b"XLRM", &[0]), radius(5.0)]),
        (
            131,
            vec![numbers(b"XRMR", &[0x8000]), numbers(b"LNAM", &[6]), radius(5.0), numbers(b"XRMR", &[0]), radius(6.0)],
        ),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn changed_placed_things_mean_the_same() {
    prepare_for_placed();
    let base = number_field(b"NAME", &[7]);
    for (version, fields) in [unusual_placed_things(), unusual_links_of_placed_things()].concat() {
        let data = [base.clone(), fields.concat()].concat();
        compare_one(version, &data, same_placed::<{ u32::from_le_bytes(*b"REFR") }>);
    }
    // A weight is not a cost, which it replaces in the game.
    let data = [base.clone(), real_field(b"XFVC", &[5.0]), real_field(b"XHTW", &[0.5])].concat();
    let theirs = game().load_form(PlacedObject::TAG, 131, &data);
    // SAFETY: the places and types are those of the original's classes.
    let cost = unsafe { extra_data(theirs.get(0x100), 0x97).map(|extra| extra.get::<f32>(0x18)) };
    assert_eq!((cost, read::<PlacedObject>(131, &data, None).data.favor_cost), (Some(0.5), Some(5.0)));
    // A later plugin does not have to say again what something is one of.
    let ours: Form<PlacedObject> = read(131, &base, None);
    let theirs = game().load_form(PlacedObject::TAG, 131, &base);
    game().load_form_again(&theirs, PlacedObject::TAG, 131, &[]);
    same_placed(&read(131, &[], Some(&ours)), &theirs);
    // The game makes as much room as some of these say.
    let counts = [b"FULL", b"NAME", b"XMRK", b"XRMR", b"XWCN", b"XWCU", b"XWPG"];
    compare::<PlacedObject>(&counts, &[], false, same_placed);
    compare::<PlacedPerson>(&counts, &[], false, same_placed);
    compare::<PlacedGrenade>(&counts, &[], false, same_placed);
    compare::<PlacedMissile>(&counts, &[], false, same_placed);
    compare::<PlacedHazard>(&counts, &[], false, same_placed);
}
