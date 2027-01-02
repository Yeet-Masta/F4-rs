//! The made-up people of scenes in the game: objects of its kinds, and stand-ins for all that is asked of them.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, VecDeque},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Forms, Link, answer::Answer, dialogue::Topic, scene::Scene, sound::SoundOutput};
use f4_gameplay::{
    dialogue::{Chooser, Labels, Memory, Occasion, Quests, Talk, Topics},
    scenes::{Choice, Direction, MenuCue, Turn},
};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{FormNumbers, Reader, Writer};

use crate::{
    stage::{Stage, put},
    troupe::{Fact, Note, THE_PLAYER, Troupe, percent},
};

/// Places of a reference.
const FORM_FLAGS: usize = 0x10;
const USES: usize = 0x28;
const VALUES: usize = 0x58;
const CELL: usize = 0xb8;
const BASE: usize = 0xe0;
const LOADED: usize = 0xf0;
const EXTRA: usize = 0x100;
/// Places of an actor.
const STATE: usize = 0x130;
const PROCESS: usize = 0x300;
const TALKS_TO: usize = 0x37c;
const LEFT: usize = 0x38c;
const LOCK: usize = 0x430;
const PACKAGE_FLAGS: usize = 0x43c;
const MORE_FLAGS: usize = 0x440;
const SEEN: usize = 0x484;
/// Places of the player.
const LAST_CHOICE: usize = 0xd3c;
const PLAYER_FLAGS: usize = 0xe00;
const REWARD: usize = 0xe01;
/// The object for the menu for talking.
const CONVERSATION: usize = 0x1_458c_eb30;

/// The scene that stands for what the player hears from a holotape, and packages of another kind.
const WATCHES: usize = 0;
const OTHER_PACKAGE: usize = 1;

/// Somebody in the game's memory.
#[derive(Clone, Copy, Default)]
struct Body {
    /// As an actor, and as something else.
    forms: [usize; 2],
    process: usize,
    /// What they say, the response of it, and what something says that is no actor.
    line: usize,
    response: usize,
    extra: usize,
    furniture: usize,
}

/// What the stand-ins know.
#[derive(Default)]
struct Known {
    troupe: Option<Troupe>,
    /// The dice of the game, whose numbers are compared elsewhere. The stand-ins throw the same ones.
    dice: Option<Random>,
    bodies: Vec<Body>,
    /// Scenes, topics, answers, labels, sounds and packages by their addresses, and the other way round.
    numbers: HashMap<usize, u32>,
    addresses: HashMap<u32, usize>,
    topics: Option<&'static Topics>,
    memory: Memory,
    packages: [usize; 2],
    /// Furniture that one has to leave for talking, and other furniture.
    seats: [usize; 2],
    /// What the quest says of somebody who can be missing, and of others.
    members: [usize; 2],
    layer: usize,
    menu: usize,
    any: usize,
    tape: usize,
    results: HashMap<u32, i32>,
    tried: u32,
    /// The kinds of occasions that were asked for without a label.
    occasions: BTreeSet<u32>,
    /// The codes of forms in a save, and what is left of one that is loaded.
    form_numbers: Option<FormNumbers>,
    loaded: VecDeque<u8>,
    settled: Vec<usize>,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
    /// The forms of all people.
    static BODIES: RefCell<Vec<[usize; 2]>> = const { RefCell::new(Vec::new()) };
}

fn read<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the stand-ins only read numbers and addresses that are there in the original.
    unsafe { GameForm { address }.get(offset) }
}

fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: as in `read`.
    unsafe { put(&GameForm { address }, offset, value) };
}

fn set_bit(address: usize, offset: usize, bit: u32, is_set: bool) {
    let flags: u32 = read(address, offset);
    write(address, offset, if is_set { flags | bit } else { flags & !bit });
}

fn empty(size: usize) -> usize {
    vec![0_u64; size / 8].leak().as_ptr().expose_provenance()
}

impl Known {
    fn troupe(&mut self) -> &mut Troupe {
        self.troupe.as_mut().unwrap()
    }

    /// The form of somebody.
    fn address(&self, who: usize) -> usize {
        let is_actor = self.troupe.as_ref().unwrap().people[who].is_actor;
        self.bodies[who].forms[usize::from(!is_actor)]
    }

    fn who(&self, form: usize) -> Option<usize> {
        self.bodies.iter().position(|body| body.forms.contains(&form))
    }

    fn who_has(&self, process: usize) -> usize {
        self.bodies.iter().position(|body| body.process == process).unwrap_or(usize::MAX)
    }

    fn handle(&self, who: Option<usize>) -> u32 {
        who.map_or(0, |who| who as u32 + 1)
    }

    fn link<T>(&self, address: usize) -> Option<Link<T>> {
        (address != 0).then(|| Link::new(FormId(self.numbers[&address])))
    }

    /// Takes over what the game has written into its memory.
    fn take(&mut self) {
        for who in 0..self.troupe().people.len() {
            let form = self.address(who);
            if !self.troupe().people[who].is_actor {
                continue;
            }
            let (talks_to, packages, more) =
                (read::<u32>(form, TALKS_TO), read::<u32>(form, PACKAGE_FLAGS), read::<u32>(form, MORE_FLAGS));
            let somebody = &mut self.troupe().people[who];
            somebody.talks_to = (talks_to as usize).checked_sub(1);
            (somebody.keeps_package, somebody.is_in_small_talk) = (packages & 1 != 0, packages & 0x10 != 0);
            somebody.is_firm = more & 0x10 != 0;
            somebody.is_with_player = more & 8 != 0;
            if who == THE_PLAYER {
                somebody.takes_part = read::<u8>(form, PLAYER_FLAGS) & 0x20 != 0;
            }
            if read::<f32>(form, LEFT) == -1.0 && !self.settled.contains(&who) {
                self.settled.push(who);
            }
        }
        let menu = self.menu;
        self.troupe().menu.can_choose = read(menu, 0x55);
        self.troupe().menu.stays_open = read(menu, 0x52);
        if read::<bool>(menu, 0x53) {
            write(menu, 0x53, false);
            self.troupe().note(Note::Menu(MenuCue::ShowHelp));
        }
    }

    /// Shows the game what somebody is like now.
    fn show(&mut self) {
        for who in 0..self.troupe().people.len() {
            let (form, body) = (self.address(who), self.bodies[who]);
            let troupe = self.troupe.as_ref().unwrap();
            let (somebody, is) = (troupe.people[who], |fact| troupe.is(who, fact));
            set_bit(form, FORM_FLAGS, 0x800, is(Fact::Disabled));
            set_bit(form, FORM_FLAGS, 0x20, is(Fact::Deleted));
            write(form, LOADED, if is(Fact::NotLoaded) { 0 } else { self.any });
            write(body.extra, 0x18, somebody.topic.map_or(0, |topic| self.addresses[&topic.id.0]));
            if !somebody.is_actor {
                continue;
            }
            let state = read::<u32>(form, STATE) & !0x1e_0000;
            write(form, STATE, if is(Fact::Reanimated) { state | 0x8_0000 } else { state });
            write(form, PROCESS, if is(Fact::NoProcess) { 0 } else { body.process });
            write(form, TALKS_TO, self.handle(somebody.talks_to));
            write(form, SEEN, if is(Fact::Unseen) { 3_u32 } else { 7 });
            set_bit(form, PACKAGE_FLAGS, 1, somebody.keeps_package);
            set_bit(form, PACKAGE_FLAGS, 0x10, somebody.is_in_small_talk);
            set_bit(form, MORE_FLAGS, 0x10, somebody.is_firm);
            set_bit(form, MORE_FLAGS, 0x400, is(Fact::BeingDisabled));
            set_bit(form, MORE_FLAGS, 2, is(Fact::CountsAsSaid));
            set_bit(form, MORE_FLAGS, 8, somebody.is_with_player);
            write(body.process, 0xdf, u8::from(is(Fact::Far)));
            write(body.process, 0x20, somebody.package.map_or(0, |package| self.addresses[&package.id.0]));
            if let Some(answer) = somebody.answer {
                let answer = self.addresses[&answer.id.0];
                write(body.line, 0x18, answer);
                write(body.line, 0x20, read::<usize>(answer, 0x20));
                write(body.response, 0x3a, is(Fact::StopsWithScene));
            }
        }
        let menu = self.troupe().menu;
        let speaker = menu.speaker.map(|speaker| self.troupe().place(speaker));
        write(self.menu, 0x14, self.handle(speaker));
        write(self.menu, 0x4c, menu.is_open);
        write(self.menu, 0x4e, menu.can_skip);
        write(self.menu, 0x55, menu.can_choose);
        write(self.menu, 0x52, menu.stays_open);
        write(self.menu, 0x2c, menu.until_shown);
    }
}

