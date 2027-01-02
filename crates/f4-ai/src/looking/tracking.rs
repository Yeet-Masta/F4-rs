//! Whom a head follows, from frame to frame.
//!
//! [`Tracking`] belongs to somebody who is near. A frame has these steps, in the order of the original:
//!
//! 1. [`Tracking::notice_missing`], with the rest of their AI.
//! 2. [`Tracking::track`], while they move. It gives a list of [`Request`]s.
//! 3. [`Tracking::move_eyes`] and [`Tracking::move_head`], once all have moved. Then
//!    [`Face::update`](crate::faces::Face::update) may run.
//!
//! [`Tracking::place`] is what their behavior graph looks at.

mod path;

use std::mem;

use f4_core::{formulas::BodySize, random::Random, settings::settings};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Attention, EyeSettings, EyeView, Eyes, HeadDelay, HeadTracking, LookSettings, Observer, Reason, Viewer};
use crate::faces::{BlinkSettings, Face};

pub use path::{Goal, Path, PathSettings, Walker};

settings! {
    /// How often people look for another target.
    pub struct TrackingSettings {
        /// Whether nobody looks at anything but the way ahead.
        is_off: bool = Ini("bDisableHeadTracking:HeadTracking", false),
        /// Least number of seconds until somebody may choose another default target.
        least_choice_time: f32 = Ini("fUpdateDelaySecondsMin:HeadTracking", 1.0),
        /// Greatest number of seconds until somebody may choose another default target.
        greatest_choice_time: f32 = Ini("fUpdateDelaySecondsMax:HeadTracking", 1.5),
        /// Seconds for which those in a scene look where it wants, before they look at their default target for a while.
        scene_time: f32 = Game("fAIStayonScriptHeadtrack", 20.0),
        /// When they look again where the scene wants: seconds after the end of `scene_time`, as a negative number.
        scene_break_end: f32 = Game("fAIRevertToScriptTracking", -3.0),
    }
}

/// What is the same for all heads.
#[derive(Clone, Copy, Debug)]
pub struct TrackingRules<'a> {
    /// How often targets change.
    pub tracking: &'a TrackingSettings,
    /// How long targets are kept.
    pub look: &'a LookSettings,
    /// How far away targets can be.
    pub reach: &'a HeadTracking,
    /// How far ahead people look on their way.
    pub path: &'a PathSettings,
}

/// What somebody does in this frame, as far as their head has to know it.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    /// Who they are.
    pub key: ReferenceKey,
    /// Who the player is.
    pub player: ReferenceKey,
    /// Where they are, and what matters for whom they can look at.
    pub observer: &'a Observer,
    /// How they move.
    pub walker: Walker,
    /// Whether they can turn to every target.
    pub viewer: Viewer,
    /// Seconds since their last frame.
    pub seconds: f32,
    /// Seconds since the last frame of the world. They differ from `seconds` if time goes slower for somebody, as in
    /// V.A.T.S.
    pub world_seconds: f32,
    /// Whether heads of their race turn.
    pub race_looks: bool,
    /// What they look like, if their model is there.
    pub model: Option<Model>,
    /// Whether their AI runs.
    pub is_processed: bool,
    /// Whether they are dying, dead, unconscious, reanimated or restrained. Those who bleed out still look around.
    pub is_helpless: bool,
    /// Whether they are in combat.
    pub in_combat: bool,
    /// What they look at if they have a combat controller, and do not ignore combat.
    pub fight: Option<Fight>,
    /// The scene that they are in.
    pub scene: Option<SceneRole>,
    /// Whether the player cannot save the game at the moment. This keeps people in scenes from looking away.
    pub saving_is_disabled: bool,
    /// Whether they look at the player even if they have not noticed them: they talk to or greet the player, or their
    /// package is to escort somebody.
    pub minds_player: bool,
    /// Whether their package keeps them from talking with others whom they meet.
    pub avoids_talk: bool,
    /// Whether the player's head is seen turning: the camera is the one of dialogues, or they change their looks. It is
    /// only asked for the player.
    pub player_is_filmed: bool,
    /// How their body can turn.
    pub body: Body,
}

