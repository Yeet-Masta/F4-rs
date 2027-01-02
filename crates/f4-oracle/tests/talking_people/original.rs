//! The game's own people, with stand-ins for what belongs to other parts of the game.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
};

use f4_formats::{plugin::Tag, reader};
use f4_forms::{FormId, Forms, Link, answer::Answer};
use f4_gameplay::{
    dialogue::{Effect, Moment, VoiceFile},
    talking::{Around, Body, Cue, Gesture, Lips, Performer, Playing},
};
use f4_oracle::{
    game::{Game, text},
    records::GameForm,
};

use crate::{
    backstage::{Backstage, Done, ordinary_body},
    made_up::{self, Made},
    stage::{GameForms, Raw, Stage, put},
};

/// Places of an actor.
pub mod actor {
    pub const FLAGS: usize = 0x2d0;
    pub const EXTRA: usize = 0x100;
    pub const PROCESS: usize = 0x300;
    pub const FACE: usize = 0x310;
    pub const LEFT: usize = 0x38c;
    pub const LENGTH: usize = 0x390;
    pub const MORE_FLAGS: usize = 0x440;
    pub const POSITION: usize = 0xd0;
    pub const BASE: usize = 0xe0;
    /// The part with its behavior graphs.
    pub const GRAPHS: usize = 0x48;
}

/// Places of what an actor does, if they are near.
pub mod near {
    pub const WAITING: usize = 0x318;
    pub const TALK_IDLE: usize = 0x418;
    pub const LINE: usize = 0x438;
    pub const LIPS: usize = 0x4a0;
    pub const CHOOSES_IDLE: usize = 0x571;
    pub const IS_GIVEN: usize = 0x570;
    pub const UNTIL_HELLO: usize = 0x3fc;
}

/// Where a process has its parts, and what was said last.
const NEARER: usize = 0x8;
const NEAR: usize = 0x10;
pub const TOPIC: usize = 0xd0;

/// Whether the game loads a save, so that lines have no effects.
const SAVE_FLAGS: usize = 0x360;
const LOADS: u32 = 1 << 1;

/// Where a response has the kind of face, as a place in a list. Here it is 1 for the only one.
const FACE_OF_RESPONSE: usize = 0x14;

/// Global variables of the game.
const CONVERSATION: usize = 0x1_458c_eb30;
const DEFAULT_OBJECTS: usize = 0x620;
/// The handle for no sound.
const NO_SOUND: usize = 0x1_4384_1aa8;
const LIPS_KIND: usize = 0x1_458d_bba4;

/// Where the menu for talking has the mark that it stays open.
const LEAVES_MENU_OPEN: usize = 0x52;

/// The mark of a player who already got something for what they have persuaded somebody of.
const HAS_REWARD: u8 = 1 << 4;

/// What the stand-ins know.
#[derive(Default)]
struct Known {
    world: Backstage,
    body: Option<Body>,
    around: Option<Around>,
    actor: usize,
    model: usize,
    sounds: usize,
    listener: usize,
    scenes: Vec<(u32, usize)>,
    /// The next numbers of sounds.
    next_sound: u32,
    /// The voice that will be played, and how it sounds.
    voice: Option<(VoiceFile, usize)>,
    /// What stands for a loaded file for lips.
    lips: usize,
    near: usize,
    /// The topic of each scene, by addresses.
    of_scenes: Vec<(usize, usize)>,
    /// What people say for an occasion.
    for_occasion: usize,
    /// The kind of face that some responses have.
    face: usize,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
}

fn known<R>(action: impl FnOnce(&mut Known) -> R) -> R {
    KNOWN.with_borrow_mut(action)
}

fn body() -> Body {
    // The game also asks while it makes somebody.
    known(|known| known.body).unwrap_or_else(ordinary_body)
}

fn read<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the stand-ins only read numbers and addresses that are there in the original.
    unsafe { GameForm { address }.get(offset) }
}

fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: as in `read`.
    unsafe { put(&GameForm { address }, offset, value) };
}

pub fn id_of(address: usize) -> Option<FormId> {
    (address != 0).then(|| FormId(read(address, 0x14)))
}

fn link_of<T>(address: usize) -> Option<Link<T>> {
    id_of(address).map(Link::new)
}

/// Puts into the game's memory how far lips are.
fn show_lips(known: &Known) {
    const STATE: usize = 0xc;
    let state: u32 = match known.world.lips() {
        Lips::None => return write(known.near, near::LIPS, 0_usize),
        Lips::Loading => 0x1000_0000,
        Lips::Ready => 0x3000_0000,
        Lips::Failed => 0x5000_0000,
    };
    // The other bits count who uses it. Nobody gives it up.
    write(known.lips, STATE, state | 0x1000);
    write(known.near, near::LIPS, known.lips);
}

