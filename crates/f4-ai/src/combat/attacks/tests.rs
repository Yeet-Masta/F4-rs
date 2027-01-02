use f4_core::name::Name;
use f4_forms::equipment::{Weapon, WeaponKind};
use f4_world::time::TimeStamp;

use self::fighter::{Fighter, TARGET, key};
use super::{
    AttackState, Blow, BowContext, Burst, GunContext, GunState, HandContext, HiddenReload, Memory, Missile, Question,
    Shots, StrikeContext, Striking, Task, ThrowContext,
    blocks::{self, Blocking, BlockingDanger},
    bows::BowShot,
    guns, strikes,
};
use crate::combat::{
    aim::AimFlags,
    board::keys,
    tree::{
        Next,
        outline::{self, Words},
    },
};

mod fighter;

const AUTOMATIC: u32 = Weapon::IS_AUTOMATIC;

fn with_gun(flags: u32) -> (Fighter, GunContext) {
    let mut who = Fighter::new(WeaponKind::Gun, flags);
    let item = who.item;
    let context = who.after(0.0, |turn| GunContext::new(&item, turn));
    (who, context)
}

fn with_blows(blow: Blow) -> (Fighter, StrikeContext) {
    let mut who = Fighter::new(WeaponKind::OneHandSword, 0);
    who.distance = 50.0;
    who.add_attack("slow", 0, 0.8);
    who.add_attack("quick", 0, 0.2);
    who.add_attack("pommel", 1 << 1, 0.3);
    let item = who.item;
    let context = who.after(0.0, |turn| StrikeContext::new(blow, &item, turn));
    (who, context)
}

#[test]
fn every_task_and_question_of_these_trees_is_known() {
    fn words(node: &outline::Outline, unknown: &mut Vec<&'static str>) {
        let mut look = |words: Words| {
            unknown.extend(Task::from_words(&words).is_none().then_some(words.name));
            Ok::<_, std::convert::Infallible>(())
        };
        let Ok(_) = node.clone().try_map(&mut |_, task| look(task), &mut |_, _: Words| Ok(()));
    }
    let trees = ["ActionEquipmentSelector", "Gun", "Bow", "Grenade", "Throw", "Melee", "Block"];
    let mut unknown = Vec::new();
    for (name, tree) in outline::all() {
        if trees.iter().any(|other| Name::new(other) == name) {
            words(&tree, &mut unknown);
        }
    }
    assert!(unknown.is_empty(), "{unknown:?}");
    assert_eq!(Question::from_words(&Words { name: "nothing", given: Vec::new() }), None);
}

#[test]
fn a_burst_ends_after_its_time_and_the_next_one_waits() {
    let (mut who, context) = with_gun(AUTOMATIC);
    let (mut burst, next) = who.after(1.0, |turn| Burst::enter(&context, turn));
    assert_eq!((next, who.done()), (Next::Stay, vec!["StartFiring".to_owned(), "shoots".to_owned()]));
    assert!(who.aims[context.aim.unwrap()].flags.contains(AimFlags::FIRING));

    who.is_shooting = true;
    assert_eq!(who.after(0.01, |turn| burst.update(&context, turn)), Next::Stay);
    assert!(who.done().is_empty());
    assert_eq!(who.after(60.0, |turn| burst.update(&context, turn)), Next::Stay);
    assert_eq!(who.done(), ["StopFiring"]);
    assert!(!burst.fire_timer.is_started() && burst.pause_timer.is_started());
    assert_eq!(who.after(60.0, |turn| burst.update(&context, turn)), Next::Restart);
}

#[test]
fn a_burst_breaks_off_when_the_target_cannot_be_hit_any_more() {
    let (mut who, context) = with_gun(AUTOMATIC);
    let (mut burst, _) = who.after(1.0, |turn| Burst::enter(&context, turn));
    who.is_shooting = true;
    who.can_hit = false;
    assert_eq!(who.after(0.2, |turn| burst.update(&context, turn)), Next::Fail);
}

#[test]
fn nobody_shoots_without_bullets_or_at_a_target_that_nobody_knows_of() {
    for spoil in [|who: &mut Fighter| who.bullets = 0, |who: &mut Fighter| who.state.target.report.is_known = false] {
        let (mut who, context) = with_gun(0);
        spoil(&mut who);
        assert_eq!(who.after(1.0, |turn| Shots::enter(&context, turn)).1, Next::Fail);
        assert!(who.done().is_empty());
    }
}

