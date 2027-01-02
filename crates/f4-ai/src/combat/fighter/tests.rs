//! A whole fighter in a made-up world, without the game.

mod world;

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    ActorKey,
    time::{TimeStamp, Timer},
};

use glam::Vec3;

use self::world::{ENEMY, ME, Made, SPELL, key};
use super::{
    Acting, Beginning, Field, Guide, Lent, Presence, Rules, Warrior,
    mind::{Standing, plant},
};
use crate::combat::{
    aim::ViewRank,
    area::{Bounds, HeldArea, Kind, Places, Purpose},
    attacks::Combatant,
    board::keys,
    controller::{Entry, Group as _, Joining, Line, Loaded, Parts, Saved, Stance, Tick},
    events::{Event, HoldArea, PathState},
    state::{Place, Report},
    tree::outline,
};

type Somebody = Acting<Made, Standing>;
type Change = fn(&mut Presence);
type Resting = (Warrior<Made, Standing>, Lent<Made>);

/// The version of the newest saves.
const NEWEST: u8 = 69;
/// How long a frame takes, in seconds.
const FRAME: f32 = 0.1;

fn guide() -> Arc<Guide<Made, Standing>> {
    Arc::new(Guide { rules: Rules::default(), trees: plant::<Somebody>(outline::all()).unwrap() })
}

fn beginning() -> Beginning {
    Beginning {
        entry: Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false },
        style: None,
        is_absorbed: false,
        here: Place { position: Vec3::ZERO, space: None },
        radius: 40.0,
        turns_head: true,
        can_strafe: true,
    }
}

/// Somebody who has just begun to fight the enemy.
fn begin(world: Made, guide: &Arc<Guide<Made, Standing>>) -> Resting {
    let (me, enemy): (ActorKey, ActorKey) = (key(ME), key(ENEMY));
    let mut field = Field::default();
    let Joining::Begins(group) = field.fights.attack(me, None, enemy, true) else { panic!("nobody fights") };
    let tick = Tick { clock: world.clock, seconds: FRAME };
    let lent = Lent { field, world, random: Random::new(7), tick };
    Acting::begin(me, group, beginning(), Arc::clone(guide), lent).finish()
}

/// Gives somebody one more turn, and says whether the fight is over.
fn turn((warrior, mut lent): Resting, guide: &Arc<Guide<Made, Standing>>) -> (bool, Somebody) {
    lent.world.clock.advance(FRAME);
    lent.tick.clock = lent.world.clock;
    let mut acting = Acting::new(warrior, Arc::clone(guide), lent);
    acting.with_fighter(|fighter, this, _, clock| {
        let known = Report { is_detected: true, is_known: true, detected_at: TimeStamp::now(clock), ..Report::NOTHING };
        let awareness = this.tools.lent.world.awareness();
        fighter.notice(known, &awareness, this, clock);
    });
    let is_over = acting.turn();
    (is_over, acting)
}

/// Lets somebody fight for some frames.
fn fight(mut resting: Resting, guide: &Arc<Guide<Made, Standing>>, frames: u32) -> Resting {
    for _ in 0..frames {
        let (is_over, acting) = turn(resting, guide);
        assert!(!is_over, "the enemy is still there");
        resting = acting.finish();
    }
    resting
}

fn written(acting: &Somebody, numbers: &mut FormNumbers) -> Vec<u8> {
    let mut writer = Writer::new(numbers);
    acting.save(&mut Saved::default(), &mut writer);
    writer.finish()
}

fn has_done(resting: &Resting, what: &str) -> bool {
    resting.1.world.done.iter().any(|done| done == what)
}

#[test]
fn a_fight_goes_from_its_beginning_to_its_end() {
    let guide = guide();
    let mut resting = fight(begin(Made::new(), &guide), &guide, 50);
    assert_eq!(resting.0.fighter.target(), Some(key(ENEMY)));
    assert_eq!(resting.0.fighter.kept.len(), 3, "both ways to look, and what keeps their place");
    let first = |what: &str| resting.1.world.done.iter().position(|done| done == what);
    assert!(first("take") < first("draw") && first("draw") < first("act"), "they take their gun, draw it, and shoot");
    assert!(has_done(&resting, "turn_to") && resting.0.fighter.current_aim().is_some());

    resting.1.world.enemy_is_dead = true;
    let (is_over, acting) = turn(resting, &guide);
    assert!(is_over, "nobody is left to fight");
    let me: ActorKey = key(ME);
    let mut lent = acting.end();
    assert!(lent.world.keys.is_empty(), "nobody keeps what belonged to the fight");
    assert_eq!(lent.field.places, Places::default());
    assert!(lent.field.fights.groups().all(|(_, group)| !group.is_member(me)));
    assert_eq!(lent.world.done.pop().as_deref(), Some("shows None false"));
}