fn cue(cue: Cue) {
    known(|known| {
        // Whether the scene ends is only seen in its flags.
        note_scene_end(known);
        known.world.cue(cue);
        show_lips(known);
        write(known.near, near::CHOOSES_IDLE, known.world.chooses_idle());
    });
}

/// Notes that the scene was told to end, and takes that back.
fn note_scene_end(known: &mut Known) {
    const FLAGS: usize = 0x28;
    const ENDS: u32 = 0x10_0000;
    for &(_, scene) in &known.scenes {
        let flags: u32 = read(scene, FLAGS);
        if flags & ENDS != 0 {
            write(scene, FLAGS, flags & !ENDS);
            known.world.done.push(Done::Cue(Cue::EndScene));
        }
    }
}

fn sound(handle: &u32) -> Option<Playing> {
    known(|known| known.world.sound().filter(|_| *handle == known.next_sound && *handle != 0))
}

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn is_there(handle: &u32) -> bool {
        sound(handle).is_some_and(|sound| sound.is_there)
    }

    pub extern "win64" fn is_ready(handle: &u32) -> bool {
        sound(handle).is_some_and(|sound| sound.is_ready)
    }

    pub extern "win64" fn is_playing(handle: &u32) -> bool {
        sound(handle).is_some_and(|sound| sound.is_playing)
    }

    pub extern "win64" fn is_paused(handle: &u32) -> bool {
        sound(handle).is_some_and(|sound| sound.is_paused)
    }

    pub extern "win64" fn duration(handle: &u32) -> u32 {
        sound(handle).map_or(0, |sound| sound.milliseconds)
    }

    fn new_sound() -> u32 {
        known(|known| {
            known.next_sound += 1;
            known.next_sound
        })
    }

    /// `BSAudioManager::GetSoundHandleByFile`. The name begins with the number of the answer.
    pub extern "win64" fn sound_of_file(
        _: usize,
        handle: &mut u32,
        _: usize,
        _: u32,
        _: u8,
        name: *const c_char,
    ) -> bool {
        *handle = new_sound();
        let file = file_of(name);
        known(|known| known.voice = Some((file, 0)));
        true
    }

    fn file_of(name: *const c_char) -> VoiceFile {
        // SAFETY: the game gives the name that `file_name` made.
        let name = unsafe { text(name.cast()) };
        let (answer, name) = name.strip_suffix(".wav").unwrap().split_once('|').unwrap();
        VoiceFile { answer: FormId(u32::from_str_radix(answer, 16).unwrap()), name: name.to_owned() }
    }

    pub extern "win64" fn set_output(_: usize, model: usize) {
        /// Where a form has the part for sounds.
        const PART: usize = 0x20;
        known(|known| known.voice.as_mut().unwrap().1 = model.saturating_sub(PART));
    }

    fn play(is_late: bool) {
        let (file, output) = known(|known| known.voice.take().unwrap());
        // The usual ones have no number.
        let output = link_of(output).filter(|link| link.id.0 != 0);
        cue(Cue::PlayVoice { file, output, is_late });
    }

    pub extern "win64" fn play_now(_: usize) -> bool {
        play(false);
        true
    }

    pub extern "win64" fn play_later(_: usize, _: u32) -> bool {
        play(true);
        true
    }

    pub extern "win64" fn play_sound<'a>(_: usize, handle: &'a mut u32, sound: usize, _: bool) -> &'a mut u32 {
        *handle = new_sound();
        cue(Cue::PlaySound(link_of(sound).unwrap()));
        handle
    }

    /// Only those who are near have a place for it.
    fn note_sound(process: usize, handle: u64) {
        const SOUND: usize = 0x3cc;
        let near: usize = read(process, NEAR);
        if near != 0 {
            write(near, SOUND, handle);
        }
    }

    /// `AIProcess::SetSoundHandle`, for the voice.
    pub extern "win64" fn set_sound(process: usize, place: u32, handle: &u64) {
        assert_eq!(place, 0);
        note_sound(process, *handle);
        if *handle as u32 == read::<u32>(NO_SOUND, 0) {
            cue(Cue::LeaveSound);
        }
    }

    pub extern "win64" fn stop_sound(process: usize, _: u32) {
        note_sound(process, read::<u64>(NO_SOUND, 0));
        cue(Cue::StopSound);
    }

    pub extern "win64" fn fade_sound(_: usize, milliseconds: u16) -> bool {
        cue(Cue::FadeSound(milliseconds));
        true
    }

    /// `TESResponse::GetAudioFullPath`, with the number of the answer in the place of folders.
    pub extern "win64" fn file_name(response: usize, out: *mut c_char, _: usize, topic: usize, answer: usize) -> bool {
        const SAME_AS: usize = 0x30;
        type Name = unsafe extern "win64" fn(usize, *mut c_char, usize, usize, bool);
        if !body().has_voice {
            return false;
        }
        let other: usize = read(answer, SAME_AS);
        let id: u32 = read(if other == 0 { answer } else { other }, 0x14);
        let mut name = [0; 260];
        // SAFETY: the signature is that of `TESResponse::GetAudioFilename`, which writes up to 260 letters, and so
        // is the size of `out`.
        unsafe {
            let of_response: Name = std::mem::transmute(0x1_4061_24f0_usize);
            of_response(response, name.as_mut_ptr(), topic, answer, false);
            let name = reader::text(CStr::from_ptr(name.as_ptr()).to_bytes()).into_owned();
            let all = format!("{id:08X}|{name}.wav\0");
            out.cast::<u8>().copy_from_nonoverlapping(all.as_ptr(), all.len());
        }
        true
    }

    /// `BGSKeyword::GetTypedKeywordByIndex`. There is only one.
    pub extern "win64" fn keyword_at(_: u32, place: u16) -> usize {
        if place == 1 { known(|known| known.face) } else { 0 }
    }

    /// `BGSKeyword::GetIndexForTypedKeyword`.
    pub extern "win64" fn place_of_keyword(keyword: usize, _: u32) -> u16 {
        u16::from(keyword != 0)
    }

    pub extern "win64" fn load_lips(actor: usize, name: *const c_char, is_later: bool) {
        let is_player = known(|known| known.actor == actor) && body().is_player;
        cue(Cue::LoadLips { file: file_of(name), is_later: is_later && !is_player });
    }

    pub extern "win64" fn forget_lips(_: usize, _: usize) {
        cue(Cue::ForgetLips);
    }

    pub extern "win64" fn move_lips(_: usize, _: usize, _: usize, _: usize) {
        cue(Cue::MoveLips);
    }

    pub extern "win64" fn hold_eyes(_: u32, seconds: f32) {
        cue(Cue::HoldEyes(seconds));
    }

    pub extern "win64" fn stop_idle(_: usize, _: usize, is_instant: bool, also_of_place: bool) -> bool {
        assert!(!is_instant);
        cue(Cue::StopIdle { also_of_place });
        true
    }

    pub extern "win64" fn choose_idle(_: usize, chooses: bool) {
        assert!(chooses);
        cue(Cue::ChooseIdle);
    }

    /// `AIProcess::SetupSpecialIdle`.
    pub extern "win64" fn gesture(_: usize, _: usize, action: u32, idle: usize, _: bool, _: usize) -> bool {
        const TALKING: u32 = 0x53;
        const FILE: usize = 0x58;
        assert_eq!(action, TALKING);
        let gesture = match id_of(idle) {
            None => Gesture::Any,
            Some(FormId(made_up::TALK_IDLE)) if body().is_in_power_armor => Gesture::InPowerArmor,
            Some(FormId(made_up::TALK_IDLE)) => {
                // SAFETY: the signature is that of `BSFixedString::QString`.
                let name = unsafe {
                    let text_of: unsafe extern "win64" fn(usize) -> *const c_char =
                        std::mem::transmute(0x1_41b4_1fe0_usize);
                    CStr::from_ptr(text_of(idle + FILE)).to_str().unwrap().to_owned()
                };
                let name = name.strip_suffix(".hkx").unwrap();
                let (answer, name) = name.split_once('|').unwrap();
                let answer = FormId(u32::from_str_radix(answer, 16).unwrap());
                Gesture::Recorded(VoiceFile { answer, name: name.to_owned() })
            }
            Some(id) => Gesture::Of(Link::new(id)),
        };
        known(|known| {
            note_scene_end(known);
            known.world.gesture(gesture)
        })
    }

    pub extern "win64" fn graph_bool(_: usize, _: u32, value: &mut bool) -> bool {
        *value = body().is_in_flavor;
        true
    }

    pub extern "win64" fn is_busy(_: usize) -> bool {
        body().is_busy
    }

    pub extern "win64" fn is_eating(_: usize) -> bool {
        body().is_eating
    }

    pub extern "win64" fn has_lost(_: usize, _: u32) -> bool {
        !body().has_head
    }

    pub extern "win64" fn is_in_power_armor(_: usize) -> bool {
        body().is_in_power_armor
    }

    pub extern "win64" fn model(_: usize) -> usize {
        if body().has_model { known(|known| known.model) } else { 0 }
    }

    pub extern "win64" fn scene(_: usize) -> usize {
        let Some(scene) = body().scene else { return 0 };
        known(|known| known.scenes.iter().find(|(id, _)| *id == scene.scene.id.0).unwrap().1)
    }

    pub extern "win64" fn sounds() -> usize {
        known(|known| known.sounds)
    }

    pub extern "win64" fn listener(_: usize) -> usize {
        known(|known| known.listener)
    }

    pub extern "win64" fn show_subtitle(_: usize, _: usize, _: usize, _: usize, is_important: bool) {
        cue(Cue::ShowSubtitle { is_important });
    }

    pub extern "win64" fn hide_subtitle(_: usize, _: usize) {
        cue(Cue::HideSubtitle);
    }

    pub extern "win64" fn hide_all_subtitles(_: usize) {
        cue(Cue::HideAllSubtitles);
    }

    pub extern "win64" fn tell_scripts(answer: u32, _: usize, is_end: u32, stage: u16, _: usize) {
        let moment = if is_end == 0 { Moment::Begin } else { Moment::End };
        let stage = (stage != u16::MAX).then_some(stage);
        cue(Cue::Effect(Effect::Result { answer: made_up::link(answer), moment, stage }));
    }

    pub extern "win64" fn start_scene(answer: usize, _: usize) {
        // SAFETY: the signature is that of `TESTopicInfo::GetScene`.
        let scene = unsafe {
            let scene_of: unsafe extern "win64" fn(usize) -> usize = std::mem::transmute(0x1_4062_2620_usize);
            scene_of(answer)
        };
        // Without one, this function does nothing.
        if let Some(scene) = link_of(scene) {
            cue(Cue::Effect(Effect::StartScene { scene, phase: 0, alias: None }));
        }
    }

    pub extern "win64" fn finish_in_scene(_: usize) {
        cue(Cue::FinishInScene);
    }

    pub extern "win64" fn keep_listener(_: usize, _: usize, _: bool, _: bool) {
        cue(Cue::KeepListener);
    }

    pub extern "win64" fn finish_tape(_: usize, kind: u32) {
        const RADIO: u32 = 6;
        assert_eq!(kind, RADIO);
        cue(Cue::FinishTape);
    }

    pub extern "win64" fn calm_scene(_: usize, _: usize, what: u32, is_over: bool) {
        assert!(what == 2 && is_over);
        cue(Cue::CalmScene);
    }

    pub extern "win64" fn let_go(_: usize, _: usize, _: bool) {
        cue(Cue::LetGo { ends_dialogue: false });
    }

    /// Follows the one before.
    pub extern "win64" fn let_go_of_dialogue(_: usize, _: usize, _: bool) {
        known(|known| {
            let Some(Done::Cue(Cue::LetGo { ends_dialogue })) = known.world.done.last_mut() else {
                panic!("nobody was let go")
            };
            *ends_dialogue = true;
        });
    }

    pub extern "win64" fn calm_face(_: usize, _: usize, seconds: f32) {
        cue(Cue::CalmFace(seconds));
    }

    pub extern "win64" fn change_face(_: usize) {
        cue(Cue::ChangeFace(None));
    }

    pub extern "win64" fn express(_: usize, actor: usize, _: usize) -> bool {
        cue(Cue::Express(link_of(read(actor, actor::FACE)).unwrap()));
        true
    }

    pub extern "win64" fn player_has_spoken() {
        cue(Cue::PlayerHasSpoken);
    }

    pub extern "win64" fn open_barter(_: usize, _: u32, _: bool) {
        cue(Cue::OpenBarter);
    }

    pub extern "win64" fn scene_of_topic(topic: usize) -> usize {
        known(|known| known.of_scenes.iter().find(|pair| pair.0 == topic).map_or(0, |pair| pair.1))
    }

    /// `Actor::GetHeadingTarget`.
    pub extern "win64" fn nobody(_: usize, out: &mut u32) -> &mut u32 {
        *out = 0;
        out
    }

    /// `BSPointerHandleManagerInterface::CreateHandle`. The speaker is the first one that has a handle.
    pub extern "win64" fn handle(out: &mut u32, reference: usize) -> &mut u32 {
        *out = u32::from(known(|known| known.actor) == reference);
        out
    }

    /// The line with which the player tried to persuade somebody. Any will do, as `has_worked` is made up, too.
    pub extern "win64" fn tried(_: usize) -> usize {
        known(|known| known.for_occasion)
    }

    pub extern "win64" fn has_worked(_: usize) -> u32 {
        1
    }

    pub extern "win64" fn reward(_: usize, _: f32, _: bool, _: usize, _: usize) {
        cue(Cue::Persuaded);
    }

    /// `TESTopic::GetMatchingInfo`.
    pub extern "win64" fn answer_to(topic: usize) -> usize {
        if id_of(topic) == Some(FormId(made_up::EMPTY_TOPIC)) { 0 } else { known(|known| known.for_occasion) }
    }

    /// `BGSStoryTeller::GetRunningQuestTopicInfo`.
    pub extern "win64" fn answer_for_occasion() -> usize {
        known(|known| known.for_occasion)
    }
}