#[test]
fn covering_fire_swaps_the_aims_and_swaps_them_back() {
    let (mut who, mut context) = with_gun(0);
    let (aim, covering) = (context.aim.unwrap(), context.covering_aim.unwrap());
    assert!(who.aims[covering].flags.contains(AimFlags::DISABLED));
    assert!(who.after(0.0, |turn| context.begin_covering(turn)));
    assert_eq!(context.current_aim, Some(covering));
    assert!(who.aims[aim].flags.contains(AimFlags::INACTIVE));
    assert!(!who.aims[covering].flags.contains(AimFlags::DISABLED));
    who.after(0.0, |turn| context.end_covering(turn));
    assert_eq!(context.current_aim, Some(aim));
    assert!(!who.aims[aim].flags.contains(AimFlags::INACTIVE));
    assert!(who.aims[covering].flags.contains(AimFlags::DISABLED));

    // Who shoots at something beside the target does not cover anybody.
    who.aims[aim].target = Some(key(TARGET + 1));
    assert!(!who.after(0.0, |turn| context.begin_covering(turn)));
}

#[test]
fn an_empty_gun_is_loaded_at_once_and_others_when_the_target_is_out_of_sight() {
    let (mut who, context) = with_gun(0);
    who.state.target.seen_at = TimeStamp::now(who.clock);
    let should_reload = |who: &mut Fighter, loaded, seconds| {
        who.loaded = loaded;
        who.after(seconds, |turn| context.should_reload(turn))
    };
    assert!(should_reload(&mut who, 0.0, 0.0));
    assert!(!should_reload(&mut who, 0.1, 0.0));
    assert!(should_reload(&mut who, 0.1, 60.0));
    assert!(!should_reload(&mut who, 1.0, 0.0));
    who.gun_state = GunState::Reloading;
    assert!(!should_reload(&mut who, 0.0, 0.0));
}

#[test]
fn bullets_that_are_loaded_one_by_one_go_on_until_the_gun_is_full() {
    const LOADS_EACH_SHOT: u32 = 1 << 3;
    let (mut who, context) = with_gun(LOADS_EACH_SHOT);
    who.rules.guns.single_reload_chance = 1.0;
    let mut hear = |bullets, event| {
        who.bullets = bullets;
        who.after(0.0, |turn| guns::reload_on(Name::new(event), &context, turn));
        who.done()
    };
    assert_eq!(hear(7, "ReloadComplete"), ["Reload"]);
    assert!(hear(8, "ReloadComplete").is_empty());
    assert!(hear(7, "weaponFire").is_empty());
}

#[test]
fn a_bow_is_drawn_held_and_let_go() {
    let mut who = Fighter::new(WeaponKind::Bow, 0);
    let item = who.item;
    let context = who.after(0.0, |turn| BowContext::new(&item, turn));
    let (mut shot, next) = who.after(1.0, |turn| BowShot::enter(&context, turn));
    assert_eq!((next, who.done()), (Next::Stay, vec!["DrawBow".to_owned()]));
    who.attack = AttackState::BowDrawn;
    assert_eq!(who.after(0.5, |turn| shot.update(&context, turn)), Next::Stay);
    assert!(shot.hold_timer.is_started() && who.done().is_empty());
    assert_eq!(who.after(9.0, |turn| shot.update(&context, turn)), Next::Stay);
    assert_eq!(who.done(), ["ReleaseBow", "says Attack"]);
    who.attack = AttackState::BowNextAttack;
    assert_eq!(who.after(0.5, |turn| shot.update(&context, turn)), Next::Ascend);

    who.attack = AttackState::BowDrawn;
    who.after(0.0, |turn| BowShot::exit(&context, turn));
    assert_eq!(who.done(), ["LowerBow"]);
}

