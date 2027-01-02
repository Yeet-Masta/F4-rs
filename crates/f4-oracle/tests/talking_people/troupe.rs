//! Made-up people for scenes, which are the same on both sides, with a list of all that they are told to do.

use std::collections::{BTreeMap, HashMap};

use f4_forms::{
    Forms, Link, answer::Answer, condition::Condition, dialogue::Topic, package::Package, quest::Quest, scene::Scene,
    sound::SoundOutput,
};
use f4_gameplay::{
    dialogue::{Circumstances, Talk},
    radio::Progress,
    scenes::{Choice, Direction, Following, Menu, MenuCue, OnAir, PLAYER, People, Person, Seat, Turn},
};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

use crate::stage::{World, chance};

/// The place of the player among the people.
pub const THE_PLAYER: usize = 0;

/// Something that somebody was told. What only changes a number in the game's memory is compared on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Direct(usize, Direction),
    Menu(MenuCue),
    Scene(usize, Option<Link<Scene>>),
    Say(usize, Link<Answer>),
    Speak(usize, Option<Link<Topic>>, Option<Link<SoundOutput>>),
    Stop(usize, bool),
    Skip(usize),
    GoOn(usize, bool),
    Camera,
    Follow(usize, Link<Package>),
    Send(Option<usize>, Turn),
    Member(u32, usize),
    /// A condition of an answer, asked with these people.
    Asked(u16, Option<usize>, Option<usize>),
}

/// Somebody, as far as scenes change them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Somebody {
    pub is_actor: bool,
    pub scene: Option<Link<Scene>>,
    pub is_talking: bool,
    pub is_given: bool,
    pub topic: Option<Link<Topic>>,
    pub answer: Option<Link<Answer>>,
    pub looks_at: Option<usize>,
    pub faces: Option<usize>,
    pub talks_to: Option<usize>,
    pub is_with_player: bool,
    pub package: Option<Link<Package>>,
    /// Whether their packages belong to the scene, and whether nothing can come between.
    pub keeps_package: bool,
    pub is_firm: bool,
    pub is_in_small_talk: bool,
    /// Whether they take part in an action, which only the player knows.
    pub takes_part: bool,
    pub cannot_fight: bool,
    /// The frame in which they have said it all.
    until: u32,
}

/// Something about somebody that changes now and then.
#[derive(Clone, Copy, Debug)]
pub enum Fact {
    Dead,
    Disabled,
    BeingDisabled,
    Deleted,
    Reanimated,
    Paralyzed,
    NoProcess,
    Far,
    Combat,
    IgnoresCombat,
    WatchesCombat,
    Commanded,
    Loading,
    NoModel,
    NotLoaded,
    Walking,
    Unseen,
    InTalk,
    BeganTalk,
    Seat,
    CountsAsSaid,
    CutShort,
    LastResponse,
    StopsWithScene,
    CannotLook,
    NotFacing,
    Aimed,
    CannotChat,
    CannotSay,
    Interrupted,
    PackageDone,
    RadioOver,
    Answers,
    Optional,
    OutOfReach,
    Turns,
}

/// All people of a made-up world.
pub struct Troupe {
    pub seed: u32,
    pub frame: u32,
    pub forms: &'static Forms,
    /// Answers the conditions that the game also has.
    pub world: Option<World>,
    pub people: Vec<Somebody>,
    /// Their keys, which are the same in each world.
    pub keys: Vec<ReferenceKey>,
    places: HashMap<ReferenceKey, usize>,
    /// Who has which number.
    pub numbers: BTreeMap<u32, usize>,
    pub menu: Menu,
    /// Whether anybody talks. Then everybody has a process, as the original crashes otherwise.
    pub has_talk: bool,
    pub notes: Vec<Note>,
}

