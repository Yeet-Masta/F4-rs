//! Worked by hand, without the game. `crates/f4-oracle/tests/conversation` compares all of it with the original.

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    answer::Answer,
    load_order::{Plugin, Slot},
    scene::Scene,
};
use f4_save::actor::Attention;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    Around, Deed, InScene, Intent, People, Person, Rest, Seat, Stage, Subject, TalkSettings, Talks,
    greeting::{Menu, is_player_free},
    occasions,
    partners::Chats,
    with_player::{AtMenu, Bounds, Listening, Scenes, Voice},
};
use crate::{
    conversation::{
        Chat,
        meeting::{Walkers, Way},
    },
    detection::Priority,
    life::LifeState,
    packages::rules::{flags::Behavior, kind::Kind},
};

const TALK: FormId = FormId(0x10);
/// Two scenes that are made from each other, as no editor allows.
const CIRCLE: [u32; 2] = [0x11, 0x12];
const HELLO: u32 = 0x13;

fn record(tag: [u8; 4], id: u32, fields: &[(&[u8; 4], &[u32])]) -> Vec<u8> {
    let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
    let field = |&(tag, contents): &(&[u8; 4], &[u32])| {
        [&tag[..], &(contents.len() as u16 * 4).to_le_bytes(), &numbers(contents)].concat()
    };
    let data: Vec<u8> = fields.iter().flat_map(field).collect();
    [&tag[..], &numbers(&[data.len() as u32, 0, id, 0, 131]), &data].concat()
}

