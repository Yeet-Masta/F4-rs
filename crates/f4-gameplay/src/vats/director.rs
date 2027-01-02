//! Which shot of the camera is shown, for how long, and what it is about.
//!
//! A [path](CameraPath) has shots for shooting, for what flies, and for the hit. The camera goes on to the next one when
//! the command is so far, or when its time is over. Some paths time each shot by how fast the weapon is and how far
//! away the target.

use f4_ai::combat::attacks::AttackState;
use f4_core::settings::settings;
use f4_forms::{
    Forms, Link,
    camera::{CameraPath, CameraShot},
    equipment::Weapon,
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    command::{Command, CommandKey, Deed, Queue, State},
    stage::{Handling, Order, Picture, Sound, Spot, Stage},
    time::{self, Shown, SlowTime, TimeSettings},
};
use crate::{camera::View, projectile::ProjectileKey};

settings! {
    /// How long shots of the camera are shown.
    pub struct DirectorSettings {
        /// From then on, the time of a shot counts, in seconds after the command began.
        intro: f32 = Game("fVATSCommandIntroTime", 0.1),
        /// How long a shot is shown at least.
        least: f32 = Game("fVATSCameraMinTime", 0.1),
        /// How long the camera shows whoever strikes before they do.
        before_blow: f32 = Game("fVATSCameraIntroMeleeSec", 0.0),
        /// The same for a shot that will hit.
        before_hit: f32 = Game("fVATSCameraIntroShootHitSec", 1.5),
        /// The same for a shot that will miss.
        before_miss: f32 = Game("fVATSCameraIntroShootMissSec", 1.0),
        /// How much longer it waits at most for somebody who works the bolt of their gun.
        bolt: f32 = Game("fVATSCameraIntroBoltModMaxSec", 3.0),
        /// How long one sees at least how somebody shoots.
        least_shooting: f32 = Ini("fVATSAttackTimeSecMin:VATS", 0.3),
        /// How long one sees the hit.
        hit: f32 = Game("fVATSCameraHitSec", 2.0),
        /// After how long the blow of a weapon hits that strikes on and on.
        automatic_blow: f32 = Game("fVATSCameraAutoMeleeHitTimeSec", 1.0),
        /// How near a projectile has to be to its target for the camera to go on to the hit.
        hit_distance: i32 = Game("iVATSCameraHitDist", 100),
        /// How much farther than the target a projectile may fly until the camera lets it go.
        miss_distance: f32 = Game("fVATSCameraMissDist", 300.0),
        /// How long the camera flies from one shot to the next.
        flight: f32 = Game("fVATSCameraDollyTime", 1.0),
        /// From how far on it flies at all.
        least_flight: f32 = Game("fVATSCameraDollyMin", 256.0),
        /// The camera looks out of the player's eyes if it is so near what it looks at.
        cut_away: f32 = Game("fVATSCameraCutAwayDistance", 30.0),
        /// Whether the camera shows the hit as soon as the last shot has left the weapon. The game also shows critical
        /// hits without V.A.T.S. then.
        shows_kills: bool = Ini("bVATSCriticalDeathPlayback:VATS", false),
    }
}

/// Flags of shots and paths that only matter here.
mod flag {
    /// A shot is at the body of whoever attacks, and not at their weapon.
    pub const NOT_AT_WEAPON: u32 = 1 << 2;
    /// A shot is out of the player's own eyes.
    pub const FIRST_PERSON: u32 = 1 << 3;
    /// The shots of a path are as long as what they show.
    pub const TIMED_BY_ACTION: u8 = 1 << 2;
}

/// What a shot shows, as the [`action`](CameraShot::action) of its record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Phase {
    /// How somebody attacks.
    #[default]
    Attack = 0,
    /// What flies from their weapon.
    Flight = 1,
    /// The hit.
    Hit = 2,
}

/// The action of a closer look, which a list of shots never begins with.
const CLOSE_UP: u32 = 3;