/// What somebody looks like.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// Whether it has a face that moves.
    pub has_face: bool,
    /// The square of the distance from the player. It is `f32::MAX` if the two are not in the same space.
    pub player_distance_squared: f32,
}

/// What somebody who fights looks at.
#[derive(Clone, Copy, Debug)]
pub struct Fight {
    /// The place that their combat controller wants them to look at.
    pub place: Option<Vec3>,
}

/// What somebody does in a scene.
#[derive(Clone, Copy, Debug)]
pub struct SceneRole {
    /// Whether they say something now.
    pub talks: bool,
}

/// How the body of somebody turns to what the head looks at.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Whether it should turn if the head cannot turn far enough. Scenes decide it.
    pub should_turn: bool,
    /// Whether it can: they are mobile, and do not fly, or hover.
    pub can_turn: bool,
    /// Whether they, or whom they ride, follow a path.
    pub is_pathing: bool,
    /// Whether it faces the place of the last [`Request::Face`]. `None` if that is not known.
    pub faces_place: Option<bool>,
    /// Whether the behavior graph says that the head cannot turn far enough: its variable `LookAtOutOfRange`.
    pub head_is_at_end: bool,
}

/// What the head wants others to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    /// Tells the story manager that they meet somebody, who could be greeted.
    Meet(ReferenceKey),
    /// Turns the body to a place, and keeps it there until [`Request::StopFacing`].
    Face(Vec3),
    /// Lets go of the place that the body faces.
    StopFacing,
    /// Turns the body to a place once.
    TurnTo(Vec3),
}

/// Somebody or something that is looked at.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    /// Where it stands.
    pub position: Vec3,
    /// The place of the part of its model that is made to be looked at, the node `LookAtNode`.
    pub marked: Option<Vec3>,
    /// What it is.
    pub kind: ThingKind,
}

/// What is looked at.
#[derive(Clone, Copy, Debug)]
pub enum ThingKind {
    /// Somebody.
    Actor {
        /// The [point](super::Parts::looked_at) at which others look.
        looked_at: Vec3,
        /// Whether they are dead, and their model is not there any more.
        is_gone: bool,
        /// Whether they are in a scene.
        in_scene: bool,
    },
    /// A door. Heads do not turn to doors.
    Door,
    /// Anything else.
    Object,
}

/// What is around somebody who looks for a target. What takes long to find out is only asked for when it counts.
pub trait Surroundings: Path {
    /// What is known about a target. `None` if it is not there any more.
    fn thing(&self, target: ReferenceKey) -> Option<Thing>;

    /// Whether they have noticed the player: the level of detection is above 0. `None` if it is not known yet.
    ///
    /// This asks for another look with [`Priority::Normal`](crate::detection::Priority::Normal) if it is time for one.
    fn has_noticed_player(&mut self) -> Option<bool>;

    /// Who or what is most worth looking at, of all that [`can_look_at`](Self::can_look_at) is true for: see
    /// [`best_target`](super::best_target).
    fn best_target(&mut self) -> Option<ReferenceKey>;

    /// Whether the head can turn to a target: see [`HeadTracking::can_look_at`].
    fn can_look_at(&mut self, target: ReferenceKey) -> bool;
}

/// Where somebody looks, and for how long.
#[derive(Clone, Debug)]
pub struct Tracking {
    /// Whether the head turns at all. Scripts can change it; see also [`turn_off`](Self::turn_off).
    pub is_on: bool,
    /// Seconds until they may look for another default target. Saves have it.
    pub until_choice: f32,
    /// The eyes, if they have any that move.
    pub eyes: Option<Eyes>,
    attention: Attention,
    head: HeadDelay,
    /// Whom the whole body is turned to because a script wants it.
    body_target: Option<ReferenceKey>,
    /// What the eyes look at.
    seen: Option<ReferenceKey>,
    /// Seconds for which they still look where a scene wants. Below zero, they look away.
    scene_left: f32,
    /// Whether the body turns to the target, as the head cannot.
    is_facing: bool,
}

