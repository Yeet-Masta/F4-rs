//! What is asked of groups, the music that they deserve, their saves, and what has to be done after loading one.

use std::collections::HashMap;

use f4_ai::{
    combat::{
        board::keys,
        controller::{Class, Fights, Group, GroupId, Loaded, MusicSettings},
        group::{Cluster, Engaged, Importance, Squad, Target},
    },
    detection::Levels,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader};
use f4_world::time::TimeStamp;
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::Loading,
    fights::{Both, NEWEST, Written, cases, describe, go_through, save, save_theirs, sort_board},
    original::{Original, listed, play, squad},
    stage::Object,
    world::{PEOPLE, PLAYER, Store, actor, door, who},
};

type PlaceOfGame = ([f32; 4], usize);

/// Asks the game something about a group and somebody.
///
/// # Safety
///
/// The function at `address` takes both and gives an `R`.
unsafe fn ask<R>(game: &Game, address: usize, group: usize, person: usize) -> R {
    // SAFETY: the caller vouches for the function.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> R>(address)(group, person) }
}

/// Groups after some steps, and one of them with people in it.
fn some_groups(
    game: &mut Game,
    dice: &mut Random,
    seed: u32,
    steps: usize,
) -> Result<Option<(Both, GroupId, usize)>, TestCaseError> {
    let mut both = Both::new(game, seed);
    go_through(&mut both, game, dice, steps)?;
    both.sync(game);
    let ids: Vec<_> = both.fights.groups().filter(|(_, squad)| !squad.is_empty()).map(|(id, _)| id).collect();
    if ids.is_empty() {
        return Ok(None);
    }
    let id = ids[dice.below(ids.len() as u32) as usize];
    let index = both.ids().iter().position(|&it| it == id).unwrap();
    let group = both.theirs.groups()[index];
    Ok(Some((both, id, group)))
}

/// Somebody by their address.
fn named(theirs: &Original, address: usize) -> Option<usize> {
    (0..PEOPLE).find(|&who| theirs.person(who) == address)
}

fn seconds(since: impl Fn(&Target) -> f32, target: Option<&Target>) -> f32 {
    target.map_or(f32::MAX, since)
}