/// What the camera shows at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scene {
    /// What is done.
    pub command: CommandKey,
    /// By whom.
    pub attacker: ReferenceKey,
    /// To whom.
    pub target: Option<ReferenceKey>,
    /// The first and the last thing that flew from the weapon and is still there.
    pub flying: [Option<ProjectileKey>; 2],
    /// How long all of this has been shown, in seconds.
    pub seconds: f32,
    /// How long this command has been done.
    pub command_seconds: f32,
}

impl Scene {
    fn any_flying(&self) -> Option<ProjectileKey> {
        self.flying[0].or(self.flying[1])
    }
}

/// All that it needs beside itself.
pub(super) struct Moment<'a> {
    pub settings: &'a DirectorSettings,
    pub times: &'a TimeSettings,
    pub slow: SlowTime,
    pub forms: &'a Forms,
    pub stage: &'a mut dyn Stage,
    /// How long the frame is, whatever makes time slow.
    pub frame_seconds: f32,
}

/// Flying from one shot to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Flight {
    /// Whether the camera still does.
    is_on: bool,
    /// From where and when. Nothing if that is not known yet.
    start: Option<(Vec3, f32)>,
    /// How long it takes.
    seconds: f32,
    /// How much of the way is done, from 0 to 1.
    part: f32,
}

/// The camera of V.A.T.S.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Director {
    /// A path that is shown whatever happens, for tests.
    pub forced_path: Option<Link<CameraPath>>,
    /// Whether all is shown out of the player's own eyes.
    pub first_person: bool,
    path: Option<Link<CameraPath>>,
    shots: Vec<Link<CameraShot>>,
    shot: Option<Link<CameraShot>>,
    /// Whether the model of the shot is there.
    has_model: bool,
    /// Whether the shot knows what it is at, and what it looks at.
    has_spots: [bool; 2],
    phase: Phase,
    command: Option<CommandKey>,
    previous: Option<CommandKey>,
    /// How long the shot is shown at most and at least from now on.
    left: [f32; 2],
    /// After how long the camera goes on, if the path is timed by what happens.
    cut: Option<f32>,
    shown_for: f32,
    /// In how many seconds a blow hits. Known only for a moment.
    blow_in: Option<f32>,
    pub(super) goes_on: bool,
    /// Whether the path has shots for what flies and for the hit.
    has_phases: [bool; 2],
    is_timed: bool,
    pub(super) times_blow: bool,
    pub(super) is_finished: bool,
    flight: Flight,
    /// Whether one hears that the camera is near.
    is_near: bool,
    has_picture: bool,
}