#[test]
fn a_fight_goes_on_from_a_save() {
    let guide = guide();
    for has_magic in [false, true] {
        let mut world = Made::new();
        world.spells = if has_magic { vec![SPELL] } else { Vec::new() };
        let (warrior, mut lent) = fight(begin(world, &guide), &guide, 30);
        lent.world.done.clear();
        let tick = lent.tick;
        let acting = Acting::new(warrior, Arc::clone(&guide), lent);
        let mut numbers = FormNumbers::default();
        let save = written(&acting, &mut numbers);

        // The field of the other one has to know the group already, as it comes first in a save.
        let load = || {
            let mut world = Made::new();
            world.held = acting.tools.lent.world.held;
            world.spells.clone_from(&acting.tools.lent.world.spells);
            world.clock = tick.clock;
            let mut field = Field::default();
            let begun = field.fights.attack(key(ME), None, key(ENEMY), true);
            assert!(matches!(begun, Joining::Begins(_)));
            let lent = Lent { field, world, random: acting.tools.lent.random.clone(), tick };
            let mut reader = Reader::new(&save, &numbers, NEWEST);
            let loaded =
                Somebody::load(key(ME), None, Arc::clone(&guide), lent, &mut Loaded::default(), &mut reader).unwrap();
            reader.finish().unwrap();
            loaded
        };
        let loaded = load();
        assert_eq!(loaded.tools.lent.world.target, Some(key(ENEMY)));
        hears_everything(loaded);
        let loaded = load();
        let again = written(&loaded, &mut numbers);
        assert_eq!(again.len(), save.len());
        let different: Vec<_> = (0..save.len()).filter(|&at| save[at] != again[at]).collect();
        // Threads that come out of a save get new numbers at first, so that only the next number is another one.
        let is_one_number = matches!(different[..], [first, .., last] if last - first < 4) || different.len() == 1;
        assert!(is_one_number, "it writes what it has read, but for {different:?}");

        let [going_on, loaded] = [acting, loaded].map(|acting| fight(acting.finish(), &guide, 40));
        assert!(going_on.1.world.done.len() > 40);
        assert_eq!(loaded.1.world.done, going_on.1.world.done, "both do the same after that");
    }
}

#[test]
fn magic_shares_the_hands_with_weapons() {
    let guide = guide();
    let mut world = Made::new();
    world.spells.push(SPELL);
    let mut resting = fight(begin(world, &guide), &guide, 10);
    assert!(has_done(&resting, "ready_spell"), "{:?}", resting.1.world.done);
    assert!(has_done(&resting, "begin_cast"), "{:?}", resting.1.world.done);
    assert_eq!(resting.0.plans.len(), 1);
    assert_eq!(resting.0.fighter.aims.all().len(), 1);

    resting.1.world.enemy_is_dead = true;
    let (is_over, acting) = turn(resting, &guide);
    assert!(is_over && acting.end().world.keys.is_empty());
}

#[test]
fn who_cannot_fight_does_nothing() {
    let guide = guide();
    let change: [(Change, bool); 6] = [
        (|presence| presence.is_suspended = true, false),
        (|presence| presence.is_dead = true, true),
        (|presence| presence.is_processed = false, true),
        (|presence| presence.is_only_ridden = true, true),
        (|presence| presence.is_restrained = true, false),
        (|presence| presence.is_in_combat = false, false),
    ];
    for (number, (change, ends)) in change.into_iter().enumerate() {
        let mut resting = fight(begin(Made::new(), &guide), &guide, 5);
        change(&mut resting.1.world.presence);
        resting.1.world.done.clear();
        let (is_over, acting) = turn(resting, &guide);
        assert_eq!(is_over, ends, "case {number}");
        let done = &acting.tools.lent.world.done;
        match number {
            0 => assert!(done.is_empty()),
            5 => assert_eq!(done.last().map(String::as_str), Some("shows None false")),
            _ => assert_eq!(*done, ["shows Some(2) false"], "case {number}"),
        }
    }
}

