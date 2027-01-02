//! Scenes.

use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    scene::{Action, ActionKind, Conversation, Line, Phase, Scene, SceneActor},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, compare_one,
    conditions::{conditions, same_conditions},
    field, in_map,
    labels::{make_labels, same_keywords},
    linked, raw, raw_all, stages,
};

pub const SPECIAL: Special = Special::NONE;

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
        let mut actors = [0x48, 0x60, 0x78].map(|place| theirs.array::<u32>(place));
        if linked::is_linked() {
            // The game only takes the numbers of unknown actors out. It asks for the bits by their places.
            let count = actors[0].len();
            actors.iter_mut().for_each(|actors| actors.truncate(count));
        }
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
                    // The game leaves the conditions as they are if there is no such scene to begin.
                    if raw(Some(ours.scene)) != 0 {
                        same_conditions(&ours.conditions.list, &conditions(&theirs, 0x18));
                    }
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
