//! Who becomes a companion of the player, and who is one in the owner's saves.

use std::{ffi::c_void, fs, path::Path, sync::Mutex};

use f4_ai::packages::old::{
    lists::{FollowerLists, ListedFollower},
    teammates::{BodyGroup, Candidate, Change, Partnership, Teammates},
};
use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::FormId;
use f4_save::{ChangedForm, Extra, FormNumbers, Reader, Writer, actor::OnlyActor};
use f4_world::{Reference, References};

use super::{
    stage::{ME, Object, PEOPLE, PLAYER, call, chance, key, lock, one_of, read, room, seeds, stage, things, write},
    stubs::{answer, calls, fake, reset, stub, stubs, with_stubs},
};

const PROCESS: usize = 0x300;
const FLAGS: usize = 0x2d0;
const MORE_FLAGS: usize = 0x43c;
const COMPANIONS: usize = 0xcb0;
const HOUR: f32 = 13.5;

static VALUE: Mutex<f32> = Mutex::new(0.0);
/// When somebody thought last, if the game said that.
static LAST_THOUGHT: Mutex<Option<f32>> = Mutex::new(None);

const BODY: usize = 0x1_40e7_2d50;
const SET_COMMAND_PACKAGE: usize = 0x1_40e3_b070;
const SET_COMMAND: usize = 0x1_40e3_b0d0;
const IS_HELD: usize = 0x1_40e3_b0f0;
const VALUES: usize = 0x1_4006_b1f0;
const SET_VALUE: usize = 1;
const IS_DEAD: usize = 2;

mod instead {
    use super::*;

    pub extern "win64" fn set_value(_: Object, info: Object, value: f32) {
        assert_eq!((info, value), (WAITING, 0.0));
        stub::<SET_VALUE>(0, 0, 0, 0, 0, 0, 0, 0);
    }
    pub extern "win64" fn value(_: Object, info: Object) -> f32 {
        assert_eq!(info, WAITING);
        *lock(&VALUE)
    }
    pub extern "win64" fn hour(_: Object) -> f32 {
        HOUR
    }
    pub extern "win64" fn think_last(_: Object, hour: f32, now: bool) {
        assert!(!now);
        *lock(&LAST_THOUGHT) = Some(hour);
    }
}

/// Stands for the actor value `WaitingForPlayer`.
const WAITING: Object = 0x77;

