//! Actions of scenes on the radio: the same things play one after another, while radios are turned on and off.
//!
//! The actions are those of the owner's scenes, read by the game. What is said, and by whom, is made up, and the same
//! on both sides.

use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Link,
    answer::Answer,
    dialogue::Topic,
    keyword::Keyword,
    scene::{self, Action, ActionKind, Scene},
    sound::{Sound, SoundOutput},
};
use f4_gameplay::radio::{Broadcast, Click, Part, Progress, SoundKey, Speech, Station, Studio, Voices};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    original::{
        IS_TAPE_THERE, Object, PLAYER, TAPE_CATEGORY, TAPE_OUTPUT, blank, call, form, prepare, read, stage, write,
    },
    owned::{SceneRecord, owned},
    speakers::{Event, Made, NONE},
    world::{Both, Spot},
    worlds,
};

/// What happened around what is said.
#[derive(Clone, Debug, PartialEq)]
enum Talk {
    /// By topic and by the answer that was chosen for it, or 0.
    Skip(u32, u32),
    Say(u32, u32),
    Interrupt,
    NoteMusic(u32),
    NoteVoice(u32),
    FinishPart,
    GoOn,
    SayFromTape(u32, u32),
    PlayTape(u32, u32),
}

/// The flag of an action whose topic is chosen by the occasion.
const BY_OCCASION: u32 = 1 << 10;
const SPEAKER: usize = 1;
const COUNT: usize = 4;

/// The topic for an occasion. Some have none.
fn topic_for(occasion: u32) -> Option<u32> {
    (!occasion.is_multiple_of(3)).then_some(0x10_0000 + occasion % 1000)
}

/// An answer for each topic.
fn answer_of(topic: u32) -> u32 {
    0x20_0000 + topic
}

fn has_answers(topic: u32) -> bool {
    !topic.is_multiple_of(5)
}

/// How many parts there are to say. Some topics have nothing that fits.
fn parts(topic: u32) -> u32 {
    topic % 4
}

fn part(topic: u32, left: u32) -> Part {
    let music = topic.is_multiple_of(7).then(|| Link::new(FormId(0x800 + topic % 50)));
    Part { music, voice: (!(topic + left).is_multiple_of(6)).then(|| format!("{topic:x}_{left}.fuz")) }
}

/// What a reference is saying, with the parts that are left and how often it still has to be asked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Saying {
    topic: u32,
    music: u32,
    left: u32,
    waits: u32,
    is_part_over: bool,
}

/// Our side of the talk.
#[derive(Default)]
struct Ours {
    talk: Vec<Talk>,
    saying: Option<Saying>,
    /// A transmitter that is disabled.
    gone: Option<ReferenceKey>,
}

fn number<T>(link: Option<Link<T>>) -> u32 {
    link.map_or(0, |link| link.id.0)
}

impl Voices for Ours {
    fn choose(
        &mut self,
        _: Option<ReferenceKey>,
        occasion: Option<Link<Keyword>>,
    ) -> Option<(Link<Topic>, Link<Answer>)> {
        let topic = topic_for(number(occasion))?;
        Some((Link::new(FormId(topic)), Link::new(FormId(answer_of(topic)))))
    }

    fn say(&mut self, _: ReferenceKey, topic: Link<Topic>, output: Option<Link<SoundOutput>>) -> Option<Part> {
        let topic = topic.id.0;
        self.talk.push(Talk::Say(topic, number(output)));
        let left = parts(topic).checked_sub(1)?;
        self.saying = Some(Saying { topic, music: NONE, left, waits: 2, is_part_over: false });
        Some(part(topic, left))
    }

    fn note_voice(&mut self, _: ReferenceKey, voice: Option<SoundKey>) {
        self.talk.push(Talk::NoteVoice(voice.map_or(NONE, |voice| voice.0)));
    }

    fn skip(&mut self, _: ReferenceKey, topic: Link<Topic>, answer: Option<Link<Answer>>) {
        self.talk.push(Talk::Skip(topic.id.0, number(answer)));
    }

    fn has_answers(&self, topic: Link<Topic>) -> bool {
        has_answers(topic.id.0)
    }

    fn can_send(&self, speaker: ReferenceKey) -> bool {
        self.gone != Some(speaker)
    }

