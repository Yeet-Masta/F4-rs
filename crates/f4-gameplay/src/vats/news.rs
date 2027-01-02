//! What V.A.T.S. makes of shots, hits and deaths.

use f4_ai::perks::Place;
use f4_forms::{Forms, equipment::Weapon};
use f4_world::ReferenceKey;

use super::{
    Vats, VatsSettings,
    command::{Command, CommandKey, Hit, State},
    critical,
    playback::stop,
    stage::{Menu, Order, Picture, Sound, Stage},
};
use crate::projectile::ProjectileKey;

/// The place where perks give all action points back for killing somebody: the chance for it, from 0 to 1.
pub const ACTION_POINTS_FOR_KILL: Place = Place(107);

/// What V.A.T.S. changes in a shot that has just left its weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It is only for show: it cannot hit anybody.
    ForShow,
    /// It hits its target, whatever it touches.
    AlwaysHits,
    /// It is a critical hit.
    Critical,
}

/// What happened to somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Who did it.
    pub cause: Option<ReferenceKey>,
    /// To whom.
    pub target: Option<ReferenceKey>,
    /// The command whose hit it was, if it was one.
    pub command: Option<CommandKey>,
    /// What it does, if it was a hit in a fight.
    pub hit: Hit,
}

impl Vats {
    /// Somebody has shot. `weapon` has the flags of what they shot with, and `shots` all that left it.
    pub fn hear_shot(
        &mut self,
        settings: &VatsSettings,
        forms: &Forms,
        stage: &mut dyn Stage,
        (shooter, weapon): (ReferenceKey, u32),
        shots: &[ProjectileKey],
    ) {
        let (Some(key), Some(&shot)) = (self.queue.first(), shots.first()) else { return };
        let command = self.queue[key].clone();
        if self.attacker != Some(shooter) || command.shots == 0 || !command.deed.is_attack() {
            return;
        }
        let is_player = shooter == stage.player();
        let is_for_show = self.is_next_for_show(command.fake_part);
        let mut mark = |shots: &[ProjectileKey], mark| {
            for &shot in shots {
                stage.order(Order::Mark(shot, mark));
            }
        };
        if is_for_show {
            mark(shots, Mark::ForShow);
        }
        if command.is(State::BY_STRANGER) {
            mark(&shots[..1], Mark::AlwaysHits);
        }
        if command.is(State::CRITICAL_NEXT) {
            mark(shots, Mark::Critical);
            mark(&shots[..1], Mark::AlwaysHits);
            if is_player {
                if command.is(State::COSTS_CHARGE) {
                    stage.order(Order::SpendMeter);
                }
                stage.order(Order::Picture(Picture::Critical));
            }
            self.queue[key].state.remove(State::CRITICAL_NEXT);
        }
        if weapon & Weapon::IS_AUTOMATIC == 0 || self.flying == [None; 2] {
            self.set_first_projectile(settings, forms, stage, Some(shot));
        }
        self.flying[1] = Some(shot);

        let command = &self.queue[key];
        if is_player
            && !command.state.intersects(State::DONE_ONCE | State::CRITICAL)
            && command.is(State::HITS | State::RUNS)
        {
            stage.order(Order::ChargeMeter);
        }
        if !is_for_show {
            self.count_down(key);
        }
        if self.queue[key].shots == 0 {
            stop(&self.queue[key], stage, shooter);
        }
    }

    /// Whether the next shot of a burst is only for show.
    fn is_next_for_show(&mut self, part: f32) -> bool {
        if part <= 0.0 {
            return false;
        }
        self.fake_shots += part;
        let is_for_show = self.fake_shots >= 1.0;
        if is_for_show {
            self.fake_shots -= 1.0;
        }
        is_for_show
    }

    fn count_down(&mut self, key: CommandKey) {
        let command = &mut self.queue[key];
        command.shots = command.shots.saturating_sub(1);
        command.state.insert(State::DONE_ONCE);
        self.has_hit = true;
    }