#[test]
#[ignore = "needs the game's executable"]
fn people_become_companions_the_same() {
    const SET_TEAMMATE: usize = 0x1_40da_7170;
    const GROUP: usize = 0x384;
    const CHOOSES_SOON: u32 = 1 << 16;
    const STARTS_ANEW: u32 = 1 << 17;
    const IS_CHILD: u32 = 1 << 21;

    let mut game = stage();
    let special =
        [(0x1_40d1_dae0, instead::hour as *const c_void), (0x1_40e2_91d0, instead::think_last as *const c_void)];
    let more = stubs! { 0x1_40e7_2d50 0x1_40e3_b070 0x1_40e3_b0d0 0x1_40e3_b0f0 0x1_4006_b1f0 };
    let stubs: Vec<_> = more.iter().copied().chain(special).collect();
    let mut counts = [0_usize; 5];
    with_stubs(&mut game, &stubs, |game| {
        let values = room(0x60);
        write(values, 0x278, WAITING);
        let owner = [(0x48, instead::set_value as *const c_void), (8, instead::value as *const c_void)];
        let owner: Object = read(fake(1, &owner), 0);
        let class: Object = read(fake(1, &[(0x600, stub::<IS_DEAD> as *const c_void)]), 0);
        let people = &things().objects[..PEOPLE];
        let old: Vec<[Object; 2]> = people.iter().map(|&person| [read(person, 0), read(person, 0x58)]).collect();
        for &person in people {
            write(person, 0, class);
            write(person, 0x58, owner);
        }
        for seed in seeds(3000) {
            let mut random = Random::new(seed);
            let mut teammates = Teammates::default();
            write(people[PLAYER], COMPANIONS, 0_u32);
            for &person in people {
                write(person, FLAGS, 0_u32);
                write(person, MORE_FLAGS, 0_u32);
            }
            for _ in 0..12 {
                reset();
                answer(VALUES, values);
                let place = random.below(PEOPLE as u32) as usize;
                let person = people[place];
                let candidate = Candidate {
                    has_mind: !chance(&mut random, 4),
                    has_body: !chance(&mut random, 4),
                    is_child: chance(&mut random, 3),
                    is_dead: chance(&mut random, 4),
                    still_waits: chance(&mut random, 4),
                    is_held_by_command: chance(&mut random, 4),
                };
                let wanted = Partnership {
                    is_teammate: chance(&mut random, 2),
                    does_favors: chance(&mut random, 2),
                    gives_experience: chance(&mut random, 2),
                };
                let (process, body, race) = (room(0x40), room(0x80), room(0x40));
                write(person, PROCESS, if candidate.has_mind { process } else { 0 });
                write(body, GROUP, u32::MAX);
                write(race, 0x1d8, if candidate.is_child { IS_CHILD } else { 0 });
                write(person, 0x418, race);
                // What else is noted has to stay.
                let noted = random.below(1 << 16) & !0x80;
                write(person, FLAGS, read::<u32>(person, FLAGS) & !(CHOOSES_SOON - 1) | noted | STARTS_ANEW);
                answer(BODY, if candidate.has_body { body } else { 0 });
                answer(IS_DEAD, candidate.is_dead.into());
                answer(IS_HELD, candidate.is_held_by_command.into());
                *lock(&VALUE) = if candidate.still_waits { 1.0 } else { one_of(&mut random, &[0.0, -1.0]) };
                *lock(&LAST_THOUGHT) = None;
                call!(
                    game,
                    SET_TEAMMATE,
                    fn(Object, bool, bool, bool),
                    person,
                    wanted.is_teammate,
                    wanted.does_favors,
                    wanted.gives_experience
                );
                let mut theirs = Vec::new();
                let group = match read::<u32>(body, GROUP) {
                    u32::MAX => None,
                    0 => Some(BodyGroup::Child),
                    1 => Some(BodyGroup::Teammate),
                    3 => Some(BodyGroup::Other),
                    other => panic!("nobody is in group {other}"),
                };
                theirs.extend(group.map(Change::SetGroup));
                let calls = calls();
                for call in &calls {
                    theirs.extend(match call.function {
                        SET_VALUE => Some(Change::StopWaiting),
                        SET_COMMAND => Some(Change::DropCommand),
                        _ => None,
                    });
                }
                let dropped = calls.iter().filter(|call| call.function == SET_COMMAND_PACKAGE);
                assert_eq!(dropped.count(), usize::from(theirs.contains(&Change::DropCommand)));
                let flags: u32 = read(person, FLAGS);
                if let Some(hour) = lock(&LAST_THOUGHT).take() {
                    assert_eq!((hour, flags & (CHOOSES_SOON | STARTS_ANEW)), (HOUR - 1.0, CHOOSES_SOON));
                    theirs.push(Change::ChooseSoon);
                }
                let ours = teammates.set(key(place), wanted, candidate, key(PLAYER));
                assert_eq!(ours, theirs, "seed {seed}: {wanted:?} {candidate:?}");
                let more_flags: u32 = read(person, MORE_FLAGS);
                assert_eq!(teammates.of(key(place)), Partnership::load(flags, more_flags), "seed {seed}");
                assert_eq!(flags & 0xffff, noted);
                assert_eq!(teammates.count() as u32, read::<u32>(people[PLAYER], COMPANIONS), "seed {seed}");
                for (count, change) in counts.iter_mut().zip([
                    Change::SetGroup(BodyGroup::Child),
                    Change::SetGroup(BodyGroup::Teammate),
                    Change::SetGroup(BodyGroup::Other),
                    Change::DropCommand,
                    Change::ChooseSoon,
                ]) {
                    *count += usize::from(ours.contains(&change));
                }
                // The next one begins without what this one left behind.
                write(person, FLAGS, flags & !(CHOOSES_SOON | STARTS_ANEW));
                write(person, PROCESS, 0_usize);
            }
        }
        for (&person, [class, owner]) in people.iter().zip(old) {
            write(person, 0, class);
            write(person, 0x58, owner);
            write(person, 0x418, 0_usize);
            write(person, FLAGS, 0_u32);
            write(person, MORE_FLAGS, 0_u32);
        }
        write(people[PLAYER], COMPANIONS, 0_u32);
        assert!(people[ME] != people[PLAYER]);
    });
    assert!(counts.iter().all(|&count| count > 300), "{counts:?}");
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names.
pub fn saves() -> Vec<(String, Vec<u8>)> {
    let folder = std::env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), std::path::PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    files.sort();
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| (path.display().to_string(), fs::read(path).unwrap())).collect()
}