    fn interrupt(&mut self, _: ReferenceKey) {
        self.talk.push(Talk::Interrupt);
        self.saying = None;
    }

    fn speech(&self, _: ReferenceKey) -> Option<Speech> {
        let link = |number: u32, none: u32| (number != none).then_some(FormId(number));
        self.saying.map(|saying| Speech {
            topic: link(saying.topic, 0).map(Link::new),
            music: link(saying.music, NONE).map(Link::new),
        })
    }

    fn note_music(&mut self, _: ReferenceKey, music: Option<Link<Sound>>) {
        let music = music.map_or(NONE, |music| music.id.0);
        self.talk.push(Talk::NoteMusic(music));
        self.saying.get_or_insert_default().music = music;
    }

    fn finish_part(&mut self, _: ReferenceKey) {
        self.talk.push(Talk::FinishPart);
        self.saying.as_mut().unwrap().is_part_over = true;
    }

    fn forget_topic(&mut self, _: ReferenceKey, _: Option<Link<Topic>>) {}

    fn go_on(&mut self, _: ReferenceKey) -> Option<Part> {
        self.talk.push(Talk::GoOn);
        let saying = go_on(&mut self.saying)?;
        Some(part(saying.topic, saying.left))
    }

    fn say_from_tape(&mut self, topic: Link<Topic>, output: Option<Link<SoundOutput>>) -> bool {
        self.talk.push(Talk::SayFromTape(topic.id.0, number(output)));
        parts(topic.id.0) > 0
    }

    fn play_tape(&mut self, music: Link<Sound>, output: Option<Link<SoundOutput>>) {
        self.talk.push(Talk::PlayTape(music.id.0, number(output)));
    }

    fn is_tape_there(&self) -> bool {
        *IS_TAPE_THERE.lock().unwrap()
    }
}

/// Goes on with what is said, as both sides do. Gives what is said next.
fn go_on(saying: &mut Option<Saying>) -> Option<Saying> {
    let now = saying.as_mut()?;
    if !now.is_part_over {
        now.waits = now.waits.saturating_sub(1);
        now.is_part_over = now.waits == 0;
        return None;
    }
    if now.topic == 0 || now.left == 0 {
        *saying = None;
        return None;
    }
    *now = Saying { left: now.left - 1, waits: 2, is_part_over: false, ..*now };
    Some(*now)
}

/// The game's side.
static TALK: Mutex<Vec<Talk>> = Mutex::new(Vec::new());
static SAYING: Mutex<Option<Saying>> = Mutex::new(None);
/// The speaker, the scene and the action of the test that runs.
static NOW: Mutex<[Object; 3]> = Mutex::new([0; 3]);

const NUMBER: usize = 0x14;
const LINE_MUSIC: usize = 0x40;
const LEFT: usize = 0x48;
const PLAYING: usize = 0x4c;
const IS_MUSIC_OVER: usize = 0x50;
const TOPIC: usize = 0x58;
const WAITED: usize = 0x60;
const FLAGS: usize = 0x10;
const STATE: usize = 0x14;
const IS_ACTIVE: u8 = 1;
const IS_COMPLETE: u8 = 2;
/// The flag of a scene to which somebody listened.
const WAS_HEARD: u32 = 1 << 7;

fn talk(talk: Talk) {
    TALK.lock().unwrap().push(talk);
}

/// The number of a form, or 0.
fn id(form: Object) -> u32 {
    if form == 0 { 0 } else { read(form, NUMBER) }
}

/// What the game notes about what a reference says.
fn note() -> Object {
    static NOTE: OnceLock<Object> = OnceLock::new();
    *NOTE.get_or_init(blank)
}

extern "win64" fn alias(_: Object, handle: &mut u32, _: u32) -> &mut u32 {
    let speaker = NOW.lock().unwrap()[0];
    *handle = if speaker == 0 { 0 } else { stage(|stage| stage.references[stage.place(speaker)].1) };
    handle
}