impl Tracking {
    /// Somebody who does not look at anything yet.
    pub fn new(eyes: Option<Eyes>, settings: &TrackingSettings) -> Self {
        Self {
            is_on: true,
            until_choice: 0.0,
            eyes,
            attention: Attention::default(),
            head: HeadDelay::default(),
            body_target: None,
            seen: None,
            scene_left: settings.scene_time,
            is_facing: false,
        }
    }

    /// The targets of their head, and the reasons for them.
    pub fn attention(&self) -> &Attention {
        &self.attention
    }

    /// The place in the world that the head turns to, if it turns to any.
    pub fn place(&self) -> Option<Vec3> {
        self.head.place()
    }

    /// Who or what the eyes look at, if the head turns. [`EyeView::target`] has to be where its eyes are, or the camera
    /// for a player in first person. Nobody looks into the eyes of things.
    pub fn seen(&self) -> Option<ReferenceKey> {
        self.seen
    }

    /// Changes the targets. If another one counts afterwards, the eyes go there at once, and the head a little later.
    ///
    /// `change` says whether another one counts, as the functions of [`Attention`] do.
    pub fn attend(&mut self, settings: &LookSettings, change: impl FnOnce(&mut Attention) -> bool) {
        if change(&mut self.attention) {
            self.seen = self.attention.followed().filter(|_| self.is_on);
            if let Some(eyes) = &mut self.eyes {
                eyes.look_at_new_target();
            }
            self.head.start(settings);
        }
    }

    /// Looks at `target` because a script wants it, and at nothing else. Nobody, whose key is `own`, looks at themselves.
    pub fn look_only_at(&mut self, own: ReferenceKey, target: ReferenceKey, viewer: Viewer, settings: &LookSettings) {
        if own != target {
            self.attend(settings, |attention| attention.look_only_at(target, viewer));
        }
    }

    /// Ends [`look_only_at`](Self::look_only_at), and looks for another target at once.
    pub fn stop_looking_only(&mut self, viewer: Viewer, settings: &LookSettings) {
        self.attend(settings, |attention| attention.end(Reason::Script, viewer));
        self.until_choice = 0.0;
    }

    /// Turns the head no more, as an animation wants to move it. Whom they looked at for no special reason is forgotten.
    ///
    /// `race_looks` and `in_combat` are as in [`Moment`].
    #[must_use = "the body may have to stop turning"]
    pub fn turn_off(
        &mut self,
        viewer: Viewer,
        race_looks: bool,
        in_combat: bool,
        settings: &LookSettings,
    ) -> Option<Request> {
        self.is_on = false;
        self.attend(settings, |attention| attention.end(Reason::Default, viewer));
        if !race_looks {
            return None;
        }
        self.head.stop();
        let was_facing = mem::take(&mut self.is_facing);
        (was_facing && !in_combat).then_some(Request::StopFacing)
    }

    /// Whom the whole body is turned to because a script wants it.
    pub fn body_target(&self) -> Option<ReferenceKey> {
        self.body_target
    }

    /// Says whom the whole body is turned to because a script wants it. Until this ends, the head does not turn the body.
    ///
    /// The turning itself is the caller's work.
    pub fn set_body_target(&mut self, target: Option<ReferenceKey>) {
        self.body_target = target;
    }

    /// Ends [`body_target`](Self::body_target) if it is `target`, which will not be there any more.
    pub fn forget_body_target(&mut self, target: ReferenceKey) {
        self.body_target.take_if(|known| *known == target);
    }

    /// Stops looking at whatever is not `there` any more.
    pub fn notice_missing(&mut self, viewer: Viewer, settings: &LookSettings, there: impl Fn(ReferenceKey) -> bool) {
        self.attend(settings, |attention| attention.forget_missing(viewer, there));
        if let Some(eyes) = &mut self.eyes {
            eyes.let_go_at_sides(!self.is_on);
        }
    }

