//! Things that are moved together, and what happens when something is taken up and put down.

use f4_core::{
    maths::{
        AngleOrder, Transform,
        rotation::{from_angles, to_angles},
    },
    random::Random,
};
use f4_gameplay::settlement::{
    placing::{
        Block, Carried, Description as Held, Group, Hold, Item, Kind, Load, Origin, Placing, Rules, Selection, View,
        expand,
    },
    snapping::Steps,
};
use glam::{Mat3, Vec3};

use crate::{
    frames::{at, begin, fitting, handle, look, next_view, status},
    grounds::{Both, begins_inside},
    items::{self, has_same_sides},
    original::{self, Object, call, read, write},
    stage::{Placed, known, prepare},
    world::{Description, PARTS, load},
};

/// Where the game keeps what goes along.
mod moving {
    pub const THINGS: usize = 0x1_458e_07b0;
    /// The size of each, and where it has its handle and where it was.
    pub const SIZE: usize = 0x70;
    pub const IS_ASKED: usize = 0x1_458d_f5f2;
    pub const PLACE: usize = 0x1_458d_fe20;
    pub const ANGLES: usize = 0x1_458d_fe30;
}

/// Things that could stand in a settlement, some on others, with a workshop. Gives that and what they are.
fn settle(both: &mut Both, parts: &[Description], random: &mut Random) -> (Object, Vec<Description>) {
    let mut described = Vec::new();
    let bench = both.stage.open_workshop();
    for number in 0..8 {
        let kinds = if number < 3 { 4 } else { parts.len() as u32 };
        let mut what = parts[random.below(kinds) as usize].clone();
        if random.below(4) == 0 {
            // Only what is no part of a building belongs to what it stands on.
            what.remove_points();
        }
        what.kind = if random.below(8) == 0 { Kind::Tree } else { Kind::Solid { is_stackable: true } };
        what.traits.stacks_when_snapped = random.below(4) == 0;
        what.traits.shares_power = random.below(2) == 0;
        what.set_clear(false);
        let spread = Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.3) * 400.0;
        both.add(&what, spread, random.between(0.0, 6.0), false);
        described.push(what);
        let thing = both.placed[number].reference;
        both.stage.link(thing, bench, original::known::ITEM);
        if random.below(6) > 0 {
            both.stage.set_buildable(thing);
            both.ours.things[number].is_buildable = true;
        }
        if number > 0 && random.below(3) == 0 {
            let on = random.below(number as u32) as usize;
            both.stage.link(thing, both.placed[on].reference, known::STANDS_ON);
            both.ours.things[number].on = Some(on);
        }
    }
    (bench, described)
}

/// What the game moves along, by our numbers.
fn followers(both: &Both) -> Vec<usize> {
    let handles: Vec<_> = both.placed.iter().map(|placed| handle(&both.stage, placed.reference)).collect();
    let (data, count): (Object, u32) = (read(moving::THINGS, 0), read(moving::THINGS, 0x10));
    (0..count as usize)
        .map(|index| {
            let entry = data + index * moving::SIZE;
            let words: [u32; moving::SIZE / 4] = read(entry, 0);
            handles.iter().position(|handle| words.contains(handle)).expect("only these things are there")
        })
        .collect()
}