extern "win64" fn choose(
    _: Object,
    kind: u32,
    group: u32,
    _: Object,
    _: Object,
    _: Object,
    _: Object,
    occasion: Object,
) -> Object {
    assert_eq!((kind, group), (0, if occasion == 0 { 2 } else { 0 }));
    let Some(topic) = topic_for(id(occasion)) else { return 0 };
    let answer = form(answer_of(topic));
    write(answer, 0x20, topic_form(topic));
    answer
}

/// A topic, which has its answers at 0x58.
fn topic_form(topic: u32) -> Object {
    let form = form(topic);
    write(form, 0x60, u32::from(has_answers(topic)));
    form
}

extern "win64" fn nothing(_: Object) {}

extern "win64" fn begin_line(
    topic: Object,
    _: Object,
    _: Object,
    _: Object,
    answer: Object,
    _: Object,
    _: Object,
) -> bool {
    talk(Talk::Skip(id(topic), id(answer)));
    true
}

/// How many of the three steps of skipping a line were done.
static STEPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "win64" fn run_result(_: Object, end: u32, _: bool) {
    STEPS.lock().unwrap().push(end);
}

extern "win64" fn start_scene(_: Object) {
    STEPS.lock().unwrap().push(7);
}

extern "win64" fn interrupt(_: Object, _: bool) {
    talk(Talk::Interrupt);
    *SAYING.lock().unwrap() = None;
}

/// Plays a part as the game does, with its own functions.
fn play_part(topic: u32, left: u32) {
    let [speaker, scene, action] = *NOW.lock().unwrap();
    let Part { music, voice } = part(topic, left);
    // SAFETY: the signatures are those of the originals. The game is there, as it called this.
    unsafe {
        if let Some(music) = music {
            let radio_sound: unsafe extern "win64" fn(u32, Object, Object, f32) -> u32 =
                std::mem::transmute(0x1_40cc_1e00_usize);
            let music = form(music.id.0);
            let playing = radio_sound(id(scene), speaker, music, 0.0);
            if read::<u8>(action, STATE) & (IS_ACTIVE | IS_COMPLETE) == IS_ACTIVE {
                write(action, LINE_MUSIC, music);
                write(action, PLAYING, playing);
            }
        }
        if let Some(voice) = voice {
            let radio_file: unsafe extern "win64" fn(u32, Object, &mut [u32; 2], &[u32; 3], *const u8) =
                std::mem::transmute(0x1_40cc_2340_usize);
            let (voice, mut sound) = (voice + "\0", [0; 2]);
            radio_file(id(scene), speaker, &mut sound, &[0; 3], voice.as_ptr());
            talk(Talk::NoteVoice(sound[0]));
        }
    }
}

extern "win64" fn say(speaker: Object, _: Object, topic: Object, _: Object, output: Object, category: Object) -> bool {
    let topic = id(topic);
    if stage(|stage| stage.place(speaker)) == PLAYER {
        assert_eq!(category, TAPE_CATEGORY);
        talk(Talk::SayFromTape(topic, if output == TAPE_OUTPUT { 0 } else { id(output) }));
        return parts(topic) > 0;
    }
    assert_eq!(category, 0);
    talk(Talk::Say(topic, id(output)));
    let Some(left) = parts(topic).checked_sub(1) else { return false };
    *SAYING.lock().unwrap() = Some(Saying { topic, music: NONE, left, waits: 2, is_part_over: false });
    play_part(topic, left);
    true
}

extern "win64" fn play_tape(_: Object, music: Object, output: Object, category: Object) {
    assert_eq!(category, TAPE_CATEGORY);
    talk(Talk::PlayTape(id(music), if output == TAPE_OUTPUT { 0 } else { id(output) }));
}

extern "win64" fn note_music(_: Object, music: u32) {
    talk(Talk::NoteMusic(music));
    SAYING.lock().unwrap().get_or_insert_default().music = music;
}

const IS_PART_OVER: usize = 0x51;

extern "win64" fn speech(_: Object) -> Object {
    take_mark();
    let Some(saying) = *SAYING.lock().unwrap() else { return 0 };
    write(note(), 0x18, if saying.topic == 0 { 0 } else { form(saying.topic) });
    write(note(), 0x54, saying.music);
    note()
}