fn forms() -> Forms {
    let [one, other] = CIRCLE;
    let records = [
        record(*b"TES4", 0, &[]),
        // The player takes part in the first one.
        record(*b"SCEN", TALK.0, &[(b"FNAM", &[0x20])]),
        record(*b"SCEN", one, &[(b"TNAM", &[other])]),
        record(*b"SCEN", other, &[(b"TNAM", &[one])]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

/// Somebody who stands there and has nothing to do.
fn idle() -> Person {
    Person {
        position: Vec3::ZERO,
        is_indoors: Some(false),
        has_model: true,
        is_visible: true,
        attention: Attention::High,
        is_essential: false,
        is_ghost: false,
        has_head: true,
        is_gone: false,
        life: LifeState::Alive,
        is_knocked_out: false,
        can_speak: true,
        is_taciturn: false,
        is_invisible: false,
        rest: Rest::Stands,
        seat: None,
        is_mounted: false,
        swims: false,
        is_moving: false,
        can_move: true,
        can_turn: true,
        turns_to_target: true,
        has_weapon_out: false,
        is_in_combat: false,
        is_fighting: false,
        is_fleeing: false,
        is_trespassing: false,
        is_guard: false,
        is_companion: false,
        is_in_command_mode: false,
        has_commander: false,
        is_talking: false,
        has_line: false,
        has_order_to_speak: false,
        has_sound: false,
        has_subtitle: false,
        scene: None,
        package: Some(Kind::Custom),
        interruption: None,
        waits_to_talk: false,
        faces: None,
        is_attentive: false,
        is_after_player: false,
        leaves_out: Behavior::empty(),
        race_speaks: true,
        speaks_in_combat: false,
        race_chatter: [0.0; 2],
        own_chatter: [0.0; 2],
        usual_chatter: [0.0; 2],
        opening: None,
    }
}

/// The player and two others, and what they did.
struct Street {
    keys: [ReferenceKey; 3],
    people: [Option<Person>; 3],
    /// How far everybody is from everybody, in game units.
    distance: f32,
    dice: Random,
    said: Vec<(ReferenceKey, Tag)>,
    deeds: Vec<Deed>,
    asked: Vec<[ReferenceKey; 2]>,
    opened: Vec<ReferenceKey>,
    ended: Vec<ReferenceKey>,
    /// How many times the menu was closed.
    closed: u32,
    lost: Vec<Link<Scene>>,
    menu: AtMenu,
    listening: Listening,
}

impl Street {
    fn new() -> Self {
        let mut keys: SlotMap<ReferenceKey, ()> = SlotMap::with_key();
        Self {
            keys: std::array::from_fn(|_| keys.insert(())),
            people: [Some(idle()); 3],
            distance: 100.0,
            dice: Random::new(1),
            said: Vec::new(),
            deeds: Vec::new(),
            asked: Vec::new(),
            opened: Vec::new(),
            ended: Vec::new(),
            closed: 0,
            lost: Vec::new(),
            menu: AtMenu::default(),
            listening: Listening::default(),
        }
    }

    /// What is remembered of the three, who are all near.
    fn talks(&mut self, settings: &TalkSettings) -> Talks {
        let mut talks = Talks::default();
        for who in self.keys {
            talks.begin(who);
            talks.come_near(who, &mut self.dice, settings);
        }
        talks
    }
}

impl People for Street {
    fn person(&self, who: ReferenceKey) -> Option<Person> {
        self.people[self.keys.iter().position(|key| *key == who)?]
    }

    fn distance_squared(&self, _: ReferenceKey, _: ReferenceKey) -> f32 {
        self.distance * self.distance
    }

    fn has_noticed(&mut self, _: ReferenceKey, _: ReferenceKey, _: Priority) -> bool {
        true
    }

    fn sees(&mut self, _: ReferenceKey, _: ReferenceKey, _: bool, _: Priority) -> bool {
        true
    }

    fn answer(
        &mut self,
        subject: Subject,
        speaker: ReferenceKey,
        _: Option<ReferenceKey>,
        _: bool,
    ) -> Option<Link<Answer>> {
        // Everybody but the player has a hello.
        (subject == Subject::Occasion(occasions::HELLO) && speaker != self.keys[0]).then(|| Link::new(FormId(HELLO)))
    }

    fn say(&mut self, who: ReferenceKey, answer: Link<Answer>) {
        assert_eq!(answer.id, FormId(HELLO));
        self.said.push((who, occasions::HELLO));
    }

    fn say_on(&mut self, who: ReferenceKey, occasion: Tag, _: Option<ReferenceKey>) -> bool {
        self.said.push((who, occasion));
        true
    }

    fn random(&mut self) -> &mut Random {
        &mut self.dice
    }

    fn act(&mut self, _: ReferenceKey, deed: Deed) {
        self.deeds.push(deed);
    }
}

impl Chats for Street {
    fn is_in_area_of(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }

    fn request(&mut self, first: ReferenceKey, second: ReferenceKey) -> Chat {
        self.asked.push([first, second]);
        Chat(self.asked.len() as u32)
    }
}

impl Menu for Street {
    fn open(&mut self, who: ReferenceKey, _: bool, _: Option<Link<Answer>>, _: bool) -> bool {
        self.opened.push(who);
        true
    }

    fn close(&mut self) {
        self.closed += 1;
    }

    fn speaker(&self) -> Option<ReferenceKey> {
        None
    }
}

impl Walkers for Street {
    fn way(&self, _: ReferenceKey) -> Way {
        Way { is_walking: false, has_arrived: true, has_failed: false, goal: Vec3::ZERO }
    }

    fn go_to(&mut self, _: ReferenceKey, _: ReferenceKey, _: f32) {}
}

impl Scenes for Street {
    fn bounds(&self, scene: Link<Scene>) -> Bounds {
        Bounds { has_lost_player: self.lost.contains(&scene), ..Bounds::default() }
    }

    fn listening(&self) -> Listening {
        self.listening
    }

    fn distance_to_middle(&self) -> f32 {
        self.distance * self.distance
    }

    fn at_menu(&mut self) -> &mut AtMenu {
        &mut self.menu
    }

    fn find_middle(&mut self) {}

    fn offer_choice(&mut self, _: Link<Scene>, _: bool) -> bool {
        false
    }

    fn allow_skipping(&mut self) {}

    fn walk_away(&mut self, scene: Link<Scene>) {
        self.lost.push(scene);
    }

    fn end_talk(&mut self, who: ReferenceKey, _: Option<Link<Scene>>) {
        self.ended.push(who);
    }

    fn join(&mut self, _: ReferenceKey, _: Link<Scene>) {}
}

/// Lets something happen on a street in a frame of so many seconds.
fn on<R>(street: &mut Street, seconds: f32, action: impl FnOnce(&mut Stage<'_, Street>) -> R) -> R {
    let (forms, settings) = (forms(), TalkSettings::default());
    let around = Around { player: street.keys[0], seconds, ..Around::default() };
    action(&mut Stage { forms: &forms, settings: &settings, around, people: street })
}

#[test]
fn somebody_greets_who_comes_near_and_then_waits() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    street.distance = 151.0;
    talks.begin_frame();
    on(&mut street, 1.0, |stage| talks.look_for_words(stage, who));
    assert!(street.said.is_empty(), "the player is too far away");

    street.distance = 150.0;
    talks.begin_frame();
    on(&mut street, 1.0, |stage| talks.look_for_words(stage, who));
    assert_eq!(street.said, [(who, occasions::HELLO)]);
    assert!(talks.get(who).unwrap().greets_player);

    // What was said has no voice here, so nothing keeps them from greeting again but the time that they wait.
    talks.rest_from_greeting(who, &TalkSettings::default());
    talks.begin_frame();
    on(&mut street, 1.0, |stage| talks.look_for_words(stage, who));
    assert_eq!(street.said.len(), 1);
}

#[test]
fn others_keep_quiet_for_five_seconds() {
    let mut talks = Talks::default();
    talks.note_greeting();
    talks.pass_greeting_time(5.0);
    assert!(talks.is_greeting_player());
    talks.pass_greeting_time(0.1);
    assert!(!talks.is_greeting_player());
}

#[test]
fn who_is_gone_is_forgotten() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, other] = street.keys;
    talks.near_mut(who).unwrap().spoken_to = vec![other];
    talks.near_mut(other).unwrap().until_search = 0.0;
    on(&mut street, 1.0, |stage| talks.want_partner(stage, other));
    assert_eq!(talks.seekers(), [other]);

    talks.end(other);
    assert!(talks.get(other).is_none());
    assert!(talks.seekers().is_empty());
    assert!(talks.get(who).unwrap().near.as_ref().unwrap().spoken_to.is_empty());
}

#[test]
fn two_people_ask_for_a_chat() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [player, who, other] = street.keys;
    assert!(!on(&mut street, 1.0, |stage| talks.can_chat(stage, who, player, false)), "the player has a menu for that");

    talks.near_mut(who).unwrap().until_search = 0.0;
    on(&mut street, 1.0, |stage| {
        talks.want_partner(stage, who);
        talks.let_one_search(stage, &[player, who, other]);
    });
    assert_eq!(street.asked, [[who, other]]);
}