pub fn form_numbers(save: &Save<'_>) -> FormNumbers {
    FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect())
}

#[test]
#[ignore = "needs saves of the game"]
fn companions_of_saves_come_back_with_the_same_bytes() {
    let (mut followed, mut companions, mut actors) = (0, 0, 0);
    for (name, data) in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = form_numbers(&save);
        let mut references = References::default();
        let (mut lists, mut teammates) = (FollowerLists::default(), Teammates::default());
        for form in &save.changed_forms {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let read = ChangedForm::read(form.kind, id, form.changes, reader).unwrap();
            let ChangedForm::Actor(mut actor) = read else { continue };
            actors += 1;
            let person = references.add(Reference::actor(id)).unwrap();
            // Somebody else who has a list loses it if the save knows of none.
            let other =
                ListedFollower { person: references.add(Reference::actor(FormId(!id.0))).unwrap(), distance: 1.0 };
            lists.add(person, other, other.person);
            lists.add(person, ListedFollower { person, distance: 1.0 }, other.person);
            let extra = actor.reference.extra.take().unwrap_or_default();
            lists.load(person, &extra);
            let has_list = extra.iter().any(|extra| matches!(extra, Extra::Followers(())));
            assert_eq!(lists.saved(person).is_some(), has_list, "{name}: {id}");
            followed += usize::from(has_list);
            // All else is put back, and the list as ours says it.
            let kept = extra.into_iter().map(|extra| match extra {
                Extra::Followers(()) => lists.saved(person).unwrap(),
                other => other,
            });
            let kept: Vec<_> = kept.collect();
            let mut more_flags = match &actor.actor {
                Some(OnlyActor::Idle { circumstances, .. }) => circumstances.more_flags,
                _ => 0,
            };
            teammates.load(person, Partnership::load(actor.flags, more_flags));
            let partnership = teammates.of(person);
            // Nothing but ours may say what ours knows.
            let (mut flags, old_flags) = (actor.flags ^ 3 << 26, actor.flags);
            let old_more_flags = more_flags;
            more_flags ^= 1 << 7;
            partnership.save(&mut flags, &mut more_flags);
            assert_eq!((flags, more_flags), (old_flags, old_more_flags), "{name}: {id}");
            actor.flags = flags;
            if let Some(OnlyActor::Idle { circumstances, .. }) = &mut actor.actor {
                circumstances.more_flags = more_flags;
            }
            actor.reference.extra = (!kept.is_empty()).then_some(kept);
            let changed = ChangedForm::Actor(actor);
            let mut writer = Writer::new(&mut numbers);
            changed.write(&mut writer);
            let written = writer.finish();
            if written != *contents {
                // An empty list of extra data is not the same as none.
                let ChangedForm::Actor(mut actor) = changed else { unreachable!() };
                assert!(actor.reference.extra.is_none(), "{name}: {id}");
                actor.reference.extra = Some(Vec::new());
                let mut writer = Writer::new(&mut numbers);
                ChangedForm::Actor(actor).write(&mut writer);
                assert!(writer.finish() == *contents, "{name}: other bytes for {id}");
            }
        }
        companions += teammates.count();
        println!("{name}: {} companions", teammates.count());
    }
    println!("{actors} actors, {followed} with followers");
    assert!(actors > 1000 && followed > 0 && companions > 0, "{actors} {followed} {companions}");
}
