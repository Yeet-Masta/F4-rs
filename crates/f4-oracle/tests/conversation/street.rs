//! A made-up street: who is there, and what is known of them. Both sides have one that begins the same.

use f4_ai::{
    conversation::{
        Chat, Deed, InScene, People, Person, Rest, Seat, Subject,
        greeting::Menu,
        meeting::{Attended, Invitation, Meeting, Meetings, Walkers, Way},
        partners::Chats,
        remarks::{PlayerAction, Witnesses},
        steps::Places,
    },
    detection::Priority,
    life::LifeState,
    packages::{
        places::Area,
        rules::{
            flags::{Behavior, Flags, Manner, Speed},
            kind::Kind,
        },
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Link, answer::Answer, dialogue::Topic, scene::Scene};
use f4_save::actor::Attention;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use crate::{
    with_player::{Moment, holds_player},
    words::Words,
};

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
    Asks(Subject, usize, Option<usize>),
    Requests(usize, usize),
    StepsAside(usize),
    /// Somebody gets a package for a meeting.
    Invites(usize, Invitation),
    Joins(Meeting),
    GivesUp(usize, usize),
    Goes(usize, usize, f32),
    GoesInto(usize, usize),
    Forgets(PlayerAction),
    Opens(usize, bool, Option<Link<Answer>>, bool),
    Closes,
    /// The middle of those who talk is looked for.
    FindsMiddle,
    /// The player gets something to choose in a scene, perhaps from what comes next.
    Offers(Link<Scene>, bool),
    AllowsSkipping,
    WalksAway(Link<Scene>),
    EndsTalk(usize, Option<Link<Scene>>),
    JoinsScene(usize, Link<Scene>),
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
    pub way: Way,
    /// In which of two places they are, and whether they are where their package leads.
    pub places: [bool; 3],
    /// Whom their package is about, and how near they come.
    pub target: Option<usize>,
    pub reach: Option<u32>,
    pub has_routine: bool,
    /// What a package says of how they behave.
    pub flags: u32,
    /// Whether their scene was told to end, and whether they look for somebody else to look at.
    pub scene_ends: bool,
    pub looks_around: bool,
}

/// All of it.
pub struct Street<'a> {
    pub keys: [ReferenceKey; CROWD],
    pub crowd: Vec<Somebody>,
    /// How far they are from each other.
    pub distances: [[f32; CROWD]; CROWD],
    pub speaker: Option<usize>,
    pub menu_works: bool,
    /// Whose package each has, as two people share the one for a meeting, and the meeting that it is for.
    pub shared: [usize; CROWD],
    pub meetings: [Meeting; CROWD],
    pub can_search: bool,
    /// One who talks with the player, whether the player can go on before their line is over, and the scenes from which
    /// the player has walked away.
    pub moment: Moment,
    pub can_skip: bool,
    pub lost: Vec<Link<Scene>>,
    /// Whether the player can still come back to another scene.
    pub has_kept_scene: bool,
    /// Whether a scene holds somebody to their package.
    pub is_kept_to_package: bool,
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
    pub shared: [usize; CROWD],
    pub meetings: [Meeting; CROWD],
    pub can_search: bool,
    pub moment: Moment,
    pub lost: Vec<Link<Scene>>,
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
    /// Scenes in which the player takes part.
    pub talks: Vec<Link<Scene>>,
    pub answers: Vec<Link<Answer>>,
}

impl Somebody {
    /// Somebody made up. Most things are as they have to be for a talk, as otherwise nobody would ever say anything.
    pub fn random(random: &mut Random, choices: &Choices) -> Self {
        let mut person = Self::person(random, choices);
        if person.rest != Rest::Stands || once_in(random, 5) {
            person.seat = (!once_in(random, 4)).then(|| Seat {
                must_be_left: once_in(random, 4),
                is_changing: once_in(random, 4),
                is_workbench: once_in(random, 4),
            });
        }
        if once_in(random, 5) {
            person.scene = Some(InScene {
                scene: pick(random, &choices.scenes),
                is_paused: once_in(random, 2),
                is_chat: !once_in(random, 4),
            });
        }
        let target = (!once_in(random, 8)).then(|| random.below(CROWD as u32) as usize);
        person.is_after_player = target == Some(0);
        Self {
            person,
            way: Way {
                is_walking: once_in(random, 2),
                has_arrived: once_in(random, 2),
                has_failed: once_in(random, 3),
                goal: Vec3::ZERO,
            },
            places: [(); 3].map(|()| once_in(random, 2)),
            target,
            reach: once_in(random, 2).then(|| pick(random, &[0, 90, 100, 170, 400])),
            has_routine: !once_in(random, 5),
            flags: random.number(),
            scene_ends: false,
            looks_around: false,
            notices: random.number() | random.number(),
            sees: random.number() | random.number(),
            sees_ahead: random.number(),
            area: once_in(random, 4).then(|| random.number() | random.number()),
            has_voice: !once_in(random, 8),
            steps_aside: once_in(random, 2),
            owns: random.number(),
        }
    }

