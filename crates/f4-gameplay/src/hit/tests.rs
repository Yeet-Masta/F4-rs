//! Hits between two people whose numbers are easy to work with by hand.

use slotmap::KeyData;

use super::*;

const HEALTH_OF_ALL: f32 = 200.0;

/// Two people without any values, whose perks change one number.
#[derive(Default)]
struct Plain {
    /// At which place perks double the number.
    doubled: Option<Place>,
}

impl Fighters for Plain {
    fn value(&self, _: Side, _: Link<ActorValue>) -> f32 {
        0.0
    }

    fn limited_value(&self, _: Side, _: Link<ActorValue>) -> f32 {
        0.0
    }

    fn full_health(&self) -> f32 {
        HEALTH_OF_ALL
    }

    fn ask_perks(&mut self, question: &PerkQuestion<'_>, number: f32) -> f32 {
        if self.doubled == Some(question.place) { number * 2.0 } else { number }
    }

    fn sees_aggressor(&mut self, _: bool) -> i32 {
        100
    }

    fn is_immune(&self, _: Link<DamageType>) -> bool {
        false
    }

    fn armor_over(&self, _: Option<Link<ActorValue>>) -> f32 {
        0.0
    }

    fn cast(&mut self, _: Link<Any>) {}

    fn faces_danger(&mut self) -> bool {
        true
    }

    fn is_faced(&mut self) -> bool {
        true
    }

    fn node_of_limb(&self, _: Option<u8>) -> Option<(Vec3, Option<BodyKey>)> {
        None
    }

    fn reach(&mut self) -> Option<Reach> {
        None
    }
}

fn key(number: u64) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | number).into()
}

fn target() -> Target<'static> {
    Target {
        key: key(2),
        is_player: false,
        level: 1,
        place: Vec3::new(0.0, 100.0, 0.0),
        height: 120.0,
        is_processed: true,
        is_dead: false,
        is_bleeding_out: false,
        is_invulnerable: false,
        is_in_kill_move: false,
        is_striking: false,
        is_blocking: false,
        cannot_block: false,
        shield: None,
        weapon_stagger: None,
        has_weapon: false,
        is_weapon_drawn: false,
        body: None,
        awareness: Awareness { seconds_in_fight: Some(30.0), group: None },
    }
}

/// Lets something happen to somebody whom nobody attacks.
fn hit(target: &Target<'static>, fighters: &mut Plain, action: impl Fn(&mut Bout<'_, '_, Plain>) -> f32) -> f32 {
    hit_by(None, target, fighters, action)
}

/// Lets something happen to somebody.
fn hit_by(
    aggressor: Option<&Aggressor<'static>>,
    target: &Target<'static>,
    fighters: &mut Plain,
    action: impl Fn(&mut Bout<'_, '_, Plain>) -> f32,
) -> f32 {
    action(&mut Bout {
        forms: &Forms::default(),
        rules: &Rules::default(),
        difficulty: Difficulty::Normal,
        vats: Vats::Off,
        vats_target: None,
        aggressor,
        target: Some(target),
        fighters,
        random: &mut Random::new(1),
    })
}

const BLAST: Blast<'static> =
    Blast { source: None, weapon: None, damage: 100.0, power: 0.25, stagger: 0, is_nobodys: false };

#[test]
fn explosions_hurt_by_their_power() {
    let health = hit(&target(), &mut Plain::default(), |bout| bout.explosion(Hit::default(), &BLAST).health);
    assert_eq!(health, 25.0);
}

#[test]
fn perks_change_what_explosions_do() {
    let mut fighters = Plain { doubled: Some(places::INCOMING_EXPLOSION) };
    let health = hit(&target(), &mut fighters, |bout| bout.explosion(Hit::default(), &BLAST).health);
    assert_eq!(health, 50.0);
}

#[test]
fn who_is_invulnerable_loses_nothing() {
    let target = Target { is_invulnerable: true, ..target() };
    let health = hit(&target, &mut Plain::default(), |bout| bout.harm(70.0).health);
    assert_eq!(health, 0.0);
}

#[test]
fn nobody_is_to_blame_for_a_trap() {
    hit(&target(), &mut Plain::default(), |bout| {
        let trap = Trap { source: Some(key(3)), damage: 12.0, push: 5.0, ..Trap::default() };
        let hit = bout.trap(&trap);
        assert_eq!((hit.aggressor, hit.source, hit.target), (None, Some(key(3)), Some(key(2))));
        assert_eq!((hit.health, hit.push), (12.0, 5.0));
        hit.health
    });
}

#[test]
fn things_do_not_hurt_who_threw_them() {
    let thrown = |is_own| Collision { damage: 30.0, is_own, ..Collision::default() };
    for (is_own, expected) in [(true, 0.0), (false, 30.0)] {
        let health = hit(&target(), &mut Plain::default(), |bout| bout.collision(&thrown(is_own)).health);
        assert_eq!(health, expected);
    }
}

#[test]
fn shields_hold_off_a_part() {
    let shield = Some(Shield { rating: 2, stagger: 0 });
    let target = Target { is_blocking: true, shield, ..target() };
    let aggressor = Aggressor {
        key: key(1),
        is_player: false,
        level: 1,
        place: Vec3::ZERO,
        is_bashing: false,
        is_sneaking: false,
        is_harmless: false,
        attack: None,
        unarmed: None,
        shield: None,
        ammo: None,
        weapon_condition: 1.0,
        crippled_arms: 0,
    };
    hit_by(Some(&aggressor), &target, &mut Plain::default(), |bout| {
        let trap = Trap { source: Some(key(3)), damage: 50.0, ..Trap::default() };
        assert_eq!(bout.trap(&trap).health, 50.0, "nobody blocks a trap");
        let hit = bout.harm(50.0);
        assert!(hit.marks.contains(Marks::BLOCKED) && !hit.marks.contains(Marks::BLOCKED_WITH_WEAPON));
        // A quarter of the rating, and 0.08.
        assert!((hit.part_blocked - 0.58).abs() < 1e-6, "{}", hit.part_blocked);
        assert!((hit.health - 21.0).abs() < 1e-4, "{}", hit.health);
        hit.health
    });
}

#[test]
fn hits_without_damage_keep_what_they_are() {
    let mut hit = Hit { health: 10.0, total: 12.0, stagger: 2, ..Hit::marked(Marks::CRITICAL | Marks::MELEE) };
    hit.take_damage_away();
    assert_eq!((hit.health, hit.total, hit.stagger, hit.marks), (0.0, 0.0, 0, Marks::MELEE));
}

#[test]
fn numbers_that_are_too_large_become_the_lowest() {
    let numbers = [2.9, -2.9, 3.0e9, f32::INFINITY, f32::NAN];
    assert_eq!(numbers.map(whole), [2, -2, i32::MIN, i32::MIN, i32::MIN]);
}