    /// Something that flies has a model now.
    pub fn hear_model(
        &mut self,
        settings: &VatsSettings,
        forms: &Forms,
        stage: &mut dyn Stage,
        projectile: ProjectileKey,
    ) {
        if self.flying[0].or(self.flying[1]) == Some(projectile) {
            let mut director = std::mem::take(&mut self.director);
            director.notice_model(&mut self.moment(settings, forms, stage, 0.0), projectile);
            self.director = director;
        }
    }

    /// Somebody was hit.
    pub fn hear_blow(&mut self, settings: &VatsSettings, stage: &mut dyn Stage, blow: &Blow) {
        if let Some(attacker) = self.attacker {
            if blow.cause == Some(attacker) {
                self.count_blow(stage, blow, attacker);
            }
            return;
        }
        let player = stage.player();
        let Some(target) = blow.target.filter(|&target| target != player) else { return };
        if settings.director.shows_kills
            && blow.cause == Some(player)
            && blow.hit.contains(Hit::KILLS)
            && !stage.is_open(Menu::Vats)
            && stage.body(target).is_some_and(|target| !target.is_dead)
        {
            let state = State::RUNS | State::HITS | State::CRITICAL | State::DONE_ONCE | State::MAY_CHAIN;
            let deed = stage.weapon(player).deed();
            self.show(settings, stage, Command { state, ..Command::new(deed, Some(target)) }, true);
        }
    }

    /// Counts a blow of the command that is done now.
    fn count_blow(&mut self, stage: &mut dyn Stage, blow: &Blow, attacker: ReferenceKey) {
        let Some(key) = self.queue.first().filter(|&first| blow.command == Some(first)) else { return };
        let Some(target) = blow.target.filter(|_| blow.target == self.target) else { return };
        let command = &mut self.queue[key];
        if !command.deed.is_blow() {
            return;
        }
        if !command.is(State::PAIRED)
            && stage.body(target).is_some_and(|target| target.is_actor)
            && let Some(spell) = command.effect.take()
        {
            stage.order(Order::Cast { spell, target, by: attacker });
        }
        self.settle_charge(stage, key, attacker);
        self.count_down(key);
        if self.queue[key].shots == 0 {
            stop(&self.queue[key], stage, attacker);
        }
    }

    /// Takes a critical hit from the meter, or adds a hit to it, for the first hit of a command of the player's.
    fn settle_charge(&self, stage: &mut dyn Stage, key: CommandKey, attacker: ReferenceKey) {
        let command = &self.queue[key];
        if attacker != stage.player() || command.is(State::DONE_ONCE) {
            return;
        }
        if command.is(State::CRITICAL) {
            if command.is(State::COSTS_CHARGE) {
                stage.order(Order::SpendMeter);
            }
        } else if command.is(State::HITS | State::RUNS) {
            stage.order(Order::ChargeMeter);
        }
    }

    /// Somebody is about to die.
    pub fn hear_death(&mut self, stage: &mut dyn Stage, victim: ReferenceKey, killer: Option<ReferenceKey>) {
        let Some(key) = self.queue.first() else { return };
        if self.queue[key].target != Some(victim) || stage.body(victim).is_none() || killer != self.attacker {
            return;
        }
        if self.queue[key].is(State::BY_STRANGER) {
            stage.order(Order::Play(Sound::StrangerKills));
        }
        if let Some(attacker) = self.attacker
            && attacker == stage.player()
            && self.queue[key].is(State::PAIRED)
            && !self.queue[key].is(State::DONE_ONCE)
        {
            self.settle_charge(stage, key, attacker);
            self.queue[key].state.insert(State::DONE_ONCE);
            self.has_hit = true;
        }
        let chance = stage.perks(ACTION_POINTS_FOR_KILL, 0.0, None);
        if chance > 0.0 && stage.random() <= chance {
            stage.order(Order::RestoreActionPoints);
            if stage.perks(critical::places::FILL_ON_ACTION_POINTS, 0.0, None) > 0.0 {
                stage.order(Order::FillMeter);
            }
        }
    }
}
