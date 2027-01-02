//! Numbers and orders that were worked out by hand.

use f4_ai::life::{KnockedDown, LifeState, Posture, Weapon};
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    Animation, Body, Bump, Change, Close, Cry, Deed, Evading, Evasion, Hurt, Meeting, Near, Others, Rules, Scene, Site,
    Sphere, Stumble, Wounds,
    fall::{Fall, Falls, Motion},
    limbs::{
        hit_limb,
        lost::{Hidden, HideRules, Struck, Waiting, bone_to_cut},
    },
    push::{Blow, PushRules},
    struck::{Thing, Touch},
};

/// Keeps what is done. Each animation begins if `begins` says so.
#[derive(Default)]
struct Notes {
    begins: bool,
    deeds: Vec<Deed>,
    animations: Vec<Animation>,
}

impl Others for Notes {
    fn act(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }

    fn animate(&mut self, animation: Animation) -> bool {
        self.animations.push(animation);
        self.begins
    }

    fn stagger_strength(&mut self, force: i32) -> u8 {
        (force / 20).clamp(0, 4) as u8
    }
}

struct Somebody {
    body: Body,
    wounds: Wounds,
    posture: Posture,
    notes: Notes,
}

impl Somebody {
    fn new() -> Self {
        Self {
            body: Body {
                thinks: true,
                has_model: true,
                is_in_physics: true,
                has_ragdoll: true,
                has_walker: true,
                ..Body::default()
            },
            wounds: Wounds { near: Some(Near::default()), close: Some(Close::default()), ..Wounds::default() },
            posture: Posture::default(),
            notes: Notes { begins: true, ..Notes::default() },
        }
    }

    fn hurt(&mut self, action: impl FnOnce(&mut Hurt<'_, Notes>)) -> Vec<Deed> {
        let Self { body, wounds, posture, notes } = self;
        let rules = &Rules::default();
        action(&mut Hurt { rules, body, wounds, posture, others: notes });
        std::mem::take(&mut notes.deeds)
    }
}

fn somebody_else() -> ActorKey {
    SlotMap::with_key().insert(())
}

#[test]
fn who_is_thrown_lies_for_a_while_and_gets_up() {
    let mut them = Somebody::new();
    let deeds = them.hurt(|hurt| hurt.throw(Vec3::ZERO, 40.0, Vec3::X, false));
    assert_eq!(deeds.last(), Some(&Deed::PushAway { from: Vec3::ZERO, force: 40.0 }));
    assert_eq!(them.posture.knocked, KnockedDown::AboutToBeThrown);

    let scene = Scene { seconds: 10.0, has_trunk: true, ..Scene::default() };
    them.hurt(|hurt| hurt.update_fall(&scene));
    assert_eq!(them.posture.knocked, KnockedDown::Thrown);
    // 15 seconds: after the second frame, no time is left.
    them.hurt(|hurt| hurt.update_fall(&scene));
    them.hurt(|hurt| hurt.update_fall(&scene));
    assert_eq!(them.posture.knocked, KnockedDown::Thrown);
    assert_eq!(them.hurt(|hurt| hurt.update_fall(&scene)), [Deed::QueueStandUp]);

    them.posture.weapon = Weapon::Drawing;
    them.hurt(|hurt| hurt.stand_up(true, true, false));
    assert_eq!((them.posture.knocked, them.posture.weapon), (KnockedDown::No, Weapon::WantsToDraw));
}

#[test]
fn crippled_legs_keep_people_down() {
    let mut them = Somebody::new();
    them.posture.knocked = KnockedDown::WaitingForGame;
    them.body.crippled_legs = 2;
    them.hurt(|hurt| hurt.stand_up(true, false, false));
    assert_eq!(them.posture.knocked, KnockedDown::Down);
    them.hurt(|hurt| assert!(!hurt.can_fall(false) && hurt.lies_crippled() && !hurt.is_limp()));
}

#[test]
fn whom_nothing_throws_staggers() {
    let mut them = Somebody::new();
    them.body.is_never_knocked_down = true;
    let deeds = them.hurt(|hurt| hurt.throw(Vec3::ZERO, 45.0, Vec3::X, false));
    assert_eq!(deeds, [Deed::SetStaggerStrength(2.0)]);
    assert!(them.posture.is_staggered);
    let mut passes = |seconds| them.wounds.pass(seconds, &mut them.posture);
    passes(2.0);
    passes(0.5);
    assert!(them.posture.is_staggered);
    them.wounds.pass(0.5, &mut them.posture);
    assert!(!them.posture.is_staggered);
}

#[test]
fn nobody_staggers_twice_or_without_strength() {
    let mut them = Somebody::new();
    assert!(them.hurt(|hurt| hurt.stagger(0, Stumble::Blow, None)).is_empty());
    them.hurt(|hurt| hurt.stagger(0, Stumble::Feet, None));
    assert!(them.posture.is_staggered);
    assert!(them.hurt(|hurt| hurt.stagger(4, Stumble::Blow, None)).is_empty());
}

#[test]
fn cries_have_pauses() {
    let mut them = Somebody::new();
    let cry = Cry { is_heard: true, blurs: true };
    assert_eq!(them.hurt(|hurt| hurt.feel_pain(cry, 10.0, false)), [Deed::CryOut]);
    assert!(them.hurt(|hurt| hurt.feel_pain(cry, 11.4, false)).is_empty());
    assert_eq!(them.hurt(|hurt| hurt.feel_pain(cry, 11.5, false)), [Deed::CryOut]);
}

#[test]
fn patience_ends_after_some_pushes() {
    let mut them = Somebody::new();
    if let Some(close) = &mut them.wounds.close {
        close.bump = Some(Bump::Small);
    }
    let bumper = somebody_else();
    let meeting = |now| Meeting { bumper, now, speed: 0.0, is_ghost: false, makes_way: false, has_complaint: true };
    assert!(them.hurt(|hurt| hurt.be_brushed(&meeting(1.0))).is_empty());
    assert!(them.hurt(|hurt| hurt.be_brushed(&meeting(5.9))).is_empty());
    let deeds = them.hurt(|hurt| hurt.be_brushed(&meeting(6.0)));
    let expected = [
        Deed::Halt,
        Deed::MakeWay { bumper, interrupts: true },
        Deed::StopTalking,
        Deed::Complain(bumper),
        Deed::IgnorePlayerDeed,
    ];
    assert_eq!(deeds, expected);
}

/// A plain on which one can go everywhere, or nowhere.
struct Plain(bool);

impl Site for Plain {
    fn nearest(&self, place: Vec3) -> Option<Vec3> {
        self.0.then_some(place)
    }