/// Lets somebody look at the people, as the game has left them.
fn with<R>(action: impl FnOnce(&mut Known) -> R) -> R {
    KNOWN.with_borrow_mut(|known| {
        known.take();
        let result = action(known);
        known.show();
        result
    })
}

fn note(note: Note) {
    with(|known| known.troupe().note(note));
}

fn is(form: usize, fact: Fact) -> bool {
    with(|known| {
        let who = known.who(form).unwrap();
        known.troupe().is(who, fact)
    })
}

fn is_with_process(process: usize, fact: Fact) -> bool {
    with(|known| {
        let who = known.who_has(process);
        who != usize::MAX && known.troupe().is(who, fact)
    })
}

fn direct_form(form: usize, direction: impl FnOnce(&mut Known) -> Direction) {
    with(|known| {
        let who = known.who(form).unwrap();
        let direction = direction(known);
        known.troupe().note(Note::Direct(who, direction));
    });
}

/// Somebody without a process gets no directions, though the game gives them.
fn direct(process: usize, direction: impl FnOnce(&mut Known) -> Direction) {
    with(|known| {
        let who = known.who_has(process);
        if who != usize::MAX {
            let direction = direction(known);
            known.troupe().note(Note::Direct(who, direction));
        }
    });
}

fn cue(cue: impl FnOnce(&mut Known) -> MenuCue) {
    with(|known| {
        let cue = cue(known);
        known.troupe().note(Note::Menu(cue));
    });
}

