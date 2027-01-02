use std::ops::ControlFlow;

use f4_forms::{FormId, Link};
use f4_save::{FormNumbers, Reader, Writer};

use super::{
    BadFollowUp, Event, EventKind, Events, FollowUp, Hit, LONGEST_CHAIN, Listeners, Reply, Strike, StrikeFlags,
};

const SWAM: EventKind = EventKind::PlayerSwam;
const LOADED: EventKind = EventKind::GameLoaded;

/// Sends one event and gives who was told of what, in this order. `act` is what listeners do.
fn told(
    listeners: &mut Listeners<char>,
    event: Event,
    mut act: impl FnMut(char, &Event, &mut Reply<char>) -> ControlFlow<()>,
) -> Vec<(char, EventKind)> {
    let mut events = Events::default();
    events.send(event);
    let mut told = Vec::new();
    events.deliver(listeners, |listener, event, reply| {
        told.push((listener, event.kind()));
        act(listener, event, reply)
    });
    assert!(events.is_empty());
    told
}

fn nothing(_: char, _: &Event, _: &mut Reply<char>) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn with(kinds: &[EventKind], names: &str) -> Listeners<char> {
    let mut listeners = Listeners::default();
    for &kind in kinds {
        names.chars().for_each(|name| listeners.join(kind, name));
    }
    listeners
}

#[test]
fn each_kind_is_in_its_place() {
    assert!(EventKind::ALL.into_iter().enumerate().all(|(place, kind)| kind as usize == place));
}

#[test]
fn the_last_one_takes_the_place_of_who_leaves() {
    let mut listeners = with(&[SWAM], "abcd");
    listeners.join(SWAM, 'b');
    listeners.leave(SWAM, 'a');
    assert_eq!(listeners.of(SWAM), ['d', 'b', 'c']);
    assert_eq!(listeners.of(LOADED), []);
    assert_eq!(told(&mut listeners, Event::PlayerSwam, nothing), ['d', 'b', 'c'].map(|name| (name, SWAM)));
}

#[test]
fn what_follows_is_told_before_the_next_listener() {
    let mut listeners = with(&[SWAM, LOADED], "ab");
    let order = told(&mut listeners, Event::PlayerSwam, |listener, event, reply| {
        if listener == 'a' && event.kind() == SWAM {
            reply.send(Event::GameLoaded);
        }
        ControlFlow::Continue(())
    });
    assert_eq!(order, [('a', SWAM), ('a', LOADED), ('b', LOADED), ('b', SWAM)]);
}

#[test]
fn who_joins_meanwhile_is_told_the_next_time() {
    let mut listeners = with(&[SWAM], "ab");
    let order = told(&mut listeners, Event::PlayerSwam, |listener, _, reply| {
        if listener == 'a' {
            reply.join(SWAM, 'c');
            reply.leave(SWAM, 'b');
        }
        ControlFlow::Continue(())
    });
    assert_eq!(order, [('a', SWAM)]);
    assert_eq!(told(&mut listeners, Event::PlayerSwam, nothing), [('a', SWAM), ('c', SWAM)]);
}

#[test]
fn a_listener_can_keep_an_event() {
    let mut listeners = with(&[SWAM], "ab");
    assert_eq!(told(&mut listeners, Event::PlayerSwam, |_, _, _| ControlFlow::Break(())), [('a', SWAM)]);
}

#[test]
fn what_another_part_of_the_game_sent_can_be_moved_into_the_reply() {
    let mut listeners = with(&[SWAM, LOADED], "a");
    let order = told(&mut listeners, Event::PlayerSwam, |_, event, reply| {
        let mut of_engine = Events::default();
        if event.kind() == SWAM {
            of_engine.send(Event::GameLoaded);
        }
        reply.send_all(&mut of_engine);
        assert!(of_engine.is_empty());
        ControlFlow::Continue(())
    });
    assert_eq!(order, [('a', SWAM), ('a', LOADED)]);
}

/// The original ends with a crash here.
#[test]
fn an_endless_answer_waits_for_the_next_time() {
    let mut listeners = with(&[SWAM], "a");
    let mut events = Events::default();
    events.send(Event::PlayerSwam);
    for _ in 0..2 {
        let mut count = 0;
        events.deliver(&mut listeners, |_, _, reply| {
            count += 1;
            reply.send(Event::PlayerSwam);
            ControlFlow::Continue(())
        });
        assert_eq!(count, LONGEST_CHAIN);
        assert!(!events.is_empty());
    }
}

#[test]
fn bare_hands_are_a_weapon_that_nothing_flies_from() {
    let [weapon, hands, bullet] = [1, 2, 3].map(FormId);
    let strike = Strike {
        weapon: None,
        object: None,
        flags: StrikeFlags::POWER,
        health_damage: 1.0,
        limb_damage: 0.0,
        limb: -1,
        sneak_bonus: 1.0,
    };
    let hit = |strike| Hit::in_fight(None, None, Some(Link::new(hands)), Some(Link::new(bullet)), None, strike);
    let with_hands = hit(strike);
    assert_eq!((with_hands.source, with_hands.projectile), (Some(Link::new(hands)), None));
    let with_gun = hit(Strike { weapon: Some(Link::new(weapon)), ..strike });
    assert_eq!((with_gun.source, with_gun.projectile), (Some(Link::new(weapon)), Some(Link::new(bullet))));
}

fn read(data: &[u8]) -> Result<FollowUp, BadFollowUp> {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, 68);
    let read = FollowUp::read(&mut reader)?;
    reader.finish()?;
    Ok(read)
}

#[test]
fn a_follow_up_in_a_save_begins_with_its_name() {
    let stage = FollowUp::QuestStage { quest: Link::new(FormId(0x1234)), stage: 0x0201, entry: 3 };
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    stage.write(&mut writer);
    assert_eq!(writer.finish(), *b"\x0a\0\0\0QuestStage\x40\x12\x34\x01\x02\x03");
    assert_eq!(read(b"\x0a\0\0\0questSTAGE\x40\x12\x34\x01\x02\x03").unwrap(), stage);
    assert_eq!(read(b"\x0b\0\0\0TopicInfo\0x").unwrap(), FollowUp::Line);
}

#[test]
fn what_is_no_follow_up_is_an_error() {
    for data in [&b"\0\0\0\0"[..], b"\x05\0\0\0Topic", b"\x0a\0\0\0TopicInfos"] {
        assert!(matches!(read(data), Err(BadFollowUp::Unknown(_))), "{data:?}");
    }
    for data in [&b"\x09\0\0"[..], b"\xff\xff\xff\xffTopicInfo", b"\x0c\0\0\0SceneResults\x40\x12"] {
        assert!(matches!(read(data), Err(BadFollowUp::Data(_))), "{data:?}");
    }
}