#[test]
fn grenades_keep_their_distance_in_time_for_the_whole_group() {
    let mut who = Fighter::new(WeaponKind::Grenade, 0);
    let item = who.item;
    let mut context = who.after(100.0, |turn| ThrowContext::new(Missile::Grenade, &item, turn));
    assert_eq!(context.radius, 400.0);
    assert_eq!(who.after(0.0, |turn| context.throw_at_target(turn)), Next::Stay);
    assert_eq!(who.done(), ["Throw", "says ThrowGrenade"]);
    assert_eq!(who.group.value(keys::GRENADE_THROWN), TimeStamp::now(who.clock));
    assert_eq!(who.after(0.1, |turn| context.throw_at_target(turn)), Next::Fail);

    // Somebody else of the group waits as well.
    context.thrown_at = TimeStamp::NEVER;
    assert_eq!(who.after(0.1, |turn| context.throw_at_target(turn)), Next::Fail);
    assert_eq!(who.after(100.0, |turn| context.throw_at_target(turn)), Next::Stay);
}

#[test]
fn only_a_grenade_that_reaches_enough_targets_is_for_a_group() {
    let mut who = Fighter::new(WeaponKind::Grenade, 0);
    let item = who.item;
    let mut context = who.after(100.0, |turn| ThrowContext::new(Missile::Grenade, &item, turn));
    assert_eq!(who.after(0.0, |turn| context.throw_at_group(turn)), Next::Fail);
    who.others = vec![key(TARGET + 1)];
    // The aim of this grenade goes to where the fighter stands, and everybody else is too far away from there.
    assert_eq!(who.after(0.0, |turn| context.throw_at_group(turn)), Next::Fail);
    who.distance = 300.0;
    assert_eq!(who.after(0.0, |turn| context.throw_at_group(turn)), Next::Stay);
}

#[test]
fn a_blow_that_comes_too_late_is_not_chosen() {
    let (mut who, mut context) = with_blows(Blow::Weapon);
    assert_eq!(context.strikes.len(), 2);
    (who.will_be_struck, who.seconds_until_struck) = (true, 0.5);
    let (striking, next) = who.after(0.0, |turn| Striking::enter(&mut context, turn));
    assert_eq!((next, striking.strike), (Next::Stay, Some(Name::new("quick"))));
    assert_eq!(who.done(), ["strikes quick", "says Attack"]);

    // It needs a rest now, and the other one is too slow.
    assert_eq!(who.after(1.0, |turn| Striking::enter(&mut context, turn)).1, Next::Fail);
    who.will_be_struck = false;
    let (striking, _) = who.after(0.0, |turn| Striking::enter(&mut context, turn));
    assert_eq!(striking.strike, Some(Name::new("slow")));
}

#[test]
fn a_blow_ends_with_its_animation() {
    let (mut who, mut context) = with_blows(Blow::Weapon);
    let (mut striking, _) = who.after(0.0, |turn| Striking::enter(&mut context, turn));
    who.strike = AttackState::Swing;
    assert_eq!(who.after(0.1, |turn| striking.update(&context, turn)), Next::Stay);
    who.strike = AttackState::NextAttack;
    assert_eq!(who.after(0.1, |turn| striking.update(&context, turn)), Next::Ascend);
    assert_eq!(who.board.value(keys::ANIMATED_ATTACK), TimeStamp::now(who.clock));
}

#[test]
fn nobody_strikes_what_is_out_of_reach() {
    let (mut who, mut context) = with_blows(Blow::Weapon);
    who.distance = context.reach + 1.0;
    assert_eq!(who.after(0.0, |turn| Striking::enter(&mut context, turn)).1, Next::Fail);
}

#[test]
fn special_attacks_need_a_rest() {
    let (mut who, mut context) = with_blows(Blow::Weapon);
    assert_eq!(who.after(0.0, |turn| strikes::begin_special(&context, turn)), Next::Stay);
    assert_eq!(who.attack, AttackState::Swing);
    assert_eq!(who.after(1.0, |turn| strikes::update_special(&mut context, turn)), Next::Ascend);
    assert_eq!(who.after(1.0, |turn| strikes::begin_special(&context, turn)), Next::Fail);
    assert_eq!(who.after(60.0, |turn| strikes::begin_special(&context, turn)), Next::Stay);
}

#[test]
fn who_blocks_knows_their_attacks_only_after_a_look() {
    let (mut who, mut context) = with_blows(Blow::Bash);
    let mut before = context.clone();
    assert_eq!(who.after(0.0, |turn| blocks::begin_bash(&mut before, turn)), Next::Fail);
    context.gather(&who, &who.rules.strikes);
    assert_eq!(who.after(0.0, |turn| blocks::begin_bash(&mut context, turn)), Next::Stay);
    assert_eq!(who.done(), ["strikes pommel", "says Bash"]);
}