    fn room(&self, place: Vec3, _: f32, _: f32, _: &[Sphere]) -> Option<Vec3> {
        self.0.then_some(place)
    }
}

#[test]
fn people_go_away_from_who_bumped_into_them() {
    let scene = Evading {
        now: 0.0,
        position: Vec3::ZERO,
        radius: 20.0,
        bumper: Some(Vec3::new(10.0, 0.0, 0.0)),
        is_on_way: false,
        chooses_idle: true,
        is_walking: false,
        walked: None,
        is_held_by_idle: false,
        can_strafe: false,
        crowd: &[],
        player: None,
    };
    let mut them = Somebody::new();
    for (is_open, flees) in [(true, None), (false, Some(150.0))] {
        let deeds = them.hurt(|hurt| assert_eq!(hurt.evade(&scene, &Plain(is_open)), Evasion::Begins));
        let [Deed::Follow(way)] = deeds[..] else { panic!("{deeds:?}") };
        assert_eq!((way.goal, way.flees), (Vec3::new(-150.0, 0.0, 0.0), flees));
    }
    // Then they stand there for 5 seconds.
    let waits = |now| Evading { now, is_on_way: true, ..scene };
    them.hurt(|hurt| assert_eq!(hurt.evade(&waits(3.0), &Plain(true)), Evasion::GoesOn));
    them.hurt(|hurt| assert_eq!(hurt.evade(&waits(7.9), &Plain(true)), Evasion::GoesOn));
    them.hurt(|hurt| assert_eq!(hurt.evade(&waits(8.0), &Plain(true)), Evasion::Ends));
}

#[test]
fn ice_paralyzes_until_it_thaws() {
    let mut them = Somebody::new();
    them.wounds.change = Change::Freezing;
    let deeds = them.hurt(|hurt| hurt.apply_change(None, |_| false, 0.0));
    assert_eq!(deeds, [Deed::ChangeParalysis(1.0), Deed::QueueParalyze]);
    them.wounds.change = Change::Thawing;
    let deeds = them.hurt(|hurt| hurt.apply_change(None, |_| false, 0.0));
    assert_eq!(deeds, [Deed::ChangeParalysis(-1.0), Deed::SeparateParts]);
    assert_eq!(them.wounds.change, Change::None);
}

#[test]
fn dying_ends_in_ash() {
    let mut them = Somebody::new();
    them.body.life = LifeState::Dying;
    them.wounds.change = Change::Ash;
    assert_eq!(them.hurt(|hurt| hurt.apply_change(None, |_| false, 0.0)).last(), Some(&Deed::FinishDeath));
}

#[test]
fn falls_hurt_from_some_height_on() {
    let falls = Falls::default();
    let fall = |distance| Fall { is_player: true, distance, depth: 0.0 };
    assert_eq!(falls.damage(&fall(600.0), 1.0, |damage| damage), 0.0);
    // 100 units more are 10 to the power of 1.65.
    let damage = falls.damage(&fall(700.0), 1.0, |damage| damage);
    assert!((damage - 44.668).abs() < 0.01, "{damage}");
    assert_eq!(falls.damage(&Fall { depth: 0.7, ..fall(700.0) }, 1.0, |damage| damage), 0.0);
}

#[test]
fn water_lets_people_get_up_while_they_drift() {
    let drift = Motion { head: 0.3, root: 0.1 };
    assert!(drift.is_rest(true) && !drift.is_rest(false));
}

#[test]
fn strikes_push_from_nearer_than_shots() {
    let strike = Blow {
        damage: 25.0,
        factor: 1.0,
        direction: Vec3::Y * 3.0,
        place: Vec3::ZERO,
        is_ranged: false,
        has_attacker: true,
    };
    // Half of the way from 35 to 85, for a body that weighs 20 times 0.15 and 3 more.
    let (source, force) = strike.push(20.0, &Default::default(), &PushRules::default());
    assert_eq!((source, force), (Vec3::new(0.0, -1024.0, 0.0), 10.0));
    let (source, _) = Blow { has_attacker: false, ..strike }.push(20.0, &Default::default(), &PushRules::default());
    assert_eq!(source.y, -2048.0);
}

#[test]
fn the_nearest_bone_says_which_limb_it_is() {
    let bones = [Some("spine"), Some("head"), None, Some("head")];
    assert_eq!(hit_limb(["jaw", "head", "spine"], &bones), Some(1));
    assert_eq!(hit_limb(["tail"], &bones), None);
}

#[test]
fn limbs_come_off_where_they_were_hit() {
    let cut = |struck, is_forced| bone_to_cut(struck, is_forced, Some("arm"), || Some("leg"));
    assert_eq!(cut(Struck::Bone("hand"), true), Some("hand"));
    assert_eq!(cut(Struck::Root, false), None);
    assert_eq!(cut(Struck::Root, true), Some("arm"));
    assert_eq!(cut(Struck::Nothing, false), Some("arm"));
    assert_eq!(bone_to_cut(Struck::Nothing, false, None, || Some("leg")), Some("leg"));
}

#[test]
fn limbs_are_hidden_after_a_moment() {
    let mut waiting = Waiting::default();
    let limb = |limb| Hidden { limb, models: (limb, None), is_burst: false };
    waiting.add(limb(1));
    waiting.add(limb(2));
    waiting.add(limb(3));
    let rules = HideRules::default();
    assert!(waiting.pass(0.25, false, &rules, |hidden| hidden.limb == 2).is_empty());
    assert_eq!(waiting.pass(0.1, false, &rules, |_| false), [limb(3), limb(1)]);
}

#[test]
fn what_the_player_holds_does_not_hurt() {
    let crate_ = Thing { mass: 4.0, speed: 5.0, ..Thing::default() };
    assert_eq!(crate_.touch(true, |mass, speed| mass * speed), Touch::Hit(20.0));
    assert_eq!(Thing { is_held: true, ..crate_ }.touch(false, |mass, speed| mass * speed), Touch::None);
}
