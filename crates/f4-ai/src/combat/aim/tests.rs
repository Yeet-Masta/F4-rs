//! Aims in a small world, with values that one can work out.

use f4_core::{crc::crc32, name::Name, random::Random};
use f4_forms::{FormId, Link, projectile::Projectile};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::{Vec2, Vec3};
use slotmap::{Key, KeyData};

use super::{
    Aim, AimFlags, AimSettings, Aimer, Aims, Goal, GroupTraces, Manner, Moment, Obstacle, Purpose, Rank, Shooting,
    Shot, Stand, Surroundings, View, ViewRank, ViewSettings,
};
use crate::{
    combat::{
        controller::{AimManner, Choice, Class, Loaded, Saved, Thing, Things},
        events::PathState,
        state::{Report, TargetSight, VisibilitySettings},
    },
    detection::{Awareness, BodyPart},
    packages::places::Space,
};

/// A fighter at the origin who looks north, a target, and somebody else.
#[derive(Clone, Debug)]
struct World {
    target: Vec3,
    velocity: Vec3,
    obstacle: Option<Obstacle>,
    fall: f32,
    may_attack: bool,
    is_attacking: bool,
}

const TARGET: u64 = 2;
const OTHER: u64 = 3;
/// How high weapons and eyes are, and the middle of a body.
const MIDDLE: f32 = 50.0;

fn key<K: From<KeyData>>(who: u64) -> K {
    KeyData::from_ffi(1 << 32 | who).into()
}

impl Default for World {
    fn default() -> Self {
        let target = Vec3::Y * 1000.0;
        Self { target, velocity: Vec3::ZERO, obstacle: None, fall: 0.0, may_attack: true, is_attacking: false }
    }
}

impl Surroundings for World {
    type Stance = ();

    fn person(&self, reference: ReferenceKey) -> Option<ActorKey> {
        Some(reference.data().into())
    }
    fn place(&self, reference: ReferenceKey) -> Option<Vec3> {
        Some(if reference == key(TARGET) { self.target } else { Vec3::ZERO })
    }
    fn distance_squared(&self, _: ReferenceKey) -> f32 {
        self.target.length_squared()
    }
    fn is_player(&self, _: ActorKey) -> bool {
        false
    }
    fn is_opponent(&self, _: ActorKey) -> bool {
        true
    }
    fn is_unobstructed(&mut self, _: ActorKey) -> bool {
        true
    }
    fn look(&mut self, _: ActorKey) -> Option<Awareness> {
        None
    }
    fn noticed(&self, _: ActorKey) -> Option<Awareness> {
        None
    }
    fn traces(&self, _: ActorKey) -> Option<GroupTraces> {
        None
    }
    fn spot(&self, _: ReferenceKey, part: Option<BodyPart>) -> Vec3 {
        Vec3::Z * if part == Some(BodyPart::Feet) { 0.0 } else { MIDDLE }
    }
    fn width(&self, _: ActorKey) -> f32 {
        40.0
    }
    fn height(&self, _: ActorKey) -> f32 {
        MIDDLE * 2.0
    }
    fn eye_level(&self, _: ActorKey) -> f32 {
        MIDDLE
    }
    fn direction(&self, _: ActorKey) -> Vec2 {
        Vec2::ZERO
    }
    fn heading(&self) -> f32 {
        0.0
    }
    fn looks_at(&self, _: ActorKey) -> Option<Vec3> {
        None
    }
    fn face(&self, _: ReferenceKey) -> Option<Vec3> {
        Some(self.target)
    }
    fn anticipate(&self, _: ReferenceKey, seconds: f32) -> Vec3 {
        self.target + self.velocity * seconds
    }
    fn extents(&self) -> f32 {
        0.0
    }
    fn stance(&self) {}
    fn eye_level_in(&self, (): ()) -> f32 {
        MIDDLE
    }
    fn head_in(&self, (): (), _: Vec3) -> Option<Vec3> {
        None
    }
    fn anticipate_stand(&self, _: f32) -> Stand {
        Stand::default()
    }
    fn is_mobile(&self) -> bool {
        true
    }
    fn may_attack(&self) -> bool {
        self.may_attack
    }
    fn allow_attacks(&mut self, are_allowed: bool) {
        self.may_attack = are_allowed;
    }
    fn is_attacking(&self) -> bool {
        self.is_attacking
    }
    fn place_ahead(&self, _: [f32; 2], _: f32) -> Option<Vec3> {
        Some(Vec3::X)
    }
    fn node(&self, _: Name, _: u8) -> Option<Vec3> {
        None
    }
    fn muzzle_in(&self, (): (), _: u8, _: Vec2) -> Option<Vec3> {
        Some(Vec3::Z * MIDDLE)
    }
    fn depth(&self) -> f32 {
        10.0
    }
    fn fall(&self, _: Link<Projectile>) -> f32 {
        self.fall
    }
    fn obstacle(&self, _: Option<Link<Projectile>>, _: f32, _: [Vec3; 2]) -> Option<Obstacle> {
        self.obstacle
    }
    fn blast_reaches(&self, _: Vec3, _: ActorKey) -> bool {
        true
    }
    fn breaking_damage(&self, _: ReferenceKey, _: f32, _: f32) -> Option<f32> {
        None
    }
    fn can_walk(&self, _: [Vec3; 2]) -> bool {
        true
    }
    fn is_clear(&self, _: [Vec3; 2]) -> bool {
        true
    }
}