/// The game marks a part as over in the note itself.
fn take_mark() {
    if read::<u8>(note(), IS_PART_OVER) != 0 {
        write(note(), IS_PART_OVER, 0_u8);
        talk(Talk::FinishPart);
        SAYING.lock().unwrap().as_mut().unwrap().is_part_over = true;
    }
}

/// The game stops what the scene sends right after it marked a part as over.
extern "win64" fn go_on_there(_: Object, ends_action: bool) {
    assert!(ends_action);
    take_mark();
    talk(Talk::GoOn);
    let next = go_on(&mut SAYING.lock().unwrap());
    if let Some(next) = next {
        play_part(next.topic, next.left);
    }
}

/// An action of a scene that the game read, with forms in place of their numbers.
struct Theirs {
    action: Object,
    scene: Object,
}

impl Theirs {
    fn new(action: Object, scene: u32, flags: u32, content: &scene::Radio) -> Self {
        let object = |number: u32| if number == 0 { 0 } else { form(number) };
        // The record has numbers that depend on its plugin. `record_values` compares how they are read.
        write(action, 0x20, content.line.topic.map_or(0, |topic| topic_form(topic.id.0)));
        write(action, 0x28, object(number(content.sound)));
        write(action, 0x30, object(number(content.output)));
        write(action, 0x38, object(number(content.line.occasion)));
        write(action, FLAGS, flags);
        write(action, STATE, 0_u8);
        static HOLDER: OnceLock<Object> = OnceLock::new();
        let holder = *HOLDER.get_or_init(|| {
            let holder = blank();
            // Its quest, of which nothing is asked but who an alias is.
            write(holder, 0xa8, blank());
            holder
        });
        write(holder, NUMBER, scene);
        Self { action, scene: holder }
    }

    /// The state of the action as we have it.
    fn state(&self) -> Broadcast {
        let action = self.action;
        let link = |number: u32| (number != 0).then_some(FormId(number));
        let left: f32 = read(action, LEFT);
        Broadcast {
            topic: link(id(read(action, TOPIC))).map(Link::new),
            line_music: link(id(read(action, LINE_MUSIC))).map(Link::new),
            playing: Some(read(action, PLAYING)).filter(|&playing| playing != NONE).map(|id| Link::new(FormId(id))),
            left: (left != -1.0).then_some(left),
            is_music_over: read::<u8>(action, IS_MUSIC_OVER) != 0,
            waited: read(action, WAITED),
            is_from_tape: read::<u32>(action, FLAGS) & 0x4000 != 0,
        }
    }
}

struct Stand<'a, 'g> {
    both: &'a mut Both<'g>,
    voices: Ours,
    speaker: Option<usize>,
    was_heard: bool,
}

impl Stand<'_, '_> {
    /// Lets both sides begin an action or go on with it, and compares everything. Gives whether it goes on.
    fn step(
        &mut self,
        ours: &mut Broadcast,
        theirs: &Theirs,
        action: &Action,
        seconds: Option<f32>,
        context: &str,
    ) -> Progress {
        let function = if seconds.is_some() { 0x1_402c_77e0 } else { 0x1_402c_7300 };
        call!(self.both.game, function, fn(Object, Object), theirs.action, theirs.scene);
        take_mark();

        let ActionKind::Radio(content) = &action.kind else { unreachable!() };
        let speaker = self.speaker.map(|speaker| self.both.key(speaker));
        let (voices, was_heard) = (&mut self.voices, &mut self.was_heard);
        let scene = Link::<Scene>::new(FormId(read(theirs.scene, NUMBER)));
        let progress = self.both.ours(|radio, _, sounds| {
            let mut studio = Studio { scene, speaker, flags: action.flags, content, was_heard, radio, voices, sounds };
            match seconds {
                Some(seconds) => ours.update(seconds, &mut studio),
                None => ours.start(&mut studio),
            }
        });
        assert_eq!(*ours, theirs.state(), "{context}");
        assert_eq!(self.was_heard, read::<u32>(theirs.scene, 0xb8) & WAS_HEARD != 0, "{context}");
        assert_eq!(self.voices.talk, *TALK.lock().unwrap(), "{context}");
        assert_eq!(self.voices.saying, *SAYING.lock().unwrap(), "{context}");
        let state: u8 = read(theirs.action, STATE);
        assert_eq!(progress == Progress::GoesOn, state & IS_ACTIVE != 0, "{context}");
        self.voices.talk.clear();
        TALK.lock().unwrap().clear();
        let steps = std::mem::take(&mut *STEPS.lock().unwrap());
        assert!(steps.chunks(3).all(|steps| steps == [0, 7, 1]), "{context}: {steps:?}");
        progress
    }
}