impl Known {
    fn key(&mut self, form: usize) -> f4_world::ReferenceKey {
        let who = self.who(form).unwrap();
        self.troupe().keys[who]
    }
}

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn yes() -> bool {
        true
    }

    pub extern "win64" fn member(_: usize, out: &mut u32, number: u32) -> &mut u32 {
        *out = with(|known| {
            let who = known.troupe().numbers.get(&number).copied();
            known.handle(who)
        });
        out
    }

    pub extern "win64" fn reference(handle: &u32, out: &mut usize) -> bool {
        let handle = *handle as usize;
        *out = with(|known| match handle {
            0 => 0,
            SEATS.. => known.bodies[handle - SEATS].furniture,
            _ => known.address(handle - 1),
        });
        if *out != 0 {
            write(*out, USES, read::<u32>(*out, USES) + 1);
        }
        *out != 0
    }

    pub extern "win64" fn handle_of(out: &mut u32, form: usize) -> &mut u32 {
        *out = with(|known| {
            let who = known.who(form);
            known.handle(who)
        });
        out
    }

    pub extern "win64" fn own_handle(form: usize, out: &mut u32) -> &mut u32 {
        handle_of(out, form)
    }

    /// `TESQuest::GetAlias`, whose flag says whether somebody is optional.
    pub extern "win64" fn member_of_quest(_: usize, number: u32) -> usize {
        with(|known| {
            let is_optional = number != u32::MAX && known.troupe().is_optional_number(number);
            known.members[usize::from(is_optional)]
        })
    }

    pub extern "win64" fn tape(_: usize) -> usize {
        KNOWN.with_borrow(|known| known.tape)
    }

    pub extern "win64" fn level(actor: usize) -> u32 {
        u32::from(is(actor, Fact::Far))
    }

    pub extern "win64" fn has_camera(_: usize, state: u32) -> bool {
        assert_eq!(state, 12);
        with(|known| known.troupe().menu.has_camera)
    }

    pub extern "win64" fn keep_facing(process: usize, seconds: f32) {
        direct(process, |_| Direction::KeepFacing(seconds));
    }

    pub extern "win64" fn stop_walking(actor: usize, _: f32) {
        direct_form(actor, |_| Direction::StopWalking);
    }

    /// `AIProcess::SetupSpecialIdle`.
    pub extern "win64" fn gesture(process: usize, _: usize, action: u32, _: usize, _: bool, _: usize) -> bool {
        let direction = match action {
            0x5a => Direction::Relax,
            0x55 => Direction::Listen(Choice::Yes),
            0x56 => Direction::Listen(Choice::No),
            0x58 => Direction::Listen(Choice::Neither),
            0x57 => Direction::Listen(Choice::Question),
            _ => unreachable!("{action}"),
        };
        direct(process, |_| direction);
        true
    }

    pub extern "win64" fn sound_like(process: usize, output: usize) {
        direct(process, |known| Direction::SoundLike(known.link(output)));
    }

    pub extern "win64" fn is_in_talk(actor: usize) -> bool {
        is(actor, Fact::InTalk)
    }

    pub extern "win64" fn can_chat(_: usize, one: usize, other: usize, _: bool) -> bool {
        with(|known| {
            let [one, other] = [one, other].map(|who| known.who(who).unwrap());
            known.troupe().can_chat_at(one, other)
        })
    }

    pub extern "win64" fn began_talk(process: usize) -> bool {
        is_with_process(process, Fact::BeganTalk)
    }

    /// `AIProcess::SetQueuedDialogueTarget`, with a handle by its address.
    pub extern "win64" fn go_talk_to(process: usize, handle: &u32) {
        let who = *handle as usize - 1;
        direct(process, |known| Direction::GoTalkTo(known.troupe().keys[who]));
    }

    pub extern "win64" fn look_at(process: usize, _: usize, target: usize) {
        direct(process, |known| Direction::LookAt(known.key(target)));
    }

    pub extern "win64" fn look_away(process: usize, _: usize) {
        direct(process, |_| Direction::LookAway);
    }

    pub extern "win64" fn face_nobody(process: usize, _: usize, _: bool) {
        direct(process, |_| Direction::Face(None));
    }

    pub extern "win64" fn face(process: usize, _: usize, target: usize) {
        with(|known| {
            let who = known.who_has(process);
            let target = known.key(target);
            // The game first turns away from anybody.
            let last = known.troupe().notes.pop();
            assert_eq!(last, Some(Note::Direct(who, Direction::Face(None))));
            known.troupe().note(Note::Direct(who, Direction::Face(Some(target))));
        });
    }

    pub extern "win64" fn looks_at(process: usize, out: &mut u32, track: u32) -> &mut u32 {
        *out = with(|known| {
            let who = known.who_has(process);
            let Some(somebody) = known.troupe().people.get(who) else { return 0 };
            let target = match track {
                3 => somebody.faces,
                4 => somebody.looks_at,
                _ => unreachable!("{track}"),
            };
            known.handle(target)
        });
        out
    }

    pub extern "win64" fn wait_for_player(_: usize, _: f32) {
        cue(|_| MenuCue::WaitForPlayer);
    }

    pub extern "win64" fn lose_patience(_: usize, seconds: f32) {
        cue(|_| MenuCue::LosePatience(-seconds));
    }

    pub extern "win64" fn turn_to(_: usize, target: usize, _: bool) {
        cue(|known| MenuCue::TurnTo(known.key(target)));
    }

    pub extern "win64" fn keep_turning(_: usize) {
        cue(|_| MenuCue::KeepTurning);
    }

    pub extern "win64" fn turn_camera(_: usize, _: bool) -> bool {
        note(Note::Camera);
        with(|known| known.troupe().frame % 3 == 0)
    }

    pub extern "win64" fn act(actor: usize, action: u32, _: usize) -> bool {
        assert_eq!(action, 111);
        direct_form(actor, |_| Direction::StopFighting);
        true
    }

    /// `BSInputEnableManager::AllocateNewLayer`.
    pub extern "win64" fn new_layer(_: usize, out: &mut usize, _: usize) {
        note(Note::Direct(THE_PLAYER, Direction::ForbidFighting(true)));
        *out = KNOWN.with_borrow(|known| known.layer);
    }

    pub extern "win64" fn drop_layer(_: usize) -> i32 {
        note(Note::Direct(THE_PLAYER, Direction::ForbidFighting(false)));
        1
    }

    pub extern "win64" fn allow_skipping(_: usize, can_skip: bool) {
        cue(|_| MenuCue::AllowSkipping(can_skip));
    }

    pub extern "win64" fn speaker(_: usize) -> usize {
        with(|known| {
            let speaker = known.troupe().menu.speaker;
            speaker.map_or(0, |speaker| {
                let who = known.troupe().place(speaker);
                known.address(who)
            })
        })
    }

    pub extern "win64" fn speaker_as_actor(menu: usize, out: &mut usize) -> bool {
        *out = speaker(menu);
        if *out != 0 && read::<u8>(*out, 0x1a) != 0x41 {
            *out = 0;
        }
        *out != 0
    }

    pub extern "win64" fn talk_with(_: usize, speaker: usize) {
        cue(|known| MenuCue::TalkWith(known.key(speaker)));
    }

    pub extern "win64" fn hide_choices() {
        cue(|_| MenuCue::HideChoices);
    }

    pub extern "win64" fn start_camera(_: usize) {
        cue(|_| MenuCue::StartCamera);
    }

    pub extern "win64" fn stop_camera(_: usize) {
        cue(|_| MenuCue::StopCamera);
    }

    pub extern "win64" fn open(_: usize, speaker: usize, _: bool, _: usize, _: bool) -> bool {
        cue(|known| MenuCue::Open(known.key(speaker)));
        true
    }

    pub extern "win64" fn close(_: usize, _: usize, _: usize, _: bool) {
        cue(|_| MenuCue::Close);
    }

    pub extern "win64" fn show() {
        cue(|_| MenuCue::Show);
    }

    pub extern "win64" fn is_shown(_: usize, _: usize) -> bool {
        with(|known| known.troupe().menu.is_shown)
    }

    pub extern "win64" fn any() -> usize {
        KNOWN.with_borrow(|known| known.any)
    }

    /// `ViewCasterBase::GetViewCasterData`.
    pub extern "win64" fn aims_at(_: usize, out: &mut [u32; 10]) -> &mut [u32; 10] {
        *out = [0; 10];
        out[0] = with(|known| {
            let aimed = known.troupe().aimed();
            known.handle(aimed)
        });
        out
    }

    pub extern "win64" fn heed_player(process: usize, heeds: bool) {
        assert!(heeds);
        direct(process, |_| Direction::HeedPlayer);
    }

    pub extern "win64" fn turn_body(actor: usize, turns: bool) {
        direct_form(actor, |_| Direction::TurnBody(turns));
    }

    /// `GetSayToTopicInfoExtraData`, which has what something says that is no actor.
    pub extern "win64" fn extra(list: usize) -> usize {
        with(|known| {
            let who =
                known.bodies.iter().position(|body| body.forms.iter().any(|&form| read::<usize>(form, EXTRA) == list));
            let who = who.unwrap();
            if known.troupe().people[who].is_given { known.bodies[who].extra } else { 0 }
        })
    }

    pub extern "win64" fn go_on(form: usize, goes_on: bool) {
        with(|known| {
            let who = known.who(form).unwrap();
            known.troupe().note(Note::GoOn(who, !goes_on));
        });
    }

    pub extern "win64" fn speak(form: usize, topic: usize, output: usize) {
        with(|known| {
            let who = known.who(form).unwrap();
            let (topic, output) = (known.link::<Topic>(topic), known.link::<SoundOutput>(output));
            known.troupe().note(Note::Speak(who, topic, output));
        });
    }

    pub extern "win64" fn line(process: usize) -> usize {
        with(|known| {
            let who = known.who_has(process);
            let has_line = known.troupe().people.get(who).is_some_and(|somebody| somebody.answer.is_some());
            if has_line { known.bodies[who].line } else { 0 }
        })
    }

    fn who_says(known: &Known, line: usize) -> usize {
        known.bodies.iter().position(|body| body.line == line).unwrap()
    }

    pub extern "win64" fn response(line: usize) -> usize {
        with(|known| known.bodies[who_says(known, line)].response)
    }

    pub extern "win64" fn is_last_response(line: usize) -> bool {
        with(|known| {
            let who = who_says(known, line);
            known.troupe().is(who, Fact::LastResponse)
        })
    }

    pub extern "win64" fn next_response(line: usize) -> bool {
        with(|known| {
            let who = who_says(known, line);
            known.troupe().note(Note::Skip(who));
        });
        true
    }

    pub extern "win64" fn set_topic(process: usize, topic: usize) {
        assert_eq!(topic, 0);
        direct(process, |_| Direction::ForgetTopic);
    }

    /// The first handle for furniture.
    pub const SEATS: usize = 0x1000;

    fn seat_of(process: usize, is_right: impl Fn(f4_gameplay::scenes::Seat) -> bool) -> u32 {
        with(|known| {
            let who = known.who_has(process);
            if who == usize::MAX {
                return 0;
            }
            let Some(seat) = known.troupe().seat(who).filter(|&seat| is_right(seat)) else { return 0 };
            write(known.bodies[who].furniture, BASE, known.seats[usize::from(seat.must_be_left)]);
            (SEATS + who) as u32
        })
    }

    pub extern "win64" fn furniture(process: usize, out: &mut u32) -> &mut u32 {
        *out = seat_of(process, |_| true);
        out
    }

    pub extern "win64" fn occupied_furniture(process: usize, out: &mut u32) -> &mut u32 {
        *out = seat_of(process, |seat| seat.is_taken);
        out
    }

    pub extern "win64" fn must_be_left(furniture: usize) -> bool {
        KNOWN.with_borrow(|known| known.seats[1] == furniture)
    }

    fn seat(actor: usize) -> Option<f4_gameplay::scenes::Seat> {
        with(|known| {
            let who = known.who(actor).unwrap();
            known.troupe().seat(who)
        })
    }

    pub extern "win64" fn sits(actor: usize, _: bool) -> bool {
        seat(actor).is_some_and(|seat| seat.is_taken)
    }

    pub extern "win64" fn enters(actor: usize) -> bool {
        seat(actor).is_some_and(|seat| seat.is_being_entered)
    }

    pub extern "win64" fn can_look_at(actor: usize, _: usize, _: bool) -> bool {
        !is(actor, Fact::CannotLook)
    }

    pub extern "win64" fn turns_as_needed(actor: usize) -> bool {
        direct_form(actor, |_| Direction::TurnAsNeeded);
        true
    }

    pub extern "win64" fn is_facing(actor: usize, _: usize) -> bool {
        !is(actor, Fact::NotFacing)
    }

    pub extern "win64" fn is_loading(_: usize, form: usize) -> bool {
        is(form, Fact::Loading)
    }

    /// Chooses with the port, whose choices are compared elsewhere.
    fn choose(what: Result<Occasion, usize>, speaker: usize, listener: usize) -> usize {
        with(|known| {
            let [speaker, listener] = [speaker, listener].map(|form| (form != 0).then(|| known.key(form)));
            let talk = Talk { speaker, listener };
            let topic = what.map_err(|topic| known.link::<Topic>(topic).unwrap());
            let Known { troupe, memory, topics, dice, .. } = known;
            let troupe = troupe.as_mut().unwrap();
            let forms = troupe.forms;
            let quests: Vec<_> = forms.quests.iter().map(|quest| Link::new(quest.id)).collect();
            let mut chooser =
                Chooser { forms, topics: topics.unwrap(), memory, dice: dice.as_mut().unwrap(), circumstances: troupe };
            let answer = match topic {
                Ok(occasion) => chooser.answer_on(occasion, Quests::Running(&quests), talk),
                Err(topic) => chooser.answer(topic, talk),
            };
            answer.map_or(0, |answer| known.addresses[&answer.id.0])
        })
    }

    pub extern "win64" fn choose_for_topic(topic: usize, speaker: usize, listener: usize) -> usize {
        choose(Err(topic), speaker, listener)
    }

    /// `BGSStoryTeller::GetRunningQuestTopicInfo`.
    pub extern "win64" fn choose_on_occasion(
        _: usize,
        _: u32,
        occasion: u32,
        speaker: usize,
        listener: usize,
        _: usize,
        _: usize,
        label: usize,
    ) -> usize {
        let occasion = with(|known| {
            if label == 0 {
                known.occasions.insert(occasion);
            }
            known.link(label).map_or(Occasion::RUMOR, |label| Labels::default().occasion(label))
        });
        choose(Ok(occasion), speaker, listener)
    }

    /// The next number of the dice, on which all others depend.
    pub extern "win64" fn throw(_: usize) -> u32 {
        KNOWN.with_borrow_mut(|known| known.dice.as_mut().map_or(0, Random::number))
    }

    pub extern "win64" fn forget_rumors(_: usize) {
        with(|known| known.memory.forget_rumors());
    }

    /// `AIProcess::ProcessGreet`.
    pub extern "win64" fn say(_: usize, actor: usize, _: usize, answer: usize) -> bool {
        with(|known| {
            let who = known.who(actor).unwrap();
            let answer = known.link::<Answer>(answer).unwrap();
            let can = known.troupe().can_say(who);
            if can {
                known.troupe().note(Note::Say(who, answer));
            }
            can
        })
    }

    pub extern "win64" fn linked(actor: usize, _: usize) -> usize {
        direct_form(actor, |_| Direction::Broadcast);
        0
    }

    fn data_of(address: usize) -> &'static Answer {
        with(|known| {
            let link = known.link::<Answer>(address).unwrap();
            &known.troupe().forms.get(link).unwrap().data
        })
    }

    pub extern "win64" fn scene_of_answer(answer: usize) -> usize {
        // Any other scene only has to be another one.
        data_of(answer).scene.map_or(0, |scene| {
            KNOWN.with_borrow(|known| known.addresses.get(&scene.id.0).copied().unwrap_or(known.any))
        })
    }

    /// `TESTopicInfo::GetForcedAlias`.
    pub extern "win64" fn number_for_answer(answer: usize) -> u32 {
        data_of(answer).forced_alias.unwrap_or(u32::MAX)
    }

    /// `TESTopicInfo::GetSceneStartPhaseIndex`.
    pub extern "win64" fn first_phase(answer: usize) -> u32 {
        data_of(answer).scene_phase
    }

    /// `TESQuest::ForceRefIntoAlias`.
    pub extern "win64" fn set_member(_: usize, number: u32, form: usize) {
        with(|known| {
            let who = known.who(form).unwrap();
            known.troupe().note(Note::Member(number, who));
        });
    }

    pub extern "win64" fn challenge(answer: usize) -> u32 {
        data_of(answer).challenge
    }

    pub extern "win64" fn result(answer: usize) -> i32 {
        with(|known| {
            let id = known.numbers[&answer];
            known.results.get(&id).copied().unwrap_or(-1)
        })
    }

    pub extern "win64" fn set_result(answer: usize, result: i32) {
        with(|known| {
            let id = known.numbers[&answer];
            known.results.insert(id, result);
        });
    }

    pub extern "win64" fn tried(_: usize) -> usize {
        with(|known| known.addresses.get(&known.tried).copied().unwrap_or(0))
    }

    pub extern "win64" fn set_tried(player: usize, answer: usize) {
        with(|known| known.tried = if answer == 0 { 0 } else { known.numbers[&answer] });
        write(player, REWARD, read::<u8>(player, REWARD) & !0x10);
    }

    pub extern "win64" fn chance(_: f32, challenge: u32, target: usize) -> f32 {
        with(|known| {
            let who = known.who(target).unwrap();
            known.troupe().chance_of(who, challenge)
        })
    }

    pub extern "win64" fn is_walking(actor: usize) -> bool {
        is(actor, Fact::Walking)
    }

    pub extern "win64" fn is_given(process: usize) -> bool {
        with(|known| {
            let who = known.who_has(process);
            known.troupe().people.get(who).is_some_and(|somebody| somebody.is_given)
        })
    }

    pub extern "win64" fn is_cut_short(process: usize) -> bool {
        is_with_process(process, Fact::CutShort)
    }

    pub extern "win64" fn topic_of(process: usize) -> usize {
        with(|known| {
            let who = known.who_has(process);
            let topic = known.troupe().people[who].topic;
            topic.map_or(0, |topic| known.addresses[&topic.id.0])
        })
    }

    pub extern "win64" fn talk_to(process: usize, handle: &u32) {
        direct(process, |known| Direction::TalkWith(known.troupe().keys[*handle as usize - 1]));
    }

    pub extern "win64" fn percent_said(_: usize) -> f32 {
        with(|known| percent(known.troupe().seed, known.troupe().frame))
    }

    pub extern "win64" fn set_choice(player: usize, choice: u32) {
        write(player, LAST_CHOICE, choice);
    }

    pub extern "win64" fn show_challenges(_: usize) -> bool {
        cue(|_| MenuCue::ShowChallenges);
        true
    }

    /// `BGSScene::SetPlayerWalkAway`, which is compared elsewhere.
    pub extern "win64" fn walk_away(scene: usize, _: bool) {
        with(|known| {
            let scene = known.link::<Scene>(scene);
            let speaker = known.troupe().menu.speaker.map(|speaker| known.troupe().place(speaker));
            if speaker.is_some_and(|speaker| known.troupe().people[speaker].scene == scene) {
                known.troupe().note(Note::Menu(MenuCue::WalkAway));
            }
        });
        set_bit(scene, 0x28, 0x200, true);
    }

    pub extern "win64" fn tell_challenge(_: usize) {
        cue(|_| MenuCue::TellChallenge);
    }

    pub extern "win64" fn show_failure(_: usize, _: usize, _: bool, _: bool) {
        cue(|_| MenuCue::ShowFailure);
    }

    pub extern "win64" fn commander(actor: usize, out: &mut u32) -> &mut u32 {
        *out = u32::from(is(actor, Fact::Commanded));
        out
    }

    pub extern "win64" fn can_follow(package: usize, actor: usize) -> bool {
        with(|known| {
            let (who, package) = (known.who(actor).unwrap(), known.link(package).unwrap());
            known.troupe().can_follow_at(who, package)
        })
    }

    pub extern "win64" fn start_package(process: usize, _: usize, package: usize) {
        with(|known| {
            let (who, package) = (known.who_has(process), known.link(package).unwrap());
            known.troupe().note(Note::Follow(who, package));
        });
    }

    /// A package that came between ends. The game also does this before a new one begins.
    pub extern "win64" fn end_interruption(actor: usize, _: bool) {
        direct_form(actor, |_| Direction::EndInterruption);
    }

    pub extern "win64" fn choose_package(actor: usize, _: bool, _: bool) {
        direct_form(actor, |_| Direction::ChoosePackage);
    }

    pub extern "win64" fn check_package(_: usize, actor: usize, _: bool) -> bool {
        direct_form(actor, |_| Direction::ChoosePackage);
        true
    }

    fn package_of(known: &mut Known, who: usize) -> usize {
        let package = known.troupe().people[who].package;
        package.map_or(0, |package| known.addresses[&package.id.0])
    }

    pub extern "win64" fn running_package(process: usize) -> usize {
        with(|known| {
            let who = known.who_has(process);
            if known.troupe().is(who, Fact::WatchesCombat) {
                known.packages[WATCHES]
            } else if known.troupe().is_interrupted(who) {
                known.packages[OTHER_PACKAGE]
            } else {
                package_of(known, who)
            }
        })
    }

    pub extern "win64" fn current_package(actor: usize) -> usize {
        with(|known| {
            let who = known.who(actor).unwrap();
            package_of(known, who)
        })
    }

    /// What is done in a package. The last one means that it is over.
    pub extern "win64" fn step_of_package(process: usize) -> u32 {
        with(|known| {
            let who = known.who_has(process);
            if known.troupe().is_package_done(who) { DONE_STEP } else { 0 }
        })
    }

    fn send(action: usize, scene: usize, turn: Turn) {
        with(|known| {
            let number: u32 = read(action, 0x8);
            let speaker = known.troupe().numbers.get(&number).copied();
            known.troupe().note(Note::Send(speaker, turn));
            let is_over = turn == Turn::End || known.troupe().is(speaker.unwrap_or(99), Fact::RadioOver);
            if turn == Turn::Start {
                write(action, 0x14, read::<u8>(action, 0x14) | 1);
            }
            if is_over {
                write(action, 0x14, read::<u8>(action, 0x14) & !1 | 2);
            }
        });
        let _ = scene;
    }

    pub extern "win64" fn start_radio(action: usize, scene: usize) {
        send(action, scene, Turn::Start);
    }

    pub extern "win64" fn update_radio(action: usize, scene: usize) {
        // SAFETY: the place and type are those of the seconds of a frame.
        let seconds = unsafe { (SECONDS as *const f32).read() };
        send(action, scene, Turn::GoOn(seconds));
    }

    pub extern "win64" fn end_radio(action: usize, scene: usize) {
        send(action, scene, Turn::End);
    }

    /// `BGSSaveGameBuffer::SaveFormID`.
    pub extern "win64" fn save_form(buffer: usize, form: usize, _: u32) {
        let id = if form == 0 { 0 } else { read(form, 0x14) };
        let code = with(|known| {
            let mut writer = Writer::new(known.form_numbers.get_or_insert_default());
            writer.form(FormId(id));
            writer.finish()
        });
        let (data, position): (usize, u32) = (read(buffer, 0x8), read(buffer, 0x14));
        for (place, byte) in code.into_iter().enumerate() {
            write(data, position as usize + place, byte);
        }
        write(buffer, 0x14, position + 3);
    }

    /// `BGSLoadGameBuffer::LoadDataEndian`.
    pub extern "win64" fn load_data(_: usize, out: usize, size: u32, _: u32) {
        with(|known| {
            for (place, byte) in known.loaded.drain(..size as usize).enumerate() {
                write(out, place, byte);
            }
        });
    }

    /// `BGSLoadGameBuffer::LoadFormID`.
    pub extern "win64" fn load_form(_: usize, out: &mut u32) -> bool {
        *out = with(|known| {
            let code: Vec<u8> = known.loaded.drain(..3).collect();
            Reader::new(&code, known.form_numbers.as_ref().unwrap(), LATEST).form().unwrap().0
        });
        true
    }

    /// `TESForm::GetFormByNumericID`.
    pub extern "win64" fn form_of_number(id: u32) -> usize {
        // While the game reads a record, there is nobody.
        if KNOWN.with_borrow(|known| known.troupe.is_none()) {
            return 0;
        }
        with(|known| {
            let who = id.checked_sub(FIRST_PERSON).filter(|who| *who < 0x800);
            who.map_or_else(|| known.addresses.get(&id).copied().unwrap_or(0), |who| known.address(who as usize))
        })
    }

    /// `__RTDynamicCast`. All forms are of the kinds that they should be.
    pub extern "win64" fn cast(form: usize, _: i32, _: usize, _: usize, _: i32) -> usize {
        form
    }

    /// `BSInputEnableManager::GetLayerFromIDAlways`.
    pub extern "win64" fn layer_of_number(_: usize, number: u32, out: &mut usize) {
        assert_eq!(number, LAYER);
        *out = KNOWN.with_borrow(|known| known.layer);
    }

    // Functions in the tables of references.

    pub extern "win64" fn is_talking(form: usize) -> bool {
        with(|known| {
            let who = known.who(form).unwrap();
            known.troupe().people[who].is_talking
        })
    }

    pub extern "win64" fn meet_player(actor: usize, is_on: bool, _: bool, _: usize) {
        assert!(is_on);
        direct_form(actor, |_| Direction::MeetPlayer);
    }

    pub extern "win64" fn scene(form: usize) -> usize {
        with(|known| {
            let who = known.who(form).unwrap();
            let scene = known.troupe().people[who].scene;
            scene.map_or(0, |scene| known.addresses[&scene.id.0])
        })
    }

    /// `Actor::SetCurrentScene`. What entering one means is up to the game, which notes it with [`note_scene`]. What
    /// follows from leaving one belongs to whoever keeps the actors.
    pub extern "win64" fn set_scene(form: usize, scene: usize) {
        let who = with(|known| known.who(form).unwrap());
        if scene == 0 {
            note(Note::Scene(who, None));
        } else if read::<u8>(form, 0x1a) == 0x41 {
            // SAFETY: the signature is that of the original.
            unsafe {
                let enter: unsafe extern "win64" fn(usize, usize) = std::mem::transmute(ENTER);
                enter(form, scene);
            }
        } else {
            let scene = with(|known| known.link::<Scene>(scene));
            note(Note::Scene(who, scene));
        }
    }

    pub extern "win64" fn note_scene(list: usize, scene: usize) {
        with(|known| {
            let who = known.bodies.iter().position(|body| read::<usize>(body.forms[0], EXTRA) == list).unwrap();
            let scene = known.link::<Scene>(scene);
            known.troupe().note(Note::Scene(who, scene));
        });
    }

    /// `SendActorForOnPCDialogueTarget`.
    pub extern "win64" fn join_player(actor: &usize) {
        direct_form(*actor, |_| Direction::JoinPlayer);
    }

    /// `Actor::SetInDialogueWithPlayer`.
    pub extern "win64" fn be_with_player(actor: usize, is_on: bool) {
        with(|_| ());
        set_bit(actor, MORE_FLAGS, 8, is_on);
    }

    pub extern "win64" fn stop(form: usize, is_forced: bool) {
        with(|known| {
            let who = known.who(form).unwrap();
            known.troupe().note(Note::Stop(who, is_forced));
        });
    }

    pub extern "win64" fn model(form: usize) -> usize {
        if is(form, Fact::NoModel) { 0 } else { form }
    }

    pub extern "win64" fn shows_player(_: usize) -> bool {
        with(|known| known.troupe().menu.shows_player)
    }

    pub extern "win64" fn is_dead(form: usize, _: bool) -> bool {
        is(form, Fact::Dead)
    }

    pub extern "win64" fn stand_up(actor: usize) {
        direct_form(actor, |_| Direction::StandUp);
    }

    pub extern "win64" fn end_talk(actor: usize) {
        direct_form(actor, |_| Direction::EndTalk);
    }

    pub extern "win64" fn fights(actor: usize) -> bool {
        is(actor, Fact::Combat)
    }

    pub extern "win64" fn ignores_combat(actor: usize) -> bool {
        is(actor, Fact::IgnoresCombat)
    }

    /// `ActorValueOwner::GetActorValue`: whether somebody is paralyzed, or the charisma of the player.
    pub extern "win64" fn value(owner: usize, _: usize) -> f32 {
        f32::from(u8::from(is(owner - VALUES, Fact::Paralyzed)))
    }
}