fn at(seconds: f32) -> Clock {
    let mut clock = Clock::default();
    clock.advance(seconds);
    clock
}

/// What the fighter knows of a target that stands in plain sight.
fn in_sight() -> TargetSight {
    let report = Report { is_known: true, is_suspected: true, ..Report::NOTHING };
    let visible_part = Some(BodyPart::Torso);
    TargetSight { report, is_in_sight: true, is_unobstructed: true, visible_part, ..TargetSight::UNKNOWN }
}

/// Does something with an aim at some time.
fn then<R>(
    world: &mut World,
    sight: &TargetSight,
    seconds: f32,
    action: impl FnOnce(&mut Moment<'_, World>) -> R,
) -> R {
    action(&mut Moment {
        aimer: Aimer { actor: key(1), target: Some(key(TARGET)), sight },
        world,
        settings: &AimSettings::default(),
        random: &mut Random::new(1),
        clock: at(seconds),
        seconds: 0.0,
    })
}

fn bullet(speed: f32) -> Aim {
    let projectile = Some(Link::new(FormId(7)));
    let shot = Shot { projectile, speed, blast_radius: 0.0, range: 2000.0, node: None };
    Aim::shoot(shot, Rank::Medium, &AimSettings::default())
}

fn shooting(aim: &Aim) -> &Shooting {
    match &aim.manner {
        Manner::Shoot(shooting) => shooting,
        other => panic!("{other:?} does not shoot"),
    }
}

#[test]
fn a_shot_meets_a_target_that_walks() {
    let mut world = World { velocity: Vec3::X * 300.0, ..World::default() };
    let mut aim = bullet(1000.0);
    then(&mut world, &in_sight(), 1.0, |moment| aim.update(moment));
    // It flies for a little more than a second, as the target gets farther away. One guess is not enough for that.
    let seconds = aim.place.x / 300.0;
    let distance = (aim.place - Vec3::Z * MIDDLE).length();
    assert!(seconds > 1.01 && (distance / 1000.0 - seconds).abs() < 0.033, "{} {seconds}", aim.place);
    assert!(aim.flags.contains(AimFlags::LONG_RANGE) && aim.has_aim());
}

#[test]
fn a_shot_that_falls_goes_higher() {
    let mut world = World { fall: 600.0, ..World::default() };
    let mut aim = bullet(2000.0);
    then(&mut world, &in_sight(), 1.0, |moment| aim.update(moment));
    // It falls by 75 units in the half of a second that it flies.
    assert!((aim.place.z - MIDDLE - 75.0).abs() < 2.0, "{}", aim.place);
    assert_eq!(shooting(&aim).target_place, Vec3::new(0.0, 1000.0, MIDDLE));
}

#[test]
fn who_has_something_in_the_way_is_blocked_after_a_while() {
    let wall = Obstacle { reference: None, place: Vec3::Y * 100.0, part: 0.1 };
    let mut world = World { obstacle: Some(wall), ..World::default() };
    let mut aim = bullet(f32::MAX);
    let sight = in_sight();
    then(&mut world, &sight, 1.0, |moment| aim.update(moment));
    assert!(!then(&mut world, &sight, 1.0, |moment| aim.can_hit(20.0, moment)));
    assert!(aim.flags.contains(AimFlags::FAILED) && !aim.flags.contains(AimFlags::BLOCKED));
    then(&mut world, &sight, 2.0, |moment| aim.update(moment));
    assert!(!aim.flags.contains(AimFlags::BLOCKED));
    then(&mut world, &sight, 2.5, |moment| aim.update(moment));
    assert!(aim.flags.contains(AimFlags::BLOCKED));

    world.obstacle = None;
    assert!(then(&mut world, &sight, 2.5, |moment| aim.can_hit(20.0, moment)));
    assert!(!aim.flags.contains(AimFlags::BLOCKED) && !shooting(&aim).is_blocked());
}

#[test]
fn another_opponent_is_as_good_as_the_target() {
    let other = Obstacle { reference: Some(key(OTHER)), place: Vec3::Y * 100.0, part: 0.1 };
    let mut world = World { obstacle: Some(other), ..World::default() };
    let mut aim = bullet(f32::MAX);
    let place = Vec3::X * 50.0;
    assert!(then(&mut world, &in_sight(), 1.0, |moment| aim.can_hit_from(place, None, Goal::Target, moment)));
    aim.flags.remove(AimFlags::OFFENSIVE);
    assert!(!then(&mut world, &in_sight(), 1.0, |moment| aim.can_hit_from(place, None, Goal::Target, moment)));
}

#[test]
fn covering_fire_goes_to_where_the_target_vanished() {
    let vanished = TargetSight {
        seen_place: Vec3::new(300.0, 400.0, 0.0),
        visible_place: Vec3::new(300.0, 400.0, 90.0),
        seen_at: TimeStamp::now(at(1.0)),
        ..TargetSight::UNKNOWN
    };
    let mut aim = bullet(f32::MAX);
    then(&mut World::default(), &vanished, 3.0, |moment| aim.update(moment));
    // Without covering fire, nobody can be hit.
    assert_eq!(aim.current_rank, Rank::None);
    aim.flags.insert(AimFlags::COVERING_FIRE);
    then(&mut World::default(), &vanished, 3.0, |moment| aim.update(moment));
    assert_eq!(aim.place, Vec3::new(300.0, 400.0, 90.0));
}

#[test]
fn a_target_within_reach_matters_more() {
    let mut aim = Aim::strike(200.0, 2000.0, Rank::Medium);
    let mut world = World::default();
    then(&mut world, &in_sight(), 1.0, |moment| aim.update(moment));
    assert_eq!((aim.place, aim.current_rank), (Vec3::new(0.0, 1000.0, MIDDLE), Rank::Medium));
    world.target = Vec3::Y * 150.0;
    then(&mut world, &in_sight(), 1.1, |moment| aim.update_if_due(moment));
    assert_eq!(aim.current_rank, Rank::Medium, "it is not time yet");
    then(&mut world, &in_sight(), 1.3, |moment| aim.update_if_due(moment));
    assert_eq!(aim.current_rank, Rank::VeryHigh);
}

#[test]
fn some_remember_where_they_saw_the_target() {
    let mut aim = Aim::follow(f32::MAX, true, Rank::Low);
    let mut world = World::default();
    then(&mut world, &in_sight(), 1.0, |moment| aim.update(moment));
    let behind_wall =
        TargetSight { is_unobstructed: false, seen_place: Vec3::X, seen_at: TimeStamp::now(at(1.0)), ..in_sight() };
    then(&mut world, &behind_wall, 2.0, |moment| aim.update(moment));
    assert_eq!(aim.place, Vec3::X);
    then(&mut world, &behind_wall, 12.0, |moment| aim.update(moment));
    assert_eq!(aim.place, Vec3::new(0.0, 1000.0, MIDDLE), "that is too long ago");
}

#[test]
fn who_copies_an_aim_looks_to_the_same_side() {
    let mut aim = Aim::copy(key(TARGET), Rank::Low);
    then(&mut World::default(), &in_sight(), 1.0, |moment| aim.update(moment));
    assert_eq!(aim.place, Vec3::new(0.0, 1000.0 + 2048.0, MIDDLE));
}

#[test]
fn attacks_are_allowed_again() {
    let mut world = World::default();
    let mut aims = Aims::default();
    let aim = aims.insert(Aim::disable(AimFlags::NO_ATTACKS, Rank::High, &mut world));
    assert!(!world.may_attack);
    assert!(aims.remove(aim, &mut world).is_some() && world.may_attack);

    let flags = AimFlags::NO_ATTACKS | AimFlags::NOT_WHILE_ATTACKING;
    let mut aim = Aim::disable(flags, Rank::High, &mut world);
    world.is_attacking = true;
    then(&mut world, &in_sight(), 1.0, |moment| aim.update(moment));
    assert_eq!((aim.current_rank, world.may_attack), (Rank::None, true));
}

#[test]
fn a_shot_that_goes_on_comes_first() {
    let clock = at(1.0);
    let ranks = |aim: &Aim| aim.ranks().map_or(0, |[rank, _]| rank);
    let door = Aim::at(Vec3::X, Rank::Critical, clock);
    let mut gun = bullet(1000.0);
    assert_eq!(gun.ranks(), None, "it has no place yet");
    gun.set_place(Vec3::Y, clock);
    assert!(ranks(&gun) < ranks(&door));
    gun.begin_firing(clock);
    assert!(ranks(&gun) > ranks(&door));
    gun.end_firing();
    assert_eq!(ranks(&gun), 0x3_0005, "a medium rank, an attack, and one that reaches far");
}

#[test]
fn arms_aim_where_the_body_does_not_turn_to() {
    let arms = [0.5, 0.7];
    let mut aim = bullet(1000.0);
    assert_eq!(aim.body_manner(Some(arms), 15.0), AimManner::Reach(arms));
    assert_eq!(aim.body_manner(None, 15.0), AimManner::Race(15.0));
    aim.flags.insert(AimFlags::NO_AIMING);
    assert_eq!(aim.body_manner(Some(arms), 15.0), AimManner::Free);
    // Who strikes turns the whole body.
    let aim = Aim::strike(100.0, 1000.0, Rank::Medium);
    assert_eq!(aim.body_manner(Some(arms), 15.0), AimManner::Race(15.0));
}

#[test]
fn an_aim_is_found_by_what_it_is_for() {
    let (purpose, clock) = (Purpose::new(FormId(0x1234), 1), at(1.0));
    assert_eq!((purpose, purpose.slot()), (Purpose(0x12_3401), 1));
    let mut aims = Aims::default();
    let mut of_fighter = Choice::default();
    for place in [Vec3::X, Vec3::Y] {
        of_fighter.add(aims.insert(Aim { purpose, ..Aim::at(place, Rank::Low, clock) }));
    }
    let mut world = World::default();
    let first = of_fighter.all()[0];
    assert_eq!(then(&mut world, &in_sight(), 1.0, |it| aims.place_for(&of_fighter, purpose, it)), Some(Vec3::X));
    aims.get_mut(first).unwrap().flags.insert(AimFlags::INACTIVE);
    assert_eq!(then(&mut world, &in_sight(), 1.0, |it| aims.place_for(&of_fighter, purpose, it)), Some(Vec3::Y));
    let other = Purpose::new(FormId(0x1234), 0);
    assert_eq!(then(&mut world, &in_sight(), 1.0, |it| aims.place_for(&of_fighter, other, it)), None);
}

#[test]
fn a_glance_begins_later_and_ends() {
    let settings = ViewSettings::default();
    let mut world = World::default();
    let rank = ViewRank::High;
    let mut view = View::glance(key(OTHER), 0.5, Some(0.3), rank, &settings, &mut Random::new(1), at(1.0));
    let ranks = [1.4, 1.6, 1.8, 2.0].map(|seconds| {
        then(&mut world, &in_sight(), seconds, |it| view.update(None, &settings, &VisibilitySettings::default(), it));
        view.rank()
    });
    assert_eq!(ranks, [None, Some(rank), Some(rank), None]);
    assert!(view.has_ended() && view.place == world.target);
}

#[test]
fn nobody_looks_along_a_way_that_is_over() {
    let settings = ViewSettings::default();
    let mut view = View::of_way(ViewRank::Low);
    let look = |view: &mut View, seconds| {
        let visibility = VisibilitySettings::default();
        then(&mut World::default(), &in_sight(), seconds, |moment| view.update(None, &settings, &visibility, moment));
        view.rank()
    };
    assert_eq!(look(&mut view, 1.0), None);
    view.change_way(PathState::Building, PathState::Following);
    assert_eq!(look(&mut view, 2.0), Some(ViewRank::Low));
    assert_eq!(view.place, Vec3::X);
    view.change_way(PathState::Following, PathState::Completed);
    assert_eq!((look(&mut view, 3.0), view.has_ended()), (None, true));
}

#[test]
fn fighters_look_into_near_faces_or_to_where_they_aim() {
    let settings = ViewSettings::default();
    let door = Aim::at(Vec3::NEG_X, Rank::Low, at(1.0));
    let mut view = View::of_target(ViewRank::Low);
    let mut world = World::default();
    let mut look = |world: &mut World, sight: &TargetSight, aim| {
        let visibility = VisibilitySettings::default();
        then(world, sight, 1.0, |moment| view.update(aim, &settings, &visibility, moment));
        view.rank().map(|_| view.place)
    };
    assert_eq!(look(&mut world, &in_sight(), Some(&door)), Some(Vec3::NEG_X), "the target is far away");
    // Without an aim, it matters where the target was seen last, if that is in front of them.
    let seen_at = TimeStamp::now(at(0.5));
    let vanished = |visible_place| TargetSight { seen_at, visible_place, ..TargetSight::UNKNOWN };
    assert_eq!(look(&mut world, &vanished(Vec3::Y * 900.0), None), Some(Vec3::Y * 900.0));
    assert_eq!(look(&mut world, &vanished(Vec3::Y * -900.0), None), None);
    world.target = Vec3::Y * 300.0;
    assert_eq!(look(&mut world, &in_sight(), Some(&door)), Some(world.target));
}

/// Knows people by the numbers of their keys.
struct Names;

impl Things for Names {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(reference.data().as_ffi() as u32)
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        (id.0 != 0).then(|| key(id.0.into()))
    }
    fn actor(&self, _: FormId) -> Option<ActorKey> {
        None
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, _: Thing) -> Class {
        Class(0)
    }
    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }
    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> f4_formats::Result<()> {
        Ok(())
    }
}

