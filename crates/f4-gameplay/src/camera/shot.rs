//! Shots: movements of the camera that somebody else has made, played around people.
//!
//! A shot is at something and looks at something, and both can be parts of people who move. Springs let the camera
//! follow softly.

use f4_core::{
    maths::{AngleOrder, direction, rotation},
    settings::settings,
};
use f4_forms::camera::CameraShot;
use f4_world::ReferenceKey;
use glam::{Mat3, Vec2, Vec3};

use super::{spring::Spring, staged::Staged};

settings! {
    /// How the camera follows people in shots.
    pub struct ShotSettings {
        /// How much of somebody's size the camera keeps away from them.
        size_part: f32 = Game("fCameraShotActorRadiusStrength", 0.8),
        /// How fast it gets out of their way. With 0, it does not.
        size_spring: f32 = Game("fCameraShotBaseActorRadiusSpring", 1.0),
        /// How fast it follows how far up or down people look.
        pitch_spring: f32 = Game("fCameraShotPitchAdjustSpring", 1.0),
        /// From how far away it no longer follows that.
        pitch_distance: f32 = Game("fCameraShotPitchAdjustDist", 300.0),
        /// How fast it follows somebody who walks while it looks at them.
        walk_spring: f32 = Game("fCameraShotTargetReferencePosSpring", 10.0),
        /// How fast it turns from the angles of one shot to those of the next.
        turn_spring: f32 = Game("fCameraShotRotationOffsetSpring", 10.0),
    }
}

/// What a shot is at or looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// Something of a reference.
    Part {
        /// The reference.
        owner: ReferenceKey,
        /// Which part of its model it is.
        part: Part,
    },
    /// A place that stays where it is.
    Place(Vec3),
}

/// A part of the model of a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The model itself.
    Whole,
    /// The middle of somebody's body.
    Torso,
    /// Their head, by the first of its names.
    Head,
    /// Their eyes.
    Eye,
    /// Their head, by another name.
    OtherHead,
    /// The point of their body that others look at.
    LookAt,
    /// The point of a thing that others look at.
    LookAtNode,
    /// Another part of a body, by its number.
    Other(u8),
}

/// What a shot has to know about somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Where they stand.
    pub position: Vec3,
    /// The point with which they look around.
    pub eyes: Vec3,
    /// How high above their feet their eyes are. Things have none.
    pub eye_height: Option<f32>,
    /// Which way is up for somebody who cannot walk, such as a turret at a wall.
    pub up: Option<Vec3>,
    /// Their heading.
    pub heading: f32,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether an animation moves them together with somebody else, as when one of them kills the other.
    pub is_in_paired_animation: bool,
    /// Whether they stand on something that moves.
    pub is_on_moving_object: bool,
    /// Half of the size of a box around their bodies, if physics knows it.
    pub half_size: Option<Vec3>,
}

/// What is around a shot.
pub trait Scenery {
    /// What a shot has to know about somebody, or [`None`] if they are not there any more.
    fn person(&self, person: ReferenceKey) -> Option<Person>;

    /// Where a part of a reference is, if it has that part.
    fn part(&self, owner: ReferenceKey, part: Part) -> Option<Vec3>;

    /// Where the camera of the last frame shows a point: from 0 to 1 to the right and up, and how far away. That is
    /// negative for what is behind the camera.
    fn on_screen(&self, point: Vec3) -> Vec3;
}

/// What the model of a shot says about the camera at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Recorded {
    /// Where the camera is, seen from what the shot is at.
    pub position: Vec3,
    /// How it is turned, if the model turns it at all.
    pub turn: Option<Mat3>,
    /// How far one sees to the right and up at a distance of 1, if the model has a camera and not just a node.
    pub sides: Option<Vec2>,
}

/// Whom a shot is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cast {
    /// The one who attacks, or who speaks.
    pub attacker: Option<ReferenceKey>,
    /// The one who is attacked, or who is spoken to.
    pub target: Option<ReferenceKey>,
}