impl Troupe {
    pub fn new(seed: u32, forms: &'static Forms, world: Option<World>, numbers: &[u32], not_player: &[u32]) -> Self {
        let mut keys: SlotMap<ReferenceKey, ()> = SlotMap::with_key();
        let mut troupe = Self {
            seed,
            frame: 0,
            forms,
            world,
            people: vec![Somebody { is_actor: true, ..Somebody::default() }],
            keys: vec![keys.insert(())],
            places: HashMap::new(),
            numbers: BTreeMap::from([(PLAYER, THE_PLAYER)]),
            menu: Menu::default(),
            has_talk: false,
            notes: Vec::new(),
        };
        for &number in numbers {
            let kind = chance(seed, number ^ 0x0110_0000) % 16;
            if number == u32::MAX || troupe.numbers.contains_key(&number) {
                continue;
            }
            let place = if kind == 1
                && !not_player.contains(&number)
                && !troupe.numbers.values().skip(1).any(|&place| place == THE_PLAYER)
            {
                THE_PLAYER
            } else {
                troupe.people.push(Somebody { is_actor: !(2..4).contains(&kind), ..Somebody::default() });
                troupe.keys.push(keys.insert(()));
                troupe.people.len() - 1
            };
            if kind != 0 {
                troupe.numbers.insert(number, place);
            }
        }
        troupe.places = troupe.keys.iter().enumerate().map(|(place, &key)| (key, place)).collect();
        troupe
    }

    pub fn place(&self, who: ReferenceKey) -> usize {
        self.places[&who]
    }

    /// A number that changes every so many frames.
    fn changing(&self, who: usize, fact: Fact, frames: u32) -> u32 {
        chance(self.seed ^ (self.frame / frames) << 20, (fact as u32) << 16 ^ who as u32)
    }

    /// Whether something is so.
    pub fn is(&self, who: usize, fact: Fact) -> bool {
        // How many of so many people, and for how many frames.
        let (one_of, frames) = match fact {
            Fact::Dead | Fact::Disabled | Fact::BeingDisabled | Fact::Deleted | Fact::Reanimated | Fact::Paralyzed => {
                (60, 20)
            }
            Fact::NoProcess => (40, 200),
            Fact::Commanded | Fact::NoModel | Fact::NotLoaded => (20, 20),
            Fact::Far | Fact::OutOfReach => (16, 20),
            Fact::Combat | Fact::WatchesCombat => (30, 8),
            Fact::IgnoresCombat | Fact::InTalk | Fact::BeganTalk | Fact::Optional => (4, 1000),
            Fact::Loading | Fact::Walking | Fact::CannotSay | Fact::NotFacing | Fact::CannotLook => (6, 2),
            Fact::Unseen | Fact::CutShort | Fact::Interrupted | Fact::CannotChat => (5, 3),
            Fact::Seat | Fact::RadioOver | Fact::PackageDone => (4, 5),
            Fact::CountsAsSaid | Fact::LastResponse | Fact::StopsWithScene | Fact::Turns => (2, 1),
            Fact::Aimed | Fact::Answers => (1, 1),
        };
        // The player is always there.
        let is_never = who == THE_PLAYER
            && matches!(
                fact,
                Fact::NoProcess | Fact::Dead | Fact::Disabled | Fact::BeingDisabled | Fact::Deleted | Fact::Reanimated
            );
        let is_never = is_never || matches!(fact, Fact::NoProcess) && self.has_talk;
        !is_never && self.changing(who, fact, frames) % one_of == 0
    }

    /// Goes to the next frame, in which some are done with talking.
    pub fn begin_frame(&mut self, frame: u32) {
        self.frame = frame;
        for who in 0..self.people.len() {
            let wanted = self.changing(who, Fact::Answers, 1);
            let somebody = &mut self.people[who];
            if somebody.until <= frame {
                somebody.is_talking = false;
                if wanted % 3 != 0 {
                    (somebody.is_given, somebody.answer) = (false, None);
                }
            }
        }
        let dice = chance(self.seed ^ 0x0666_0000, frame / 4);
        self.menu.can_choose = dice % 2 == 0;
        self.menu.until_shown = [0.0, 1.0][dice as usize / 2 % 2];
        self.menu.has_camera = dice / 4 % 2 == 0;
        self.menu.shows_player = dice / 8 % 2 == 0;
        self.menu.is_shown &= dice / 16 % 4 != 0;
        if dice / 64 % 8 == 0 {
            self.menu.can_skip ^= true;
        }
        if dice / 512 % 16 == 0 {
            self.menu.is_open = false;
        }
        if dice / (512 * 16) % 24 == 0 {
            let who = self.numbers.values().nth(dice as usize / 1000 % self.numbers.len()).copied();
            self.menu.speaker = who.map(|who| self.keys[who]);
        }
    }

    /// At whom the player aims.
    pub fn aimed(&self) -> Option<usize> {
        let dice = self.changing(0, Fact::Aimed, 6) as usize;
        (dice % 4 != 0).then(|| 1 + dice / 4 % 3).filter(|&who| who < self.people.len())
    }

