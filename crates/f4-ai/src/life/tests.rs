//! Small cases that show what the comparisons with the game cannot: how things go over time, with numbers by hand.

use f4_core::formulas::movement::Diving;
use f4_save::actor::Attention;
use f4_world::ActorKey;
use slotmap::SlotMap;

use super::*;

/// Writes down what others have to do. Every animation takes this long.
struct Log {
    deeds: Vec<Deed>,
    seconds: Option<f32>,
}

impl Others for Log {
    fn act(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }

    fn animate(&mut self, _: Animation) -> Option<f32> {
        self.seconds
    }

    fn person(&self, _: ActorKey) -> Person {
        Person { is_known_enemy: true, ..Person::default() }
    }

    fn random_below(&mut self, _: u32) -> u32 {
        0
    }
}

struct Case {
    rules: Rules,
    who: Subject,
    life: Life,
    log: Log,
}

impl Case {
    /// Somebody close to the player, with a model and a ragdoll.
    fn new() -> Self {
        let [actor, player] = actors();
        let who = Subject {
            attention: Some(Attention::High),
            has_model: true,
            has_ragdoll: true,
            ..Subject::new(actor, player)
        };
        let life = Life { near: Some(Near::default()), close: Some(Close::default()), ..Life::default() };
        Self { rules: Rules::default(), who, life, log: Log { deeds: Vec::new(), seconds: Some(1.0) } }
    }

    fn actor(&mut self) -> ActorLife<'_, Log> {
        ActorLife { rules: &self.rules, who: &self.who, life: &mut self.life, others: &mut self.log }
    }

    /// Kills them as the player does it.
    fn kill(&mut self) {
        let scene = Scene { is_body_ready: true, can_be_pushed: true, force: 1.0, has_law: true, ..Scene::default() };
        let kill = Kill { attacker: Some(self.who.player), is_told: true, ..Kill::default() };
        self.actor().kill(&kill, &scene);
    }

    fn has(&self, deed: Deed) -> bool {
        self.log.deeds.contains(&deed)
    }
}

fn actors<const N: usize>() -> [ActorKey; N] {
    let mut actors = SlotMap::<ActorKey, ()>::with_key();
    std::array::from_fn(|_| actors.insert(()))
}

#[test]
fn a_death_takes_three_seconds() {
    let mut case = Case::new();
    case.kill();
    assert_eq!((case.life.state, case.life.killer), (LifeState::Dying, Some(case.who.player)));
    assert!(case.life.is_murder && case.has(Deed::MarkMurderer) && !case.life.is_settled);
    for _ in 0..5 {
        case.actor().wait_to_die(0.5);
        assert_eq!(case.life.state, LifeState::Dying);
    }
    assert!(!case.has(Deed::Tell(News::Dead { killer: case.life.killer })));
    case.actor().wait_to_die(0.5);
    assert_eq!(case.life.state, LifeState::Dead);
    assert!(case.has(Deed::Tell(News::Dead { killer: case.life.killer })) && case.life.is_settled);

    case.log.deeds.clear();
    case.kill();
    assert_eq!(case.log.deeds, [], "nobody dies twice");

    // The largest number means that they are dead already.
    case.life = Life {
        state: LifeState::Dying,
        close: Some(Close { dying_seconds: f32::MAX, ..Close::default() }),
        ..Life::default()
    };
    case.actor().wait_to_die(0.5);
    assert_eq!(case.life.state, LifeState::Dead);
}

#[test]
fn far_away_a_death_takes_no_time() {
    let mut case = Case::new();
    case.who.attention = Some(Attention::Low);
    (case.life.near, case.life.close) = (None, None);
    case.kill();
    assert!(case.life.state == LifeState::Dead && case.life.died_unseen);
    assert!(!case.has(Deed::BeginRagdoll) && case.has(Deed::AddDeathItems));
}

#[test]
fn who_cannot_be_killed_gets_up_again() {
    let mut case = Case::new();
    case.who.bleedout_health = 30.0;
    let essential = Sources { by_record: true, ..Sources::default() };
    let attacker = Some(case.who.player);
    case.actor().kill(&Kill { attacker, ..Kill::default() }, &Scene { essential, ..Scene::default() });
    assert_eq!((case.life.state, case.life.down_seconds), (LifeState::EssentialDown, 10.0));
    assert_eq!(case.life.near.map(|near| near.bleedout_rate), Some(2.0), "30 of health, over 15 seconds");
    assert!(case.life.state.is_dead() && !case.life.state.is_dead_for_good());

    case.actor().wait_to_get_up(9.5);
    assert_eq!(case.life.state, LifeState::EssentialDown);
    case.who.is_fighting = true;
    case.actor().wait_to_get_up(9.5);
    assert_eq!(case.life.down_seconds, 0.5, "not while fighting others");
    case.who.is_fighting = false;
    case.actor().wait_to_get_up(0.5);
    assert_eq!((case.life.state, case.life.down_seconds), (LifeState::Alive, 2.0));
    assert!(case.has(Deed::Recover));
}