/// The blocks of all things that are moved, as they are seen from one of them, whose own come first.
fn blocks_of_all(what: &[Description], things: &[usize], lowest: usize, places: &[Transform]) -> Vec<Block> {
    let others = things.iter().copied().filter(|&thing| thing != lowest);
    let seen = places[lowest].inverse();
    std::iter::once(lowest)
        .chain(others)
        .flat_map(|thing| {
            let at = seen * places[thing];
            what[thing].blocks.iter().map(move |block| Block {
                place: at * block.place,
                is_own: thing == lowest,
                ..block.clone()
            })
        })
        .collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_are_chosen() {
    let mut random = Random::new(11);
    let parts = load(&PARTS);
    let game = prepare();
    let (mut alone, mut others, mut together, mut hid) = (0, Vec::new(), 0, 0);
    for scene in 0..150 {
        let mut both = Both::new(&game);
        let (bench, _) = settle(&mut both, &parts, &mut random);
        let first = random.below(both.placed.len() as u32) as usize;
        begin(&both.stage, &both.placed[first], bench);
        call!(&game, 0x1_4020_eb00, fn());
        let heading = random.between(0.0, 6.0);
        both.look(look(both.placed[first].place() - Vec3::Y * 300.0, heading, 0.0));
        write(moving::IS_ASKED, 0, true);
        let ours = expand(&both.ours, first, |thing| both.ours.member(thing));
        call!(&game, 0x1_4021_9d00, fn(Object), both.stage.view);
        let is_group = read::<bool>(at::IS_GROUP, 0);
        let mut theirs = followers(&both);
        theirs.sort_unstable();
        let hidden: Vec<_> = (0..both.placed.len()).filter(|&thing| both.placed[thing].is_hidden()).collect();
        theirs.retain(|thing| !hidden.contains(thing));
        hid += hidden.len();
        let lowest = read::<u32>(at::ITEM, 0);
        let lowest = both.placed.iter().position(|placed| handle(&both.stage, placed.reference) == lowest);
        let (things, chosen_lowest, own_hidden) = match ours {
            Some(mut ours) => {
                ours.things.sort_unstable();
                ours.hidden.sort_unstable();
                (ours.things, Some(ours.lowest), ours.hidden)
            }
            None => (Vec::new(), None, Vec::new()),
        };
        assert_eq!(is_group, !theirs.is_empty());
        if is_group {
            together += 1;
        } else {
            alone += 1;
        }
        if things != theirs || own_hidden != hidden || is_group && chosen_lowest != lowest {
            // What we choose touches, so it is never more than the game chooses.
            assert!(things.iter().all(|thing| theirs.contains(thing)), "{scene}: {things:?}, theirs {theirs:?}");
            others.push(format!("{scene}: {things:?}, theirs {theirs:?}"));
        }
    }
    println!("{alone} alone, {together} together, {hid} hidden, {} others", others.len());
    others.iter().take(10).for_each(|other| println!("{other}"));
    assert!(alone > 20 && together > 20 && hid > 5);
    // The game compares boxes around single triangles, and we compare the triangles.
    assert!(others.len() <= 9, "{} others", others.len());
}

/// Where a thing is now, as the game and we say it. Nothing if both agree.
fn compare(what: &str, ours: (Vec3, f32), theirs: (Vec3, f32)) -> Option<String> {
    let turn = to_angles(AngleOrder::Zxy, &Mat3::from_rotation_z(ours.1 - theirs.1)).z;
    let is_same = ours.0.abs_diff_eq(theirs.0, 0.5) && turn.abs() < 0.01;
    (!is_same).then(|| format!("{what}: {ours:?}, theirs {theirs:?}"))
}

/// What both sides have taken up.
struct Taken {
    /// The thing that the player has chosen, and the one that stands on the ground.
    first: usize,
    lowest: usize,
    is_group: bool,
    things: Vec<usize>,
    hidden: Vec<usize>,
    /// Where everything was before.
    origins: Vec<Origin>,
}

/// What came out of one scene.
#[derive(Default)]
struct Outcome {
    has_moved: bool,
    is_linked: bool,
    is_joined: bool,
    wrong: Vec<String>,
}

impl Taken {
    /// Lets the game take up a thing, either with everything that touches it or only with what stands on it. Gives
    /// nothing if the game does not take the same things along.
    fn new(both: &mut Both, bench: Object, first: usize, is_asked: bool) -> Option<Self> {
        let origin = |placed: &Placed| Origin { place: placed.place(), angles: placed.angles() };
        let origins: Vec<_> = both.placed.iter().map(origin).collect();
        let game = both.stage.game;
        begin(&both.stage, &both.placed[first], bench);
        call!(game, 0x1_4020_eb00, fn());
        write(moving::PLACE, 0, origins[first].place.to_array());
        write(moving::ANGLES, 0, origins[first].angles.to_array());
        write(at::USES_GRID, 0, false);
        // No new thing is built.
        write(at::EDITS, 0, true);
        write(moving::IS_ASKED, 0, is_asked);
        call!(game, 0x1_4020_b9e0, fn(Object, bool), both.stage.view, is_asked);
        call!(game, 0x1_4021_9d00, fn(Object), both.stage.view);

        let is_group = read::<bool>(at::IS_GROUP, 0);
        let member = |thing: usize| both.ours.member(thing);
        let (things, hidden, lowest) = if is_group {
            let Selection { things, hidden, lowest } = expand(&both.ours, first, member)?;
            (things, hidden, lowest)
        } else {
            let Load { things, hidden } = Load::of(first, &member);
            if is_asked && !things.is_empty() {
                // The game leaves behind what stands on a thing that cannot be moved with others.
                return None;
            }
            (things, hidden, first)
        };
        let mut theirs = followers(both);
        theirs.retain(|thing| !both.placed[*thing].is_hidden());
        theirs.sort_unstable();
        let mut ours = things.clone();
        ours.sort_unstable();
        assert!(is_group || ours == theirs, "{things:?}, theirs {theirs:?}");
        (ours == theirs).then_some(Self { first, lowest, is_group, things, hidden, origins })
    }

    /// Everything that does not stand there any more.
    fn gone(&self) -> Vec<usize> {
        self.things.iter().chain(&self.hidden).copied().chain([self.first]).collect()
    }

    fn group(&self) -> Group<usize> {
        let mut group = Group::default();
        let first = self.origins[self.first];
        for &thing in &self.things {
            let Origin { place, angles } = self.origins[thing];
            group.add(thing, place, angles, first.place, first.angles.z);
        }
        group
    }

    /// Lets both sides make a picture, and says what differs.
    fn compare_picture(
        &self,
        both: &Both,
        placing: &mut Placing<usize>,
        item: &Item<'_>,
        now: &View,
        (rules, steps): (&Rules, &Steps),
    ) -> Vec<String> {
        let (first, lowest) = (&both.placed[self.first], &both.placed[self.lowest]);
        let shown = lowest.transform();
        let apart = self.is_group.then(|| first.place() - lowest.place());
        call!(both.stage.game, 0x1_401e_f4e0, fn(Object), both.stage.view);
        let group = self.group();
        let mut after = Vec::new();
        let carry = |place: Vec3, heading: f32| {
            after = group.poses(place, heading).collect();
            Carried { wires_fit: true, is_inside: group.is_inside(&both.ours, place, heading) }
        };
        let ours = placing.frame(&both.ours, item, now, &shown, apart, rules, steps, false, carry);
        let mut wrong = Vec::new();
        wrong.extend(compare("held", (ours.place, ours.heading), first.pose()));
        for (thing, place, heading) in after {
            wrong.extend(compare("follower", (place, heading), both.placed[thing].pose()));
        }
        let theirs = read::<u8>(at::STATUS, 0);
        if status(placing.obstacle) != theirs {
            wrong.push(format!("status {:?}, theirs {theirs}", placing.obstacle));
        }
        if !wrong.is_empty() {
            let (place, heading) = placing.hold.pose(now);
            let rotation = from_angles(AngleOrder::Zxy, Vec3::Z * heading);
            let at = Transform { translation: place - apart.unwrap_or_default(), rotation, scale: 1.0 };
            if begins_inside(both, item, &at, &placing.footing, false, now.eyes) {
                wrong.insert(0, INSIDE.to_owned());
            }
        }
        wrong
    }

    /// Lets the game put everything down where it is now, and says what differs.
    fn put_down(&self, both: &mut Both, placing: &Placing<usize>, [own, lowest]: [&Item<'_>; 2]) -> Outcome {
        let first = &both.placed[self.first];
        let before: Vec<_> = both.placed.iter().map(Placed::pose).collect();
        let (place, heading) = first.pose();
        let has_moved = self.origins[self.first].has_moved(place, heading);
        both.stage.take_joined();
        call!(both.stage.game, 0x1_4020_b9e0, fn(Object, bool), both.stage.view, false);
        let mut wrong = Vec::new();
        for &thing in self.things.iter().filter(|&&thing| thing != self.first) {
            let origin = self.origins[thing];
            let expected = if has_moved { before[thing] } else { (origin.place, origin.angles.z) };
            wrong.extend(compare("put down", expected, both.placed[thing].pose()));
        }
        // In a group, the game forgets what was hidden on others than the first one.
        for thing in Load::of(self.first, &|thing| both.ours.member(thing)).hidden {
            if both.placed[thing].is_hidden() != has_moved {
                wrong.push(format!("{thing} is hidden or gone: {has_moved}"));
            }
        }
        let settled = placing.settle(&both.ours, self.first, own, &first.transform());
        let theirs = both.number(both.stage.linked(first.reference, known::STANDS_ON));
        // In a group, the game asks the lowest thing whether points matter.
        let ignores_points = |item: &Item<'_>| item.facing.is_some() || item.traits.stacks_when_snapped;
        if settled.on != theirs && ignores_points(own) == ignores_points(lowest) {
            wrong.push(format!("stands on {:?}, theirs {theirs:?}", settled.on));
        }
        let joined = both.stage.take_joined();
        assert!(joined.iter().all(|(from, _)| *from == first.reference));
        let joined: Vec<_> = joined.into_iter().filter_map(|(_, to)| both.number(to)).collect();
        if settled.shares_power != joined {
            wrong.push(format!("shares power with {:?}, theirs {joined:?}", settled.shares_power));
        }
        Outcome { has_moved, is_linked: theirs.is_some(), is_joined: !joined.is_empty(), wrong }
    }
}

/// Marks differences that come from where the search for the ground begins.
const INSIDE: &str = "inside";

/// A view in which a thing may snap to something, or is above it.
fn aim(random: &mut Random, both: &Both, own: &Item<'_>, hold: &Hold, gone: &[usize], now: &View) -> View {
    let (place, heading) = hold.pose(now);
    let noise = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 20.0));
    let goal = fitting(random, both, own, heading, gone).unwrap_or_else(|| {
        let rest: Vec<_> = (0..both.placed.len()).filter(|thing| !gone.contains(thing)).collect();
        if rest.is_empty() {
            return place;
        }
        let other = &both.ours.things[rest[random.below(rest.len() as u32) as usize]];
        other.place.point(other.bounds.center().with_z(other.bounds.max.z)) + Vec3::Z * (own.foot + 30.0)
    });
    let eye = now.place + goal + noise - place;
    View { place: eye, player: eye - Vec3::Z * 120.0, eyes: eye.z, ..*now }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_is_taken_up_goes_to_the_same_places() {
    let parts = load(&PARTS);
    let game = prepare();
    let rules: Rules = game.settings(0);
    let steps: Steps = game.settings(0);
    let (mut pictures, mut groups, mut moved, mut linked, mut joined) = (0, 0, 0, 0, 0);
    let (mut inside, mut others) = (0, Vec::new());
    for scene in 0..400 {
        let mut random = Random::new(1200 + scene);
        let mut both = Both::new(&game);
        let (bench, what) = settle(&mut both, &parts, &mut random);
        let first = random.below(both.placed.len() as u32) as usize;
        let places: Vec<_> = both.placed.iter().map(Placed::transform).collect();
        let heading = random.between(0.0, 6.0);
        let ahead = from_angles(AngleOrder::Zxy, Vec3::Z * heading) * Vec3::Y;
        let mut now = look(places[first].translation - ahead * 300.0 + Vec3::Z * 50.0, heading, -0.1);
        both.look(now);
        let Some(taken) = Taken::new(&mut both, bench, first, random.below(2) == 0) else { continue };

        // The thing in hand, and how it is held.
        let (lowest, is_group) = (taken.lowest, taken.is_group);
        let alone = [first];
        let held = if is_group { &taken.things[..] } else { &alone };
        let blocks = blocks_of_all(&what, held, lowest, &places);
        let points = what[lowest].points();
        let item = Item::new(&Held { blocks: &blocks, ..what[lowest].when_taken(&points, places[lowest]) }, &rules);
        let own_points = what[first].points();
        let own = Item::new(&what[first].when_taken(&own_points, places[first]), &rules);
        if !has_same_sides(&item, items::take(&both.stage, &both.placed[lowest])) {
            continue;
        }
        let mut placing: Placing<usize> = Placing::take_up(&now, &own, &taken.origins[first], what[first].ball.0);
        if is_group {
            // The game still has the middle of what was held before.
            write(at::MIDDLE, 0, placing.hold.middle.to_array());
        }
        let gone = taken.gone();
        gone.iter().for_each(|&thing| both.ours.lift(thing));
        taken.hidden.iter().for_each(|&thing| both.stage.lift(&both.placed[thing]));
        let mut wrong = Vec::new();
        for picture in 0..8 {
            if picture > 0 && random.below(4) > 0 {
                now = next_view(&mut random, &now);
            }
            if picture % 3 == 2 {
                now = aim(&mut random, &both, &own, &placing.hold, &gone, &now);
            }
            both.look(now);
            wrong = taken.compare_picture(&both, &mut placing, &item, &now, (&rules, &steps));
            pictures += 1;
            if !wrong.is_empty() {
                break;
            }
            for &thing in taken.things.iter().chain([&first]) {
                both.placed[thing].follow();
                both.stage.sync(&both.placed[thing]);
            }
        }
        if wrong.is_empty() {
            if random.below(3) == 0 {
                // It is put back to where it was, or almost.
                let gap = Vec3::X * [0.0, 0.2, 0.5][random.below(3) as usize];
                let Origin { place, angles } = taken.origins[first];
                both.placed[first].set_pose(place + gap, angles.z);
            }
            let outcome = taken.put_down(&mut both, &placing, [&own, &item]);
            groups += usize::from(is_group);
            moved += usize::from(outcome.has_moved);
            linked += usize::from(outcome.is_linked);
            joined += usize::from(outcome.is_joined);
            assert!(outcome.wrong.is_empty(), "{scene} {is_group} at the end: {:#?}", outcome.wrong);
        }
        if wrong.first().is_some_and(|first| first == INSIDE) {
            inside += 1;
        } else if !wrong.is_empty() {
            others.push(format!("{scene} {is_group} {first} {lowest} {}: {wrong:#?}", what[lowest].name));
        }
    }
    println!("{pictures} pictures, {groups} groups, {moved} moved, {linked} linked, {joined} joined");
    println!("{inside} inside, {} others", others.len());
    others.iter().take(8).for_each(|other| println!("{other}"));
    assert!(groups > 15 && moved > 50 && linked > 10 && joined > 3);
    // As for a single thing, the edges of what is below decide now and then.
    assert!(others.len() <= 14 && inside <= 75, "{} others", others.len());
}