#[test]
fn templates_in_a_circle_end() {
    let mut street = Street::new();
    on(&mut street, 1.0, |stage| {
        let scene = stage.forms.get(Link::<Scene>::new(FormId(CIRCLE[0]))).unwrap();
        assert!(!stage.is_with_player(scene));
    });
}

#[test]
fn the_player_can_come_back_for_a_while() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    let scene = Link::new(TALK);
    street.people[1].as_mut().unwrap().scene = Some(InScene { scene, is_paused: false, is_chat: false });
    let frame = |street: &mut Street, talks: &mut Talks, seconds| {
        on(street, seconds, |stage| talks.go_on_with_player(stage, who, &Voice::default()));
    };

    // 250 game units are the limit.
    street.distance = 251.0;
    frame(&mut street, &mut talks, 1.0);
    assert_eq!(street.menu.until_shown, 25.0);

    // They come back with a weapon in their hands, and have to look at somebody for a second.
    street.distance = 250.0;
    street.people[0].as_mut().unwrap().has_weapon_out = true;
    street.listening.aims_at = Some(who);
    frame(&mut street, &mut talks, 1.0);
    assert_eq!((street.menu.until_shown, street.menu.heeding), (24.0, Some(1.0)));
    frame(&mut street, &mut talks, 1.0);
    assert!(street.opened.is_empty());
    frame(&mut street, &mut talks, 1.0);
    assert_eq!(street.opened, [who]);
    assert_eq!(street.said, [(who, occasions::NO_ANSWER)]);

    // Then they go for good.
    street.distance = 1_000.0;
    frame(&mut street, &mut talks, 23.0);
    assert_eq!(street.lost, [scene]);
    assert_eq!(street.ended, [who]);
    assert!(street.deeds.contains(&Deed::StopTalking));
}