    pub fn seat(&self, who: usize) -> Option<Seat> {
        let dice = self.changing(who, Fact::Seat, 7) / 16;
        self.is(who, Fact::Seat).then(|| Seat {
            must_be_left: dice % 2 == 0,
            is_taken: dice / 2 % 4 != 0,
            is_being_entered: dice / 8 % 3 == 0,
        })
    }

    /// The package that somebody does just now.
    pub fn is_interrupted(&self, who: usize) -> bool {
        self.is(who, Fact::WatchesCombat) || self.is(who, Fact::Interrupted)
    }

    pub fn is_package_done(&self, who: usize) -> bool {
        !self.is_interrupted(who) && self.is(who, Fact::PackageDone)
    }

    pub fn is_optional_number(&self, number: u32) -> bool {
        self.is(number as usize, Fact::Optional)
    }

    /// The chance to persuade somebody.
    pub fn chance_of(&self, who: usize, challenge: u32) -> f32 {
        (chance(self.seed ^ self.frame, who as u32 ^ challenge << 8) % 1000) as f32 / 10.0
    }

    pub fn can_chat_at(&self, who: usize, with: usize) -> bool {
        !self.is(who.min(with), Fact::CannotChat)
    }

    /// Does what is told, and notes it if the game has a function for it.
    pub fn note(&mut self, note: Note) {
        let (frame, seed) = (self.frame, self.seed);
        match note {
            Note::Direct(who, direction) => {
                let place = |key: ReferenceKey| self.places[&key];
                let somebody = &mut self.people[who];
                match direction {
                    Direction::LookAt(other) => somebody.looks_at = Some(place(other)),
                    Direction::LookAway => somebody.looks_at = None,
                    Direction::Face(other) => somebody.faces = other.map(place),
                    Direction::TalkTo(other) => {
                        somebody.talks_to = other.map(place);
                        return;
                    }
                    Direction::ForgetTopic => somebody.topic = None,
                    Direction::JoinPlayer => somebody.is_with_player = true,
                    Direction::BeWithPlayer(is_with_player) => {
                        somebody.is_with_player = is_with_player;
                        return;
                    }
                    Direction::KeepPackage(keeps) => {
                        somebody.keeps_package = keeps;
                        return;
                    }
                    Direction::CanBeInterrupted(can) => {
                        somebody.is_firm = !can;
                        return;
                    }
                    Direction::EndSmallTalk => {
                        somebody.is_in_small_talk = false;
                        return;
                    }
                    Direction::TakePart(takes_part) => {
                        somebody.takes_part = takes_part;
                        return;
                    }
                    Direction::ForbidFighting(forbids) => {
                        if std::mem::replace(&mut somebody.cannot_fight, forbids) == forbids {
                            return;
                        }
                    }
                    Direction::MeetPlayer if chance(seed ^ frame, 0x0777_0000) % 4 != 0 => {
                        self.menu.is_open = true;
                        self.menu.speaker = Some(self.keys[who]);
                    }
                    _ => {}
                }
            }
            Note::Menu(cue) => match cue {
                MenuCue::TalkWith(who) => self.menu.speaker = Some(who),
                MenuCue::Open(who) => {
                    self.menu.is_open = true;
                    self.menu.speaker = Some(who);
                }
                MenuCue::Show => self.menu.is_shown = true,
                MenuCue::HideChoices => self.menu.can_choose = false,
                MenuCue::AllowSkipping(can_skip) => self.menu.can_skip = can_skip,
                _ => {}
            },
            Note::Scene(who, scene) => {
                self.people[who].scene = scene;
                if scene.is_none() {
                    self.people[who].is_with_player = false;
                    self.people[who].keeps_package = false;
                }
            }
            Note::Say(who, answer) => {
                let length = self.changing(who, Fact::Turns, 1) / 4 % 6;
                let topic = self.forms.get(answer).and_then(|answer| answer.data.topic);
                let somebody = &mut self.people[who];
                (somebody.is_talking, somebody.is_given) = (true, true);
                (somebody.topic, somebody.answer, somebody.until) = (topic, Some(answer), frame + 1 + length);
            }
            Note::Speak(who, topic, _) => {
                let length = self.changing(who, Fact::Turns, 1) / 4 % 6;
                let can = !self.is(who, Fact::CannotSay);
                let somebody = &mut self.people[who];
                (somebody.is_talking, somebody.is_given) = (can, can);
                (somebody.topic, somebody.until) = (topic, frame + 1 + length);
            }
            Note::Stop(who, _) | Note::GoOn(who, true) => {
                let somebody = &mut self.people[who];
                (somebody.is_talking, somebody.is_given, somebody.answer) = (false, false, None);
            }
            Note::Follow(who, package) => {
                self.people[who].package = Some(package);
            }
            Note::Member(number, who) => {
                self.numbers.insert(number, who);
            }
            Note::Skip(_) | Note::GoOn(_, false) | Note::Camera | Note::Send(..) | Note::Asked(..) => {}
        }
        self.notes.push(note);
    }