/// How dialogues want their shots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForDialogue {
    /// How much of the picture's border does not count as shown, from 0 to 1.
    pub border: f32,
    /// How fast the camera turns back to somebody who is not shown.
    pub spring: f32,
}

/// The camera of the shots that follow one another.
#[derive(Clone, Debug)]
pub struct Shots {
    location: Spring<Vec3>,
    /// How far it is out of the way of somebody's body. [`Vec3::MAX`] is not known yet.
    sidestep: Spring<Vec3>,
    pitch_change: Spring<f32>,
    target: Spring<Vec3>,
    /// What it looks at, as long as that is not in the picture.
    returning: Spring<Vec3>,
    /// The one it looks at. [`Vec3::MAX`] is not known yet.
    walking: Spring<Vec3>,
    turn: Spring<Vec3>,
    /// Where the one that the shot is at was in the last frame. [`Vec3::MAX`] is not known.
    location_owner: Vec3,
    at: Option<Anchor>,
    looks_at: Option<Anchor>,
    last_at: Option<Anchor>,
    last_looks_at: Option<Anchor>,
    cast: Cast,
    dialogue: Option<ForDialogue>,
    model: Option<String>,
    starts_again: bool,
    pitch: f32,
    heading: f32,
    is_paired: bool,
    /// Whether shots change how wide one sees.
    pub changes_width: bool,
}

impl Anchor {
    /// The reference that it belongs to.
    pub fn owner(self) -> Option<ReferenceKey> {
        match self {
            Self::Part { owner, .. } => Some(owner),
            Self::Place(_) => None,
        }
    }
}

impl Default for Shots {
    fn default() -> Self {
        Self::new()
    }
}

impl Shots {
    /// A camera without a shot.
    pub fn new() -> Self {
        Self {
            location: Spring::default(),
            sidestep: Spring::default(),
            pitch_change: Spring::default(),
            target: Spring::default(),
            returning: Spring::default(),
            walking: Spring::at(Vec3::MAX),
            turn: Spring::default(),
            location_owner: Vec3::MAX,
            at: None,
            looks_at: None,
            last_at: None,
            last_looks_at: None,
            cast: Cast::default(),
            dialogue: None,
            model: None,
            starts_again: true,
            pitch: 0.0,
            heading: 0.0,
            is_paired: false,
            changes_width: true,
        }
    }

    /// Forgets all that one shot takes over from the last one.
    pub fn forget(&mut self) {
        self.location = Spring::default();
        self.sidestep = Spring::default();
        self.target = Spring::default();
        self.turn = Spring::default();
        self.model = None;
        self.starts_again = true;
        self.last_at = None;
        self.last_looks_at = None;
    }

    /// Forgets from where people were seen last.
    pub fn forget_direction(&mut self) {
        self.is_paired = false;
        (self.pitch, self.heading) = (0.0, 0.0);
    }

    /// Ends a shot. The next one goes on from where the camera is, if it is for the same.
    pub fn end(&mut self) {
        self.pitch_change = Spring::default();
        self.returning = Spring::default();
        self.walking = Spring::at(Vec3::MAX);
        self.location_owner = Vec3::MAX;
        self.at = None;
        self.looks_at = None;
        self.cast = Cast::default();
        self.dialogue = None;
        self.changes_width = true;
    }

    /// Begins a shot. [`Shots::stand_at`] and [`Shots::look_at`] say where.
    pub fn begin(&mut self, shot: &CameraShot, cast: Cast, dialogue: Option<ForDialogue>) {
        if dialogue.is_some() {
            self.forget_direction();
        }
        self.cast = cast;
        self.dialogue = dialogue;
        self.returning.strength = dialogue.map_or(0.0, |dialogue| dialogue.spring);
        let is_same = match (&self.model, &shot.model.path) {
            (Some(last), Some(next)) => last.eq_ignore_ascii_case(next),
            (last, next) => last.is_none() && next.is_none(),
        };
        self.starts_again = !is_same || shot.flags & CameraShot::FROM_START != 0;
        self.model.clone_from(&shot.model.path);
    }

