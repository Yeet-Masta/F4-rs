use std::sync::Arc;

use f4_forms::FormId;
use f4_world::{Reference, ReferenceKey, References};
use glam::Vec3;

use super::{Asker, Limits, Purpose, Request, Rules, Settlement, opening};

const WORLD: FormId = FormId(0x3c);
const RAIDERS: FormId = FormId(0x10);
const VASSALS: FormId = FormId(0x11);

/// Settlements in a row, each so far from the one before, and somebody who lives in none.
fn settlements(distances: &[f32]) -> (Vec<Settlement>, ReferenceKey) {
    let mut references = References::default();
    let mut add = |id| references.add(Reference::object(FormId(id))).unwrap();
    let mut x = 0.0;
    let of = |(number, distance): (u32, &f32)| {
        x += distance;
        Settlement {
            workbench: add(number),
            location: Some(FormId(number + 100)),
            name: format!("Place {number}").into(),
            keywords: Vec::new(),
            is_owned: true,
            is_supplied: false,
            is_reserved: false,
            people: 5,
            worlds: vec![WORLD],
            position: Vec3::new(x, 0.0, 0.0),
        }
    };
    let settlements = (1..).zip(distances).map(of).collect();
    (settlements, add(1_000))
}

fn asker(key: ReferenceKey, home: Option<u32>) -> Asker {
    Asker { key, name: "Sturges".into(), home: home.map(FormId), is_workbench: false }
}

fn offered(request: &Request, settlements: &[Settlement]) -> Vec<u32> {
    let limits = Limits { raiders: Some(RAIDERS), vassals: Some(VASSALS), ..Limits::default() };
    request.destinations(settlements, &Rules::default(), &limits).map(|(_, location)| location.0).collect()
}

#[test]
fn supply_lines_lead_to_new_places() {
    let (mut all, key) = settlements(&[0.0, 1.0, 1.0, 1.0]);
    all[1].is_supplied = true;
    all[3].is_owned = false;
    let request = |purpose| Request { asker: Some(asker(key, Some(101))), purpose, ..Request::default() };
    assert_eq!(offered(&request(Purpose::Caravan), &all), [103]);
    assert_eq!(offered(&request(Purpose::Home), &all), [102, 103]);
    assert_eq!(offered(&request(Purpose::Other), &all), [101, 102, 103]);
}

#[test]
fn nobody_moves_to_a_full_settlement() {
    let (mut all, _) = settlements(&[0.0]);
    let request = Request { purpose: Purpose::Home, ..Request::default() };
    let limits = Limits { charisma: 3.0, ..Limits::default() };
    // Ten and one for each point of charisma.
    for (people, is_full) in [(12, false), (13, true)] {
        all[0].people = people;
        assert_eq!(request.is_disabled(&all[0], &Rules::default(), &limits), is_full);
    }
    let caravan = Request { purpose: Purpose::Caravan, ..Request::default() };
    assert!(!caravan.is_disabled(&all[0], &Rules::default(), &limits));
}

#[test]
fn raiders_take_what_is_near() {
    let (mut all, _) = settlements(&[0.0, 49_999.0, 50_000.0, 1.0]);
    all[0].keywords = vec![RAIDERS];
    all[3].keywords = vec![VASSALS];
    let request = Request { only_for_raiders: true, ..Request::default() };
    assert_eq!(offered(&request, &all), [101, 102, 104]);
    all[1].worlds = vec![FormId(0x4000)];
    assert_eq!(offered(&request, &all), [101, 104]);
}

#[test]
fn a_lonely_workbench_has_nowhere_to_go() {
    let (all, _) = settlements(&[0.0, 60_000.0, 10.0]);
    let count = |place: usize| {
        let asker = Asker { is_workbench: true, ..asker(all[place].workbench, None) };
        Request { asker: Some(asker), ..Request::default() }.count(&all, &Rules::default(), &Limits::default())
    };
    assert_eq!([count(0), count(1)], [0, 3]);
}

#[test]
fn it_opens_once_and_for_the_living() {
    assert_eq!(
        [(false, false), (true, false), (false, true)].map(|(dead, open)| opening(dead, open).is_some()),
        [true, false, false]
    );
    assert_eq!(Request::default().question, Arc::from(""));
}