#[test]
fn who_sits_gets_up_first() {
    let guide = guide();
    let mut resting = fight(begin(Made::new(), &guide), &guide, 5);
    resting.1.world.presence.is_seated = true;
    let (_, acting) = turn(resting, &guide);
    let (mut warrior, mut lent) = acting.finish();
    assert_eq!(lent.world.done.iter().filter(|done| *done == "gets up").count(), 1);

    lent.world.done.clear();
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    acting.with_fighter(|fighter, this, _, _| fighter.pause(this));
    (warrior, lent) = acting.finish();
    assert!(warrior.machine.threads().next().is_none(), "nothing goes on while the fight is paused");
    let (_, acting) = turn((warrior, lent), &guide);
    assert!(acting.tools.lent.world.done.iter().all(|done| done != "gets up"));
}

#[test]
fn who_is_far_away_has_a_tree_for_that() {
    let guide = guide();
    for (is_near, root) in [(true, "Root - Combat"), (false, "Root - LowCombat")] {
        let mut world = Made::new();
        world.presence.is_near = is_near;
        let (warrior, _) = fight(begin(world, &guide), &guide, 15);
        let first = warrior.machine.threads().next().and_then(|thread| thread.path().next());
        assert_eq!(first.map(|node| guide.trees.node(node).name), Some(Name::new(root)));
    }
}

#[test]
fn a_package_can_keep_somebody_from_noticing_the_fight() {
    let guide = guide();
    let (me, enemy): (ActorKey, ActorKey) = (key(ME), key(ENEMY));
    let world = Made::new();
    let mut field = Field::default();
    let Joining::Begins(group) = field.fights.attack(me, None, enemy, true) else { panic!("nobody fights") };
    let tick = Tick { clock: world.clock, seconds: FRAME };
    let lent = Lent { field, world, random: Random::new(7), tick };
    let beginning = Beginning { is_absorbed: true, ..beginning() };
    let mut acting = Somebody::begin(me, group, beginning, guide, lent);
    assert!(acting.fighter().is_inactive());
    acting.take_package(None, true);
    assert!(acting.fighter().is_inactive());
    acting.take_package(None, false);
    assert!(!acting.fighter().is_inactive());
}

#[test]
fn everything_hears_what_it_listens_to() {
    let guide = guide();
    let (warrior, mut lent) = fight(begin(Made::new(), &guide), &guide, 5);
    lent.world.target = None;
    let acting = Acting::new(warrior, Arc::clone(&guide), lent);
    assert_eq!(acting.tools.lent.world.target, Some(key(ENEMY)), "the world knows from the beginning whose turn it is");
    hears_everything(acting);
}

fn hears_everything(mut acting: Somebody) {
    let me: ActorKey = key(ME);
    let to = Vec3::new(700.0, 0.0, 0.0);
    assert!(acting.tell(&Event::Moved { actor: me, to }));
    assert_eq!(acting.tools.lent.field.places.of(me, Purpose::Main), Some(to));

    let view = acting.fighter.views.all()[1];
    assert!(acting.views[view].has_ended());
    let way = Event::PathChanged { actor: me, from: PathState::Building, to: PathState::Following };
    assert!(acting.tell(&way));
    assert!(!acting.views[view].has_ended(), "who walks looks along the way");

    let hit = Event::Hit { attacker: Some(key(ENEMY)), target: me };
    assert!(acting.tell(&hit), "the trees listen to what nobody else does");
}

#[test]
fn who_comes_near_turns_to_the_target_and_begins_anew() {
    let guide = guide();
    let root = |acting: &Somebody| {
        let first = acting.machine.threads().next().and_then(|thread| thread.path().next());
        first.map(|node| guide.trees.node(node).name)
    };
    for (distance, turns) in [(100.0, true), (600.0, false)] {
        let mut world = Made::new();
        world.here = Vec3::new(50.0, 0.0, 0.0);
        (world.presence.is_near, world.enemy) = (false, Vec3::new(50.0, distance, 0.0));
        let mut resting = fight(begin(world, &guide), &guide, 15);
        resting.1.world.presence.is_near = true;
        let (warrior, lent) = resting;
        let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
        assert_eq!(acting.change_distance(false, true), turns.then_some(Vec3::new(0.0, distance, 0.0)));
        let (_, acting) = turn(acting.finish(), &guide);
        assert_eq!(root(&acting), Some(Name::new("Root - Combat")));
    }
}