/// Lets the game read a scene, and gives its actions.
fn read_scene(game: &Game, record: &SceneRecord) -> Vec<Object> {
    let scene = game.load_form(Tag(*b"SCEN"), record.version, &record.data);
    // SAFETY: `BGSScene` has its actions there.
    unsafe { scene.array(0x90) }
}

/// Lets others talk in the game as above.
fn replace_talk(game: &mut Game) {
    for (address, stand_in) in [
        (0x1_405d_cf60, alias as *const c_void),
        (0x1_407f_a8e0, choose as *const c_void),
        (0x1_40ca_07d0, nothing as *const c_void),
        (0x1_40ca_0a90, nothing as *const c_void),
        (0x1_4061_a310, begin_line as *const c_void),
        (0x1_40ca_0c40, run_result as *const c_void),
        (0x1_40ca_0cc0, start_scene as *const c_void),
        (0x1_403f_8220, interrupt as *const c_void),
        (0x1_403e_e470, say as *const c_void),
        (0x1_40eb_9f10, play_tape as *const c_void),
        (0x1_4009_40e0, note_music as *const c_void),
        (0x1_4008_f5c0, speech as *const c_void),
        (0x1_403e_ebb0, go_on_there as *const c_void),
    ] {
        // SAFETY: the signatures are those of the originals, and no other test of this program calls these.
        unsafe { game.replace(address, stand_in) };
    }
}

/// How much was played.
#[derive(Debug, Default)]
struct Played {
    actions: usize,
    finished: usize,
    seconds: f64,
    /// How often music began in the middle.
    sought: usize,
}

/// Plays all programs of the owner one after another, on a clock of several days, while radios are turned on and off.
#[test]
#[ignore = "needs the game's executable and files"]
fn programs_of_the_owner_go_on_in_the_same_way() {
    let owned = owned();
    let mut game = prepare(COUNT, SPEAKER);
    replace_talk(&mut game);
    let mut scenes: Vec<_> = owned.scenes.values().collect();
    scenes.sort_by_key(|scene| scene.id);
    let mut actions = Vec::new();
    for record in scenes {
        let scene = owned.forms.get(Link::<Scene>::new(record.id)).unwrap();
        if scene.data.actions.iter().any(|action| matches!(action.kind, ActionKind::Radio(_))) {
            let pairs = scene.data.actions.iter().zip(read_scene(&game, record));
            actions.extend(pairs.map(|(ours, theirs)| (record.id, ours, theirs)));
        }
    }
    actions.retain(|(_, action, _)| matches!(action.kind, ActionKind::Radio(_)));

    let rounds = worlds(6);
    let mut played = Played::default();
    for round in 0..rounds {
        let random = &mut Random::new(round);
        let mut both = Both::new(&game, 0, 0);
        for place in 0..COUNT {
            both.put(place, NEARBY);
        }
        stage(|stage| stage.stations[SPEAKER] = Some(STATION));
        both.add_transmitter(SPEAKER, None);
        both.tune_pip_boy(95.0, false);
        let mut stand = Stand { both: &mut both, voices: Ours::default(), speaker: None, was_heard: false };
        for (scene, action, theirs) in &actions {
            stand.play(*scene, action, *theirs, random, &mut played);
        }
        *IS_TAPE_THERE.lock().unwrap() = false;
        both.reset();
        let sought = |sound: &&Made| sound.events.iter().any(|event| matches!(event, Event::Seek(_)));
        played.sought += both.speakers.made.iter().filter(sought).count();
    }
    let Played { actions, finished, seconds, sought } = played;
    let is_enough = actions > 500 * rounds as usize && finished * 2 > actions && seconds > 86_400.0 && sought > 30;
    assert!(is_enough, "{played:?}");
}

const NEARBY: Spot = Spot { position: Vec3::ONE, cell: Some(2), is_disabled: false };
const STATION: Station =
    Station { frequency: 95.0, weak_from: 100.0, weak_to: 200.0, is_everywhere: true, is_repeater: false };

