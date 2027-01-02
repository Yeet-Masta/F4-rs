//! A made-up street: who is there, and what is known of them. Both sides have one that begins the same.

use f4_ai::{
    conversation::{
        Chat, Deed, InScene, People, Person, Rest, Seat, Subject,
        greeting::Menu,
        partners::Chats,
        remarks::{PlayerAction, Witnesses},
    },
    detection::Priority,
    life::LifeState,
    packages::rules::{flags::Behavior, kind::Kind},
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Link, answer::Answer, dialogue::Topic, scene::Scene};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use crate::words::Words;

/// How many people there are. The first one is the player.
pub const CROWD: usize = 7;

/// Something that somebody was told or asked, in its order.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Did(usize, Deed),
    Says(usize, Link<Answer>),
    SaysOn(usize, Tag, Option<usize>),
    Notices(usize, usize),
    Sees(usize, usize, bool),
    Asks(Subject, usize, usize),
    Requests(usize, usize),
    StepsAside(usize),
    Forgets(PlayerAction),
    Opens(usize, bool, Option<Link<Answer>>, bool),
    Closes,
}

/// Somebody, and what others find out about them.
#[derive(Clone, Debug)]
pub struct Somebody {
    pub person: Person,
    /// Whom they have noticed and see, as bits.
    pub notices: u32,
    pub sees: u32,
    pub sees_ahead: u32,
    /// Who is in the area where they spend their time, if they have one.
    pub area: Option<u32>,
    /// Whether one hears them if they say something.
    pub has_voice: bool,
    pub steps_aside: bool,
    /// What belongs to them.
    pub owns: u32,
}

/// All of it.
pub struct Street<'a> {
    pub keys: [ReferenceKey; CROWD],
    pub crowd: Vec<Somebody>,
    /// How far they are from each other.
    pub distances: [[f32; CROWD]; CROWD],
    pub speaker: Option<usize>,
    pub menu_works: bool,
    pub chats: u32,
    pub notes: Vec<Note>,
    pub words: Words<'a>,
}

/// What can change about the street from one moment to the next, the same for both.
#[derive(Clone, Debug)]
pub struct Facts {
    pub crowd: Vec<Somebody>,
    pub distances: [[f32; CROWD]; CROWD],
    pub speaker: Option<usize>,
    pub menu_works: bool,
}

pub fn keys() -> [ReferenceKey; CROWD] {
    let mut keys: SlotMap<ReferenceKey, ()> = SlotMap::with_key();
    std::array::from_fn(|_| keys.insert(()))
}

/// True once in `of` times.
pub fn once_in(random: &mut Random, of: u32) -> bool {
    random.below(of) == 0
}

pub fn pick<T: Copy>(random: &mut Random, from: &[T]) -> T {
    from[random.below(from.len() as u32) as usize]
}

/// What topics and scenes the made-up people can have.
pub struct Choices {
    pub topics: Vec<Link<Topic>>,
    pub scenes: Vec<Link<Scene>>,
}