#[test]
fn saves_have_an_aim_in_the_order_of_the_original() {
    let data = [
        &1.5_f32.to_le_bytes()[..],
        &2.0_f32.to_le_bytes(),
        &(-3.0_f32).to_le_bytes(),
        // A form of the first plugin, both ranks, the purpose and the flags.
        &[0x40, 0, 2],
        &3_u32.to_le_bytes(),
        &5_u32.to_le_bytes(),
        &0x701_u32.to_le_bytes(),
        &0x805_u32.to_le_bytes(),
        // It was brought up to date half a second ago, for a quarter.
        &(-0.5_f32).to_le_bytes(),
        &0.25_f32.to_le_bytes(),
        // How far away, whether it remembers, and how near.
        &900.0_f32.to_le_bytes(),
        &[1],
        &128.0_f32.to_le_bytes(),
    ]
    .concat();
    let class = Class(crc32(0, *b"CombatMeleeAimController"));
    let mut aim = Aim::of_class(class).unwrap();
    let (numbers, clock) = (FormNumbers::default(), at(4.0));
    let mut reader = Reader::new(&data, &numbers, 24);
    aim.load(&Names, clock, &mut reader).unwrap();
    reader.finish().unwrap();
    assert_eq!((aim.rank, aim.current_rank, aim.purpose.slot()), (Rank::Medium, Rank::VeryHigh, 1));
    assert_eq!(aim.flags, AimFlags::ACTIVE | AimFlags::OFFENSIVE | AimFlags::CHECKS);
    assert!(aim.target == Some(key(TARGET)) && !aim.is_new(clock));

    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    aim.save(&Names, clock, &mut writer);
    assert_eq!(writer.finish(), data);
    assert!(Aim::of_class(Class::named("CombatAreaStandard")).is_none());
}