/// Somebody of the game who can talk.
pub struct Person {
    pub form: GameForm,
    pub process: GameForm,
    pub near: GameForm,
    base: GameForm,
    save: GameForm,
    menu: GameForm,
    talk_idle: usize,
    empty_topic: usize,
    player: usize,
}

/// The player, and the player as a reference.
const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];

/// Where the flags are that say whether the face is made, and whether effects are left out.
const OTHERS: [usize; 2] = [0x1_458d_0880, 0x1_45a7_3360];

/// The seconds of a frame.
const SECONDS: usize = 0x1_45b5_b6d0;

fn empty(size: usize) -> GameForm {
    GameForm { address: vec![0_u128; size.div_ceil(16)].leak().as_ptr().expose_provenance() }
}

/// Lets the game read the made-up records, and links them.
pub fn load(stage: &mut Stage, records: &[Made], forms: &Forms) {
    /// Places of an answer and of a topic.
    const TOPIC_OF: usize = 0x20;
    const SAME_AS: usize = 0x30;
    const QUEST_OF: usize = 0x40;

    let game = &stage.game;
    let all: &mut GameForms = &mut stage.game_forms;
    for (tag, id) in
        [(b"SNDR", made_up::SOUND), (b"SOPM", made_up::OUTPUT), (b"KYWD", made_up::FACE), (b"IDLE", made_up::IDLE)]
    {
        let raw = Raw { tag: Tag(*tag), flags: 0, version: 131, data: Vec::new() };
        all.load(game, &raw, FormId(id), &[]);
    }
    let waiting_room = game.create_form(Tag(*b"DIAL")).unwrap();
    // SAFETY: the place and type are those of the topic that answers go to.
    unsafe { game.global::<usize>(0x1_459d_b480).write(waiting_room.address) };
    for made in records {
        let raw = Raw { tag: made.tag, flags: 0, version: 131, data: Vec::new() };
        all.load(game, &raw, FormId(made.id), &made.data);
        write(waiting_room.address, 0x60, 0_u32);
    }
    let address = |id: u32| {
        let form = all.get(Some(made_up::link::<Answer>(id)));
        form.unwrap_or_else(|| panic!("no form {id:x}")).address
    };
    for topic in &forms.topics {
        write(address(topic.id.0), QUEST_OF, address(made_up::QUEST));
    }
    for answer in &forms.answers {
        let data = &answer.data;
        let form = address(answer.id.0);
        write(form, TOPIC_OF, address(data.topic.unwrap().id.0));
        // Otherwise the game would also look at the other one.
        write(form, SAME_AS, 0_usize);
        link_answer(game, form, &address);
        write(form, SAME_AS, data.same_as.map_or(0, |other| address(other.id.0)));
    }
}