    pub fn condition_of_answer(&mut self, condition: &Condition, talk: Talk) -> bool {
        let [speaker, listener] = [talk.speaker, talk.listener].map(|who| who.map(|who| self.places[&who]));
        self.notes.push(Note::Asked(condition.function, speaker, listener));
        chance(self.seed ^ self.frame / 9 << 12, u32::from(condition.function)) % 6 != 0
    }

    pub fn can_say(&self, who: usize) -> bool {
        !self.is(who, Fact::CannotSay)
    }
}

impl Circumstances for Troupe {
    fn is_true(&mut self, condition: &Condition, talk: Talk, _: Option<Link<Quest>>) -> bool {
        match &mut self.world {
            Some(world) if world.knows(condition) => world.ask(condition),
            _ => self.condition_of_answer(condition, talk),
        }
    }

    fn is_running(&self, quest: Link<Quest>) -> bool {
        crate::stage::is_running(self.seed, quest.id)
    }

    fn player(&self) -> Option<ReferenceKey> {
        Some(self.keys[THE_PLAYER])
    }

    fn is_activated(&self, _: ReferenceKey) -> bool {
        self.seed % 2 == 0
    }
}

impl People for Troupe {
    fn member(&self, _: Link<Quest>, number: u32) -> Option<ReferenceKey> {
        self.numbers.get(&number).map(|&place| self.keys[place])
    }

    fn is_optional(&self, _: Link<Quest>, number: u32) -> bool {
        self.is_optional_number(number)
    }

    fn set_member(&mut self, _: Link<Quest>, number: u32, who: ReferenceKey) {
        self.note(Note::Member(number, self.places[&who]));
    }

    fn can_chat(&self, who: ReferenceKey, with: ReferenceKey) -> bool {
        self.can_chat_at(self.places[&who], self.places[&with])
    }

    fn is_out_of_reach(&self, _: ReferenceKey) -> bool {
        self.is(THE_PLAYER, Fact::OutOfReach)
    }

    fn distance_to_middle(&self, _: &[ReferenceKey]) -> f32 {
        1.0
    }

    fn person(&self, who: ReferenceKey) -> Person {
        let who = self.places[&who];
        let somebody = self.people[who];
        let is = |fact| self.is(who, fact);
        let key = |place: Option<usize>| place.map(|place| self.keys[place]);
        let has_process = !is(Fact::NoProcess);
        Person {
            is_actor: somebody.is_actor,
            scene: somebody.scene,
            is_dead: is(Fact::Dead),
            is_disabled: is(Fact::Disabled),
            is_being_disabled: is(Fact::BeingDisabled),
            is_deleted: is(Fact::Deleted),
            is_reanimated: is(Fact::Reanimated),
            is_paralyzed: is(Fact::Paralyzed),
            has_process,
            is_near: !is(Fact::Far),
            is_in_combat: is(Fact::Combat),
            ignores_combat: is(Fact::IgnoresCombat),
            watches_combat: has_process && is(Fact::WatchesCombat),
            is_commanded: is(Fact::Commanded),
            has_model: !is(Fact::NoModel),
            is_loaded: !is(Fact::NotLoaded),
            is_loading: is(Fact::Loading),
            is_walking: is(Fact::Walking),
            is_seen: !is(Fact::Unseen),
            seat: self.seat(who).filter(|_| has_process),
            is_with_player: somebody.is_with_player,
            keeps_package: somebody.keeps_package,
            is_in_talk: is(Fact::InTalk),
            began_talk: is(Fact::BeganTalk),
            is_talking: somebody.is_talking,
            is_given: somebody.is_given,
            counts_as_said: is(Fact::CountsAsSaid),
            is_cut_short: is(Fact::CutShort),
            topic: somebody.topic,
            answer: somebody.answer,
            is_last_response: somebody.answer.is_some() && is(Fact::LastResponse),
            stops_with_scene: somebody.answer.is_some() && is(Fact::StopsWithScene),
            looks_at: key(somebody.looks_at),
            faces: key(somebody.faces),
            talks_to: key(somebody.talks_to),
        }
    }

