use f4_core::name::Name;
use f4_forms::{FormId, Link};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_script::{Handle, Request, Value};

use super::{Event, Labels, Stat, Statistics, Victim, Watcher};

/// The layout of today's saves.
const LAYOUT: u8 = 68;

fn script(class: &str) -> Watcher {
    Watcher { handle: Handle::Form(FormId(0x800)), class: Name::new(class) }
}

/// The classes of the scripts that were told, and how much the number was.
fn told(requests: &mut Vec<Request>) -> Vec<(Name, i32)> {
    requests
        .drain(..)
        .map(|request| match request {
            Request::Event(event) => match event.arguments[..] {
                [Value::Text(_), Value::Integer(value)] => (event.class.unwrap(), value),
                _ => panic!("{event:?}"),
            },
            _ => panic!("{request:?}"),
        })
        .collect()
}

#[test]
fn a_kill_counts_by_the_race() {
    let [human, synth, other] = [1, 2, 3].map(|number| Link::new(FormId(number)));
    let labels = Labels { human: Some(human), synth: Some(synth), ..Labels::default() };
    let (mut statistics, mut requests) = (Statistics::default(), Vec::new());
    for race in [&[human, other][..], &[synth], &[other], &[]] {
        let victim = Victim { race, keywords: &[], is_legendary: false, player_drank_nuka_cola: false };
        statistics.count(Event::Kill(victim), &labels, &mut requests);
    }
    let kills = [Stat::PeopleKilled, Stat::SynthsKilled, Stat::CreaturesKilled, Stat::LegendaryEnemiesKilled];
    assert_eq!(kills.map(|stat| statistics.get(stat)), [1, 1, 2, 0]);
}

#[test]
fn a_script_hears_once_that_there_is_enough() {
    let (mut statistics, mut requests) = (Statistics::default(), Vec::new());
    let (patient, eager) = (script("Patient"), script("Eager"));
    assert!(statistics.watch(patient, "caps found", 10, &mut requests));
    assert!(statistics.watch(eager, "Caps Found", 5, &mut requests));
    assert!(!statistics.watch(eager, "Caps Lost", 0, &mut requests));
    assert_eq!(told(&mut requests), []);

    statistics.change(Stat::CapsFound, 5, &mut requests);
    assert_eq!(told(&mut requests), [(eager.class, 5)]);
    statistics.change(Stat::CapsFound, 7, &mut requests);
    assert_eq!(told(&mut requests), [(patient.class, 12)]);
    statistics.change(Stat::CapsFound, 1, &mut requests);
    assert_eq!(told(&mut requests), []);

    assert!(statistics.watch(eager, "Caps Found", 13, &mut requests));
    assert_eq!(told(&mut requests), [(eager.class, 13)]);
}

#[test]
fn a_save_has_name_group_and_value() {
    let mut forms = FormNumbers::default();
    let mut statistics = Statistics::default();
    statistics.set(Stat::LocationsDiscovered, -2);
    let mut writer = Writer::new(&mut forms);
    PartContents::Statistics(statistics.saved()).write(&mut writer);
    let data = writer.finish();
    assert!(
        data.starts_with(b"\x63\0\0\0\x14\0Locations Discovered\0\xfe\xff\xff\xff\x10\0Dungeons Cleared\0\0\0\0\0")
    );
    assert!(data.ends_with(b"\x1b\0Nuka World Creatures Killed\x07\0\0\0\0"));
}

#[test]
fn what_is_not_known_is_not_loaded() {
    let data = b"\x02\0\0\0\x07\0Unknown\x07\x01\0\0\0\x0a\0caps FOUND\0\x09\0\0\0";
    let forms = FormNumbers::default();
    let mut statistics = Statistics::default();
    let read = |data| PartContents::read(Part::Statistics, Reader::new(data, &forms, LAYOUT));
    let PartContents::Statistics(saved) = read(data).unwrap() else { panic!("another part") };
    statistics.load(&saved);
    assert_eq!(statistics.numbers().len(), Stat::ALL.len());
    assert_eq!(statistics.get(Stat::CapsFound), 9);

    assert!(read(&data[..data.len() - 1]).is_err());
}

#[test]
fn others_wait_no_longer_if_a_script_is_gone() {
    let (mut statistics, mut requests) = (Statistics::default(), Vec::new());
    let (here, gone) = (script("Here"), script("Gone"));
    for (watcher, stat) in [(here, "Murders"), (gone, "Murders"), (here, "Assaults")] {
        assert!(statistics.watch(watcher, stat, 1, &mut requests));
    }
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    statistics.save_watches(&mut writer, |watcher| if watcher == here { 7 } else { 8 });
    let data = writer.finish();

    let load = |statistics: &mut Statistics, data: &[u8]| {
        statistics.forget_watches();
        let find = |number| (number == 7).then_some(here);
        statistics.load_watches(&mut Reader::new(data, &forms, LAYOUT), 17, find)
    };
    assert_eq!(load(&mut statistics, &data).unwrap(), [8]);
    statistics.change(Stat::Murders, 1, &mut requests);
    statistics.change(Stat::Assaults, 1, &mut requests);
    assert_eq!(told(&mut requests), [(here.class, 1)]);

    assert!(load(&mut statistics, &data[..data.len() - 1]).is_err());
    assert!(load(&mut statistics, &[0xff; 12]).is_err());
}

#[test]
fn the_pip_boy_hides_factions_without_quests() {
    let mut statistics = Statistics::default();
    let is_shown = |statistics: &Statistics, stat: Stat| statistics.numbers()[stat as usize].is_shown();
    assert!(is_shown(&statistics, Stat::QuestsCompleted));
    assert!(!is_shown(&statistics, Stat::RRQuestsCompleted));
    assert!(!is_shown(&statistics, Stat::Happiness));
    statistics.set(Stat::RRQuestsCompleted, 1);
    assert!(is_shown(&statistics, Stat::RRQuestsCompleted));
}