/// Puts the addresses of forms in the place of their numbers into what the game has for an answer. It keeps these in
/// maps for all answers.
fn link_answer(game: &Game, answer: usize, address: &impl Fn(u32) -> usize) {
    /// Where the first response is, and where each has the next.
    const RESPONSES: usize = 0x48;
    const NEXT: usize = 0x8;
    type Get = unsafe extern "win64" fn(usize) -> usize;
    type Set = unsafe extern "win64" fn(usize, usize);

    let link = |object: usize, [get, set]: [usize; 2]| {
        // SAFETY: these are functions that get and set a form, of the class of the object.
        unsafe {
            let id = game.function::<Get>(get)(object) as u32;
            if id != 0 {
                game.function::<Set>(set)(object, address(id));
            }
        }
    };
    // The scene of `TESTopicInfo`, and how it sounds.
    link(answer, [0x1_4062_2620, 0x1_4062_2780]);
    link(answer, [0x1_4062_2bf0, 0x1_4062_2d30]);
    let mut response: usize = read(answer, RESPONSES);
    while response != 0 {
        // What the speaker of `TESResponse` does, and its sound.
        link(response, [0x1_4061_2680, 0x1_4061_2720]);
        link(response, [0x1_4061_2ac0, 0x1_4061_2b60]);
        response = read(response, NEXT);
    }
}