impl Director {
    /// The shot that is shown, if it has begun.
    pub fn shown<'f>(&self, forms: &'f Forms) -> Option<&'f CameraShot> {
        self.data(forms).filter(|shot| self.has_begun(shot))
    }

    /// The shot that is shown or about to begin.
    pub fn shot(&self) -> Option<Link<CameraShot>> {
        self.shot
    }

    /// How long the shot is shown at most and at least from now on, in seconds.
    pub fn seconds_left(&self) -> [f32; 2] {
        self.left
    }

    /// The command that is shown.
    pub(super) fn command(&self) -> Option<CommandKey> {
        self.command
    }

    pub(super) fn is_timed(&self) -> bool {
        self.is_timed
    }

    pub(super) fn data<'f>(&self, forms: &'f Forms) -> Option<&'f CameraShot> {
        Some(&forms.get(self.shot?)?.data)
    }

    /// Whether the camera shows what flies now.
    pub(super) fn follows(&self, forms: &Forms) -> Option<bool> {
        self.data(forms).map(|shot| shot.action == Phase::Flight as u32)
    }

    fn has_begun(&self, shot: &CameraShot) -> bool {
        shot.action != CLOSE_UP && (self.has_model || shot.model.path.as_ref().is_none_or(String::is_empty))
    }

    /// Ends all that was shown.
    pub(super) fn reset(&mut self, stage: &mut dyn Stage) {
        self.leave(stage);
        self.times_blow = false;
        (self.command, self.previous) = (None, None);
        self.clear(stage);
    }

    fn leave(&mut self, stage: &mut dyn Stage) {
        if std::mem::take(&mut self.is_near) {
            stage.order(Order::Play(Sound::CameraOut));
        }
    }

    /// Ends the shot and the path.
    pub(super) fn clear(&mut self, stage: &mut dyn Stage) {
        if self.shot.is_some() {
            stage.order(Order::EndShot);
        }
        if self.has_picture {
            stage.order(Order::Picture(Picture::EndShot));
        }
        *self = Self {
            forced_path: self.forced_path,
            first_person: self.first_person,
            command: self.command,
            previous: self.previous,
            times_blow: self.times_blow,
            is_finished: true,
            ..Self::default()
        };
    }

    /// Lets a frame pass. `new_path` takes the place of the path before it.
    pub(super) fn update(
        &mut self,
        moment: &mut Moment<'_>,
        queue: &mut Queue,
        scene: &Scene,
        new_path: Option<Link<CameraPath>>,
    ) {
        self.take_command(moment, queue, scene);
        let deed = queue[scene.command].deed;
        let has_begun = self.shown(moment.forms).is_some();
        if has_begun && scene.command_seconds > moment.settings.intro && !deed.prepares() {
            self.left = self.left.map(|left| (left - moment.frame_seconds).max(0.0));
            self.shown_for += moment.frame_seconds;
        }
        if self.path.is_none() || new_path.is_some() {
            self.take_path(moment, scene, new_path);
        }
        let swing = moment.stage.weapon(scene.attacker).swing;
        self.update_phase(moment, queue, scene, swing);
        let player = moment.stage.player();
        let weapon = moment.stage.weapon(player).weapon;
        self.time_blow(moment, queue, scene, weapon);
        self.goes_on |= self.is_over(moment.forms);

        let has_scope = weapon.is_some_and(|weapon| weapon.flags & Weapon::HAS_SCOPE != 0);
        // Some paths have a shot twice, and so go round in circles. If no model of theirs were there, the original would
        // never come to an end.
        let mut tries = self.shots.len() + 1;
        while std::mem::take(&mut self.goes_on) {
            if tries == 0 {
                self.is_finished = true;
                break;
            }
            tries -= 1;
            self.go_on(moment, queue, scene, has_scope);
        }
        if self.shot.is_some() {
            if let Some(shot) = self.shown(moment.forms) {
                self.show(moment, queue, scene, shot, has_scope);
            } else {
                moment.stage.order(Order::Time(1.0));
            }
        } else if !queue[scene.command].is(State::RUNS) {
            queue[scene.command].shots = 0;
        }
    }

    fn take_command(&mut self, moment: &mut Moment<'_>, queue: &mut Queue, scene: &Scene) {
        if self.command == Some(scene.command) {
            return;
        }
        self.previous = self.command.replace(scene.command);
        if self.previous.is_some_and(|previous| queue[previous].deed.prepares()) {
            self.set_times(moment, queue, scene);
        } else {
            self.clear(moment.stage);
        }
    }

    fn take_path(&mut self, moment: &mut Moment<'_>, scene: &Scene, new: Option<Link<CameraPath>>) {
        let chosen = new.or(self.forced_path);
        self.path = chosen.or_else(|| moment.stage.choose_path(scene.attacker, scene.target));
        moment.stage.order(Order::NewPath);
        self.shots.clear();
        self.is_finished = false;
        if let Some(path) = self.path.and_then(|path| moment.forms.get(path)) {
            self.is_timed = path.data.flags & flag::TIMED_BY_ACTION != 0;
            self.shots.extend(path.data.shots.iter().filter(|&&shot| moment.forms.get(shot).is_some()));
        }
        let actions = self.shots.iter().filter_map(|&shot| moment.forms.get(shot)).map(|shot| shot.data.action);
        for action in actions {
            for (has, phase) in self.has_phases.iter_mut().zip([Phase::Flight, Phase::Hit]) {
                *has |= action == phase as u32;
            }
        }
        self.goes_on = true;
    }

    /// Finds out how far the command is.
    pub(super) fn update_phase(&mut self, moment: &mut Moment<'_>, queue: &Queue, scene: &Scene, swing: AttackState) {
        let command = &queue[scene.command];
        let target = command.target.and_then(|target| moment.stage.body(target));
        let [first, last] = scene.flying;
        if command.deed.is_blow() {
            if self.phase != Phase::Attack {
                return;
            }
            if swing as u8 >= AttackState::Hit as u8 || target.is_some_and(|target| target.is_dead) {
                self.phase = Phase::Hit;
                self.goes_on |= self.left[1] == 0.0;
            }
        } else if moment.settings.shows_kills
            && command.deed.is_attack()
            && command.is(State::DONE_ONCE)
            && command.shots == 0
        {
            self.phase = Phase::Hit;
        } else if self.is_timed {
            let [has_flight, has_hit] = self.has_phases;
            if first.is_some() && has_flight {
                self.phase = Phase::Flight;
            } else if !command.is(State::DONE_ONCE) {
                self.phase = Phase::Attack;
            } else if has_hit {
                self.phase = Phase::Hit;
            }
        } else {
            if first.is_some() && self.phase == Phase::Attack {
                self.phase = Phase::Flight;
            }
            let shows_hit = self.data(moment.forms).is_none_or(|shot| shot.action == Phase::Hit as u32);
            let has_arrived = |projectile: Option<ProjectileKey>| {
                let Some((target, flying)) = target.zip(projectile.and_then(|key| moment.stage.projectile(key))) else {
                    return false;
                };
                target.position.distance(flying.position) < moment.settings.hit_distance as f32 + target.half_length
            };
            let is_hit = match (first, last) {
                (None, None) => self.phase == Phase::Flight,
                (None, Some(_)) => true,
                (Some(_), last) => last.is_some() && shows_hit || has_arrived(first) || has_arrived(last),
            };
            if is_hit {
                self.phase = Phase::Hit;
            }
        }
    }

    /// Looks when a blow will hit, so that the camera can be there.
    fn time_blow(&mut self, moment: &mut Moment<'_>, queue: &mut Queue, scene: &Scene, weapon: Option<Handling>) {
        let Some(shot) = self.data(moment.forms) else { return };
        let command = &queue[scene.command];
        if !command.deed.is_blow() {
            return;
        }
        if shot.action == Phase::Attack as u32 && command.is(State::WAITS) {
            self.cut = None;
        }
        if !std::mem::take(&mut self.times_blow) {
            return;
        }
        let is_automatic = weapon.is_some_and(|weapon| weapon.flags & Weapon::IS_AUTOMATIC != 0);
        let partner = scene.target.filter(|_| command.is(State::PAIRED));
        let partner = partner.filter(|&target| moment.stage.body(target).is_some_and(|target| target.is_actor));
        let together = partner.and_then(|target| moment.stage.time_until_blow(scene.attacker, Some(target)));
        self.blow_in = together.or_else(|| {
            if is_automatic {
                Some(moment.settings.automatic_blow)
            } else {
                moment.stage.time_until_blow(scene.attacker, None)
            }
        });
        self.set_times(moment, queue, scene);
    }

    /// Whether the time of the shot is over.
    fn is_over(&self, forms: &Forms) -> bool {
        let Some(shot) = self.data(forms) else { return false };
        if self.is_timed {
            self.cut.is_some_and(|cut| cut < self.shown_for)
        } else {
            let [most, least] = self.left;
            least <= 0.0 && self.phase as u32 > shot.action || most <= 0.0
        }
    }

    /// The shot after the one that is shown.
    fn next(&self) -> Option<Link<CameraShot>> {
        let place = self.shot.map_or(Some(0), |now| Some(self.shots.iter().position(|&shot| shot == now)? + 1));
        self.shots.get(place?).copied()
    }

    fn go_on(&mut self, moment: &mut Moment<'_>, queue: &mut Queue, scene: &Scene, has_scope: bool) {
        let next = self.next();
        self.is_finished = next.is_none();
        let Some(next) = next else { return };
        if self.shot.is_some() {
            moment.stage.order(Order::EndShot);
        }
        (self.has_model, self.has_spots) = (false, [false; 2]);
        self.shot = Some(next);
        (self.left, self.cut, self.shown_for) = ([0.0; 2], None, 0.0);
        self.set_times(moment, queue, scene);

        let Some(shot) = self.data(moment.forms) else { return };
        let is_first_person = shot.flags & flag::FIRST_PERSON != 0 || self.first_person;
        moment.stage.order(Order::View(if is_first_person { View::FirstPerson } else { View::Vats }));
        if has_scope {
            moment.stage.order(Order::Scope(is_first_person));
        }
        if !self.has_begun(shot) {
            self.begin(moment, queue, scene, next, shot);
            self.goes_on = !self.has_begun(shot);
        }
    }

    /// Begins a shot, and decides what it is about.
    fn begin(
        &mut self,
        moment: &mut Moment<'_>,
        queue: &Queue,
        scene: &Scene,
        link: Link<CameraShot>,
        shot: &CameraShot,
    ) {
        let Some(path) = self.path.and_then(|path| moment.forms.get(path)) else { return };
        let command = &queue[scene.command];
        let stage = &mut *moment.stage;
        self.has_model = stage.begin_shot(link, Some(scene.attacker), scene.target, scene.seconds);

        self.flight = Flight::default();
        if path.data.flags & (CameraPath::NO_ZOOM | CameraPath::ZOOM_IN_LIST) == 0 {
            self.flight = Flight { is_on: true, seconds: moment.settings.flight, ..Flight::default() };
        } else if path.data.flags & CameraPath::ZOOM_IN_LIST != 0 && shot.action == CLOSE_UP {
            let least = shot.time[1];
            let seconds = if least > 0.0 { least } else { moment.settings.flight };
            self.flight = Flight { is_on: true, seconds, ..Flight::default() };
        }
        let shows_hit = shot.action == Phase::Hit as u32;
        if !self.is_near && shows_hit && !command.hit.is_empty() {
            self.is_near = true;
            stage.order(Order::Play(Sound::CameraIn));
        } else if !shows_hit {
            self.leave(stage);
        }

        let spots = Spots::new(stage, scene, command, shot);
        let location = spots.lead(stage, command.target, shot.location);
        match location {
            CameraShot::ATTACKER => self.stand_at(stage, spots.attacker),
            CameraShot::PROJECTILE if !self.has_spots[0] => match scene.any_flying() {
                Some(projectile) => self.stand_at_projectile(stage, projectile),
                // The original says what it looks at here, and not where it is.
                None => self.look_at(stage, spots.attacker),
            },
            CameraShot::TARGET => self.stand_at(stage, spots.target),
            _ => {}
        }
        let target = spots.lead(stage, command.target, shot.target);
        match target {
            CameraShot::ATTACKER => self.look_at(stage, spots.attacker),
            CameraShot::PROJECTILE if !self.has_spots[1] => match scene.any_flying() {
                Some(projectile) => {
                    if stage.projectile(projectile).is_some_and(|flying| flying.hides_trail) {
                        stage.order(Order::ShowTrail(projectile));
                    }
                    if shot.flags & CameraShot::NO_TRACER != 0 {
                        stage.order(Order::HideTracer(projectile));
                    }
                    self.look_at_projectile(stage, projectile);
                }
                None => self.look_at(stage, spots.attacker),
            },
            CameraShot::TARGET => self.look_at(stage, spots.target),
            _ => {}
        }
        self.change_picture(stage, shot);
    }

    fn stand_at(&mut self, stage: &mut dyn Stage, spot: Spot) {
        self.has_spots[0] = true;
        stage.order(Order::StandAt(Some(spot)));
    }

    fn look_at(&mut self, stage: &mut dyn Stage, spot: Spot) {
        self.has_spots[1] = true;
        stage.order(Order::LookAt(Some(spot)));
    }

    fn stand_at_projectile(&mut self, stage: &mut dyn Stage, projectile: ProjectileKey) {
        let spot = spot_of(stage, Some(projectile));
        self.has_spots[0] = spot.is_some();
        stage.order(Order::StandAt(spot));
    }

    fn look_at_projectile(&mut self, stage: &mut dyn Stage, projectile: ProjectileKey) {
        let spot = spot_of(stage, Some(projectile));
        self.has_spots[1] = spot.is_some();
        stage.order(Order::LookAt(spot));
    }

    fn change_picture(&mut self, stage: &mut dyn Stage, shot: &CameraShot) {
        self.has_picture |= shot.image_modifier.is_some();
        stage.order(Order::Picture(Picture::Shot(shot.image_modifier)));
    }

    /// Something else flies first now, or nothing.
    pub(super) fn follow(&mut self, moment: &mut Moment<'_>, projectile: Option<ProjectileKey>) {
        let Some(shot) = self.data(moment.forms) else { return };
        let spot = spot_of(moment.stage, projectile);
        if shot.location == CameraShot::PROJECTILE {
            self.has_spots[0] = spot.is_some();
            moment.stage.order(Order::StandAt(spot));
        }
        if shot.target == CameraShot::PROJECTILE {
            self.has_spots[1] = spot.is_some();
            moment.stage.order(Order::LookAt(spot));
        }
    }

    /// Goes on to the next shot if something flies that this one does not show, and if it was shown for long enough.
    pub(super) fn hurry(&mut self, forms: &Forms) {
        let is_ahead = self.data(forms).is_some_and(|shot| self.phase as u32 > shot.action);
        self.goes_on |= is_ahead && (self.left[1] <= 0.0 || self.is_timed);
    }

    /// The model of something that flies is there now, for which the shot may have waited.
    pub(super) fn notice_model(&mut self, moment: &mut Moment<'_>, projectile: ProjectileKey) {
        let Some(shot) = self.data(moment.forms) else { return };
        if shot.location == CameraShot::PROJECTILE && !self.has_spots[0] {
            self.stand_at_projectile(moment.stage, projectile);
        }
        if shot.target == CameraShot::PROJECTILE && !self.has_spots[1] {
            self.look_at_projectile(moment.stage, projectile);
            self.change_picture(moment.stage, shot);
        }
    }

    /// Lets the shot go on that is shown.
    fn show(&mut self, moment: &mut Moment<'_>, queue: &Queue, scene: &Scene, shot: &CameraShot, has_scope: bool) {
        /// The world nearly stands still while the camera flies from one shot to the next.
        const TIME_IN_FLIGHT: f32 = 0.001;

        let (settings, stage) = (moment.settings, &mut *moment.stage);
        let eye = stage.eye();
        if self.flight.is_on && self.flight.start.is_none() {
            self.flight.start = Some((eye, scene.seconds));
        }
        let is_close = stage.looked_at().is_some_and(|watched| watched.distance(eye) <= settings.cut_away);
        if is_close && queue[scene.command].deed != Deed::Die && shot.action != Phase::Flight as u32 {
            stage.order(Order::KeepWidth);
            stage.order(Order::View(View::FirstPerson));
            if let Some(target) = queue[scene.command].target.filter(|_| self.has_picture)
                && stage.body(target).is_some()
            {
                stage.order(Order::Picture(Picture::Center(target)));
            }
            if has_scope && stage.weapon(stage.player()).is_sighted {
                stage.order(Order::Scope(true));
            }
        }
        stage.order(Order::MoveShot(scene.seconds));
        self.fly(settings, stage, scene, eye);
        let factor = if self.flight.is_on { TIME_IN_FLIGHT } else { shot.time_factors[2] };
        stage.order(Order::Time(factor));
    }

    fn fly(&mut self, settings: &DirectorSettings, stage: &mut dyn Stage, scene: &Scene, eye: Vec3) {
        let flight = &mut self.flight;
        let Some((from, start)) = flight.start.filter(|_| flight.is_on && flight.seconds > 0.0) else { return };
        let way = eye - from;
        flight.is_on = way.length() > settings.least_flight && self.phase != Phase::Attack;
        if !flight.is_on {
            return;
        }
        if flight.part == 0.0 && !self.is_near {
            stage.order(Order::Play(Sound::CameraIn));
        }
        flight.part = (scene.seconds - start) / flight.seconds;
        flight.is_on = flight.part < 1.0;
        if flight.is_on {
            stage.order(Order::PlaceCamera(from + way * flight.part));
        }
    }

    /// Finds out how long the shot is to be shown.
    fn set_times(&mut self, moment: &mut Moment<'_>, queue: &mut Queue, scene: &Scene) {
        let (Some(shot), Some(command)) = (self.data(moment.forms), self.command) else { return };
        let [most, least] = shot.time;
        self.left = [most, if least > moment.settings.least { least } else { moment.settings.least }];
        (self.shown_for, self.cut) = (0.0, None);
        if !self.is_timed {
            return;
        }
        let [before, during, after] = self.times_of(moment, queue, scene, shot);
        let next = self.next().and_then(|next| moment.forms.get(next)).map(|next| &next.data);
        // The next shot begins before this one is over if its time is negative.
        let overlap = next.filter(|next| next.time[0] != 0.0 && next.action != Phase::Flight as u32);
        let cut = match overlap {
            Some(next) => (before + next.time[0]).max(0.0),
            None => before + during + after,
        };
        self.cut = Some(cut).filter(|&cut| cut >= 0.0);
        if self.shots.first() == self.shot.as_ref() {
            queue[command].delay = before;
        }
    }

    /// How long a shot shows what happens before the action, the action, and what comes after it.
    fn times_of(&mut self, moment: &mut Moment<'_>, queue: &Queue, scene: &Scene, shot: &CameraShot) -> [f32; 3] {
        if !self.command.is_some_and(|command| queue[command].deed.is_attack()) {
            return [0.0; 3];
        }
        let settings = moment.settings;
        let (before, during) = if shot.action == Phase::Attack as u32 {
            self.times_of_attack(moment, queue, scene, shot)
        } else if shot.action == Phase::Flight as u32 {
            let flying = scene.flying[0].and_then(|projectile| moment.stage.projectile(projectile));
            let goal = queue[scene.command].aim.filter(|_| scene.target.is_some()).map(Spot::Aim);
            let Some((flying, goal)) = flying.zip(goal.and_then(|goal| moment.stage.spot(goal))) else {
                return [0.0, 0.0, shot.time[1].max(0.0)];
            };
            let speed = shot.time_factors[2] * shot.time_factors[0];
            let can_arrive = flying.speed > 0.0 && speed > 0.0;
            let flight = if can_arrive { flying.position.distance(goal) / (speed * flying.speed) } else { 0.0 };
            let most = shot.time[0];
            (if most > 0.0 && flight >= most { most } else { flight }, 0.0)
        } else if shot.action == Phase::Hit as u32 {
            (settings.hit, 0.0)
        } else {
            (0.0, 0.0)
        };
        [before, during, (shot.time[1] - before - during).max(0.0)]
    }

    fn times_of_attack(
        &mut self,
        moment: &mut Moment<'_>,
        queue: &Queue,
        scene: &Scene,
        shot: &CameraShot,
    ) -> (f32, f32) {
        /// A little more than the time between the first shot and the last one.
        const BURST_END: f32 = 0.1;

        let settings = moment.settings;
        let Some(command) = self.command.map(|command| &queue[command]) else { return (0.0, 0.0) };
        let previous = self.previous.map(|previous| &queue[previous]);
        let intro = if command.deed.is_blow() {
            settings.before_blow
        } else if command.is(State::HITS) {
            settings.before_hit
        } else {
            settings.before_miss
        };
        let mut before = (intro + shot.time[0]).max(0.0);
        if let Some(sight) = previous.filter(|previous| previous.deed == Deed::Sight) {
            before = (before - sight.least_seconds).max(0.0);
        }
        if let Some(blow_in) = self.blow_in.take() {
            if let Some(next) = self.next().and_then(|next| moment.forms.get(next)) {
                let is_paired = queue[scene.command].is(State::PAIRED);
                let most = next.data.time[0];
                let shown = most * self.factor(moment, queue, &next.data, is_paired).unwrap_or(1.0);
                let time = (shown + blow_in) / self.factor(moment, queue, shot, is_paired).unwrap_or(1.0);
                before = time.max(0.0) - most;
            }
            return (before, 0.0);
        }
        let Some(weapon) = moment.stage.weapon(scene.attacker).weapon else { return (before, 0.0) };
        let factor = self.factor(moment, queue, shot, false).unwrap_or(1.0);
        if weapon.flags & Weapon::HAS_BOLT != 0
            && previous.is_some_and(|previous| previous.deed.is_attack())
            && let Some(age) = moment.stage.bolt_animation_time(scene.attacker)
        {
            let most = settings.bolt + before;
            let left = weapon.bolt_seconds - age;
            let wait = if left > most { most } else { left.max(0.0) } / factor;
            if wait >= before {
                before = wait;
            }
        }
        let mut during = weapon.shot_seconds;
        if command.shots > 1 {
            let pause = if weapon.shots_per_second > 0.0 { 1.0 / weapon.shots_per_second } else { 0.0 };
            during += f32::from(command.shots - 1) * pause + BURST_END;
        }
        during /= factor;
        (before, if during > settings.least_shooting { during } else { settings.least_shooting })
    }

    /// How fast time goes by for the player in a shot. For an animation together with somebody, that is as it is now.
    /// Nothing if it stands still.
    fn factor(&self, moment: &Moment<'_>, queue: &Queue, shot: &CameraShot, is_paired: bool) -> Option<f32> {
        let player = if is_paired {
            let reloads = queue.first().is_some_and(|first| queue[first].deed == Deed::RELOAD);
            let shown = Shown { shot: self.shown(moment.forms), reloads };
            time::of_player(moment.times, shown, moment.slow, moment.stage.time())
        } else {
            shot.time_factors[0]
        };
        Some(player * shot.time_factors[2]).filter(|&factor| factor > 0.0)
    }
}