    /// Chooses whom or what to look at, and turns the head there.
    ///
    /// For the player in first person, this runs only while they look at something for the sake of a dialogue, a script
    /// or a procedure.
    pub fn track(
        &mut self,
        moment: &Moment,
        rules: TrackingRules,
        surroundings: &mut impl Surroundings,
        random: &mut Random,
    ) -> Vec<Request> {
        let was_facing = mem::take(&mut self.is_facing);
        let mut frame = Frame { moment, rules, surroundings, random, was_facing, requests: Vec::new() };
        self.turn_head(&mut frame);
        if was_facing && !self.is_facing && !moment.in_combat {
            frame.requests.push(Request::StopFacing);
        }
        frame.requests
    }

    /// Moves the eyes, and lets the lids follow them.
    pub fn move_eyes(
        &mut self,
        view: EyeView,
        seconds: f32,
        settings: &EyeSettings,
        random: &mut Random,
        face: &mut Face,
        blinking: &BlinkSettings,
    ) {
        let view = EyeView { target: view.target.filter(|_| self.seen.is_some()), ..view };
        let eyes = self.eyes.as_mut();
        let Some(step) = eyes.and_then(|eyes| eyes.update(view, seconds, settings, random)) else { return };
        face.follow_eyes(step.height, blinking);
        if step.blinks {
            face.hurry_blink(blinking);
        }
    }

    /// Lets time pass for a head that waits before it follows the eyes.
    pub fn move_head(&mut self, seconds: f32, is_processed: bool) {
        self.head.update(seconds, is_processed);
    }

    fn turn_head<S: Surroundings>(&mut self, frame: &mut Frame<S>) {
        let Frame { moment, rules, .. } = *frame;
        let farthest = rules.reach.farthest_from_player(moment.observer.size);
        let from_player = moment.observer.from_player.filter(|_| !moment.observer.is_player);
        if !self.is_on || from_player.is_some_and(|distance| distance < 0.0 || distance > farthest) {
            self.look_at_nothing(moment);
            return;
        }
        self.until_choice -= moment.seconds;
        self.attention.pass_time(moment.seconds);
        let target = self.wanted_target(moment, rules.tracking);
        let target = self.without_unnoticed_player(target, frame);

        let Some(model) = moment.model else { return };
        if model.has_face && model.player_distance_squared > farthest * farthest {
            self.look_at_nothing(moment);
            return;
        }
        let aim = self.aim(target, frame);
        let place = aim.place.or_else(|| rules.path.look_ahead(&moment.walker, frame.surroundings));
        let is_seen = !moment.observer.is_player || moment.player_is_filmed || moment.scene.is_some();
        let Some(place) = place.filter(|_| is_seen) else {
            self.look_at_nothing(moment);
            return;
        };
        if !moment.race_looks {
            return;
        }
        if self.needs_body(&moment.body, frame.was_facing) {
            self.is_facing = aim.target.is_some() && !moment.body.is_pathing;
            frame.requests.push(if self.is_facing { Request::Face(place) } else { Request::TurnTo(place) });
        }
        self.head.turn_to(place, moment.is_processed);
    }

    fn look_at_nothing(&mut self, moment: &Moment) {
        if moment.race_looks {
            self.head.stop();
        }
    }

    /// The target that counts. In a scene, they look away from where it wants now and then.
    fn wanted_target(&mut self, moment: &Moment, settings: &TrackingSettings) -> Option<ReferenceKey> {
        let listens = moment.scene.is_some_and(|scene| !scene.talks) && !moment.observer.talks_with_player;
        let looks_for_scene = self.attention.reason() == Some(Reason::Script);
        let target = self.attention.target();
        if !listens || !looks_for_scene || moment.saving_is_disabled {
            return target;
        }
        let looks_away = self.scene_left < 0.0;
        if looks_away && self.scene_left < settings.scene_break_end {
            self.scene_left = settings.scene_time;
        }
        self.scene_left -= moment.world_seconds;
        let other = self.attention.target_for(Reason::Default).filter(|_| looks_away);
        other.or(target)
    }