impl Person {
    /// Makes somebody, with the game's own constructors.
    pub fn new(stage: &mut Stage, forms: &Forms) -> Self {
        /// More than an actor has, as the player has more.
        const SIZE: usize = 0x1000;
        const SIZE_OF_ACTOR: usize = 0x490;
        const SIZES: [usize; 3] = [0xe8, 0x600, 0x5a0];
        const CONSTRUCTORS: [usize; 2] = [0x1_40e2_8120, 0x1_40e6_90c0];

        let game = &stage.game;
        KNOWN.take();
        // Without it, the game does not note new forms for a save.
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<usize>(OTHERS[1]) = 0 };
        let player = stage.player.address;
        for place in PLAYERS {
            // SAFETY: the game has pointers there.
            unsafe { *game.global::<usize>(place) = player };
        }
        let made = game.create_form(Tag(*b"ACHR")).unwrap();
        let form = empty(SIZE);
        // SAFETY: both have at least this size, and the game has nothing that points into a new actor.
        unsafe { (form.address as *mut u8).copy_from((made.address) as *const u8, SIZE_OF_ACTOR) };
        let [process, nearer, near] = SIZES.map(empty);
        // That of the part between them would make a shape for the physics.
        for (object, constructor) in [&process, &near].into_iter().zip(CONSTRUCTORS) {
            // SAFETY: the signatures are those of the constructors of `AIProcess` and its parts.
            unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(constructor)(object.address) };
        }
        write(process.address, NEARER, nearer.address);
        // The face, which only remembers the sound.
        write(nearer.address, 0x3c8, empty(0x400).address);
        write(process.address, NEAR, near.address);
        write(form.address, actor::PROCESS, process.address);
        // It is never given up.
        write(form.address, 0x28, 0x100_u32);
        let base = game.create_form(Tag(*b"NPC_")).unwrap();
        write(form.address, actor::BASE, base.address);
        write(form.address, 0x14, 0x14_u32);
        let talk_idle = game.create_form(Tag(*b"IDLE")).unwrap().address;
        write(talk_idle, 0x14, made_up::TALK_IDLE);

        let [faces, save, sounds, menu, lips, listener, model] =
            [0x4000, 0x400, 0x400, 0x400, 0x400, 0x400, 0x400].map(empty);
        // SAFETY: the game has pointers there.
        unsafe {
            *game.global::<usize>(OTHERS[0]) = faces.address;
            *game.global::<usize>(OTHERS[1]) = save.address;
            *game.global::<usize>(CONVERSATION) = menu.address;
        }
        write(lips.address, 0x4, read::<u32>(LIPS_KIND, 0));
        write(lips.address, 0x20, lips.address + 0x100);
        // SAFETY: the signature is that of the function for default objects.
        let defaults = unsafe { game.function::<unsafe extern "win64" fn() -> usize>(0x1_4006_b2a0)() };
        for place in 0..2 {
            write(defaults, DEFAULT_OBJECTS + 8 * place, empty(0x100).address);
        }
        let address = |id: u32| {
            let form = stage.game_forms.get(Some(made_up::link::<Answer>(id)));
            form.unwrap_or_else(|| panic!("no form {id:x}")).address
        };
        for answer in &forms.answers {
            let mut response: usize = read(address(answer.id.0), 0x48);
            for ours in &answer.data.responses {
                write(response, FACE_OF_RESPONSE, u16::from(ours.face.is_some()));
                response = read(response, 0x8);
            }
        }
        KNOWN.set(Known {
            actor: form.address,
            model: model.address,
            sounds: sounds.address,
            listener: listener.address,
            scenes: made_up::SCENES.map(|id| (id, address(id))).into(),
            lips: lips.address,
            of_scenes: (1..)
                .zip(made_up::SCENES)
                .map(|(topic, id)| (address(made_up::TOPICS + topic), address(id)))
                .collect(),
            near: near.address,
            face: address(made_up::FACE),
            ..Known::default()
        });
        stage.know_form(FormId(0x14), &form);
        stage.set_pair([form.address, stage.references[2].address]);
        let empty_topic = address(made_up::EMPTY_TOPIC);
        Self { form, process, near, base, save, menu, talk_idle, empty_topic, player }
    }

    /// Tells the game what there is in this frame.
    pub fn prepare(&self, game: &Game, body: Body, around: Around, in_earshot: bool) {
        const SIMPLE: u32 = 1 << 20;
        known(|known| {
            known.body = Some(body);
            known.around = Some(around);
            known.world.is_in_earshot = in_earshot;
            show_lips(known);
            write(known.near, near::CHOOSES_IDLE, known.world.chooses_idle());
            write(known.sounds, 0x20c, u32::from(around.is_silent) << 5);
            for &(_, scene) in &known.scenes {
                let is_interruptible = body.scene.is_some_and(|scene| scene.is_interruptible);
                let is_paused = body.scene.is_some_and(|scene| scene.is_paused);
                write(scene, 0xb8, u32::from(is_interruptible) << 4);
                write(scene, 0x28, u32::from(is_paused) << 2);
            }
        });
        write(self.base.address, 0x70, if body.is_simple { SIMPLE } else { 0 });
        write(self.near.address, near::TALK_IDLE, if body.has_recorded_gestures { self.talk_idle } else { 0 });
        write(self.form.address, actor::POSITION, if in_earshot { [0.0_f32; 3] } else { [f32::INFINITY; 3] });
        write(self.form.address, 0xe01, if body.has_persuaded { 0 } else { HAS_REWARD });
        write(self.form.address, 0xb1c, u32::from(body.gives_command));
        write(self.menu.address, 0x4c, around.is_menu_open);
        write(self.save.address, SAVE_FLAGS, if around.is_loading { LOADS } else { 0 });
        for place in PLAYERS {
            // SAFETY: the game has pointers there.
            unsafe { *game.global::<usize>(place) = if body.is_player { self.form.address } else { self.player } };
        }
        // SAFETY: a number of the game.
        unsafe { *game.global::<f32>(SECONDS) = around.seconds };
    }

    /// Whether the player can interrupt what is said now. That is what `Actor::UpdateInDialogue` begins with.
    ///
    /// The rest of it is for the menu, and is kept from doing anything here.
    pub fn is_interruptible(&self, game: &Game) -> bool {
        /// Where a line has the mark that it can be skipped.
        const CAN_BE_SKIPPED: usize = 0x3d;
        const IS_FADING: u32 = 1 << 7;

        let line: usize = read(self.near.address, near::LINE);
        if line == 0 {
            return false;
        }
        let before: bool = read(line, CAN_BE_SKIPPED);
        let flags: u32 = self.get(actor::MORE_FLAGS);
        self.set(actor::MORE_FLAGS, flags | IS_FADING);
        write(self.menu.address, LEAVES_MENU_OPEN, true);
        let scene = known(|known| known.body.as_mut().and_then(|body| body.scene.take()));
        // SAFETY: the place has the player, whom it asks for a scene. The signature is that of the original.
        unsafe {
            *game.global::<usize>(PLAYERS[0]) = self.form.address;
            game.function::<unsafe extern "win64" fn(usize, usize, bool) -> bool>(0x1_40d9_1410)(
                self.form.address,
                0,
                false,
            );
        }
        known(|known| known.body.as_mut().unwrap().scene = scene);
        self.set(actor::MORE_FLAGS, flags);
        let is_interruptible = read(line, CAN_BE_SKIPPED);
        write(line, CAN_BE_SKIPPED, before);
        is_interruptible
    }

    /// Begins with another life.
    pub fn set_world(&self, world: Backstage) {
        known(|known| known.world = world);
    }

    /// Takes away what only those have who are near.
    pub fn leave(&self) {
        write(self.process.address, NEAR, 0_usize);
    }

    /// Gives it back, as new.
    pub fn come_back(&self, game: &Game, world: Backstage, body: Body, around: Around) {
        const SIZE: usize = 0x5a0;
        // SAFETY: the object has this size, and the signature is that of its constructor.
        unsafe {
            (self.near.address as *mut u8).write_bytes(0, SIZE);
            *game.global::<usize>(OTHERS[1]) = 0;
            game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_40e6_90c0)(self.near.address);
            *game.global::<usize>(OTHERS[1]) = self.save.address;
        }
        write(self.process.address, NEAR, self.near.address);
        let in_earshot = world.is_in_earshot;
        self.set_world(world);
        self.prepare(game, body, around, in_earshot);
    }

    pub fn is_near(&self) -> bool {
        read::<usize>(self.process.address, NEAR) != 0
    }

    /// What was done since the last look.
    pub fn take_done(&self) -> Vec<Done> {
        known(|known| {
            note_scene_end(known);
            std::mem::take(&mut known.world.done)
        })
    }

    /// Lets a frame begin for the stand-ins.
    pub fn begin_frame(&self, frame: u32, seconds: f32) {
        known(|known| known.world.begin_frame(frame, seconds));
    }

    /// Chooses what is said for an occasion.
    pub fn set_answer_for_occasion(&self, answer: usize) {
        known(|known| known.for_occasion = answer);
    }

    /// The address of the topic about which there is nothing to say.
    pub fn empty_topic(&self) -> usize {
        self.empty_topic
    }

    pub fn get<T: Copy>(&self, offset: usize) -> T {
        read(self.form.address, offset)
    }

    pub fn set<T>(&self, offset: usize, value: T) {
        write(self.form.address, offset, value);
    }
}