    /// What the game knows of such a person, without what they sit in, take part in and go to.
    fn person(random: &mut Random, choices: &Choices) -> Person {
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
        let person = Self::usual_person(random);
        let mut person = Person {
            rest: pick(random, &[Rest::Stands, Rest::Stands, Rest::Stands, Rest::Sits, Rest::Sleeps, Rest::Changes]),
            package: (!once_in(random, 15)).then(|| pick(random, &KINDS)),
            life: if once_in(random, 12) { pick(random, &LifeState::ALL) } else { LifeState::Alive },
            attention: if once_in(random, 4) {
                pick(random, &[Attention::MiddleHigh, Attention::MiddleLow, Attention::Low])
            } else {
                Attention::High
            },
            interruption: once_in(random, 8).then(|| pick(random, &KINDS)),
            race_chatter: pick(random, &[[0.0; 2], [1.0, 2.0], [3.0, 1.5], [0.0, 4.0], [5.0, 0.0]]),
            own_chatter: pick(random, &[[2.0, 9.0], [2.0, 9.0], [0.5, 9.0], [2.0, 3.0]]),
            opening: once_in(random, 12).then(|| pick(random, &choices.topics)),
            position: Vec3::new(0.0, 0.0, pick(random, &[0.0, 0.0, 20.0, 30.0, 89.9, 90.0, -95.0])),
            ..person
        };
        person.leaves_out.set(Behavior::GREETS_PLAYER, once_in(random, 12));
        person.leaves_out.set(Behavior::CHATS, once_in(random, 12));
        person.leaves_out.set(Behavior::IDLE_CHATTER, once_in(random, 12));
        person.leaves_out.set(Behavior::REACTS_TO_PLAYER, once_in(random, 12));
        person
    }

    /// The yes and no of it.
    fn usual_person(random: &mut Random) -> Person {
        let mut rarely = |of| once_in(random, of);
        Person {
            position: Vec3::ZERO,
            is_indoors: if rarely(30) { None } else { Some(rarely(2)) },
            has_model: !rarely(25),
            is_gone: rarely(25),
            is_visible: !rarely(5),
            attention: Attention::High,
            is_essential: rarely(2),
            is_ghost: rarely(10),
            has_head: !rarely(2),
            life: LifeState::Alive,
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
            can_turn: !rarely(3),
            turns_to_target: !rarely(3),
            has_weapon_out: rarely(2),
            is_in_combat: rarely(25),
            is_fighting: rarely(25),
            is_fleeing: rarely(25),
            is_talking: rarely(15),
            has_line: rarely(15),
            has_order_to_speak: rarely(2),
            has_sound: rarely(30),
            has_subtitle: rarely(4),
            scene: None,
            package: None,
            interruption: None,
            waits_to_talk: rarely(4),
            faces: None,
            is_attentive: rarely(12),
            is_after_player: false,
            leaves_out: Behavior::empty(),
            race_speaks: !rarely(6),
            speaks_in_combat: rarely(4),
            race_chatter: [0.0; 2],
            own_chatter: [0.0; 2],
            usual_chatter: [2.0, 9.0],
            opening: None,
        }
    }
}