impl Somebody {
    /// Somebody made up. Most things are as they have to be for a talk, as otherwise nobody would ever say anything.
    pub fn random(random: &mut Random, choices: &Choices) -> Self {
        const KINDS: [Kind; 12] = [
            Kind::Custom,
            Kind::Custom,
            Kind::Custom,
            Kind::Sandbox,
            Kind::InGameDialogue,
            Kind::Alarm,
            Kind::StealWarning,
            Kind::PickpocketWarning,
            Kind::MovementBlocked,
            Kind::Flee,
            Kind::Greet,
            Kind::Travel,
        ];
        let mut rarely = |of| once_in(random, of);
        let person = Person {
            position: Vec3::ZERO,
            is_indoors: if rarely(30) { None } else { Some(rarely(2)) },
            has_model: !rarely(25),
            is_gone: rarely(25),
            life: if rarely(30) { LifeState::Unconscious } else { LifeState::Alive },
            is_dead: rarely(30),
            is_knocked_out: rarely(30),
            can_speak: !rarely(20),
            is_taciturn: rarely(30),
            is_invisible: rarely(20),
            is_trespassing: rarely(15),
            is_guard: rarely(3),
            is_companion: rarely(8),
            is_in_command_mode: rarely(25),
            has_commander: rarely(20),
            rest: Rest::Stands,
            seat: None,
            is_mounted: rarely(20),
            swims: rarely(30),
            is_moving: rarely(2),
            can_move: !rarely(4),
            is_in_combat: rarely(25),
            is_fighting: rarely(25),
            is_fleeing: rarely(25),
            is_talking: rarely(15),
            has_line: rarely(15),
            has_sound: rarely(30),
            has_subtitle: rarely(4),
            scene: None,
            package: None,
            interruption: None,
            waits_to_talk: rarely(4),
            is_attentive: rarely(12),
            is_after_player: rarely(10),
            leaves_out: Behavior::empty(),
            race_speaks: !rarely(6),
            speaks_in_combat: rarely(4),
            race_chatter: [0.0; 2],
            own_chatter: [0.0; 2],
            usual_chatter: [2.0, 9.0],
            opening: None,
        };
        let mut person = Person {
            rest: pick(random, &[Rest::Stands, Rest::Stands, Rest::Stands, Rest::Sits, Rest::Sleeps, Rest::Changes]),
            package: (!once_in(random, 15)).then(|| pick(random, &KINDS)),
            interruption: once_in(random, 8).then(|| pick(random, &KINDS)),
            race_chatter: pick(random, &[[0.0; 2], [1.0, 2.0], [3.0, 1.5], [0.0, 4.0], [5.0, 0.0]]),
            own_chatter: pick(random, &[[2.0, 9.0], [2.0, 9.0], [0.5, 9.0], [2.0, 3.0]]),
            opening: once_in(random, 12).then(|| pick(random, &choices.topics)),
            position: Vec3::new(0.0, 0.0, pick(random, &[0.0, 0.0, 30.0, 89.9, 90.0, -95.0])),
            ..person
        };
        person.leaves_out.set(Behavior::GREETS_PLAYER, once_in(random, 12));
        person.leaves_out.set(Behavior::CHATS, once_in(random, 12));
        person.leaves_out.set(Behavior::IDLE_CHATTER, once_in(random, 12));
        person.leaves_out.set(Behavior::REACTS_TO_PLAYER, once_in(random, 12));
        if person.rest != Rest::Stands || once_in(random, 5) {
            person.seat = (!once_in(random, 4)).then(|| Seat {
                must_be_left: once_in(random, 4),
                is_changing: once_in(random, 4),
                is_workbench: once_in(random, 4),
            });
        }
        if once_in(random, 5) {
            person.scene = Some(InScene { scene: pick(random, &choices.scenes), is_paused: once_in(random, 2) });
        }
        Self {
            person,
            notices: random.number() | random.number(),
            sees: random.number() | random.number(),
            sees_ahead: random.number(),
            area: once_in(random, 4).then(|| random.number() | random.number()),
            has_voice: !once_in(random, 8),
            steps_aside: once_in(random, 2),
            owns: random.number(),
        }
    }
}

impl Facts {
    pub fn new(random: &mut Random, choices: &Choices) -> Self {
        let crowd = (0..CROWD).map(|_| Somebody::random(random, choices)).collect();
        let mut facts = Self { crowd, distances: [[0.0; CROWD]; CROWD], speaker: None, menu_works: true };
        facts.place(random);
        facts
    }

    /// Lets the people go somewhere else.
    fn place(&mut self, random: &mut Random) {
        for one in 0..CROWD {
            for other in 0..one {
                let distance =
                    pick(random, &[20.0, 90.0, 140.0, 150.0, 151.0, 300.0, 399.0, 450.0, 600.0, 950.0, 2900.0, 3100.0]);
                self.distances[one][other] = distance * distance;
                self.distances[other][one] = distance * distance;
            }
        }
    }

    /// Changes some of it.
    pub fn change(&mut self, random: &mut Random, choices: &Choices) {
        for who in 0..CROWD {
            if once_in(random, 4) {
                self.crowd[who] = Somebody::random(random, choices);
            }
        }
        if once_in(random, 3) {
            self.place(random);
        }
        self.speaker = once_in(random, 4).then(|| random.below(CROWD as u32) as usize);
        self.menu_works = !once_in(random, 4);
    }
}

impl Street<'_> {
    /// Takes over what has changed. What somebody says goes on.
    pub fn take(&mut self, facts: &Facts) {
        self.crowd.clone_from(&facts.crowd);
        self.distances = facts.distances;
        self.speaker = facts.speaker;
        self.menu_works = facts.menu_works;
    }

    pub fn who(&self, key: ReferenceKey) -> usize {
        self.keys.iter().position(|other| *other == key).unwrap()
    }

    /// What follows from it that somebody says something.
    pub fn speaks(&mut self, who: usize, answer: Link<Answer>) -> bool {
        let has_voice = self.crowd[who].has_voice;
        self.crowd[who].person.has_line = has_voice;
        self.crowd[who].person.is_talking = has_voice;
        self.words.finish(answer);
        has_voice
    }

    pub fn did(&mut self, who: usize, deed: Deed) {
        self.notes.push(Note::Did(who, deed));
        let person = &mut self.crowd[who].person;
        match deed {
            Deed::StopTalking => (person.is_talking, person.has_line) = (false, false),
            Deed::StandStill => person.is_moving = false,
            _ => {}
        }
    }

    pub fn opens(&mut self, who: usize, is_forced: bool, greeting: Option<Link<Answer>>, is_greeted: bool) -> bool {
        self.notes.push(Note::Opens(who, is_forced, greeting, is_greeted));
        self.menu_works
    }
}