/// `Actor::SetCurrentScene`, and the seconds of a frame.
const ENTER: usize = 0x1_40d7_2f20;
const SECONDS: usize = 0x1_45b5_b6d0;

/// The newest layout of saves.
pub const LATEST: u8 = 68;

/// The number of whoever is the player. Others have those behind it.
pub const FIRST_PERSON: u32 = 0xff00_0800;

/// The number of what forbids the player to fight.
pub const LAYER: u32 = 77;

/// The step at which a package of the first kind is over.
const DONE_STEP: u32 = 1;

/// All functions of the game that have a stand-in. Those in the tables of references are in [`table`].
#[expect(clippy::too_many_lines, reason = "one line for each function")]
pub fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_405d_cf60, stand_ins::member as *const c_void),
        (0x1_4000_ab60, stand_ins::reference as *const c_void),
        (0x1_4000_ac90, stand_ins::reference as *const c_void),
        (0x1_4000_a8a0, stand_ins::handle_of as *const c_void),
        (0x1_4002_29c0, stand_ins::handle_of as *const c_void),
        (0x1_40d8_9690, stand_ins::own_handle as *const c_void),
        (0x1_4041_1410, stand_ins::own_handle as *const c_void),
        (0x1_405d_98e0, stand_ins::member_of_quest as *const c_void),
        (0x1_40eb_99b0, stand_ins::tape as *const c_void),
        (0x1_40db_8920, stand_ins::level as *const c_void),
        (0x1_40d7_3dd0, stand_ins::level as *const c_void),
        (0x1_4124_e7f0, stand_ins::has_camera as *const c_void),
        (0x1_4002_3f30, stand_ins::nothing as *const c_void),
        (0x1_40e3_5eb0, stand_ins::keep_facing as *const c_void),
        (0x1_40da_eda0, stand_ins::stop_walking as *const c_void),
        (0x1_40e3_5d50, stand_ins::nothing as *const c_void),
        (0x1_40e3_5510, stand_ins::gesture as *const c_void),
        (0x1_40e3_c4a0, stand_ins::sound_like as *const c_void),
        (0x1_40da_8e80, stand_ins::is_in_talk as *const c_void),
        (0x1_40e3_99a0, stand_ins::can_chat as *const c_void),
        (0x1_40e3_d180, stand_ins::began_talk as *const c_void),
        (0x1_40e3_b250, stand_ins::go_talk_to as *const c_void),
        (0x1_40e4_52b0, stand_ins::look_at as *const c_void),
        (0x1_40e4_5500, stand_ins::look_away as *const c_void),
        (0x1_40e4_55d0, stand_ins::face_nobody as *const c_void),
        (0x1_40e4_5380, stand_ins::face as *const c_void),
        (0x1_40e4_5db0, stand_ins::looks_at as *const c_void),
        (0x1_40e3_9910, stand_ins::wait_for_player as *const c_void),
        (0x1_40e3_98e0, stand_ins::lose_patience as *const c_void),
        (0x1_40ea_2360, stand_ins::turn_to as *const c_void),
        (0x1_40ea_2710, stand_ins::keep_turning as *const c_void),
        (0x1_40eb_91e0, stand_ins::turn_camera as *const c_void),
        (0x1_40e0_4f60, stand_ins::act as *const c_void),
        (0x1_40df_d2e0, stand_ins::nothing as *const c_void),
        (0x1_40e1_3670, stand_ins::nothing as *const c_void),
        (0x1_41b2_2180, stand_ins::new_layer as *const c_void),
        (0x1_41b2_2460, stand_ins::drop_layer as *const c_void),
        (0x1_41b2_1ea0, stand_ins::nothing as *const c_void),
        (0x1_40ca_2d00, stand_ins::allow_skipping as *const c_void),
        (0x1_40ca_3110, stand_ins::speaker as *const c_void),
        (0x1_40ca_3ed0, stand_ins::speaker_as_actor as *const c_void),
        (0x1_40ca_3c30, stand_ins::talk_with as *const c_void),
        (0x1_412b_a200, stand_ins::hide_choices as *const c_void),
        (0x1_40ca_30f0, stand_ins::start_camera as *const c_void),
        (0x1_40ca_3100, stand_ins::stop_camera as *const c_void),
        (0x1_40ca_29a0, stand_ins::open as *const c_void),
        (0x1_40ca_3f50, stand_ins::close as *const c_void),
        (0x1_412b_9ca0, stand_ins::show as *const c_void),
        (0x1_4204_2160, stand_ins::is_shown as *const c_void),
        (0x1_4204_af50, stand_ins::any as *const c_void),
        (0x1_409d_dfa0, stand_ins::aims_at as *const c_void),
        (0x1_40e3_b290, stand_ins::heed_player as *const c_void),
        (0x1_40da_7430, stand_ins::turn_body as *const c_void),
        (0x1_4008_f5c0, stand_ins::extra as *const c_void),
        (0x1_4009_4c80, stand_ins::nothing as *const c_void),
        (0x1_403e_f240, stand_ins::speak as *const c_void),
        (0x1_40e3_ab30, stand_ins::line as *const c_void),
        (0x1_40ca_0c20, stand_ins::response as *const c_void),
        (0x1_40ca_0e00, stand_ins::is_last_response as *const c_void),
        (0x1_40ca_0bd0, stand_ins::next_response as *const c_void),
        (0x1_40e2_b7b0, stand_ins::set_topic as *const c_void),
        (0x1_40e7_5370, stand_ins::furniture as *const c_void),
        (0x1_40e7_53a0, stand_ins::occupied_furniture as *const c_void),
        (0x1_4031_5130, stand_ins::must_be_left as *const c_void),
        (0x1_40d7_9b00, stand_ins::sits as *const c_void),
        (0x1_40da_8850, stand_ins::enters as *const c_void),
        (0x1_40db_62f0, stand_ins::can_look_at as *const c_void),
        (0x1_40db_9930, stand_ins::turns_as_needed as *const c_void),
        (0x1_40d7_3430, stand_ins::is_facing as *const c_void),
        (0x1_400e_4680, stand_ins::is_loading as *const c_void),
        (0x1_4061_a7a0, stand_ins::choose_for_topic as *const c_void),
        (0x1_407f_a8e0, stand_ins::choose_on_occasion as *const c_void),
        (0x1_41b1_3390, stand_ins::throw as *const c_void),
        (0x1_40eb_8a10, stand_ins::forget_rumors as *const c_void),
        (0x1_40e2_aaa0, stand_ins::say as *const c_void),
        (0x1_4048_1000, stand_ins::linked as *const c_void),
        (0x1_4062_2620, stand_ins::scene_of_answer as *const c_void),
        (0x1_4062_1a60, stand_ins::challenge as *const c_void),
        (0x1_4062_1840, stand_ins::number_for_answer as *const c_void),
        (0x1_4062_26d0, stand_ins::first_phase as *const c_void),
        (0x1_405d_b0b0, stand_ins::set_member as *const c_void),
        (0x1_4062_1cb0, stand_ins::result as *const c_void),
        (0x1_4062_1d50, stand_ins::set_result as *const c_void),
        (0x1_40eb_8c00, stand_ins::tried as *const c_void),
        (0x1_40eb_8c20, stand_ins::set_tried as *const c_void),
        (0x1_4065_cbf0, stand_ins::chance as *const c_void),
        (0x1_4006_b1f0, stand_ins::any as *const c_void),
        (0x1_40da_f800, stand_ins::is_walking as *const c_void),
        (0x1_40e3_b300, stand_ins::is_given as *const c_void),
        (0x1_40e3_aba0, stand_ins::is_cut_short as *const c_void),
        (0x1_40e2_b7d0, stand_ins::topic_of as *const c_void),
        (0x1_40e4_7c50, stand_ins::talk_to as *const c_void),
        (0x1_40d7_a4e0, stand_ins::percent_said as *const c_void),
        (0x1_40eb_8c50, stand_ins::set_choice as *const c_void),
        (0x1_4058_f6f0, stand_ins::show_challenges as *const c_void),
        (0x1_4058_ed90, stand_ins::walk_away as *const c_void),
        (0x1_4043_8cb0, stand_ins::tell_challenge as *const c_void),
        (0x1_40ae_1e90, stand_ins::show_failure as *const c_void),
        (0x1_40da_2610, stand_ins::commander as *const c_void),
        (0x1_4071_dca0, stand_ins::can_follow as *const c_void),
        (0x1_40e4_38f0, stand_ins::start_package as *const c_void),
        (0x1_40d8_92e0, stand_ins::end_interruption as *const c_void),
        (0x1_40d7_f980, stand_ins::choose_package as *const c_void),
        (0x1_40e2_8f80, stand_ins::check_package as *const c_void),
        (0x1_40e2_a710, stand_ins::running_package as *const c_void),
        (0x1_40da_8e60, stand_ins::current_package as *const c_void),
        (0x1_40e2_a740, stand_ins::step_of_package as *const c_void),
        // What else happens when a package begins: `InitializeChosenPackage`, `SetCurrentPackage`,
        // `ClearCurrentDataforProcess`, `SetupNewPackage`, `SetCommandType`, `RememberPackageStartLocation`.
        (0x1_4071_dfa0, stand_ins::nothing as *const c_void),
        (0x1_40e2_a5f0, stand_ins::nothing as *const c_void),
        (0x1_40e7_7520, stand_ins::nothing as *const c_void),
        (0x1_40e3_9fd0, stand_ins::nothing as *const c_void),
        (0x1_40e3_b0d0, stand_ins::nothing as *const c_void),
        (0x1_40da_a180, stand_ins::nothing as *const c_void),
        (0x1_402c_7300, stand_ins::start_radio as *const c_void),
        (0x1_402c_77e0, stand_ins::update_radio as *const c_void),
        (0x1_402c_76a0, stand_ins::end_radio as *const c_void),
        (0x1_4015_2a00, stand_ins::nothing as *const c_void),
        (0x1_4015_2a90, stand_ins::nothing as *const c_void),
        (0x1_40d0_9aa0, stand_ins::save_form as *const c_void),
        (0x1_40d0_6e20, stand_ins::load_data as *const c_void),
        (0x1_40d0_6bc0, stand_ins::load_form as *const c_void),
        (0x1_4015_2c90, stand_ins::form_of_number as *const c_void),
        (0x1_41b2_0c40, stand_ins::layer_of_number as *const c_void),
        (0x1_4043_8460, stand_ins::join_player as *const c_void),
        (0x1_4008_faa0, stand_ins::note_scene as *const c_void),
        (0x1_40df_f300, stand_ins::ignores_combat as *const c_void),
    ]
}