    fn set_scene(&mut self, who: ReferenceKey, scene: Option<Link<Scene>>) {
        self.note(Note::Scene(self.places[&who], scene));
    }

    fn direct(&mut self, who: ReferenceKey, direction: Direction) {
        self.note(Note::Direct(self.places[&who], direction));
    }

    fn say(&mut self, who: ReferenceKey, answer: Link<Answer>) -> bool {
        let who = self.places[&who];
        let can = self.can_say(who);
        if can {
            self.note(Note::Say(who, answer));
        }
        can
    }

    fn stop(&mut self, who: ReferenceKey, is_forced: bool) {
        self.note(Note::Stop(self.places[&who], is_forced));
    }

    fn skip_response(&mut self, who: ReferenceKey) {
        self.note(Note::Skip(self.places[&who]));
    }

    fn let_thing_speak(&mut self, who: ReferenceKey, is_over: bool) {
        self.note(Note::GoOn(self.places[&who], is_over));
    }

    fn can_look_at(&self, who: ReferenceKey, _: ReferenceKey) -> bool {
        !self.is(self.places[&who], Fact::CannotLook)
    }

    fn is_facing(&self, who: ReferenceKey, _: ReferenceKey) -> bool {
        !self.is(self.places[&who], Fact::NotFacing)
    }

    fn percent_said(&self, _: ReferenceKey) -> f32 {
        percent(self.seed, self.frame)
    }

    fn speak(&mut self, who: ReferenceKey, topic: Option<Link<Topic>>, output: Option<Link<SoundOutput>>) {
        self.note(Note::Speak(self.places[&who], topic, output));
    }

    fn menu(&self) -> Menu {
        self.menu
    }

    fn tell_menu(&mut self, cue: MenuCue) {
        self.note(Note::Menu(cue));
    }

    fn turn_camera(&mut self) -> bool {
        self.note(Note::Camera);
        self.frame % 3 == 0
    }

    fn is_aimed_at(&self, who: ReferenceKey) -> bool {
        self.aimed() == Some(self.places[&who])
    }

    fn persuasion(&self, who: ReferenceKey, answer: Link<Answer>) -> f32 {
        let challenge = self.forms.get(answer).map_or(0, |answer| answer.data.challenge);
        self.chance_of(self.places[&who], challenge)
    }

    fn send(&mut self, on_air: OnAir<'_>) -> Progress {
        let speaker = on_air.speaker.map(|who| self.places[&who]);
        self.note(Note::Send(speaker, on_air.turn));
        let is_over = on_air.turn == Turn::End || self.is(speaker.unwrap_or(99), Fact::RadioOver);
        if is_over { Progress::IsOver } else { Progress::GoesOn }
    }

    fn can_follow(&mut self, who: ReferenceKey, package: Link<Package>) -> bool {
        self.can_follow_at(self.places[&who], package)
    }

    fn follow(&mut self, who: ReferenceKey, package: Link<Package>) {
        self.note(Note::Follow(self.places[&who], package));
    }

    fn progress(&self, who: ReferenceKey, package: Link<Package>) -> Following {
        let who = self.places[&who];
        if self.people[who].package != Some(package) {
            Following::Lost
        } else if self.is_interrupted(who) {
            Following::Interrupted
        } else if self.is_package_done(who) {
            Following::IsDone
        } else {
            Following::Follows
        }
    }
}

impl Troupe {
    pub fn can_follow_at(&self, who: usize, package: Link<Package>) -> bool {
        chance(self.seed ^ self.frame / 3 << 8, package.id.0 ^ who as u32) % 3 != 0
    }
}

/// How much of a response is said.
pub fn percent(seed: u32, frame: u32) -> f32 {
    (chance(seed ^ 0x0888_0000, frame) % 100) as f32
}

/// What the player chooses in a frame, if anything.
pub fn choice(seed: u32, frame: u32) -> Option<Choice> {
    let dice = chance(seed ^ 0x0999_0000, frame);
    (dice % 6 == 0).then(|| Choice::ALL[dice as usize / 6 % 4])
}