impl Facts {
    pub fn new(random: &mut Random, choices: &Choices, keys: [ReferenceKey; CROWD]) -> Self {
        let crowd = (0..CROWD).map(|_| Somebody::random(random, choices)).collect();
        let meeting = Meeting { first: keys[0], second: keys[0], has_scene: false };
        let mut facts = Self {
            crowd,
            distances: [[0.0; CROWD]; CROWD],
            speaker: None,
            menu_works: true,
            shared: std::array::from_fn(|who| who),
            meetings: [meeting; CROWD],
            can_search: true,
            moment: Moment::random(random, choices),
            lost: Vec::new(),
        };
        facts.place(random);
        facts.settle(random, keys);
        facts.talk(random, choices);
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
    pub fn change(&mut self, random: &mut Random, choices: &Choices, keys: [ReferenceKey; CROWD]) {
        for somebody in &mut self.crowd {
            if once_in(random, 4) {
                *somebody = Somebody::random(random, choices);
            }
        }
        if once_in(random, 3) {
            self.place(random);
        }
        self.speaker = once_in(random, 4).then(|| random.below(CROWD as u32) as usize);
        self.menu_works = !once_in(random, 4);
        self.can_search = !once_in(random, 4);
        self.settle(random, keys);
        self.talk(random, choices);
    }

    /// Lets the player talk with somebody, most often in a scene.
    fn talk(&mut self, random: &mut Random, choices: &Choices) {
        let who = 1 + random.below(CROWD as u32 - 1) as usize;
        self.moment = Moment::random(random, choices).with(who, random);
        if once_in(random, 3) {
            self.speaker = Some(who);
            let scene = pick(random, &choices.talks);
            let scene = InScene { scene, is_paused: once_in(random, 4), is_chat: false };
            self.crowd[who].person.scene = Some(scene);
            self.crowd[0].person.scene = (!once_in(random, 6)).then_some(scene);
        }
        self.lost.clear();
        for somebody in &self.crowd {
            if let Some(scene) = somebody.person.scene
                && once_in(random, 6)
            {
                self.lost.push(scene.scene);
            }
        }
    }

    /// Lets some have meetings with each other, and ways that lead to where somebody is, or was.
    fn settle(&mut self, random: &mut Random, keys: [ReferenceKey; CROWD]) {
        for who in 0..CROWD {
            // The game finds people by where they are, so nobody is where another one is.
            self.crowd[who].person.position.x = 1000.0 * who as f32;
            self.crowd[who].person.faces = once_in(random, 2).then(|| keys[random.below(CROWD as u32) as usize]);
            let other = random.below(CROWD as u32) as usize;
            let (first, second) = if once_in(random, 2) { (who, other) } else { (other, who) };
            self.meetings[who] = Meeting { first: keys[first], second: keys[second], has_scene: once_in(random, 2) };
            self.shared[who] = who;
        }
        for who in 1..CROWD {
            let other = random.below(who as u32) as usize;
            if self.shared[other] == other && self.crowd[other].person.package.is_some() && once_in(random, 3) {
                self.shared[who] = other;
                self.meetings[other].second = keys[who];
                self.meetings[other].first = keys[other];
                self.crowd[who].person.package = self.crowd[other].person.package;
                self.crowd[who].person.waits_to_talk = self.crowd[other].person.waits_to_talk;
                self.crowd[who].flags = self.crowd[other].flags;
                self.crowd[who].reach = self.crowd[other].reach;
            }
        }
        for somebody in &mut self.crowd {
            somebody.person.waits_to_talk &= somebody.person.running().is_some();
        }
        for who in 0..CROWD {
            let (target, other) = (self.crowd[who].target, self.meetings[who].second);
            let other = target.or_else(|| keys.iter().position(|key| *key == other)).unwrap_or(0);
            let step = pick(random, &[0.0, 99.0, 101.0]);
            self.crowd[who].way.goal = self.crowd[other].person.position + Vec3::new(0.0, step, 0.0);
        }
    }
}

impl Street<'_> {
    /// Takes over what has changed. What somebody says goes on.
    pub fn take(&mut self, facts: &Facts) {
        self.crowd.clone_from(&facts.crowd);
        self.distances = facts.distances;
        self.speaker = facts.speaker;
        self.menu_works = facts.menu_works;
        (self.shared, self.meetings, self.can_search) = (facts.shared, facts.meetings, facts.can_search);
        (self.moment, self.can_skip) = (facts.moment, false);
        self.lost.clone_from(&facts.lost);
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
        let somebody = &mut self.crowd[who];
        let person = &mut somebody.person;
        // The game only writes these into its memory, where the test looks for them.
        match deed {
            Deed::HoldScene { waits } => {
                person.scene.as_mut().unwrap().is_paused = waits;
                return;
            }
            Deed::EndScene => {
                somebody.scene_ends = true;
                return;
            }
            Deed::LookAroundSoon => {
                somebody.looks_around = true;
                return;
            }
            Deed::StopKeepingPackage => {
                self.is_kept_to_package = false;
                return;
            }
            Deed::ForgetKeptScene => {
                self.has_kept_scene = false;
                return;
            }
            Deed::AllowSkipping => {
                self.can_skip = true;
                return;
            }
            _ => self.notes.push(Note::Did(who, deed)),
        }
        match deed {
            Deed::StopTalking => (person.is_talking, person.has_line) = (false, false),
            Deed::StandStill => person.is_moving = false,
            _ => {}
        }
    }