/// The functions in the tables of references, by their places there.
fn of_table() -> [(usize, *const c_void); 20] {
    [
        (0x68, stand_ins::nothing as *const c_void),
        (0x270, stand_ins::is_talking as *const c_void),
        (0x288, stand_ins::go_on as *const c_void),
        (0x290, stand_ins::meet_player as *const c_void),
        (0x2e0, stand_ins::scene as *const c_void),
        (0x2e8, stand_ins::set_scene as *const c_void),
        (0x308, stand_ins::stop as *const c_void),
        (0x460, stand_ins::model as *const c_void),
        (0x470, stand_ins::shows_player as *const c_void),
        (0x600, stand_ins::is_dead as *const c_void),
        (0x6f0, stand_ins::be_with_player as *const c_void),
        (0x7b0, stand_ins::end_talk as *const c_void),
        (0x7c8, stand_ins::stand_up as *const c_void),
        (0x7f0, stand_ins::fights as *const c_void),
        (0x0, stand_ins::nothing as *const c_void),
        (0x8, stand_ins::nothing as *const c_void),
        (0x10, stand_ins::nothing as *const c_void),
        (0x18, stand_ins::nothing as *const c_void),
        (0x20, stand_ins::yes as *const c_void),
        (0x28, stand_ins::nothing as *const c_void),
    ]
}