    /// Stops looking at the player if they have not noticed the player.
    fn without_unnoticed_player<S: Surroundings>(
        &mut self,
        target: Option<ReferenceKey>,
        frame: &mut Frame<S>,
    ) -> Option<ReferenceKey> {
        let Frame { moment, rules, .. } = *frame;
        let looks_at_player = target == Some(moment.player) && !moment.observer.is_player;
        if !looks_at_player || frame.surroundings.has_noticed_player() != Some(false) || moment.minds_player {
            return target;
        }
        self.attend(rules.look, |attention| attention.end(Reason::Default, moment.viewer));
        self.attention.target()
    }

    /// Finds out where to look, if not along the path.
    fn aim<S: Surroundings>(&mut self, target: Option<ReferenceKey>, frame: &mut Frame<S>) -> Aim {
        let Frame { moment, rules, .. } = *frame;
        let old = target.and_then(|target| Some((target, frame.surroundings.thing(target)?)));
        let mut target = old.map(|(target, _)| target);
        let mut person = None;
        if let Some((key, Thing { kind: ThingKind::Actor { looked_at, is_gone, .. }, .. })) = old {
            person = Some(looked_at);
            if is_gone {
                self.attend(rules.look, |attention| attention.forget_missing(moment.viewer, |known| known != key));
                target = None;
            }
        }
        if let Some(Fight { place }) = moment.fight {
            return Aim { target: None, place };
        }
        if !moment.observer.is_player && self.until_choice <= 0.0 && self.attention.can_choose_default() {
            let TrackingSettings { least_choice_time, greatest_choice_time, .. } = *rules.tracking;
            self.until_choice = frame.random.between(least_choice_time, greatest_choice_time);
            target = self.choose(target, frame);
        }

        let can_look = moment.race_looks && !moment.is_helpless && !rules.tracking.is_off;
        let thing = target.filter(|&target| can_look && target != moment.key);
        let thing = thing.and_then(|target| frame.surroundings.thing(target));
        let place = thing.filter(|thing| !matches!(thing.kind, ThingKind::Door)).map(|thing| {
            // In the frame in which another target was chosen, they still look at whom they looked at before. The
            // original has it like this. It only shows if the body turns, as the head waits anyway.
            person.or(thing.marked).unwrap_or(thing.position)
        });
        Aim { target, place }
    }

    /// Looks for another default target, and gives the one that is looked at from now on.
    ///
    /// Somebody who begins to walk lets go of the old target first, and only looks for another one the next time.
    fn choose<S: Surroundings>(&mut self, target: Option<ReferenceKey>, frame: &mut Frame<S>) -> Option<ReferenceKey> {
        let Frame { moment, rules, .. } = *frame;
        let lets_go = moment.observer.is_moving && target.is_some();
        let best = if lets_go { None } else { frame.surroundings.best_target() };
        if let Some(best) = best {
            if target != Some(best) && meets(moment, best, frame.surroundings) {
                frame.requests.push(Request::Meet(best));
            }
            self.attend(rules.look, |attention| attention.look_at(Reason::Default, best, moment.viewer));
            self.attention.keep_default(rules.look);
            return Some(best);
        }
        let target = target?;
        if !lets_go && frame.surroundings.can_look_at(target) {
            return Some(target);
        }
        self.attend(rules.look, |attention| attention.end(Reason::Default, moment.viewer));
        self.attention.keep_default(rules.look);
        None
    }

    /// Whether the body has to turn, as the head cannot turn far enough, and whether it can.
    fn needs_body(&self, body: &Body, was_facing: bool) -> bool {
        let is_turning = was_facing && body.faces_place == Some(false);
        body.should_turn
            && self.head.place().is_some()
            && (is_turning || body.head_is_at_end)
            && body.can_turn
            && self.body_target.is_none()
    }
}

/// All that a head needs in a frame, and what comes out of it.
struct Frame<'a, S> {
    moment: &'a Moment<'a>,
    rules: TrackingRules<'a>,
    surroundings: &'a mut S,
    random: &'a mut Random,
    /// Whether the body faced the target before this frame, because the head could not.
    was_facing: bool,
    requests: Vec<Request>,
}

/// What the head turns to in this frame.
#[derive(Clone, Copy, Debug)]
struct Aim {
    target: Option<ReferenceKey>,
    place: Option<Vec3>,
}

