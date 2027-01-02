//! Showing what the player has planned, one command after the other.

use f4_ai::{combat::attacks::AttackState, values::Action as Act};
use f4_core::settings::settings;
use f4_forms::{Forms, Link, camera::CameraPath, equipment::Weapon, equipment::WeaponKind};
use f4_world::ReferenceKey;

use super::{
    Vats, VatsSettings,
    command::{Command, CommandKey, Deed, Hit, State},
    critical,
    director::{Moment, Scene},
    stage::{Action, Menu, Order, Sound, Spot, Stage},
    warp::{Near, Wanted},
};

settings! {
    /// How long commands take, and who helps.
    pub struct PlaybackSettings {
        /// After how many seconds an attack is given up.
        attack_limit: f32 = Game("fVATSSafetyMaxAttackTime", 8.0),
        /// The same for an animation together with somebody.
        paired_limit: f32 = Game("fVATSSafetyMaxSyncAttackTime", 20.0),
        /// After how many seconds loading counts as done.
        reload_limit: f32 = Game("fVATSSafetyMaxReloadTime", 4.0),
        /// The chance for an animation together if a blow kills, from 0 to 1.
        paired_chance: f32 = Game("fVATSMeleeChanceToSyncKill", 0.2),
        /// The Mysterious Stranger only comes for somebody who has at most so much health left.
        stranger_health: i32 = Game("iVATSStrangerMaxHP", 50),
        /// Or at most such a part of all their health, from 0 to 1.
        stranger_health_part: f32 = Game("fVATSStrangerMaxHPPerc", 0.0),
    }
}

/// How to end V.A.T.S. early.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quit {
    /// Ends it even while the player dies.
    pub even_in_death: bool,
    /// Lets the command go on that is done now, but without more shots for show.
    pub finishes: bool,
    /// Takes its other shots back too.
    pub drops_shots: bool,
}

/// Flags of weapons that only matter here.
mod flag {
    /// It is charged when one raises it.
    pub const CHARGES_FIRST: u32 = 1 << 9;
}

/// An action that somebody tries before they do it.
type Attempt = Option<Action>;

impl Vats {
    /// Shows all that is planned, if V.A.T.S. does not show anything yet.
    pub fn start(&mut self, settings: &VatsSettings, stage: &mut dyn Stage) {
        if self.is_on {
            return;
        }
        let player = stage.player();
        self.attacker = Some(player);
        (self.seconds, self.command_seconds) = (0.0, 0.0);
        self.is_near_target = false;
        self.uses_critical = false;
        self.has_begun = false;
        self.has_hit = false;
        self.is_ending = false;
        self.wants_stranger = false;
        self.director.reset(stage);
        stage.order(Order::ForgetShots);
        stage.order(Order::Begin);
        self.call_stranger(stage);
        let first = self.queue.first().map(|first| &self.queue[first]);
        if stage.bullets(player).loaded > 0
            && first.is_some_and(|first| first.deed == Deed::Act(Act::Shot) && !first.is(State::DONE_ONCE))
        {
            self.queue.sight_first(&settings.command);
        }
        self.is_on = true;
    }

    /// With some luck, the Mysterious Stranger waits for a chance to help.
    fn call_stranger(&mut self, stage: &mut dyn Stage) {
        let attacks = self.queue.iter().next().is_some_and(|first| first.deed.is_attack());
        let Some(chance) = stage.stranger_chance().filter(|_| attacks) else { return };
        if stage.random() <= chance
            && let Some(stranger) = self.stranger
        {
            self.wants_stranger = true;
            stage.order(Order::CallStranger(stranger));
        }
    }

    /// Ends V.A.T.S.
    pub(super) fn end(&mut self, stage: &mut dyn Stage) {
        if !self.is_on {
            return;
        }
        self.clear_queue(stage);
        if let Some(stranger) = self.stranger {
            stage.order(Order::DismissStranger(stranger, self.wants_stranger));
        }
        stage.order(Order::Time(1.0));
        self.director.reset(stage);
        self.director.first_person = false;
        self.flying = [None; 2];
        let player = stage.player();
        stage.animate(player, None, Action::EndAttack, false);
        stage.order(Order::End);
        stage.order(Order::Scope(false));
        for who in [self.attacker.filter(|&attacker| attacker != player), Some(player)].into_iter().flatten() {
            stage.order(Order::CalmFace(who));
        }
        (self.target, self.attacker) = (None, None);
        self.is_on = false;
        self.queue.forget();
    }