    /// The player walks away from a scene, unless it does not let them.
    pub fn walks_away(&mut self, scene: Link<Scene>) {
        self.notes.push(Note::WalksAway(scene));
        self.lost.retain(|lost| *lost != scene);
        if !holds_player(self, scene) {
            self.lost.push(scene);
        }
    }

    pub fn joins(&mut self, who: usize, scene: Link<Scene>) {
        self.notes.push(Note::JoinsScene(who, scene));
        self.crowd[who].person.scene = self.crowd[0].person.scene;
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
        listener: Option<ReferenceKey>,
        is_activated: bool,
    ) -> Option<Link<Answer>> {
        self.notes.push(Note::Asks(subject, self.who(speaker), listener.map(|listener| self.who(listener))));
        let listener = listener.unwrap_or(speaker);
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
        if deed != Deed::ReleaseMarker || self.crowd[who].target.is_some() {
            self.did(who, deed);
        }
        if let Deed::SayByOrder { answer, .. } = deed {
            self.speaks(who, answer);
        }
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

impl Meetings for Street<'_> {
    fn attended(&self, who: ReferenceKey) -> Option<Attended> {
        let who = self.who(who);
        let person = &self.crowd[who].person;
        let is_interruption = person.interruption == Some(Kind::InGameDialogue);
        if !is_interruption && person.package != Some(Kind::InGameDialogue) {
            return None;
        }
        // An interruption is never shared, and nobody has one for every day.
        let meeting = self.meetings[if is_interruption { who } else { self.shared[who] }];
        let first = self.who(meeting.first);
        let has_package = self.crowd[first].person.package.is_some();
        let is_kept_by_first = !is_interruption && has_package && self.shared[first] == self.shared[who];
        Some(Attended { meeting, is_interruption, is_kept_by_first })
    }

    fn has_routine(&self, who: ReferenceKey) -> bool {
        self.crowd[self.who(who)].has_routine
    }

    fn manner(&self, who: ReferenceKey) -> Option<Manner> {
        let who = self.who(who);
        let person = &self.crowd[who].person;
        person.package.map(|_| self.crowd[who].manner())
    }

    fn invite(&mut self, who: ReferenceKey, invitation: &Invitation) {
        self.notes.push(Note::Invites(self.who(who), *invitation));
    }

    fn join(&mut self, meeting: &Meeting) {
        let meeting = Meeting { has_scene: true, ..*meeting };
        self.notes.push(Note::Joins(meeting));
    }

    fn give_up_on(&mut self, who: ReferenceKey, target: ReferenceKey) {
        self.notes.push(Note::GivesUp(self.who(who), self.who(target)));
    }
}

impl Somebody {
    /// How they behave in their package.
    pub fn manner(&self) -> Manner {
        Manner {
            flags: Flags::from_bits_retain(self.package_flags()),
            speed: Speed::from_number((self.flags >> 24 & 3) as u8),
            behavior: Behavior::from_bits_retain((self.flags >> 3) as u16),
        }
    }

    /// What the package says, with the flag for who waits.
    pub fn package_flags(&self) -> u32 {
        const WAITS: u32 = 1 << 5;

        if self.person.waits_to_talk { self.flags | WAITS } else { self.flags & !WAITS }
    }
}

impl Walkers for Street<'_> {
    fn way(&self, who: ReferenceKey) -> Way {
        self.crowd[self.who(who)].way
    }

    fn go_to(&mut self, who: ReferenceKey, other: ReferenceKey, distance: f32) {
        self.notes.push(Note::Goes(self.who(who), self.who(other), distance));
    }
}

/// Which of the two places of the test an area stands for, by its radius.
pub fn place_of(area: &Area) -> usize {
    let Area::Around(around) = area else { panic!("another area") };
    around.radius as usize / 1000
}

impl Places for Street<'_> {
    fn is_in(&self, who: ReferenceKey, area: &Area) -> bool {
        self.crowd[self.who(who)].places[place_of(area)]
    }

    fn go_into(&mut self, who: ReferenceKey, area: &Area, other: ReferenceKey) {
        assert_eq!(self.who(other), 0);
        self.notes.push(Note::GoesInto(self.who(who), place_of(area)));
    }

    fn can_search_way(&mut self) -> bool {
        self.can_search
    }
}