    /// What the shot is at. It follows that only if the shot says so.
    pub fn stand_at(&mut self, shot: &CameraShot, anchor: Option<Anchor>, scenery: &dyn Scenery) {
        let goes_on = shot.flags & CameraShot::KEEPS_LOCATION_SPRING != 0
            || self.last_at == anchor && !matches!(anchor, Some(Anchor::Place(_))) && !self.starts_again;
        self.location_owner = Vec3::MAX;
        if let Some(anchor) = anchor
            && (self.last_at.is_none() || !goes_on)
        {
            self.location.position = place(anchor, scenery);
            (self.sidestep.position, self.sidestep.velocity) = (Vec3::MAX, Vec3::ZERO);
            self.location_owner = owner(Some(anchor), scenery).map_or(Vec3::MAX, |person| person.position);
        }
        self.location.velocity = Vec3::ZERO;
        self.last_at = anchor;
        if shot.flags & CameraShot::FOLLOWS_POSITION != 0 {
            self.at = anchor;
        } else if let Some(anchor) = anchor {
            self.at = Some(Anchor::Place(place(anchor, scenery)));
        }
    }

    /// What the shot looks at. It follows that only if the shot says so.
    pub fn look_at(&mut self, shot: &CameraShot, anchor: Option<Anchor>, scenery: &dyn Scenery) {
        let goes_on = shot.flags & CameraShot::KEEPS_TARGET_SPRING != 0
            || self.last_looks_at == anchor && !matches!(anchor, Some(Anchor::Place(_))) && !self.starts_again;
        if let Some(anchor) = anchor
            && (self.last_looks_at.is_none() || !goes_on)
        {
            self.target.position = place(anchor, scenery);
            self.turn.position = Vec3::from_array(shot.rotation);
            self.walking.position = owner(Some(anchor), scenery).map_or(Vec3::MAX, |person| person.position);
        }
        self.target.velocity = Vec3::ZERO;
        self.turn.velocity = Vec3::ZERO;
        self.last_looks_at = anchor;
        self.looks_at = anchor.map(|anchor| match shot.flags & CameraShot::FOLLOWS_ROTATION {
            0 => Anchor::Place(place(anchor, scenery)),
            _ => anchor,
        });
    }

    /// Lets a frame pass. `seconds` does not become slower with the world. `impact` is where the shot aims at, if that
    /// is not the one who is attacked.
    pub fn update(
        &mut self,
        settings: &ShotSettings,
        shot: &CameraShot,
        recorded: &Recorded,
        scenery: &dyn Scenery,
        impact: Option<Vec3>,
        seconds: f32,
    ) -> Staged {
        self.update_direction(settings, shot, recorded, scenery, impact, seconds);
        let (stands_at, sees) = (owner(self.at, scenery), owner(self.looks_at, scenery));
        // Whether two animate together counts from the next frame on.
        let is_paired = self.dialogue.is_none() && stands_at.is_some_and(|person| person.is_in_paired_animation);

        let turn = rotation::from_angles(AngleOrder::Zxy, Vec3::new(self.pitch, 0.0, self.heading));
        self.is_paired |= is_paired;
        let mut position = turn * recorded.position;
        self.sidestep.strength = settings.size_spring;
        if settings.size_spring > 0.0
            && let Some(person) = stands_at
            && let Some(half_size) = person.half_size
        {
            let is_other = owner_key(self.at) != owner_key(self.looks_at);
            let goal = sees.filter(|_| is_other).map_or(Vec3::ZERO, |target| {
                sidestep(&person, target.position, half_size, position, settings.size_part)
            });
            if self.sidestep.position == Vec3::MAX {
                self.sidestep.position = goal;
            }
            self.sidestep.follow(goal, seconds);
            position += self.sidestep.position;
        }
        // Only in dialogues, the springs work relative to people who walk.
        let (stands_at, sees) = if self.dialogue.is_some() { (stands_at, sees) } else { (None, None) };
        let position = self.at.map(|anchor| {
            self.follow_location(shot, place(anchor, scenery), stands_at, &mut position, seconds);
            position
        });
        let width = recorded.sides.filter(|_| self.at.is_some() && self.changes_width).map(|sides| {
            let wide = 16.0 / 9.0 / (sides.x / sides.y);
            (wide * sides.x).atan().to_degrees() * 2.0
        });
        if let Some(anchor) = self.looks_at {
            self.follow_target(settings, shot, place(anchor, scenery), sees, scenery, seconds);
        }
        self.turn.strength = settings.turn_spring;
        self.turn.follow(Vec3::from_array(shot.rotation), seconds);
        self.location_owner = stands_at.map_or(Vec3::MAX, |person| person.position);

        Staged { position, width, ..self.still(shot, Some(recorded), scenery) }
    }