#[test]
fn only_the_player_kills_the_protected() {
    let [player, other] = actors();
    let protected = Protection { is_protected: true, ..Protection::default() };
    let can = |state, attacker| protected.allows_killing(state, false, attacker, player);
    assert!(can(LifeState::Alive, Some(player)) && !can(LifeState::Alive, Some(other)) && !can(LifeState::Alive, None));
    assert!(can(LifeState::Reanimated, Some(other)), "magic protects nobody");
    // A script that says no wins over the record.
    let no = Sources { by_script: Some(false), by_record: true, by_quest: true };
    assert_eq!(Protection::new(LifeState::Alive, no, Sources::default()), Protection::default());
}

#[test]
fn a_death_can_wait() {
    let mut case = Case::new();
    case.actor().hold_death(false);
    case.kill();
    assert_eq!(case.life.state, LifeState::Alive);
    case.actor().wait_for_death(14.0, false);
    case.actor().wait_for_death(5.0, true);
    assert!(case.life.near.is_some_and(|near| near.deferral.is_held()), "time stands still in the air");
    case.log.deeds.clear();
    case.actor().wait_for_death(1.0, false);
    assert_eq!(case.log.deeds, [Deed::QueueKill { damage: 0.0, is_told: true, is_limp: false }]);
    assert!(case.life.near.is_some_and(|near| !near.deferral.is_held()));
}

struct Ages;

impl Effects<u32> for Ages {
    fn age(&self, effect: u32) -> f32 {
        effect as f32
    }

    fn limit(&self, _: ActorKey, _: Option<u32>) -> f32 {
        2.0
    }
}

#[test]
fn the_oldest_follower_goes_first() {
    let [commander, one, two, three] = actors();
    let mut commands = Commands::default();
    let mut add =
        |actor, effect| commands.set_commander(Follower { actor, effect: Some(effect) }, Some(commander), &Ages);
    assert_eq!(add(one, 5), Vec::<u32>::new());
    assert!(add(two, 9).is_empty());
    assert_eq!(add(three, 1), [9]);
    assert_eq!(commands.followers(commander).iter().map(|follower| follower.actor).collect::<Vec<_>>(), [one, three]);
    // They still obey until the end of their magic says otherwise.
    assert_eq!(commands.commander(two), Some(commander));
}

#[test]
fn only_the_player_drowns() {
    let mut who = Swimmer {
        is_player: true,
        depth: 1.0,
        longest_breath: 2.0,
        full_health: 100.9,
        way_up: 100.0,
        walk_speed: 100.0,
        ..Swimmer::default()
    };
    let (depths, diving) = (Depths::default(), Diving::default());
    let drown = |who: &Swimmer| {
        let (mut wetness, mut breath) = (Wetness::default(), 2.0);
        (0..3).map(|_| wetness.update(1.0, &mut breath, who, &depths, &diving)).collect::<Vec<_>>()
    };
    let splashes = drown(&who);
    assert_eq!(splashes[0], [Splash::PlayerSwims, Splash::Enters, Splash::Surfaces]);
    assert_eq!(splashes[2], [Splash::Drowns { damage: 20.0 }], "a fifth of 100");
    who.is_player = false;
    assert_eq!(drown(&who)[2], [Splash::Surfaces]);
}

#[test]
fn one_body_goes_every_ten_seconds() {
    let people: [ActorKey; 20] = actors();
    let seconds = |place: usize| if place == 7 { 90.0 } else { 20.0 };
    let bodies: Vec<_> = people
        .iter()
        .enumerate()
        .map(|(place, actor)| Body { actor: *actor, dead_seconds: (place < 15).then(|| seconds(place)) })
        .collect();
    let mut remover = BodyRemover::default();
    let limits = BodyLimits::default();
    assert_eq!(remover.update(0.1, false, &bodies, &limits), [people[7]]);
    assert_eq!(remover.update(9.9, false, &bodies, &limits), []);
    assert_eq!(remover.update(0.2, false, &bodies[1..], &limits), [], "14 may lie around");
}

#[test]
fn summoned_creatures_take_longer_to_go() {
    let times = FadeTimes::default();
    let who = Fader { is_summoned: true, has_model: true, ..Fader::default() };
    let mut seen = Visibility::<()>::default();
    seen.vanish_and_delete();
    seen.appear(false);
    assert_eq!(seen.fading, Fading::OutAndDelete, "nothing stops it");
    let gone: Vec<bool> = (0..4).map(|_| seen.update(0.9, None, &who, &times).is_deleted).collect();
    assert_eq!(gone, [false, false, false, true]);
}

#[test]
fn midnight_is_counted_wrong() {
    assert_eq!([hours_between(8.0, 10.5), hours_between(23.0, 1.0)], [2.5, 45.0]);
}
