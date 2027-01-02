//! A fighter with a target, and nothing else of a fight.

use f4_ai::{
    combat::{
        controller::*,
        events::{Event, Listener},
        state::{Report, Weighing},
    },
    detection::Awareness,
};
use f4_core::{name::Name, random::Random};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};

/// The rest of the fight, in which nothing happens.
struct Nothing;

fn unasked<T>() -> T {
    unreachable!("nobody asks that when the target changes")
}

#[rustfmt::skip]
impl Parts for Nothing {
    fn readiness(&self, _: &Fighter) -> Readiness { unasked() }
    fn condition(&self, _: &Fighter) -> Condition { unasked() }
    fn confidence(&self, _: &Fighter) -> f32 { unasked() }
    fn is_pathing(&self, _: &Fighter) -> bool { unasked() }
    fn is_dead(&self, _: ActorKey) -> bool { true }
    fn is_attacking(&self, _: &Fighter) -> bool { unasked() }
    fn is_striking(&self, _: &Fighter) -> bool { unasked() }
    fn is_in_active_combat(&self, _: &Fighter) -> bool { unasked() }
    fn is_crouching(&self, _: &Fighter) -> bool { unasked() }
    fn stop_moving(&mut self, _: &mut Fighter) { unasked() }
    fn follow_path(&mut self, _: &mut Fighter) { unasked() }
    fn change_stance(&mut self, _: &mut Fighter, _: StanceStep) -> bool { unasked() }
    fn turn_to(&mut self, _: &Fighter, _: Option<LookAt>) {}
    fn announce(&mut self, _: &Fighter, _: Mood) { unasked() }
    fn announce_active(&mut self, _: &Fighter, _: bool) { unasked() }
    fn say(&mut self, _: &mut Fighter, _: Line, _: bool, _: Option<f32>) -> bool { unasked() }
    fn is_quiet(&self, _: &Fighter, _: Line) -> bool { unasked() }
    fn postpone(&mut self, _: &mut Fighter, _: Line, _: [f32; 2]) { unasked() }
    fn report(&self, _: &Fighter, _: ActorKey) -> Report { unasked() }
    fn look(&mut self, _: &Fighter, _: ActorKey) -> Option<Awareness> { None }
    fn was_observed(&self, _: &Fighter, _: ActorKey) -> bool { unasked() }
    fn is_searching(&self, _: &Fighter) -> bool { false }
    fn weigh(&mut self, _: &Fighter) -> Weighing { unasked() }
    fn count_attacker(&mut self, _: &Fighter, _: ActorKey, _: bool) {}
    fn tell_group_of_attack(&mut self, _: &Fighter, _: ActorKey) { unasked() }
    fn has_dangers(&self) -> bool { unasked() }
    fn dangers_changed_at(&self) -> TimeStamp { unasked() }
    fn find_dangers(&mut self, _: &Fighter) -> DangerReport { unasked() }
    fn prepare_weapons(&mut self, _: &mut Fighter) { unasked() }
    fn update_weapons(&mut self, _: &mut Fighter) { unasked() }
    fn renew_weapons(&mut self, _: &mut Fighter, _: bool) {}
    fn update_tree(&mut self, _: &mut Fighter) { unasked() }
    fn restart_tree(&mut self, _: &mut Fighter) { unasked() }
    fn abort_tree(&mut self, _: &mut Fighter, _: Name) { unasked() }
    fn end_tree(&mut self, _: &mut Fighter) { unasked() }
    fn update_area(&mut self, _: &mut Fighter, _: AreaKey) -> Option<u32> { unasked() }
    fn update_selector(&mut self, _: &mut Fighter, _: SelectorKey) -> u32 { unasked() }
    fn select(&mut self, _: &Fighter, _: SelectorKey) -> Option<ActorKey> { unasked() }
    fn is_valid_target(&self, _: &Fighter, _: ActorKey) -> bool { unasked() }
    fn update_aim(&mut self, _: &mut Fighter, _: AimKey) { unasked() }
    fn rank_aim(&self, _: AimKey) -> Option<[u32; 2]> { None }
    fn renew_aim(&mut self, _: &Fighter, _: AimKey) {}
    fn is_aim_new(&self, _: AimKey, _: Clock) -> bool { false }
    fn aim_manner(&self, _: &Fighter, _: AimKey) -> AimManner { unasked() }
    fn update_view(&mut self, _: &mut Fighter, _: ViewKey) -> Option<u32> { unasked() }
    fn hold_view(&mut self, _: &Fighter) {}
    fn end_aim(&mut self, _: &Fighter, _: AimKey) { unasked() }
    fn end_view(&mut self, _: &Fighter, _: ViewKey) { unasked() }
    fn end_area(&mut self, _: &Fighter, _: AreaKey) { unasked() }
    fn end_selector(&mut self, _: &Fighter, _: SelectorKey) { unasked() }
    fn hear(&mut self, _: &mut Fighter, _: Listener, _: &Event) { unasked() }
}

/// Somebody who has just begun to fight.
pub fn fighter(actor: ActorKey, clock: Clock) -> Fighter {
    let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
    let mut random = Random::new(1);
    Fighter::new(actor, GroupId(1), entry, &FightSettings::default(), &mut random, clock)
}

/// Gives them somebody to fight.
pub fn set_target(fighter: &mut Fighter, target: Option<ActorKey>, clock: Clock) {
    fighter.set_target(target, &mut Nothing, &FightSettings::default(), clock);
}