/// Whether somebody on their way meets `other`, and the two could begin to talk.
fn meets(moment: &Moment, other: ReferenceKey, surroundings: &impl Surroundings) -> bool {
    let is_free = |thing: Thing| matches!(thing.kind, ThingKind::Actor { in_scene: false, .. });
    moment.scene.is_none()
        && moment.body.is_pathing
        && !moment.avoids_talk
        && moment.player != other
        && surroundings.thing(other).is_some_and(is_free)
}

impl HeadTracking {
    /// How far from the player somebody of this size turns the head at all.
    fn farthest_from_player(&self, size: BodySize) -> f32 {
        if size == BodySize::VeryLarge { self.distance_of_giants } else { self.distance_from_player }
    }
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    /// Somebody at the origin, a friend, the player, and a straight way to the north.
    struct Street {
        people: [ReferenceKey; 3],
        best: Option<ReferenceKey>,
        has_noticed_player: bool,
    }

    impl Street {
        const FRIEND_FACE: Vec3 = Vec3::new(200.0, 0.0, 100.0);

        fn new() -> Self {
            let mut references = SlotMap::with_key();
            Self { people: [(); 3].map(|()| references.insert(())), best: None, has_noticed_player: true }
        }
    }

    impl Path for Street {
        fn point_ahead(&self, distance: f32) -> Option<Vec3> {
            Some(Vec3::Y * distance)
        }

        fn goal(&self) -> Option<Goal> {
            None
        }
    }

    impl Surroundings for Street {
        fn thing(&self, _target: ReferenceKey) -> Option<Thing> {
            let kind = ThingKind::Actor { looked_at: Self::FRIEND_FACE, is_gone: false, in_scene: false };
            Some(Thing { position: Vec3::X * 200.0, marked: None, kind })
        }

        fn has_noticed_player(&mut self) -> Option<bool> {
            Some(self.has_noticed_player)
        }

        fn best_target(&mut self) -> Option<ReferenceKey> {
            self.best
        }

        fn can_look_at(&mut self, _target: ReferenceKey) -> bool {
            true
        }
    }

    const OBSERVER: Observer = Observer {
        position: Vec3::ZERO,
        heading: 0.0,
        size: BodySize::Medium,
        is_dog: false,
        is_player: false,
        is_moving: false,
        rests: false,
        talks_with_player: false,
        from_player: None,
    };