#[test]
fn a_glance_is_gone_when_it_is_over() {
    let guide = guide();
    let (warrior, lent) = fight(begin(Made::new(), &guide), &guide, 5);
    let (views, kept) = (warrior.views.len(), warrior.fighter.kept.len());
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    acting.glance(key(ENEMY), 0.2, Some(0.3), ViewRank::Critical);
    assert_eq!((acting.views.len(), acting.fighter.kept.len()), (views + 1, kept + 1));
    let (warrior, _) = fight(acting.finish(), &guide, 10);
    assert_eq!((warrior.views.len(), warrior.fighter.views.all().len()), (views, views));
    assert_eq!(warrior.fighter.kept.len(), kept);
}

#[test]
fn who_loses_a_position_tells_the_group() {
    let guide = guide();
    let (warrior, lent) = fight(begin(Made::new(), &guide), &guide, 5);
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    let bounds = Bounds::around(Place { position: Vec3::ZERO, space: None }, 2_000.0);
    let until_engaged = HeldArea { purpose: HoldArea::UntilEngaged, bounds, reference: Some(key(8)) };
    let stays = HeldArea { purpose: HoldArea::Hold, reference: None, ..until_engaged };
    let package = Some(Link::new(FormId(0x900)));
    assert!(acting.hold(package, [Some(stays), None, Some(until_engaged)]));
    let (warrior, lent) = fight(acting.finish(), &guide, 15);
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    let held = acting.fighter.areas.best().unwrap();
    assert!(matches!(acting.tools.lent.field.areas.get(held).unwrap().kind, Kind::Hold(_)), "it counts by now");

    let group = acting.fighter.group;
    let lost = |acting: &Somebody| {
        let group = acting.tools.lent.field.fights.group(group).unwrap();
        group.board.get(keys::LOST_AREAS).cloned().unwrap_or_default()
    };
    assert_eq!(lost(&acting), [key(8)], "the fight has begun");

    acting.stop_holding(package);
    assert_ne!(acting.fighter.areas.best(), Some(held));
    assert!(acting.tools.lent.field.areas.get(held).is_none());
}

#[test]
fn a_fighter_answers_for_their_group() {
    let guide = guide();
    let (warrior, lent) = fight(begin(Made::new(), &guide), &guide, 5);
    let enemy: ActorKey = key(ENEMY);
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    let clock = acting.tools.lent.tick.clock;
    assert_eq!((acting.target_count(), acting.targets()), (1, vec![enemy]));
    assert!(!acting.knows(enemy), "nobody has told the group of the enemy");
    assert_eq!(acting.seconds_since_target_attacked(clock), f32::MAX);
    assert!(acting.may_be_at(Vec3::ZERO) && !acting.may_be_at(Vec3::splat(1e6)));
    let attackers = |acting: &Somebody| {
        acting.tools.lent.field.fights.group(acting.fighter.group).unwrap().target(enemy).unwrap().attackers
    };
    assert_eq!(attackers(&acting), 1);

    acting.with_fighter(|fighter, this, settings, clock| fighter.be_hit(enemy, this, settings, clock));
    assert_eq!(acting.seconds_since_target_attacked(clock), 0.0);
    acting.with_fighter(|fighter, this, settings, clock| fighter.set_target(None, this, settings, clock));
    assert_eq!(attackers(&acting), 0);
    assert_eq!(acting.believed_place(), Vec3::ZERO);
}

#[test]
fn lines_wait_for_each_other() {
    let guide = guide();
    let (warrior, mut lent) = fight(begin(Made::new(), &guide), &guide, 5);
    lent.world.done.clear();
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    acting.with_fighter(|fighter, this, _, _| {
        assert!(Parts::say(this, fighter, Line::Attack, false, None));
        assert!(!Parts::say(this, fighter, Line::Attack, false, None), "they have just said it");
        assert!(this.is_quiet(fighter, Line::Attack));
    });
    assert_eq!(acting.tools.lent.world.done, ["says Attack"]);

    acting.with_fighter(|fighter, this, _, _| {
        fighter.board.set(keys::SAY_TAUNT, Timer::STOPPED);
        assert!(!this.is_quiet(fighter, Line::Taunt));
        this.postpone(fighter, Line::Taunt, [3.0, 4.0]);
        assert!(this.is_quiet(fighter, Line::Taunt));
    });
}

#[test]
fn nothing_is_left_of_an_aim_that_was_taken_away() {
    let guide = guide();
    let (warrior, lent) = fight(begin(Made::new(), &guide), &guide, 10);
    let aim = warrior.fighter.aims.all()[0];
    let mut acting = Acting::new(warrior, Arc::clone(&guide), lent);
    acting.with_fighter(|fighter, this, _, _| fighter.pause(this));
    assert!(acting.fighter.aims.all().is_empty() && acting.aim(aim).is_none());
}