    /// Takes back all commands, and stops what is done now.
    pub(super) fn clear_queue(&mut self, stage: &mut dyn Stage) {
        if let (Some(first), Some(attacker)) = (self.queue.first(), self.attacker) {
            stop(&self.queue[first], stage, attacker);
        }
        self.queue.clear();
    }

    /// Ends V.A.T.S. before all commands are done. Somebody who is in an animation together with others, or the
    /// Mysterious Stranger, still finishes what they do.
    pub fn quit(&mut self, quit: Quit, stage: &mut dyn Stage) {
        let dies = self.queue.iter().next().is_some_and(|first| first.deed == Deed::Die);
        if !self.is_on || dies && !quit.even_in_death {
            return;
        }
        if quit.finishes || self.cannot_stop(stage) {
            self.keep_only_first(quit.drops_shots);
        } else {
            self.clear_queue(stage);
            stage.order(Order::Time(1.0));
        }
    }

    fn cannot_stop(&self, stage: &dyn Stage) -> bool {
        let is_by_stranger = self.queue.iter().next().is_some_and(|first| first.is(State::BY_STRANGER));
        stage.is_paired(stage.player()) || is_by_stranger
    }

    fn keep_only_first(&mut self, drops_shots: bool) {
        if let Some(first) = self.queue.first().map(|first| &mut self.queue[first])
            && first.shots > 1
        {
            first.fake_part = 0.0;
            if drops_shots {
                first.shots = 0;
            }
        }
        self.queue.keep_first();
    }

    /// Shows how the player dies.
    pub fn show_death(&mut self, settings: &VatsSettings, stage: &mut dyn Stage) {
        self.quit(Quit::default(), stage);
        let player = stage.player();
        self.queue.push(Command { shots: 0, ..Command::new(Deed::Die, Some(player)) });
        self.start(settings, stage);
        stage.order(Order::ShowDeath);
    }

    /// Lets a frame pass. `seconds` does not become slower with the world.
    pub fn update(&mut self, settings: &VatsSettings, forms: &Forms, stage: &mut dyn Stage, seconds: f32) {
        let Some(attacker) = self.attacker.filter(|_| self.is_on) else { return };
        let mut closes_menu = false;
        if !stage.may_go_on() {
            self.clear_queue(stage);
            stage.order(Order::Time(1.0));
            closes_menu = true;
            self.is_ending = true;
        }
        if self.queue.is_empty() {
            if self.is_ending {
                self.end(stage);
            } else {
                closes_menu = true;
                self.send_stranger(settings, stage);
            }
        }
        if let Some(command) = self.queue.first() {
            closes_menu |= self.queue[command].is(State::BY_STRANGER);
            let attacker = self.attacker.unwrap_or(attacker);
            self.go_on(settings, forms, stage, seconds, (command, attacker));
        }
        if self.queue.is_empty() && closes_menu {
            if stage.is_open(Menu::Vats) {
                stage.order(Order::CloseMenu);
            } else {
                stage.order(Order::Time(1.0));
            }
            self.is_ending = true;
        }
        if let (true, Some(attacker), Some(target)) = (self.is_on, self.attacker, self.target)
            && let Some(body) = stage.body(attacker)
        {
            stage.order(Order::Light(body.position, target));
        }
    }

    /// The Mysterious Stranger comes if the target is nearly dead after the last shot.
    fn send_stranger(&mut self, settings: &VatsSettings, stage: &mut dyn Stage) {
        if !std::mem::take(&mut self.wants_stranger) || !self.has_hit {
            return;
        }
        let Some((stranger, target)) = self.stranger.zip(self.target) else { return };
        let limits = &settings.playback;
        let is_worth_it = stage.body(target).is_some_and(|target| {
            target.is_actor
                && !target.is_dead
                && (target.health <= limits.stranger_health as f32 || target.health_part <= limits.stranger_health_part)
        });
        if !is_worth_it {
            return;
        }
        self.wants_stranger = true;
        self.attacker = Some(stranger);
        stage.order(Order::SendStranger(stranger, target));
        let kind = stage.weapon(stranger).weapon.map(|weapon| weapon.kind);
        let state = State::BY_STRANGER | State::RUNS | State::HITS | State::MAY_CHAIN | State::MAY_WARP;
        let attack = Act::attack(kind.flatten().unwrap_or(WeaponKind::HandToHand));
        self.queue.push(Command { state, ..Command::new(Deed::Act(attack), Some(target)) });
        stage.order(Order::Play(Sound::Stranger));
        stage.order(Order::Play(Sound::StrangerPerk));
        if stage.perks(critical::places::FILL_ON_STRANGER, 0.0, None) > 0.0 {
            stage.order(Order::FillMeter);
        }
    }

