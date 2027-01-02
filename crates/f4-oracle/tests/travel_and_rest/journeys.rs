//! The player is put elsewhere: every deed, in the same order.

use f4_gameplay::player::travel::{Deed, Travel, TravelSettings};
use f4_oracle::game::game;
use glam::Vec3;

use crate::{
    carrier::{Did, Ours},
    original::{Address, Choices, begin, get, is_complete, part},
    scene::{Scene, number},
    stand_ins::{self, done, flag, get_request, handle, make, place},
};

/// What the port has of a made-up player.
fn travel(scene: &Scene) -> Travel {
    let mut travel = Travel::default();
    (travel.jail, travel.last_mount) = (scene.jail, scene.last_mount.map(crate::scene::key));
    if let Some(request) = &scene.queued {
        travel.request(request.clone());
    }
    travel.set_requested_in_air(scene.after_start.clone());
    let saves = TravelSettings { saves: true, ..TravelSettings::default() };
    if scene.saves_at_door {
        travel.save_at_door(&saves, false);
    }
    travel
}

/// Leaves out what shows only in memory, or has a test of its own, and how far the model is tilted.
fn comparable(did: Vec<Did>) -> (Vec<Did>, Vec<f32>) {
    let mut tilts = Vec::new();
    let did = did.into_iter().filter_map(|did| match did {
        Did::Deed(Deed::Tilt(angle)) => {
            tilts.push(angle);
            Some(Deed::Tilt(0.0).into())
        }
        Did::Deed(Deed::EndRest | Deed::EndChatter | Deed::SpreadOut) => None,
        did => Some(did),
    });
    (did.collect(), tilts)
}

/// What the original calculates with another sine.
fn round(did: &Did) -> Did {
    /// A sine has other last digits.
    const DIGITS: f32 = 1e4;
    let rounded = |vector: Vec3| (vector * 16.0).round() / 16.0;
    match *did {
        Did::Deed(Deed::Listen { from, ahead }) => {
            Deed::Listen { from, ahead: (ahead * DIGITS).round() / DIGITS + 0.0 }.into()
        }
        Did::Deed(Deed::Bring { who, position, heading }) => {
            Deed::Bring { who, position: rounded(position), heading }.into()
        }
        ref did => did.clone(),
    }
}

/// Compares everything that has happened in one journey.
fn compare(round_number: u32, scene: &Scene, me: Address, has_moved: [bool; 2], ours: Ours<'_>, travel: &Travel) {
    let (theirs, turns) = done();
    let did_end_rest = ours.did.contains(&Deed::EndRest.into());
    let did_end_chatter = ours.did.contains(&Deed::EndChatter.into());
    let (did, tilts) = comparable(ours.did);
    let rounded = [&did, &theirs].map(|did| did.iter().map(round).collect::<Vec<_>>());
    if rounded[0] != rounded[1] {
        let first = rounded[0].iter().zip(&rounded[1]).take_while(|(ours, theirs)| ours == theirs).count();
        let from = first.saturating_sub(3);
        let [ours, theirs] = rounded.each_ref().map(|did| &did[from..did.len().min(first + 4)]);
        panic!("journey {round_number}, deed {first}:\n  ours {ours:?}\n  theirs {theirs:?}\n{scene:?}");
    }
    assert_eq!(tilts.len(), turns.len());
    for (angle, [sine, cosine]) in tilts.into_iter().zip(turns) {
        assert!(
            (angle.sin() - sine).abs() < 1e-5 && (angle.cos() - cosine).abs() < 1e-5,
            "journey {round_number}: {angle} {sine} {cosine}"
        );
    }
    assert_eq!(has_moved[0], has_moved[1], "journey {round_number}");
    assert_eq!(travel.requested(), get_request(part(me, place::QUEUED)).as_ref(), "journey {round_number}");
    let in_air = get_request(part(me, place::AFTER_START));
    assert_eq!(travel.requested_in_air(), in_air.as_ref(), "journey {round_number}");
    assert_eq!(travel.outside.to_array(), get::<[f32; 3]>(me, place::OUTSIDE), "journey {round_number}");
    assert_eq!(handle(travel.last_mount.map(number)), get::<u32>(me, place::LAST_MOUNT), "journey {round_number}");
    assert_eq!(travel.jail.is_some(), flag(me, place::IS_JAILED), "journey {round_number}");
    assert_eq!(travel.is_moving(), flag(me, place::MOVES), "journey {round_number}");
    assert_eq!(travel.is_traveling(), flag(me, place::TRAVELS), "journey {round_number}");
    assert_eq!(travel.will_save_at_door(), flag(me, place::SAVES_AT_DOOR), "journey {round_number}");
    assert_eq!(did_end_chatter, !flag(me, place::CHATTERS), "journey {round_number}");
    if did_end_rest {
        assert_eq!((get::<u32>(me, place::REST), flag(me, place::SLEEPS)), (0, false), "journey {round_number}");
    }
}

/// Everything that goes on from the request to the arrival, 20,000 times, by map, door, script and jail, with and without
/// a model, on foot and on something that flies.
#[test]
#[ignore = "needs the game in private/"]
fn the_player_is_put_elsewhere_in_the_same_way() {
    const HANDLE_REQUEST: usize = 0x1_40e9_ac60;
    let mut game = game();
    let _replaced = stand_ins::prepare(&mut game);
    let mut choices = Choices::new(58);
    let mut seen = std::collections::HashMap::<String, u32>::new();
    for round in 0..20_000 {
        begin();
        let scene = Scene::any(&mut choices);
        let waits = if choices.one_in(400) { choices.0.below(3) } else { 0 };
        let me = make(&game, &scene, waits);
        // SAFETY: the signature is that of the original, and everything that it asks is there.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn(Address) -> bool>(HANDLE_REQUEST)(me) };
        let (mut ours, mut travel) = (Ours::new(&scene), travel(&scene));
        let settings = TravelSettings { speed: scene.speed, lands: scene.lands, saves: scene.saves };
        let has_moved = travel.go_on(&settings, scene.is_survival, &mut ours);
        for did in &ours.did {
            let name = format!("{did:?}").replace("Deed(", "");
            let name = name.split([' ', '(', ')', ',']).next().unwrap_or_default().to_owned();
            *seen.entry(name).or_default() += 1;
        }
        compare(round, &scene, me, [has_moved, theirs], ours, &travel);
        assert!(is_complete(), "journey {round}");
    }
    let rare: Vec<_> = seen.iter().filter(|(_, count)| **count < 50).collect();
    assert!(rare.is_empty() && seen.len() > 60, "{} kinds of deeds, seldom {rare:?}", seen.len());
}