impl People for Street<'_> {
    fn person(&self, who: ReferenceKey) -> Option<Person> {
        Some(self.crowd[self.who(who)].person)
    }

    fn distance_squared(&self, who: ReferenceKey, other: ReferenceKey) -> f32 {
        self.distances[self.who(who)][self.who(other)]
    }

    fn has_noticed(&mut self, who: ReferenceKey, other: ReferenceKey, priority: Priority) -> bool {
        assert_eq!(priority, Priority::High);
        let (who, other) = (self.who(who), self.who(other));
        self.notes.push(Note::Notices(who, other));
        self.crowd[who].notices >> other & 1 != 0
    }

    fn sees(&mut self, who: ReferenceKey, other: ReferenceKey, looks_around: bool, priority: Priority) -> bool {
        assert_eq!(priority, Priority::High);
        let (who, other) = (self.who(who), self.who(other));
        self.notes.push(Note::Sees(who, other, looks_around));
        let of = if looks_around { self.crowd[who].sees } else { self.crowd[who].sees_ahead };
        of >> other & 1 != 0
    }

    fn answer(
        &mut self,
        subject: Subject,
        speaker: ReferenceKey,
        listener: ReferenceKey,
        is_activated: bool,
    ) -> Option<Link<Answer>> {
        self.notes.push(Note::Asks(subject, self.who(speaker), self.who(listener)));
        let is_player = self.who(speaker) == 0;
        // The game keeps with each speaker whether the player has spoken to them.
        self.words.choose(subject, speaker, listener, is_activated && !is_player, is_player)
    }

    fn say(&mut self, who: ReferenceKey, answer: Link<Answer>) {
        let who = self.who(who);
        self.notes.push(Note::Says(who, answer));
        self.speaks(who, answer);
    }

    fn say_on(&mut self, who: ReferenceKey, occasion: Tag, listener: Option<ReferenceKey>) -> bool {
        let place = self.who(who);
        self.notes.push(Note::SaysOn(place, occasion, listener.map(|listener| self.who(listener))));
        let nobody = listener.unwrap_or(who);
        let answer = self.words.choose(Subject::Occasion(occasion), who, nobody, false, false);
        answer.is_some_and(|answer| self.speaks(place, answer))
    }

    fn random(&mut self) -> &mut Random {
        &mut self.words.dice
    }

    fn act(&mut self, who: ReferenceKey, deed: Deed) {
        let who = self.who(who);
        self.did(who, deed);
    }
}

impl Chats for Street<'_> {
    fn is_in_area_of(&self, who: ReferenceKey, other: ReferenceKey) -> Option<bool> {
        self.crowd[self.who(other)].area.map(|area| area >> self.who(who) & 1 != 0)
    }

    fn request(&mut self, first: ReferenceKey, second: ReferenceKey) -> Chat {
        self.notes.push(Note::Requests(self.who(first), self.who(second)));
        self.chats += 1;
        Chat(self.chats)
    }
}

impl Witnesses for Street<'_> {
    fn is_owner(&self, object: ReferenceKey, who: ReferenceKey) -> bool {
        self.crowd[self.who(who)].owns >> self.who(object) & 1 != 0
    }

    fn step_aside(&mut self, who: ReferenceKey, other: ReferenceKey) -> bool {
        assert_eq!(self.who(other), 0);
        let who = self.who(who);
        self.notes.push(Note::StepsAside(who));
        self.crowd[who].steps_aside
    }

    fn forget_action(&mut self, action: PlayerAction) {
        self.notes.push(Note::Forgets(action));
    }
}

impl Menu for Street<'_> {
    fn open(&mut self, who: ReferenceKey, is_forced: bool, greeting: Option<Link<Answer>>, is_greeted: bool) -> bool {
        self.opens(self.who(who), is_forced, greeting, is_greeted)
    }

    fn close(&mut self) {
        self.notes.push(Note::Closes);
    }

    fn speaker(&self) -> Option<ReferenceKey> {
        self.speaker.map(|who| self.keys[who])
    }
}