#[test]
fn who_has_to_get_up_speaks_later() {
    /// How near the player has to be to speak to somebody.
    const REACH: f32 = 180.0;

    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    let seat = Seat { must_be_left: true, is_changing: false, is_workbench: false };
    let person = street.people[1].as_mut().unwrap();
    (person.rest, person.seat) = (Rest::Sits, Some(seat));
    assert!(!on(&mut street, 1.0, |stage| talks.speak_to_player(stage, who, None, true)));
    assert_eq!(street.deeds, [Deed::GetUp]);
    let intent = |talks: &Talks| talks.near(who).unwrap().intent;
    assert_eq!(intent(&talks), Some(Intent { is_forced: false, greeting: None }));

    // They sit for another frame, and then they stand.
    assert!(!on(&mut street, 1.0, |stage| talks.follow_intent(stage, who, false, REACH)));
    assert!(street.said.is_empty() && intent(&talks).is_some());
    street.people[1] = Some(idle());
    on(&mut street, 1.0, |stage| talks.follow_intent(stage, who, false, REACH));
    assert_eq!(street.said, [(who, occasions::HELLO)]);
    assert_eq!(intent(&talks), None);
}

#[test]
fn who_wanted_to_speak_forgets_it_when_the_player_goes() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    let wants = Some(Intent { is_forced: true, greeting: None });
    talks.near_mut(who).unwrap().intent = wants;
    // Who is just as far away as it may be is too far away.
    street.distance = 180.0;
    assert!(!on(&mut street, 1.0, |stage| talks.follow_intent(stage, who, false, 180.0)));
    assert!(street.said.is_empty());
    assert_eq!((talks.near(who).unwrap().intent, street.closed), (None, 1));

    // In a scene they have something else to say.
    street.distance = 100.0;
    street.people[1].as_mut().unwrap().scene =
        Some(InScene { scene: Link::new(TALK), is_paused: false, is_chat: false });
    talks.near_mut(who).unwrap().intent = wants;
    assert!(!on(&mut street, 1.0, |stage| talks.follow_intent(stage, who, false, 180.0)));
    assert!(street.said.is_empty());
    assert_eq!((talks.near(who).unwrap().intent, street.closed), (None, 1));
}

#[test]
fn the_last_speaker_opens_the_menu_when_their_time_is_up() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    let near = talks.near_mut(who).unwrap();
    (near.intent, near.minds_player) = (Some(Intent { is_forced: false, greeting: None }), 2.0);
    let mut follow = |street: &mut Street| on(street, 2.0, |stage| talks.follow_intent(stage, who, true, 180.0));
    street.people[1].as_mut().unwrap().is_talking = true;
    assert!(!follow(&mut street), "what they say goes on, and no menu is there");
    street.people[1].as_mut().unwrap().is_talking = false;
    assert!(follow(&mut street));
    assert!(street.opened.is_empty(), "no second is left, but none is missing either");
    assert!(follow(&mut street));
    assert_eq!(street.opened, [who]);
    assert!(!follow(&mut street), "there is nothing left to do");
}

#[test]
fn time_stands_still_for_who_is_busy() {
    let mut street = Street::new();
    let mut talks = street.talks(&TalkSettings::default());
    let [_, who, _] = street.keys;
    let near = talks.near_mut(who).unwrap();
    (near.until_greeting, near.until_search) = (5.0, 5.0);
    let mut pass = |street: &mut Street| {
        on(street, 2.0, |stage| {
            talks.pass_time_to_greeting(stage, who);
            talks.pass_search_time(stage, who);
        });
        let near = talks.near(who).unwrap();
        (near.until_greeting, near.until_search)
    };
    assert_eq!(pass(&mut street), (3.0, 3.0));
    let person = street.people[1].as_mut().unwrap();
    person.has_line = true;
    person.scene = Some(InScene { scene: Link::new(TALK), is_paused: false, is_chat: false });
    assert_eq!(pass(&mut street), (3.0, 3.0));
}

#[test]
fn a_guard_may_speak_to_somebody_who_is_alarmed() {
    let mut street = Street::new();
    let is_free = |street: &mut Street| {
        on(street, 1.0, |stage| {
            stage.around.is_crafting = true;
            is_player_free(stage)
        })
    };
    assert!(!is_free(&mut street));
    let player = street.people[0].as_mut().unwrap();
    (player.is_guard, player.package) = (true, Some(Kind::Alarm));
    assert!(is_free(&mut street));
}

#[test]
fn occasions_have_numbers() {
    assert_eq!(occasions::by_number(1), Some(occasions::SENT_TO_PLAYER));
    assert_eq!(occasions::number(occasions::HELLO), Some(0x58));
    assert_eq!(occasions::number(occasions::NO_ANSWER), Some(0x75));
    assert_eq!(occasions::by_number(125), None);
    assert_eq!(occasions::number(Tag(*b"NONE")), None);
}