/// The game's side of the people, whose objects are used for one scene after the other.
pub struct Actors {
    bodies: Vec<Body>,
    tables: [usize; 2],
    values: usize,
    numbers: HashMap<usize, u32>,
    addresses: HashMap<u32, usize>,
    topics: Option<&'static Topics>,
    menu: usize,
    any: usize,
}

impl Actors {
    /// Makes objects for this many people. This has to happen before there are stand-ins.
    pub fn new(stage: &Stage, count: usize) -> Self {
        const TABLE: usize = 0x1000;

        let tables = [*b"ACHR", *b"REFR"].map(|tag| {
            let made = stage.game.create_form(Tag(tag)).unwrap();
            let table = empty(TABLE);
            // SAFETY: behind the table of a class, the game has others.
            unsafe { (table as *mut u8).copy_from(read::<usize>(made.address, 0) as *const u8, TABLE) };
            for (place, function) in of_table().into_iter().filter(|&(place, _)| place >= 0x68) {
                write(table, place, function);
            }
            table
        });
        let values = empty(0x100);
        write(values, 0x8, stand_ins::value as *const c_void);
        let mut all = Self {
            bodies: Vec::new(),
            tables,
            values,
            numbers: HashMap::new(),
            addresses: HashMap::new(),
            topics: None,
            menu: empty(0x400),
            any: empty(0x1000),
        };
        all.bodies = (0..count).map(|_| all.body(stage)).collect();
        for (number, body) in (FIRST_PERSON..).zip(&all.bodies) {
            for form in body.forms {
                write(form, 0x14, number);
            }
        }
        all
    }