    /// Where the camera looks without letting time pass.
    pub fn still(&self, shot: &CameraShot, recorded: Option<&Recorded>, scenery: &dyn Scenery) -> Staged {
        let turn = recorded.and_then(|recorded| recorded.turn);
        let recorded_angles = turn.map_or(Vec3::ZERO, |turn| rotation::to_angles(AngleOrder::Zxy, &turn));
        Staged {
            position: None,
            width: None,
            target: self.target(shot, scenery),
            angles: self.turn.position * 1.0f32.to_radians() + recorded_angles,
            stands_at: self.at.map(|anchor| (anchor, place(anchor, scenery), owner(self.at, scenery))),
            looks_at: self.looks_at.map(|anchor| place(anchor, scenery)),
            is_event: false,
            is_steered: false,
        }
    }

    /// Turns the shot so that the one who attacks and the one who is attacked are on its axis.
    fn update_direction(
        &mut self,
        settings: &ShotSettings,
        shot: &CameraShot,
        recorded: &Recorded,
        scenery: &dyn Scenery,
        impact: Option<Vec3>,
        seconds: f32,
    ) {
        if self.is_paired {
            return;
        }
        let find = |person: Option<ReferenceKey>| person.and_then(|person| scenery.person(person));
        let Some(attacker) = find(self.cast.attacker) else { return };
        let Some(target) = find(self.cast.target).filter(|_| self.cast.attacker != self.cast.target) else {
            if !attacker.is_dead {
                (self.pitch, self.heading) = (0.0, attacker.heading);
            }
            return;
        };
        let side = if shot.location == CameraShot::TARGET { -1.0 } else { 1.0 };
        let way = (impact.unwrap_or(target.position) - attacker.position) * side;
        let pitch = pitch_of(way);
        let near = ((recorded.position.length() - settings.pitch_distance) / -settings.pitch_distance).clamp(0.0, 1.0);
        let change = (pitch_of((target.eyes - attacker.eyes) * side) - pitch) * near;
        if self.pitch_change.position == 0.0 {
            self.pitch_change.position = change;
        }
        self.pitch_change.strength = settings.pitch_spring;
        self.pitch_change.follow(change, seconds);
        self.heading = way.x.atan2(way.y);
        self.pitch = -(pitch + self.pitch_change.position);
    }