proptest! {
    #![proptest_config(cases(400))]

    /// What a group knows of somebody, who need not be a target.
    #[test]
    #[ignore = "needs the game's executable"]
    fn what_is_known_of_targets(seed: u32, steps in 5_usize..50) {
        type Locate = unsafe extern "win64" fn(usize, usize, &mut PlaceOfGame, f32) -> bool;

        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((both, id, group)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let (clock, squad) = (both.clock(), both.fights.group(id).unwrap());
        let (settings, world) = (&both.settings, &both.world);
        for who in (0..PEOPLE).filter(|&who| world.people[who].is_there) {
            let (person, target) = (both.theirs.person(who), squad.target(actor(who)));
            // SAFETY: questions of `CombatGroup` about somebody: IsTarget, IsMember, CheckTargetValid, and those that
            // begin with GetTarget.
            let (facts, numbers, level) = unsafe {
                play(&mut game, |game| (
                    [
                        0x1_4102_5f90, 0x1_4102_67e0, 0x1_4102_b330, 0x1_4102_83a0, 0x1_4102_83f0, 0x1_4102_8440,
                        0x1_4102_86f0, 0x1_4102_8750, 0x1_4102_87b0, 0x1_4102_8db0,
                    ].map(|address| ask::<bool>(game, address, group, person)),
                    [0x1_4102_8510, 0x1_4102_8580, 0x1_4102_85e0, 0x1_4102_86a0]
                        .map(|address| ask::<f32>(game, address, group, person)),
                    ask::<i32>(game, 0x1_4102_8210, group, person),
                ))
            };
            let is = |question: fn(&Target) -> bool| target.is_some_and(question);
            let place = world.people[who].place();
            prop_assert_eq!(facts, [
                target.is_some(), squad.member(actor(who)).is_some(), squad.is_valid_target(actor(who), world),
                target.is_none_or(Target::is_lost), is(Target::is_known), is(Target::is_suspected),
                is(|target| target.detected.is_any()), is(|target| target.attacked.is_any()), is(Target::is_observed),
                target.is_some_and(|target| target.is_suspected_at(&place, &settings.knowledge, clock)),
            ]);
            prop_assert_eq!(numbers, [
                seconds(|target| target.seconds_since_known(clock), target),
                seconds(|target| target.attacked.at.elapsed(clock), target),
                seconds(|target| target.seconds_since_suspected(clock), target),
                target.map_or(settings.stealth.most_points, |target| target.stealth_points),
            ]);
            prop_assert_eq!(level, i32::from(target.map_or(Levels::NONE, Target::level)));

            let limit = [dice.between(0.0, 40.0), f32::MAX][dice.below(2) as usize];
            let within = |sighting: fn(&Target) -> &f4_ai::combat::group::Sighting| {
                target.and_then(|target| sighting(target).place_within(limit, clock))
            };
            // The places of GetTargetLastKnownLocation, Visible, Attack, Suspected, and DetectedEvent.
            let visible = target.filter(|target| target.seen.at.elapsed(clock) < limit).map(|target| target.visible_place);
            for (address, ours) in [
                (0x1_4102_8950, within(|target| &target.known)),
                (0x1_4102_8af0, visible),
                (0x1_4102_8b90, within(|target| &target.attacked)),
                (0x1_4102_8c40, target.and_then(|target| target.suspected_place(limit, clock))),
                (0x1_4102_8d00, within(|target| &target.heard)),
            ] {
                let mut place = ([0.0; 4], 0);
                // SAFETY: the named functions, with room for a place.
                let is_found = unsafe { game.function::<Locate>(address)(group, person, &mut place, limit) };
                prop_assert_eq!(ours.map(|place| both.theirs.place(&place)), is_found.then_some(place));
            }
        }

        let except = dice.below(PEOPLE as u32) as usize;
        let limit = dice.between(0.0, 60.0);
        let list = Object::new(0x40);
        // SAFETY: `BuildTargetLastSeenLocationArray` with an empty list of the game, and GetMaxTargetDetectionLevel.
        let (places, highest) = unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_41b1_0fd0)(list.address());
            game.function::<unsafe extern "win64" fn(usize, usize, f32, usize)>(0x1_4102_8eb0)(
                group, list.address(), limit, both.theirs.person(except),
            );
            (listed::<[f32; 3]>(list.address(), (0, 0x10, 12)), ask::<i32>(&game, 0x1_4102_9010, group, 0))
        };
        let ours: Vec<_> = squad.seen_places(limit, Some(actor(except)), clock).iter().map(|it| it.to_array()).collect();
        // Somebody who is gone has no handle, and so leaves nobody out.
        if world.people[except].is_there {
            prop_assert_eq!(ours, places);
        }
        prop_assert_eq!(i32::from(squad.highest_level()), highest);
    }

    /// Who of a group is near a place, and what it can do next.
    #[test]
    #[ignore = "needs the game's executable"]
    fn who_is_where(seed: u32, steps in 5_usize..50) {
        type Near = unsafe extern "win64" fn(usize, &PlaceOfGame, f32, usize) -> usize;
        type Nearest = unsafe extern "win64" fn(usize, &PlaceOfGame, usize, f32) -> usize;
        type NearestTarget = unsafe extern "win64" fn(usize, &PlaceOfGame, usize, bool) -> usize;
        type Other = unsafe extern "win64" fn(usize, usize, usize) -> usize;

        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((mut both, id, group)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let one = dice.below(PEOPLE as u32) as usize;
        let except = dice.below(PEOPLE as u32 + 3) as usize;
        let except = Some(except).filter(|&it| it < PEOPLE && both.world.people[it].is_there);
        if !both.world.people[one].is_there {
            return Ok(());
        }
        let squad = both.fights.group(id).unwrap();
        let (world, theirs) = (&both.world, &both.theirs);
        let (place, radius) = (world.people[one].place(), dice.between(100.0, 3000.0));
        let (known_only, attacked_only) = (dice.below(2) == 0, dice.below(2) == 0);
        let their_place = theirs.place(&place);
        let (person, other) = (theirs.person(one), except.map_or(0, |except| theirs.person(except)));
        // SAFETY: FindTargetNearLocation, FindMemberNearLocation, FindMemberNearActor, FindClosestTargetToLocation,
        // FindClosestMemberToLocation, FindMemberEngagingActor and IsInCombatWithGuard, and then IsPointInMemberAimCone,
        // IsFleeing, GetCombatGroupIsAggressor and IsEmpty.
        let (found, facts) = unsafe {
            play(&mut game, |game| (
                [
                    game.function::<Near>(0x1_4102_9c70)(group, &their_place, radius, known_only.into()),
                    game.function::<Near>(0x1_4102_9d90)(group, &their_place, radius, other),
                    game.function::<unsafe extern "win64" fn(usize, usize, f32) -> usize>(0x1_4102_9f20)(group, person, radius),
                    game.function::<NearestTarget>(0x1_4102_9f70)(group, &their_place, other, attacked_only),
                    game.function::<Nearest>(0x1_4102_a0c0)(group, &their_place, 0, radius),
                    game.function::<Other>(0x1_4102_a3a0)(group, person, other),
                    ask(game, 0x1_4102_b400, group, 0),
                ],
                [
                    game.function::<unsafe extern "win64" fn(usize, &[f32; 4], f32) -> bool>(0x1_4102_b240)(
                        group, &their_place.0, 0.5,
                    ),
                    ask(game, 0x1_4102_b670, group, 0),
                    ask(game, 0x1_4102_e560, group, 0),
                    ask(game, 0x1_4102_6ce0, group, 0),
                ],
            ))
        };
        let except = except.map(actor);
        prop_assert_eq!([
            squad.target_near(&place, radius, known_only, world),
            squad.member_near(&place, radius, except, world),
            squad.member_near(&place, radius, Some(actor(one)), world),
            squad.nearest_target(&place, except, attacked_only, world),
            squad.nearest_member(&place, radius, world),
            squad.member_engaging(actor(one), except, world),
            squad.guard(world),
        ].map(|found| found.map(who)), found.map(|address| named(theirs, address)));
        prop_assert_eq!(
            [squad.is_aimed_at(place.position, 0.5, world), squad.is_fleeing(), squad.is_aggressor(world), squad.is_empty()],
            facts
        );

        // SAFETY: `FindRandomMember`.
        let found = unsafe { play(&mut game, |game| ask::<usize>(game, 0x1_4102_a210, group, other)) };
        let ours = squad.random_member(except, world, &mut both.random).map(who);
        prop_assert_eq!(ours, named(theirs, found));
        prop_assert!(super::original::same_number(&mut both.random, &game));
    }

    /// Which clue a member follows, and which door they try.
    #[test]
    #[ignore = "needs the game's executable"]
    fn where_to_search(seed: u32, steps in 10_usize..60) {
        type Follow = unsafe extern "win64" fn(usize, usize, u32, &mut [u32; 12], f32, f32) -> bool;
        type Try = unsafe extern "win64" fn(usize, usize, f32) -> usize;

        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((both, id, group)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let Some(hunt) = both.fights.group(id).unwrap().hunt() else { return Ok(()) };
        for member in (0..PEOPLE).filter(|&member| both.world.people[member].is_there) {
            let person = both.theirs.person(member);
            let (number, importance) = [
                (1, Importance::Standard), (2, Importance::Important), (3, Importance::Critical),
            ][dice.below(3) as usize];
            let from = [f32::MIN, both.now - dice.between(0.0, 30.0)][dice.below(2) as usize];
            let to = [f32::MAX, both.now - dice.between(0.0, 30.0)][dice.below(2) as usize];
            let radius = dice.between(200.0, 2500.0);
            let mut clue = [0; 12];
            // SAFETY: FindSearchLocation with room for a clue, and FindSearchDoor.
            let (is_found, door_found) = unsafe {
                play(&mut game, |game| (
                    game.function::<Follow>(0x1_4102_d2e0)(group, person, number, &mut clue, from, to),
                    game.function::<Try>(0x1_4102_dac0)(group, person, radius),
                ))
            };
            let time = |seconds| TimeStamp::from_saved(seconds, f4_world::time::Clock::default());
            let times = time(from)..time(to);
            let ours = hunt.find_clue(actor(member), importance, &times, &both.world, &both.settings.hunt, both.clock());
            // Who it is about, what it is, when it was and its radius come behind the place.
            let seen = ours.map(|clue| {
                let at = clue.opened_at().unwrap().saved(f4_world::time::Clock::default());
                (clue.place.position.to_array().map(f32::to_bits), clue.kind as u32, at.to_bits(), clue.radius.to_bits())
            });
            prop_assert_eq!(seen, is_found.then(|| ([clue[0], clue[1], clue[2]], clue[7], clue[8], clue[9])));
            let ours = hunt.find_door(actor(member), radius, &both.world, &both.settings.hunt);
            let theirs = (0..super::world::DOORS).find(|&index| both.theirs.door(index) == door_found).map(door);
            prop_assert_eq!(ours, theirs);
        }
    }

    /// Where somebody is in their cluster, and how far a way goes inside of it.
    #[test]
    #[ignore = "needs the game's executable"]
    fn inside_of_clusters(seed: u32, steps in 5_usize..40) {
        type Cut = unsafe extern "win64" fn(usize, &[f32; 3], &mut [f32; 3]) -> bool;
        type Locate = unsafe extern "win64" fn(usize, &mut [f32; 3], &[f32; 3]);

        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((both, id, group)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let squad = both.fights.group(id).unwrap();
        for who in (0..PEOPLE).filter(|&who| both.world.people[who].is_there) {
            // SAFETY: `GetMemberCluster`.
            let theirs = unsafe { play(&mut game, |game| ask::<usize>(game, 0x1_4102_b300, group, both.theirs.person(who))) };
            let member = squad.member(actor(who));
            let Some(ours) = member.and_then(|member| member.cluster) else {
                prop_assert_eq!(theirs, 0);
                continue;
            };
            let Some(cluster) = both.store.clusters.get(ours) else { continue };
            let mut near = || both.world.people[who].position + Vec3::from_array([(); 3].map(|()| dice.between(-250.0, 250.0)));
            let (start, mut end) = (near(), near());
            let (mut their_end, mut part) = (end.to_array(), [0.0; 3]);
            // SAFETY: `CheckStraightLine` and `GetPosition` of a `CombatCluster`.
            let is_free = unsafe {
                game.function::<Locate>(0x1_4102_5390)(theirs, &mut part, &start.to_array());
                game.function::<Cut>(0x1_4102_5280)(theirs, &start.to_array(), &mut their_end)
            };
            let Some(position) = cluster.position_of(start) else { continue };
            prop_assert!((position.part - Vec3::from_array(part)).length() < 1e-4, "{:?} {:?}", position, part);
            prop_assert_eq!(cluster.cut_way(start, &mut end), !is_free);
            prop_assert!((end - Vec3::from_array(their_end)).length() < 1e-2, "{:?} {:?}", end, their_end);
        }
    }

    /// Whether the music plays, as the game finds it out from its own groups.
    #[test]
    #[ignore = "needs the game's executable"]
    fn music_for_real_groups(seed: u32, steps in 5_usize..50, is_playing: bool) {
        let mut game = game();
        let mut dice = Random::new(!seed);
        let settings: MusicSettings = game.settings(0);
        let Some((mut both, ..)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let started_at = if is_playing { 1.0_f32 } else { f32::MIN };
        both.theirs.set_music(started_at);
        let manager = both.theirs.manager();
        // SAFETY: `ShouldPlayCombatMusic`.
        let expected = unsafe { play(&mut game, |game| ask::<bool>(game, 0x1_4108_5810, manager, 0)) };
        let battles = both.fights.groups().map(|(_, squad)| Engaged { squad, scene: &both.world });
        prop_assert_eq!(settings.should_play(battles, is_playing), expected);
    }

    /// Which groups fight somebody, and who of those who fight the player does not search.
    #[test]
    #[ignore = "needs the game's executable"]
    fn groups_and_people_by_what_they_do(seed: u32, steps in 5_usize..50) {
        type All = unsafe extern "win64" fn(usize, usize, usize) -> u32;

        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((both, ..)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let target = dice.below(PEOPLE as u32) as usize;
        if !both.world.people[target].is_there {
            return Ok(());
        }
        let (manager, person) = (both.theirs.manager(), both.theirs.person(target));
        let mut counts = [0_u32; 2];
        // SAFETY: two instances of `ForEachCombatGroupTargetingActor` and `ForEachCombatGroupMember`, whose functions
        // are replaced by some that only note what they get. The second counts everybody who fights the player.
        unsafe {
            play(&mut game, |game| {
                game.function::<All>(0x1_406d_fc10)(manager, 0, person);
                game.function::<All>(0x1_40f0_07a0)(manager, (&raw mut counts).expose_provenance(), 0);
            });
        }
        let (groups, people) = both.theirs.take_visits();
        prop_assert_eq!(both.fights.against(actor(target)).map(|(id, _)| id.0).collect::<Vec<_>>(), groups);
        let player = actor(PLAYER);
        prop_assert_eq!(both.fights.count_against(player), counts[1] as usize);
        let attackers = both.fights.attackers_of(player, &both.world);
        prop_assert_eq!(attackers.into_iter().map(who).collect::<Vec<_>>(), people);
    }

    /// Who walks that is far from the player, and for how long.
    #[test]
    #[ignore = "needs the game's executable"]
    fn who_walks_far_away(seed: u32, steps in 5_usize..30) {
        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((mut both, ..)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let mut seconds: Vec<_> = (0..PEOPLE).map(|_| [0.0, -1.0, dice.unit() + 0.1][dice.below(3) as usize]).collect();
        seconds.iter().enumerate().for_each(|(who, &seconds)| both.theirs.set_walk(who, seconds));
        let manager = both.theirs.manager();
        // SAFETY: `UpdateLowMovement`.
        unsafe { play(&mut game, |game| ask::<()>(game, 0x1_4108_48e0, manager, 0)) };
        let mut left: HashMap<_, _> = seconds.iter_mut().enumerate().collect();
        let has_fighter = |who: usize| both.world.people[who].has_fighter;
        let walks = both.fights.take_walks(&both.world, |member| left.remove(&who(member)).filter(|_| has_fighter(who(member))));
        let walks: Vec<_> = walks.into_iter().map(|(member, seconds)| (who(member), seconds)).collect();
        prop_assert_eq!(walks, both.theirs.take_walks());
        drop(left);
        for (who, &seconds) in seconds.iter().enumerate() {
            prop_assert_eq!(both.theirs.walk(who), seconds, "{}", who);
        }
    }

    /// Ours reads what the game wrote, and the game what ours wrote. Then both put the groups in order.
    #[test]
    #[ignore = "needs the game's executable"]
    fn groups_in_saves(seed: u32, steps in 1_usize..50, is_old in prop::bool::weighted(0.3)) {
        let mut game = game();
        let mut dice = Random::new(!seed);
        let Some((mut both, id, group)) = some_groups(&mut game, &mut dice, seed, steps)? else { return Ok(()) };
        let clock = both.clock();
        let squad = both.fights.group(id).unwrap();
        // The game remembers that somebody was killed or near who is gone, without knowing who. Ours leaves them out.
        let dead = squad.board.value(keys::KILLED_MEMBERS);
        let clusters = squad.members().filter_map(|it| squad.member(it)?.cluster).chain(squad.clusters().iter().copied());
        let near = clusters.filter_map(|cluster| both.store.clusters.get(cluster)).flat_map(|it| &it.members);
        if dead.iter().chain(near).any(|&it| !both.world.people[who(it)].is_there) {
            return Ok(());
        }
        let mut ours = both.save(id);
        let mut written = save_theirs(&mut game, group);
        let version = if is_old { 17 } else { NEWEST };
        if is_old {
            // What an old save had of the same. It is only put together for groups without clusters.
            let Some(old) = as_in_version_17(&ours, squad) else { return Ok(()) };
            written.clone_from(&old);
            ours = old;
        }

        let mut store = Store { gone: both.store.gone.clone(), ..Store::default() };
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&written, &forms, version);
        let mut seen = Store::default();
        let read = Squad::load(id, &mut store, &mut seen, &mut Loaded::default(), clock, &mut reader).unwrap();
        reader.finish().unwrap();

        let (new, position) = load_theirs(&mut game, id, &ours, version);
        prop_assert_eq!(position, ours.len());
        let mut theirs = save_theirs(&mut game, new);
        sort_board(&mut theirs, &read, &store, clock);
        // Whoever is gone stands in the save of the game with no number, and ours leaves them out.
        let is_whole = squad.members().chain(squad.targets()).all(|it| both.world.people[who(it)].is_there);
        if is_whole {
            let mut again = save(&read, &store, clock);
            sort_board(&mut again, &read, &store, clock);
            prop_assert!(again == theirs, "{}", describe(&again, &theirs));
        }

        // Some are in another group by now.
        for person in &mut both.world.people {
            if dice.below(4) == 0 {
                person.group = Some(99);
            } else if person.group.is_some() {
                person.group = Some(id.0);
            }
        }
        both.theirs.arrange(&game, &both.world);
        both.theirs.regroup(&both.world, new, id);
        both.world.deeds.clear();
        // SAFETY: `CombatGroup::FinishLoadGame`, for a group that was loaded.
        unsafe { play(&mut game, |game| ask::<()>(game, 0x1_4102_fc80, new, 0)) };
        let mut fights = Fights::<Squad>::default();
        while fights.create() != id {}
        *fights.group_mut(id).unwrap() = read;
        let count = fights.finish_load(&mut both.world);
        prop_assert_eq!(std::mem::take(&mut both.world.deeds), both.theirs.take_deeds());
        // SAFETY: lists of the same group.
        let [members, targets] = unsafe {
            [listed::<u32>(new, squad::MEMBERS), listed::<u32>(new, squad::TARGETS)]
        };
        let left = fights.group(id).unwrap();
        prop_assert_eq!(count, members.len());
        prop_assert_eq!(left.members().map(|it| who(it) as u32 + 1).collect::<Vec<_>>(), members);
        prop_assert_eq!(left.targets().map(|it| who(it) as u32 + 1).collect::<Vec<_>>(), targets);
        let mut theirs = save_theirs(&mut game, new);
        let mut ours = save(left, &store, clock);
        [&mut ours, &mut theirs].into_iter().for_each(|data| sort_board(data, left, &store, clock));
        prop_assert!(ours == theirs, "{}", describe(&ours, &theirs));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_of_clusters() {
    let game = game();
    // SAFETY: `GetShapeID` and `GetObjectType` of `CombatCluster`, which look at nothing.
    let (shape, class) = unsafe {
        (
            game.function::<unsafe extern "win64" fn(usize) -> u16>(0x1_4102_5450)(0),
            game.function::<unsafe extern "win64" fn() -> u32>(0x1_4102_5620)(),
        )
    };
    assert_eq!((Cluster::shape_id(), Class::named("CombatCluster").0), (shape, class));
}

/// Lets the game read a group into one that it makes. Gives it, and how much was read.
fn load_theirs(game: &mut Game, id: GroupId, data: &[u8], version: u8) -> (usize, usize) {
    let _written = Written::new(game);
    let memory = Box::leak(Box::new([0_u128; 0x13])).as_ptr().expose_provenance();
    let mut buffer = Loading::new(data, version);
    // SAFETY: the constructor and `LoadGame` of `CombatGroup`.
    unsafe {
        play(game, |game| {
            game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4102_5660)(memory, id.0);
            game.function::<unsafe extern "win64" fn(usize, *mut Loading<'_>)>(0x1_4102_f4a0)(memory, &mut buffer);
        });
    }
    (memory, buffer.position as usize)
}

/// What version 17 had for a group: the marks of targets and members stand behind the rest, without their lower half,
/// and not in front of it. Gives nothing for members with clusters, whose place depends on their size.
fn as_in_version_17(data: &[u8], squad: &Squad) -> Option<Vec<u8>> {
    /// The number of a form is as long as that, as the save knows none of them.
    const FORM: usize = 3;
    /// The form and two numbers.
    const COMBATANT: usize = FORM + 8;
    /// Levels, stealth points and attackers.
    const KNOWLEDGE: usize = 4 + 4 + 2;
    /// Another form, six places and seven times.
    const TRACES: usize = FORM + 6 * (12 + FORM) + 7 * 4;

    if squad.members().any(|it| squad.member(it).unwrap().cluster.is_some()) {
        return None;
    }
    let mut old = vec![data[0]];
    let mut rest = &data[1..];
    let mut take = |count: usize| {
        let (taken, others) = rest.split_at(count);
        rest = others;
        taken.to_vec()
    };
    for _ in 0..squad.targets().count() {
        old.extend(take(COMBATANT));
        let marks = take(4);
        old.extend(take(KNOWLEDGE));
        old.extend(&marks[2..]);
        old.extend(take(TRACES));
    }
    old.extend(take(1));
    for _ in 0..squad.members().count() {
        old.extend(take(COMBATANT));
        let marks = take(4);
        old.extend(take(8));
        old.extend([marks[2], marks[3], 0, 0]);
    }
    old.extend(rest);
    Some(old)
}