impl Stand<'_, '_> {
    /// Plays an action to its end, or for some time.
    fn play(&mut self, scene: FormId, action: &Action, theirs: Object, random: &mut Random, played: &mut Played) {
        let mut action = action.clone();
        let flags = action.flags;
        let ActionKind::Radio(content) = &mut action.kind else { unreachable!() };
        played.actions += 1;
        if random.below(6) == 0 {
            // Something is said in several parts with music of their own, while other music plays.
            content.line.topic = Some(Link::new(FormId(7 * (0x1_0000 + random.below(40)))));
            content.sound = Some(Link::new(FormId(0x840 + random.below(20))));
        }
        let theirs = Theirs::new(theirs, scene.0, flags, content);
        write(theirs.scene, 0xb8, if self.was_heard { WAS_HEARD } else { 0 });
        // Hardly any have all that is possible, such as holotapes or nobody who speaks.
        self.speaker = [Some(SPEAKER), Some(SPEAKER), Some(SPEAKER), Some(PLAYER), None][random.below(5) as usize];
        if random.below(6) == 0 {
            action.flags ^= BY_OCCASION;
            write(theirs.action, FLAGS, action.flags);
        }
        let speaker = self.speaker.map_or(0, |speaker| self.both.object(speaker));
        *NOW.lock().unwrap() = [speaker, theirs.scene, theirs.action];
        (self.voices.saying, *SAYING.lock().unwrap()) = (None, None);
        let context = format!("scene {}, action {}", scene, action.number);

        let mut ours = Broadcast::default();
        let mut progress = self.step(&mut ours, &theirs, &action, None, &format!("{context}, start"));
        for frame in 0..60 {
            if progress == Progress::IsOver {
                played.finished += 1;
                break;
            }
            let context = format!("{context}, frame {frame}");
            match random.below(12) {
                0 | 1 => self.both.switch_pip_boy(random.below(3) != 0, Click::Silent),
                2 => self.both.pause(random.below(4) == 0),
                3 => *IS_TAPE_THERE.lock().unwrap() = random.below(3) == 0,
                4 => {
                    let is_disabled = random.below(4) == 0;
                    self.voices.gone = is_disabled.then(|| self.both.key(SPEAKER));
                    self.both.put(SPEAKER, Spot { is_disabled, ..NEARBY });
                }
                _ => {}
            }
            let seconds = [0.016, 0.6, 7.0, 45.0][random.below(4) as usize];
            played.seconds += f64::from(seconds);
            self.both.update(seconds);
            progress = self.step(&mut ours, &theirs, &action, Some(seconds), &context);
            self.both.check(0, &context);
        }
        let key = self.speaker.map(|speaker| self.both.key(speaker));
        self.end(&mut ours, &theirs, &action, key, &context);
    }

    /// Lets both sides end an action.
    fn end(
        &mut self,
        ours: &mut Broadcast,
        theirs: &Theirs,
        action: &Action,
        speaker: Option<ReferenceKey>,
        context: &str,
    ) {
        call!(self.both.game, 0x1_402c_76a0, fn(Object, Object), theirs.action, theirs.scene);
        take_mark();
        let ActionKind::Radio(content) = &action.kind else { unreachable!() };
        let (voices, was_heard) = (&mut self.voices, &mut self.was_heard);
        let scene = Link::<Scene>::new(FormId(read(theirs.scene, NUMBER)));
        self.both.ours(|radio, _, sounds| {
            let mut studio = Studio { scene, speaker, flags: action.flags, content, was_heard, radio, voices, sounds };
            ours.end(&mut studio);
        });
        assert_eq!(*ours, theirs.state(), "{context}");
        assert_eq!(self.voices.talk, *TALK.lock().unwrap(), "{context}, end");
        self.voices.talk.clear();
        TALK.lock().unwrap().clear();
        // What the action left there, as its scene ended.
        call!(self.both.game, 0x1_40cc_2830, fn(u32), scene.id.0);
        self.both.ours(|radio, _, sounds| radio.stop_scene(scene, sounds));
        self.both.check(0, context);
    }
}