    fn scene(&self, command: CommandKey, attacker: ReferenceKey) -> Scene {
        Scene {
            command,
            attacker,
            target: self.target,
            flying: self.flying,
            seconds: self.seconds,
            command_seconds: self.command_seconds,
        }
    }

    pub(super) fn moment<'a>(
        &self,
        settings: &'a VatsSettings,
        forms: &'a Forms,
        stage: &'a mut dyn Stage,
        seconds: f32,
    ) -> Moment<'a> {
        let (times, slow) = (&settings.time, self.slow);
        Moment { settings: &settings.director, times, slow, forms, stage, frame_seconds: seconds }
    }

    /// Does the first command for a frame.
    fn go_on(
        &mut self,
        settings: &VatsSettings,
        forms: &Forms,
        stage: &mut dyn Stage,
        seconds: f32,
        (mut command, attacker): (CommandKey, ReferenceKey),
    ) {
        self.begin_critical(stage, command, attacker);
        self.seconds += seconds;
        self.command_seconds += seconds;
        self.find_target(stage, command);
        self.turn_to_target(stage, command, attacker);
        let mut is_done = self.has_taken_too_long(settings, stage, command, attacker);
        self.watch_projectiles(settings, forms, stage, attacker);
        if self.director.command() != Some(command) {
            command = self.prepare(settings, stage, command);
        }

        let mut new_path = None;
        let mut has_chained = false;
        if !self.warp.waits() {
            let next = self.next_in_chain(stage, command);
            let was_finished = self.director.is_finished;
            if let Some(next) = next {
                has_chained = self.chain(settings, stage, next, attacker);
                if has_chained {
                    new_path = self.director.forced_path.or_else(|| stage.choose_path(attacker, self.target));
                    // The next one is taken back at once if its target is gone.
                    let Some(first) = self.queue.first() else { return };
                    command = first;
                    self.find_target(stage, command);
                }
            }
            if was_finished || has_chained {
                if next.is_none()
                    && let Some(asked) = self.queue.next_deed()
                {
                    self.evaluate(stage, asked);
                }
                self.look_for_way(settings, stage, command, attacker);
            }
        }
        let has_model = stage.body(attacker).is_some_and(|attacker| attacker.has_model);
        if has_model && self.warp.update(&settings.warp, stage, seconds) {
            self.warp_if_needed(stage, command, attacker);
            let shown = (forms, seconds, new_path, has_chained);
            is_done |= self.act(settings, stage, command, attacker, shown);
        }
        if is_done {
            self.advance(settings, stage);
        }
    }

    fn find_target(&mut self, stage: &dyn Stage, command: CommandKey) {
        self.target = self.queue[command].target.filter(|&target| stage.body(target).is_some());
    }

    /// Makes a critical hit of the next attack if the player has asked for it.
    fn begin_critical(&mut self, stage: &mut dyn Stage, command: CommandKey, attacker: ReferenceKey) {
        if !self.uses_critical {
            return;
        }
        self.make_next_critical(stage);
        let current = &mut self.queue[command];
        if current.is(State::CRITICAL) && current.deed.is_blow() {
            // A blow begins anew.
            self.director.times_blow = true;
            current.state.insert(State::WAITS);
            current.state.remove(State::RUNS | State::DONE_ONCE);
            stage.animate(attacker, None, Action::ResetAttack, false);
        }
    }

    fn make_next_critical(&mut self, stage: &mut dyn Stage) {
        let Some(attacker) = self.attacker else { return };
        let order = self.queue.order();
        let Some(place) = order.iter().position(|&key| is_open_for_critical(&self.queue[key], stage)) else { return };
        let (key, first) = (order[place], order[0]);
        if place == 0 || place == 1 && self.queue[first].deed == Deed::Sight {
            self.director.clear(stage);
            self.flying = [None; 2];
            self.command_seconds = 0.0;
        }
        let target = self.target;
        let command = &mut self.queue[key];
        command.state.insert(State::CRITICAL | State::CRITICAL_NEXT | State::COSTS_CHARGE | State::HITS);
        self.uses_critical = false;
        if command.deed == Deed::Act(Act::Unarmed) {
            command.effect = stage.spell_of_blow(attacker, target);
            command.state.set(State::HAS_EFFECT, command.effect.is_some());
        }
        self.evaluate(stage, key);
    }

    /// Works out anew what the hit of a command will do.
    fn evaluate(&mut self, stage: &mut dyn Stage, key: CommandKey) {
        if !self.queue[key].deed.is_attack() {
            return;
        }
        self.queue[key].hit = Hit::empty();
        let hit = stage.foresee(&self.queue[key]);
        let command = &mut self.queue[key];
        command.hit = hit;
        command.hit.set(Hit::KILLS, hit.contains(Hit::KILLS) || command.is(State::BY_STRANGER));
        self.fake_shots = 0.0;
        self.is_near_target = false;
    }

    fn turn_to_target(&self, stage: &mut dyn Stage, command: CommandKey, attacker: ReferenceKey) {
        let command = &self.queue[command];
        if command.state.intersects(State::BY_STRANGER | State::PAIRED) {
            return;
        }
        if let Some(aim) = command.aim {
            stage.order(Order::Turn(attacker, Spot::Aim(aim), command.deed.is_blow()));
        }
    }

    fn has_taken_too_long(
        &self,
        settings: &VatsSettings,
        stage: &mut dyn Stage,
        command: CommandKey,
        attacker: ReferenceKey,
    ) -> bool {
        let command = &self.queue[command];
        let limits = &settings.playback;
        let limit = if command.is(State::PAIRED) { limits.paired_limit } else { limits.attack_limit };
        if !command.is(State::RUNS) || !command.deed.is_attack() || command.shots == 0 || self.command_seconds <= limit
        {
            return false;
        }
        if !command.is(State::DONE_ONCE) {
            stop(command, stage, attacker);
        } else if stage.weapon(attacker).is_attacking {
            return false;
        } else {
            stage.animate(attacker, None, Action::EndAttack, false);
        }
        true
    }

    /// Lets the camera go on if something flies past its target, or has come near it.
    fn watch_projectiles(
        &mut self,
        settings: &VatsSettings,
        forms: &Forms,
        stage: &mut dyn Stage,
        attacker: ReferenceKey,
    ) {
        let Some(shot) = self.director.shown(forms) else { return };
        let (near_distance, follows) = (shot.near_distance, self.director.follows(forms) == Some(true));
        let first = self.flying[0].or(self.flying[1]);
        let flying = first.and_then(|key| stage.projectile(key));
        if near_distance > 0.0 && (self.is_near_target || flying.is_some_and(|flying| flying.is_near)) {
            self.director.goes_on = true;
        }
        let target = self.target.and_then(|target| stage.body(target));
        let (Some(flying), Some(target), Some(attacker)) = (flying, target, stage.body(attacker)) else { return };
        if flying.has_ended || !follows {
            return;
        }
        let distance = |place: glam::Vec3| place.distance_squared(attacker.position);
        let miss = settings.director.miss_distance;
        if distance(flying.position) - distance(target.position) > miss * miss {
            if self.flying[0].is_some() {
                self.set_first_projectile(settings, forms, stage, None);
            } else {
                self.flying[1] = None;
            }
            self.director.goes_on = true;
        }
    }

    /// Something flies now that the camera can follow, or nothing does.
    pub(super) fn set_first_projectile(
        &mut self,
        settings: &VatsSettings,
        forms: &Forms,
        stage: &mut dyn Stage,
        projectile: Option<super::ProjectileKey>,
    ) {
        let find = |stage: &dyn Stage, key: Option<_>| key.and_then(|key| stage.projectile(key));
        if find(stage, projectile).is_some_and(|flying| flying.is_line) {
            return;
        }
        let was_near = find(stage, self.flying[0]).is_some_and(|flying| flying.is_near);
        let near_distance = self.director.data(forms).map(|shot| shot.near_distance);
        self.is_near_target |= was_near && near_distance.is_some_and(|distance| distance > 0.0);
        self.flying[0] = projectile;
        if near_distance.is_none() {
            return;
        }
        let mut director = std::mem::take(&mut self.director);
        let mut moment = self.moment(settings, forms, stage, 0.0);
        director.follow(&mut moment, projectile);
        if let (Some(command), Some(attacker)) = (self.queue.first(), self.attacker) {
            let swing = moment.stage.weapon(attacker).swing;
            let scene = self.scene(command, attacker);
            director.update_phase(&mut moment, &self.queue, &scene, swing);
        }
        if projectile.is_some() {
            director.hurry(forms);
        }
        self.director = director;
    }

    fn prepare(&mut self, settings: &VatsSettings, stage: &dyn Stage, command: CommandKey) -> CommandKey {
        let bullets = stage.bullets(stage.player());
        self.queue.prepare(&settings.command, command, bullets, stage.reload_cost())
    }

    /// The next command, if it is a blow that can follow the one before it without a pause.
    fn next_in_chain(&self, stage: &dyn Stage, command: CommandKey) -> Option<CommandKey> {
        let key = self.queue.second()?;
        let (now, next) = (&self.queue[command], &self.queue[key]);
        let is_alive = || self.target.and_then(|target| stage.body(target)).is_some_and(|target| !target.is_dead);
        (next.is(State::MAY_CHAIN | State::WAITS)
            && stage.weapon(stage.player()).first_swing == AttackState::NextAttack
            && is_alive()
            && now.deed.is_blow()
            && next.deed.is_blow()
            && !now.is(State::CRITICAL)
            && !next.is(State::CRITICAL))
        .then_some(key)
    }

    /// Goes over to the next blow. If that does not work, it is done later in the usual way.
    fn chain(
        &mut self,
        settings: &VatsSettings,
        stage: &mut dyn Stage,
        next: CommandKey,
        attacker: ReferenceKey,
    ) -> bool {
        self.queue[next].state.remove(State::MAY_CHAIN);
        self.evaluate(stage, next);
        let attempt = self.try_out(settings, stage, next, attacker, None);
        self.begin(stage, next, attacker, attempt);
        if self.queue[next].is(State::RUNS) {
            self.director.times_blow = true;
            self.advance(settings, stage);
            true
        } else {
            self.queue[next].state.insert(State::WAITS);
            false
        }
    }

    /// Looks for the animation that a command needs.
    fn try_out(
        &mut self,
        settings: &VatsSettings,
        stage: &mut dyn Stage,
        key: CommandKey,
        attacker: ReferenceKey,
        before: Attempt,
    ) -> Attempt {
        if !self.queue[key].is(State::WAITS) {
            return before;
        }
        let mut attempt = before;
        let target = self.target;
        let command = &mut self.queue[key];
        command.state.remove(State::PAIRED);
        let is_blow = command.deed.is_blow();
        if is_blow
            && !command.is(State::RUNS)
            && target.is_some_and(|target| !stage.is_paired(target))
            && command.hit.contains(Hit::KILLS)
            && (command.is(State::CRITICAL) || stage.random() <= settings.playback.paired_chance)
        {
            attempt = Some(Action::Kill);
            if stage.animate(attacker, target, Action::Kill, true) {
                command.state.insert(State::PAIRED);
                command.shots = command.shots.saturating_sub(1);
                return attempt;
            }
        }
        let armed = stage.weapon(attacker);
        let action = if command.deed.is_attack() && !armed.is_reloading {
            if is_blow && command.is(State::CRITICAL) { Some(Action::PowerAttack) } else { armed.attack }
        } else {
            match command.deed {
                Deed::RELOAD => Some(Action::Reload),
                Deed::Sight => Some(Action::Sight),
                Deed::Act(_) | Deed::Die | Deed::Nothing => None,
            }
        };
        let Some(action) = action else { return attempt };
        let flags = armed.weapon.map_or(0, |weapon| weapon.flags);
        let is_gun = armed.weapon.is_some_and(|weapon| weapon.kind == Some(WeaponKind::Gun));
        let action = match action {
            Action::Sight if flags & flag::CHARGES_FIRST != 0 => Action::ChargeGun,
            Action::FireCharged if flags & flag::CHARGES_FIRST != 0 => {
                if flags & Weapon::IS_AUTOMATIC != 0 {
                    Action::FireOn
                } else if is_gun {
                    Action::Fire
                } else {
                    action
                }
            }
            Action::HoldCharge if flags & (flag::CHARGES_FIRST | Weapon::HOLD_FOR_POWER) == Weapon::HOLD_FOR_POWER => {
                Action::Fire
            }
            _ => action,
        };
        stage.animate(attacker, target, action, true);
        Some(action)
    }

    /// Begins a command, if its animation does.
    fn begin(&mut self, stage: &mut dyn Stage, key: CommandKey, attacker: ReferenceKey, attempt: Attempt) {
        let Some(action) = attempt else { return };
        let target = self.target;
        let command = &mut self.queue[key];
        command.state.remove(State::WAITS);
        let runs = stage.animate(attacker, target, action, false);
        command.state.set(State::RUNS, runs);
        if !runs {
            return;
        }
        if !self.has_begun && command.deed.is_attack() {
            self.has_begun = true;
            let is_actor = |target| stage.body(target).is_some_and(|target| target.is_actor);
            let target = target.filter(|&target| command.deed.is_blow() && is_actor(target));
            if target.is_some_and(|target| stage.is_unnoticed(attacker, target)) {
                command.state.insert(State::FROM_HIDING);
            }
        }
        stage.order(Order::Spend(attacker, command.cost));
        stage.order(Order::Tell);
    }

    fn look_for_way(
        &mut self,
        settings: &VatsSettings,
        stage: &mut dyn Stage,
        key: CommandKey,
        attacker: ReferenceKey,
    ) {
        let command = &self.queue[key];
        let Some(target) = self.target.filter(|_| command.shots > 0 && !command.is(State::PAIRED)) else { return };
        let near = if self.stranger == Some(attacker) {
            settings.warp.of_stranger()
        } else if command.deed.is_blow() {
            let armed = stage.weapon(attacker);
            Near::Reach(settings.warp.reach(armed.weapon.map(|weapon| weapon.kind), armed.reach))
        } else {
            return;
        };
        self.warp.look(&settings.warp, stage, Wanted { who: attacker, target, near });
    }

    fn warp_if_needed(&mut self, stage: &mut dyn Stage, command: CommandKey, attacker: ReferenceKey) {
        let is_finished = self.director.is_finished;
        let current = &mut self.queue[command];
        let strikes_anew = current.deed.is_blow()
            && !current.is(State::PAIRED)
            && (is_finished || !current.is(State::MAY_CHAIN) && current.is(State::RUNS));
        if current.is(State::MAY_WARP) && (self.wants_stranger || strikes_anew) {
            current.state.remove(State::MAY_WARP);
            self.warp.go(stage, attacker, self.target);
            if self.wants_stranger
                && let Some(stranger) = self.stranger
                && stage.body(stranger).is_some_and(|stranger| stranger.alpha != 1.0)
            {
                stage.order(Order::ShowStranger(stranger));
            }
        }
        let current = &self.queue[command];
        let was_blow = self.director.command().is_none_or(|last| self.queue[last].deed.is_blow());
        if is_finished && !current.is(State::CRITICAL) && current.is(State::WAITS) && was_blow {
            stage.animate(attacker, None, Action::ResetAttack, false);
        }
    }

    /// Shows the command, and begins it when it is time. Says whether it is over.
    fn act(
        &mut self,
        settings: &VatsSettings,
        stage: &mut dyn Stage,
        key: CommandKey,
        attacker: ReferenceKey,
        (forms, seconds, new_path, has_chained): (&Forms, f32, Option<Link<CameraPath>>, bool),
    ) -> bool {
        let mut attempt = None;
        if !has_chained {
            attempt = self.try_out(settings, stage, key, attacker, None);
        }
        let scene = self.scene(key, attacker);
        let mut director = std::mem::take(&mut self.director);
        let mut moment = self.moment(settings, forms, stage, seconds);
        director.update(&mut moment, &mut self.queue, &scene, new_path);
        self.director = director;

        let command = &self.queue[key];
        if !self.director.is_finished && command.is(State::WAITS) && command.delay <= self.command_seconds {
            self.begin(stage, key, attacker, attempt);
            let command = &self.queue[key];
            self.director.times_blow |= command.is(State::RUNS) && command.deed.is_blow();
            if !command.state.intersects(State::WAITS | State::RUNS) && command.deed != Deed::Sight {
                self.advance(settings, stage);
            }
        }
        if self.queue[key].deed.is_attack() {
            let is_over = self.is_attack_over(settings, forms, stage, &scene);
            self.load_early(settings, stage, key, attacker);
            return is_over;
        }
        let armed = stage.weapon(attacker);
        match self.queue[key].deed {
            Deed::RELOAD => {
                let is_loaded = !armed.is_reloading && stage.bullets(attacker).loaded != 0;
                is_loaded || settings.playback.reload_limit <= self.command_seconds
            }
            Deed::Act(Act::DrawWeapon) => {
                if !armed.is_attacking {
                    stage.order(Order::Draw(attacker, !armed.is_drawn));
                }
                !armed.is_attacking
            }
            Deed::Sight => self.queue[key].least_seconds <= self.command_seconds,
            Deed::Nothing => true,
            Deed::Act(_) | Deed::Die => false,
        }
    }

    fn is_attack_over(&mut self, settings: &VatsSettings, forms: &Forms, stage: &mut dyn Stage, scene: &Scene) -> bool {
        if self.director.is_finished {
            return true;
        }
        let command = &self.queue[scene.command];
        if self.director.is_timed() || command.shots > 0 || self.director.seconds_left()[1] > 0.0 {
            return false;
        }
        if !command.deed.is_blow() {
            return self.director.follows(forms) == Some(false);
        }
        let swing = stage.weapon(scene.attacker).swing;
        let mut director = std::mem::take(&mut self.director);
        let mut moment = self.moment(settings, forms, stage, 0.0);
        director.update_phase(&mut moment, &self.queue, scene, swing);
        self.director = director;
        true
    }

    /// Loads the weapon while the camera still shows the hit, if the next command needs that.
    fn load_early(&mut self, settings: &VatsSettings, stage: &mut dyn Stage, key: CommandKey, attacker: ReferenceKey) {
        let Some(next) = self.queue.second().filter(|_| self.queue[key].shots == 0) else { return };
        if self.queue[next].deed == Deed::RELOAD {
            return;
        }
        let next = self.prepare(settings, stage, next);
        if self.queue[next].deed == Deed::RELOAD {
            let attempt = self.try_out(settings, stage, next, attacker, None);
            self.begin(stage, next, attacker, attempt);
        }
    }

    /// Goes on to the next command that makes sense.
    fn advance(&mut self, settings: &VatsSettings, stage: &mut dyn Stage) {
        let Some(first) = self.queue.first().map(|first| &self.queue[first]) else { return };
        if let Some(attacker) = self.attacker.filter(|_| first.deed.is_attack() && first.shots > 0) {
            stop(first, stage, attacker);
        }
        let most = settings.playback.stranger_health as f32;
        self.queue.advance(|command| {
            let target = command.target.and_then(|target| stage.body(target));
            target.is_none_or(|target| target.is_dead || command.is(State::BY_STRANGER) && target.health > most)
        });
        self.command_seconds = 0.0;
    }

    /// Whether the player can use a critical hit now.
    pub fn can_be_critical(&self) -> bool {
        self.queue
            .iter()
            .next()
            .is_none_or(|first| !first.is(State::BY_STRANGER) && (!first.is(State::DONE_ONCE) || self.queue.len() > 1))
    }

    /// The player wants a critical hit. Says whether the next attack becomes one.
    pub fn use_critical(&mut self, stage: &dyn Stage) -> bool {
        if self.uses_critical {
            return false;
        }
        for command in self.queue.iter() {
            self.uses_critical = is_open_for_critical(command, stage);
            if self.uses_critical || command.state.intersects(State::CRITICAL | State::PAIRED) {
                break;
            }
        }
        self.uses_critical
    }
}

/// Whether the player can still make a critical hit of a command.
pub(super) fn is_open_for_critical(command: &Command, stage: &dyn Stage) -> bool {
    command.can_be_critical(command.target.and_then(|target| stage.body(target)).map(|target| target.is_dead))
}

/// Stops an attack that goes on and on.
pub(super) fn stop(command: &Command, stage: &mut dyn Stage, attacker: ReferenceKey) {
    let weapon = stage.weapon(attacker).weapon;
    if command.is(State::RUNS) && weapon.is_some_and(|weapon| weapon.flags & Weapon::IS_AUTOMATIC != 0) {
        stage.order(Order::InterruptAttack(attacker));
    }
}