    /// Makes objects for all topics and answers, which are only looked at a little.
    pub fn learn(&mut self, forms: &Forms, topics: &'static Topics) {
        const OCCASION: usize = 0x32;
        const ANSWERS: usize = 0x60;
        const TOPIC: usize = 0x20;

        self.topics = Some(topics);
        for topic in &forms.topics {
            let address = self.address(topic.id);
            // These are the numbers of occasions that scenes wait for.
            let occasion: u16 = match &topic.data.occasion.0 {
                b"HELO" => 0x58,
                b"SCEN" => 0x11,
                b"GREE" => 0x76,
                _ => 0,
            };
            write(address, OCCASION, occasion);
            write(address, ANSWERS, topic.data.answers.len() as u32);
        }
        for answer in &forms.answers {
            let address = self.address(answer.id);
            let topic = answer.data.topic.map_or(0, |topic| self.address(topic.id));
            write(address, TOPIC, topic);
        }
    }

    /// The object for a form, which is made if it is not there.
    pub fn address(&mut self, id: FormId) -> usize {
        *self.addresses.entry(id.0).or_insert_with(|| {
            let address = empty(0x100);
            write(address, 0x14, id.0);
            self.numbers.insert(address, id.0);
            address
        })
    }

    pub fn address_of<T>(&mut self, link: Option<Link<T>>) -> usize {
        link.map_or(0, |link| self.address(link.id))
    }