    /// Adds where the shot is to where the camera is relative to that.
    fn follow_location(
        &mut self,
        shot: &CameraShot,
        goal: Vec3,
        person: Option<Person>,
        position: &mut Vec3,
        seconds: f32,
    ) {
        self.location.strength = shot.location_spring;
        if shot.location_spring <= 0.0 {
            *position += goal;
            // The original keeps the place of the camera here, and not that of what it is at.
            self.location.position = *position;
            return;
        }
        match person {
            Some(person) if self.location_owner != Vec3::MAX => {
                self.location.position -= self.location_owner;
                self.location.follow(goal - person.position, seconds);
                self.location.position += person.position;
            }
            _ => self.location.follow(goal, seconds),
        }
        *position += self.location.position;
    }

    fn follow_target(
        &mut self,
        settings: &ShotSettings,
        shot: &CameraShot,
        goal: Vec3,
        person: Option<Person>,
        scenery: &dyn Scenery,
        seconds: f32,
    ) {
        self.target.strength = shot.target_spring;
        if shot.target_spring <= 0.0 || person.is_some_and(|person| person.is_on_moving_object) {
            self.target.position = goal;
            return;
        }
        let Some(person) = person else {
            self.target.follow(goal, seconds);
            return;
        };
        if self.walking.position == Vec3::MAX {
            self.walking.position = person.position;
        }
        self.target.position -= self.walking.position;
        self.target.follow(goal - person.position, seconds);
        self.walking.strength = settings.walk_spring;
        self.walking.follow(person.position, seconds);
        self.target.position += self.walking.position;

        let Some(dialogue) = self.dialogue.filter(|dialogue| dialogue.border > 0.0) else { return };
        let shown = scenery.on_screen(goal);
        let inside = dialogue.border..=1.0 - dialogue.border;
        if shown.z >= 0.0 && inside.contains(&shown.x) && inside.contains(&shown.y) {
            if self.returning.velocity.length_squared() <= 1e-6 {
                (self.returning.position, self.returning.velocity) = (Vec3::ZERO, Vec3::ZERO);
                return;
            }
        } else if self.returning.velocity == Vec3::ZERO {
            self.returning.position = self.target.position;
        }
        self.returning.follow(goal, seconds);
        self.target.position = self.returning.position;
    }

    /// What the camera looks at now.
    pub fn target(&self, shot: &CameraShot, scenery: &dyn Scenery) -> Vec3 {
        let Some(anchor) = self.looks_at else { return Vec3::ZERO };
        let goal = place(anchor, scenery);
        if shot.target_between > 0.0 {
            // The original cannot do this without a location.
            let start = self.at.map_or(Vec3::ZERO, |anchor| place(anchor, scenery));
            let way = goal - start;
            start + direction(way) * way.length() * shot.target_between * 0.01
        } else if shot.target_spring > 0.0 {
            self.target.position
        } else {
            goal
        }
    }
}

fn place(anchor: Anchor, scenery: &dyn Scenery) -> Vec3 {
    match anchor {
        Anchor::Part { owner, part } => scenery.part(owner, part).unwrap_or(Vec3::ZERO),
        Anchor::Place(place) => place,
    }
}

fn owner_key(anchor: Option<Anchor>) -> Option<ReferenceKey> {
    anchor?.owner()
}

fn owner(anchor: Option<Anchor>, scenery: &dyn Scenery) -> Option<Person> {
    owner_key(anchor).and_then(|owner| scenery.person(owner))
}

fn pitch_of(way: Vec3) -> f32 {
    way.z.atan2(way.truncate().length())
}

/// How the camera gets past the body of somebody who is between it and the one that it looks at. `camera` is seen from
/// the one in between.
fn sidestep(person: &Person, target: Vec3, half_size: Vec3, camera: Vec3, part: f32) -> Vec3 {
    let flat = Vec3::new(1.0, 1.0, 0.0);
    let to_target = ((target - (person.position + camera)) * flat).normalize_or_zero();
    let to_person = (-camera * flat).normalize_or_zero();
    let aside = to_person.cross(to_target).cross(to_target).normalize_or_zero();
    let size = (half_size * aside).length();
    aside * ((size - aside.truncate().dot(camera.truncate())) * part).max(0.0)
}
