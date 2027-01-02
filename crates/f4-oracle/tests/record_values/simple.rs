//! Records with few fields, of many types.

use std::ffi::c_void;

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    actor_value::ActorValue,
    camera::Zoom,
    class::Class,
    color::{ColorForm, ColorLook},
    combat::{DamageType, EquipSlot},
    component::Component,
    dialogue::DialogueBranch,
    faction::Faction,
    footstep::{Footstep, FootstepSet},
    furnishing::AnimationObject,
    global::Global,
    keyword::AttractionRule,
    list::{DefaultObject, FormList, Outfit},
    movement::MovementType,
    physics::{CollisionLayer, MaterialType},
    relationship::{Association, Relationship},
    transform::Transform,
    voice::VoiceType,
    zone::EncounterZone,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::{same_actor_value, same_properties},
    compare, compare_records,
    conditions::{conditions, same_conditions},
    factions::same_faction,
    field, linked,
    models::same_swapped_model,
    raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    match (&record.0, &field.0) {
        (b"MOVT", b"SPED") => Some(match version {
            ..28 => 40,
            28..60 => 44,
            60..104 => 68,
            _ => 112,
        }),
        _ => None,
    }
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

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn more_records_mean_the_same() {
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare_records::<ActorValue>(&[b"FULL", b"ANAM", b"DESC"], &[], true, |ours, theirs| {
        same_actor_value(&ours.data, theirs)
    });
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
        // The original looks for the quest at once, and there is none until all plugins are read.
        let quest = if linked::is_linked() { raw(*quest) } else { 0 };
        assert_eq!((quest, raw(*first_topic)), (theirs.get::<u64>(0x28), theirs.get(0x30)));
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
    compare_records::<DefaultObject>(&[], &[], true, |ours, theirs| unsafe {
        assert_eq!(raw(ours.data.form), theirs.get::<u64>(0x20));
    });
}