fn spot_of(stage: &dyn Stage, projectile: Option<ProjectileKey>) -> Option<Spot> {
    projectile.filter(|&key| stage.projectile(key).is_some_and(|flying| flying.has_model)).map(Spot::Projectile)
}

/// What a shot can be about.
struct Spots {
    attacker: Spot,
    target: Spot,
}

impl Spots {
    fn new(stage: &dyn Stage, scene: &Scene, command: &Command, shot: &CameraShot) -> Self {
        let exists = |spot: &Spot| stage.spot(*spot).is_some();
        let weapon = (shot.flags & flag::NOT_AT_WEAPON == 0).then_some(Spot::Weapon(scene.attacker));
        let attacker = weapon.filter(exists).unwrap_or(Spot::Attacker(scene.attacker));
        let target = scene.target.and_then(|target| {
            let is_actor = stage.body(target).is_some_and(|body| body.is_actor);
            let aim = command.aim.filter(|_| !command.deed.is_blow()).map(Spot::Aim);
            let part = aim.unwrap_or(Spot::Torso(target));
            Some(part).filter(|part| is_actor && exists(part)).or(Some(Spot::Target(target)).filter(exists))
        });
        Self { attacker, target: target.unwrap_or(attacker) }
    }

    /// Who is meant by a shot that is about the one who leads in an animation together with somebody.
    fn lead(&self, stage: &dyn Stage, target: Option<ReferenceKey>, about: u32) -> u32 {
        if about != CameraShot::LEAD_ACTOR {
            return about;
        }
        let leads = target.and_then(|target| stage.leader(target)) == target;
        if leads { CameraShot::TARGET } else { CameraShot::ATTACKER }
    }
}