/// Puts the stand-ins in the place of the functions of the game.
pub fn with_stand_ins(stage: &mut Stage, action: impl FnOnce(&mut Stage)) {
    use stand_ins as s;

    let actor = stage.references[0].address;
    let table: usize = read(actor, 0);
    let graphs: usize = read(actor, actor::GRAPHS);
    let all: Vec<(usize, *const c_void)> = vec![
        (read(table, 0x2e0), s::scene as *const c_void),
        (read(table, 0x460), s::model as *const c_void),
        (read(graphs, 0x88), s::graph_bool as *const c_void),
        (0x1_41ac_81f0, s::is_there as *const c_void),
        (0x1_41ac_8630, s::is_ready as *const c_void),
        (0x1_41ac_8150, s::is_playing as *const c_void),
        (0x1_41ac_81a0, s::is_paused as *const c_void),
        (0x1_41ac_8600, s::duration as *const c_void),
        (0x1_41ac_8040, s::play_now as *const c_void),
        (0x1_41ac_8080, s::play_later as *const c_void),
        (0x1_41ac_8360, s::set_output as *const c_void),
        (0x1_41ac_8720, s::nothing as *const c_void),
        (0x1_41ac_8a60, s::fade_sound as *const c_void),
        (0x1_41ac_a3d0, s::sound_of_file as *const c_void),
        (0x1_41ac_9a70, s::sounds as *const c_void),
        (0x1_41ac_ceb0, s::listener as *const c_void),
        (0x1_41b7_cd40, s::nothing as *const c_void),
        (0x1_41b6_f0e0, s::nothing as *const c_void),
        (0x1_40c8_c190, s::nothing as *const c_void),
        (0x1_40d6_e790, s::nothing as *const c_void),
        (0x1_40eb_a3c0, s::nothing as *const c_void),
        (0x1_40e7_8520, s::nothing as *const c_void),
        (0x1_4124_e7f0, s::nothing as *const c_void),
        (0x1_40da_9650, s::play_sound as *const c_void),
        (0x1_40e3_cb40, s::set_sound as *const c_void),
        (0x1_40e3_cb60, s::stop_sound as *const c_void),
        (0x1_4061_35d0, s::file_name as *const c_void),
        (0x1_4056_9070, s::keyword_at as *const c_void),
        (0x1_4056_8ff0, s::place_of_keyword as *const c_void),
        (0x1_40d9_3b00, s::load_lips as *const c_void),
        (0x1_40e3_c2b0, s::forget_lips as *const c_void),
        (0x1_40e4_6100, s::move_lips as *const c_void),
        (0x1_4066_8e70, s::move_lips as *const c_void),
        (0x1_409c_45e0, s::move_lips as *const c_void),
        (0x1_40e6_31c0, s::nothing as *const c_void),
        (0x1_409c_0360, s::hold_eyes as *const c_void),
        (0x1_40e3_58c0, s::stop_idle as *const c_void),
        (0x1_40e3_5d50, s::choose_idle as *const c_void),
        (0x1_40e3_5510, s::gesture as *const c_void),
        (0x1_40e6_fb00, s::is_busy as *const c_void),
        (0x1_40d7_28a0, s::is_eating as *const c_void),
        (0x1_4040_99d0, s::has_lost as *const c_void),
        (0x1_409c_c980, s::is_in_power_armor as *const c_void),
        (0x1_412b_2f70, s::show_subtitle as *const c_void),
        (0x1_412b_3220, s::hide_subtitle as *const c_void),
        (0x1_412b_3310, s::hide_all_subtitles as *const c_void),
        (0x1_4043_7870, s::tell_scripts as *const c_void),
        (0x1_4062_3680, s::start_scene as *const c_void),
        (0x1_403f_7a80, s::finish_in_scene as *const c_void),
        (0x1_40da_eda0, s::nothing as *const c_void),
        (0x1_40e3_9650, s::keep_listener as *const c_void),
        (0x1_403f_7a40, s::finish_tape as *const c_void),
        (0x1_4058_d890, s::calm_scene as *const c_void),
        (0x1_40e4_54a0, s::let_go as *const c_void),
        (0x1_40e4_55d0, s::let_go_of_dialogue as *const c_void),
        (0x1_40e7_8d60, s::calm_face as *const c_void),
        (0x1_40db_94f0, s::change_face as *const c_void),
        (0x1_40e7_8cc0, s::express as *const c_void),
        (0x1_40eb_3c60, s::player_has_spoken as *const c_void),
        (0x1_40eb_5ce0, s::nothing as *const c_void),
        (0x1_4126_4f40, s::open_barter as *const c_void),
        (0x1_4042_b5a0, s::scene_of_topic as *const c_void),
        (0x1_40d9_8de0, s::nobody as *const c_void),
        (0x1_412b_a200, s::nothing as *const c_void),
        (0x1_40cd_cee0, s::nothing as *const c_void),
        (0x1_4000_a8a0, s::handle as *const c_void),
        (0x1_4002_29c0, s::handle as *const c_void),
        (0x1_40da_dfb0, s::nothing as *const c_void),
        (0x1_40f2_0d70, s::nothing as *const c_void),
        (0x1_40d9_3bf0, s::nothing as *const c_void),
        (0x1_40eb_8c00, s::tried as *const c_void),
        (0x1_4062_1cb0, s::has_worked as *const c_void),
        (0x1_4062_1a60, s::has_worked as *const c_void),
        (0x1_4065_cd20, s::nothing as *const c_void),
        (0x1_40db_90f0, s::reward as *const c_void),
        (0x1_412b_a310, s::nothing as *const c_void),
        (0x1_40e9_6c70, s::nothing as *const c_void),
        (0x1_4061_a820, s::answer_to as *const c_void),
        (0x1_407f_a8e0, s::answer_for_occasion as *const c_void),
    ];
    stage.with_all_replaced(&all, action);
    KNOWN.take();
}