    fn moment(street: &Street) -> Moment<'static> {
        Moment {
            key: street.people[0],
            player: street.people[2],
            observer: &OBSERVER,
            walker: Walker { speed: 100.0, length: 10.0, eyes: 110.0, feet: 0.0 },
            viewer: Viewer::Anybody,
            seconds: 1.0,
            world_seconds: 1.0,
            race_looks: true,
            model: Some(Model { has_face: true, player_distance_squared: 0.0 }),
            is_processed: true,
            is_helpless: false,
            in_combat: false,
            fight: None,
            scene: None,
            saving_is_disabled: false,
            minds_player: false,
            avoids_talk: false,
            player_is_filmed: false,
            body: Body {
                should_turn: true,
                can_turn: true,
                is_pathing: false,
                faces_place: None,
                head_is_at_end: false,
            },
        }
    }

    /// Lets a second pass with the settings of the game.
    fn track(tracking: &mut Tracking, moment: &Moment, street: &mut Street) -> Vec<Request> {
        let (settings, look, reach, path) = Default::default();
        let rules = TrackingRules { tracking: &settings, look: &look, reach: &reach, path: &path };
        let requests = tracking.track(moment, rules, street, &mut Random::new(1));
        tracking.move_head(moment.world_seconds, moment.is_processed);
        requests
    }

    fn nobody() -> Tracking {
        Tracking::new(None, &TrackingSettings::default())
    }

    #[test]
    fn without_a_target_they_look_where_they_go() {
        let mut street = Street::new();
        let mut tracking = nobody();
        let moment = moment(&street);
        assert_eq!(track(&mut tracking, &moment, &mut street), []);
        // Where they are in 2 seconds, and 30 below their eyes.
        assert_eq!(tracking.place(), Some(Vec3::new(0.0, 200.0, 80.0)));
    }

    #[test]
    fn they_meet_somebody_on_their_way() {
        let mut street = Street::new();
        let friend = street.people[1];
        street.best = Some(friend);
        let mut tracking = nobody();
        let moment = moment(&street);
        let moment = Moment { body: Body { is_pathing: true, ..moment.body }, ..moment };
        assert_eq!(track(&mut tracking, &moment, &mut street), [Request::Meet(friend)]);
        assert_eq!((tracking.attention().target(), tracking.seen()), (Some(friend), Some(friend)));
        assert_eq!(track(&mut tracking, &moment, &mut street), []);
        assert_eq!(tracking.place(), Some(Street::FRIEND_FACE));
    }

    #[test]
    fn the_body_turns_if_the_head_cannot() {
        let mut street = Street::new();
        let friend = street.people[1];
        let mut tracking = nobody();
        tracking.look_only_at(street.people[0], friend, Viewer::Anybody, &LookSettings::default());
        let moment = moment(&street);
        for _ in 0..2 {
            assert_eq!(track(&mut tracking, &moment, &mut street), []);
        }
        let at_end = Moment { body: Body { head_is_at_end: true, ..moment.body }, ..moment };
        assert_eq!(track(&mut tracking, &at_end, &mut street), [Request::Face(Street::FRIEND_FACE)]);
        assert_eq!(track(&mut tracking, &moment, &mut street), [Request::StopFacing]);
        // A script turns the body already.
        tracking.set_body_target(Some(friend));
        assert_eq!(track(&mut tracking, &at_end, &mut street), []);
    }

    #[test]
    fn people_in_scenes_look_away_for_a_while() {
        let mut street = Street::new();
        let [own, friend, player] = street.people;
        let (settings, look) = (TrackingSettings::default(), LookSettings::default());
        let mut tracking = nobody();
        tracking.look_only_at(own, friend, Viewer::Anybody, &look);
        tracking.attend(&look, |attention| attention.look_at(Reason::Default, player, Viewer::Anybody));
        let moment = Moment { scene: Some(SceneRole { talks: false }), ..moment(&street) };
        let looks: Vec<_> = (0..46).map(|_| tracking.wanted_target(&moment, &settings) == Some(friend)).collect();
        // With a second in each frame: from 20 to 0, from -1 to -4, and as the break ends with a frame, from 19 to 0.
        let lengths: Vec<_> = looks.chunk_by(|a, b| a == b).map(<[bool]>::len).collect();
        assert!(looks[0]);
        assert_eq!(lengths, [21, 4, 20, 1]);
        assert_eq!(track(&mut tracking, &Moment { scene: None, ..moment }, &mut street), []);
    }

    #[test]
    fn whoever_has_not_noticed_the_player_does_not_look_there() {
        let mut street = Street::new();
        let player = street.people[2];
        let look = LookSettings::default();
        let mut tracking = nobody();
        tracking.attend(&look, |attention| attention.look_at(Reason::Default, player, Viewer::Anybody));
        let moment = moment(&street);
        street.has_noticed_player = false;
        track(&mut tracking, &Moment { minds_player: true, ..moment }, &mut street);
        assert_eq!(tracking.attention().target(), Some(player));
        track(&mut tracking, &moment, &mut street);
        assert_eq!(tracking.attention().target(), None);
    }

    #[test]
    fn nobody_looks_only_at_themselves() {
        let street = Street::new();
        let mut tracking = nobody();
        tracking.look_only_at(street.people[0], street.people[0], Viewer::Anybody, &LookSettings::default());
        assert_eq!(tracking.attention().target(), None);
    }

    #[test]
    fn eyes_follow_only_if_the_head_is_on() {
        let street = Street::new();
        let friend = street.people[1];
        let look = LookSettings::default();
        let mut tracking = nobody();
        assert_eq!(tracking.turn_off(Viewer::Anybody, true, false, &look), None);
        tracking.attend(&look, |attention| attention.look_at(Reason::Dialogue, friend, Viewer::Anybody));
        assert_eq!((tracking.attention().target(), tracking.seen()), (Some(friend), None));
    }
}