    /// Lets the people know an object that the game has made.
    pub fn know(&mut self, id: FormId, address: usize) {
        self.addresses.insert(id.0, address);
        self.numbers.insert(address, id.0);
    }

    fn body(&self, stage: &Stage) -> Body {
        const SIZE: usize = 0x1000;
        let forms = [(*b"ACHR", 0x490_usize), (*b"REFR", 0x110)].map(|(tag, size)| {
            let made = stage.game.create_form(Tag(tag)).unwrap();
            let form = empty(SIZE);
            // SAFETY: both have at least this size, and nothing points into a new reference.
            unsafe { (form as *mut u8).copy_from(made.address as *const u8, size) };
            form
        });
        write(forms[0], 0, self.tables[0]);
        write(forms[1], 0, self.tables[1]);
        write(forms[0], VALUES, self.values);
        for form in forms {
            write(form, EXTRA, empty(0x40));
        }
        write(forms[0], 0x1a, 0x41_u8);
        let [process, line, response, extra, furniture] = [0x600, 0x100, 0x100, 0x100, 0x400].map(empty);
        write(furniture, 0, self.tables[1]);
        write(furniture, USES, 0x100_u32);
        Body { forms, process, line, response, extra, furniture }
    }

    /// Gives the stand-ins a troupe, and the game its player.
    pub fn begin(&mut self, stage: &Stage, troupe: Troupe, tape: Option<Link<Scene>>, seed: u32) {
        assert!(troupe.people.len() <= self.bodies.len(), "{} people", troupe.people.len());
        for body in &self.bodies {
            for form in body.forms {
                write(form, USES, 0x100_u32);
                write(form, CELL, stage.cell.address);
            }
            write(body.forms[0], FORM_FLAGS, 0_u32);
            write(body.forms[0], LOCK, 0_u32);
            write(body.forms[0], PACKAGE_FLAGS, 0_u32);
            // That another package need not be ended is a flag here.
            write(body.forms[0], MORE_FLAGS, 0_u32);
        }
        let player = self.bodies[THE_PLAYER].forms[0];
        write(player, LAST_CHOICE, 4_u32);
        write(player, PLAYER_FLAGS, 0_u16);
        // SAFETY: the game has pointers there: the player twice, what it knows of saves, and of talking; and the handle
        // of the player.
        unsafe {
            *stage.game.global::<usize>(0x1_45aa_4388) = player;
            *stage.game.global::<usize>(0x1_459d_6fd0) = player;
            *stage.game.global::<u32>(0x1_45aa_4390) = THE_PLAYER as u32 + 1;
            *stage.game.global::<usize>(0x1_45a7_3360) = self.any;
            *stage.game.global::<usize>(CONVERSATION) = self.menu;
            // The label of linked loudspeakers, a default object.
            *stage.game.global::<usize>(0x1_459d_bb40) = self.any;
        }
        let [watches, other, seat, left_seat, member, optional, layer] = [0x400; 7].map(empty);
        let tape = self.address_of(tape);
        write(watches, 0x24, 0x18_u8);
        write(optional, 0x1f, 1_u8);
        write(layer, 0, LAYER);
        KNOWN.set(Known {
            troupe: Some(troupe),
            dice: Some(Random::new(seed)),
            bodies: self.bodies.clone(),
            numbers: std::mem::take(&mut self.numbers),
            addresses: std::mem::take(&mut self.addresses),
            topics: self.topics,
            packages: [watches, other],
            seats: [seat, left_seat],
            members: [member, optional],
            layer,
            menu: self.menu,
            any: self.any,
            tape,
            ..Known::default()
        });
        BODIES.set(self.bodies.iter().map(|body| body.forms).collect());
        KNOWN.with_borrow_mut(Known::show);
    }

    /// Takes back what was given to the stand-ins.
    pub fn end(&mut self) -> BTreeSet<u32> {
        let known = KNOWN.take();
        (self.numbers, self.addresses) = (known.numbers, known.addresses);
        known.occasions
    }

    /// Lets the next frame begin.
    pub fn begin_frame(frame: u32) {
        with(|known| {
            known.troupe().begin_frame(frame);
            known.settled.clear();
            for body in &known.bodies {
                write(body.forms[0], LEFT, 2.0_f32);
            }
        });
    }

    /// Looks at the people as the game has left them.
    pub fn look<R>(action: impl FnOnce(&mut Troupe) -> R) -> R {
        with(|known| action(known.troupe()))
    }

    /// What came of lines, and whether there is something to get for the last one.
    pub fn results() -> (HashMap<u32, i32>, u32, bool) {
        with(|known| {
            let player = known.bodies[THE_PLAYER].forms[0];
            (known.results.clone(), known.tried, read::<u8>(player, REWARD) & 0x10 == 0)
        })
    }

    /// Throws the dice of the game once more.
    pub fn throw() -> u32 {
        with(|known| known.dice.as_mut().unwrap().number())
    }

    /// Lets the player choose something.
    pub fn choose(choice: Option<Choice>) {
        let number = choice.map_or(4, |choice| choice as u32);
        with(|known| write(known.bodies[THE_PLAYER].forms[0], LAST_CHOICE, number));
    }

    /// Whether a form is that of somebody. The people are being looked at already.
    pub fn is(troupe: &Troupe, who: usize, form: usize) -> bool {
        let _ = troupe;
        BODIES.with_borrow(|bodies| bodies.get(who).is_some_and(|forms| forms.contains(&form)))
    }

    /// Whose line has counted as over since the last time, as only an animation said it.
    pub fn settled() -> Vec<usize> {
        with(|known| {
            for body in &known.bodies {
                write(body.forms[0], LEFT, 2.0_f32);
            }
            std::mem::take(&mut known.settled)
        })
    }

    /// The form of somebody.
    pub fn form(who: usize) -> usize {
        with(|known| known.address(who))
    }

    /// The object of an answer.
    pub fn answer(answer: Link<Answer>) -> usize {
        with(|known| known.addresses[&answer.id.0])
    }

    /// What the game saves about a scene.
    pub fn save(game: &Game, scene: &GameForm) -> Vec<u8> {
        const SIZE: u32 = 0x4000;
        thread_local!(static BUFFER: [usize; 2] = [empty(0x40), empty(SIZE as usize)]);
        let [buffer, data] = BUFFER.with(|buffer| *buffer);
        write(buffer, 0x8, data);
        write(buffer, 0x10, SIZE);
        write(buffer, 0x14, 0_u32);
        // SAFETY: the signature is that of `BGSScene::SaveGame`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4058_e710)(scene.address, buffer) };
        (0..read::<u32>(buffer, 0x14) as usize).map(|place| read(data, place)).collect()
    }

    /// Lets the game forget a scene, and load it.
    pub fn load(game: &Game, scene: &GameForm, saved: &[u8]) {
        with(|known| known.loaded = saved.iter().copied().collect());
        let buffer = empty(0x400);
        // SAFETY: the signatures are those of `BGSScene::Revert` and `LoadGame`. The game calls a function through the
        // pointer, which is put back.
        unsafe {
            let cast = game.global::<usize>(0x1_42c1_8050);
            let old = cast.replace(stand_ins::cast as *const c_void as usize);
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4058_ec40)(scene.address, 0);
            game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4058_e930)(scene.address, buffer);
            cast.write(old);
        }
        assert!(with(|known| known.loaded.is_empty()));
    }

    /// Does something with the codes that forms have in saves.
    pub fn with_form_numbers<R>(action: impl FnOnce(&mut FormNumbers) -> R) -> R {
        with(|known| action(known.form_numbers.get_or_insert_default()))
    }

    /// Who has a handle.
    pub fn who_has(handle: u32) -> Option<usize> {
        (handle as usize).checked_sub(1)
    }
}