#[test]
fn a_blow_is_blocked_until_no_other_one_comes() {
    let (mut who, _) = with_blows(Blow::Bash);
    assert_eq!(who.after(0.0, Blocking::enter_for_blow).1, Next::Fail);
    (who.target_strike, who.will_be_struck) = (AttackState::Draw, true);
    let (mut blocking, next) = who.after(0.0, Blocking::enter_for_blow);
    assert_eq!((next, who.done()), (Next::Stay, vec!["Block".to_owned()]));
    assert_eq!(who.after(0.3, |turn| blocking.update(turn)), Next::Descend);
    assert!(blocking.is_bashing());
    assert_eq!(who.after(0.0, |turn| blocking.update(turn)), Next::Stay);

    let mut update = |who: &mut Fighter| {
        // Between two thoughts about striking with the shield.
        who.after(0.3, |turn| blocking.update(turn));
        who.after(5.0, |turn| blocking.update(turn))
    };
    assert_eq!(update(&mut who), Next::Stay);
    who.will_be_struck = false;
    assert_eq!(update(&mut who), Next::Ascend);
    who.after(0.0, |turn| blocking.exit(turn));
    assert_eq!(who.done(), ["StopBlock"]);
}

#[test]
fn who_blocks_a_danger_waits_a_while_after_it() {
    let mut who = Fighter::new(WeaponKind::Mace, 0);
    assert_eq!(who.after(0.0, BlockingDanger::enter).1, Next::Fail);
    who.is_danger_ahead = true;
    let (mut blocking, _) = who.after(0.0, BlockingDanger::enter);
    assert_eq!(who.after(1.0, |turn| blocking.update(turn)), Next::Stay);
    assert!(!blocking.calm_timer.is_started());
    who.is_danger_ahead = false;
    assert_eq!(who.after(1.0, |turn| blocking.update(turn)), Next::Stay);
    assert!(blocking.calm_timer.is_started());
    who.after(4.0, |turn| blocking.update(turn));
    let mut surprised = blocking;
    assert_eq!(who.after(0.1, |turn| blocking.update(turn)), Next::Ascend);

    // Another danger in the last moment begins it all again.
    who.is_danger_ahead = true;
    assert_eq!(who.after(0.0, |turn| surprised.update(turn)), Next::Stay);
    assert!(!surprised.calm_timer.is_started());
}

#[test]
fn things_are_taken_once() {
    let mut who = Fighter::new(WeaponKind::Gun, 0);
    let mut hand = HandContext::new(0, &who);
    assert_eq!(hand.weapon_kind(&who), outline::weapon::GUN);
    assert_eq!(who.after(0.0, |turn| hand.take(turn)), Next::Stay);
    assert_eq!(who.done(), ["takes it", "has it"]);
    assert_eq!(who.after(0.0, |turn| hand.take(turn)), Next::Stay);
    assert_eq!(who.done(), ["has it"]);
    assert!(!hand.has_changed(&who, who.clock));
    who.wanted = None;
    assert!(hand.has_changed(&who, who.clock));
    assert_eq!(hand.role(&who), outline::item::NONE);
}

#[test]
fn who_hides_to_load_comes_back() {
    use crate::combat::events::PathState;

    let (mut who, _) = with_gun(0);
    let place = who.after(0.0, guns::HidingPlace::find).unwrap();
    let (mut reload, next) = who.after(0.0, |turn| HiddenReload::enter(place, turn));
    assert_eq!((next, who.done()), (Next::Stay, vec!["Reload".to_owned(), "walks".to_owned()]));
    assert_eq!(who.after(0.1, |turn| reload.update(turn)), Next::Stay);
    who.path = PathState::Completed;
    assert_eq!(who.after(0.1, |turn| reload.update(turn)), Next::Stay);
    assert_eq!((reload.path, who.done()), (None, vec!["stops walking".to_owned()]));
    // Once the gun is loaded, they go back.
    assert_eq!(who.after(0.1, |turn| reload.update(turn)), Next::Stay);
    assert_eq!((reload.start, who.done()), (None, vec!["walks".to_owned()]));
    assert_eq!(who.after(0.1, |turn| reload.update(turn)), Next::Ascend);
}

#[test]
fn nothing_is_remembered_by_default() {
    assert_eq!(Memory::default(), Memory::Nothing);
}
