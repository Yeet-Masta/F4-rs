//! Keeping the camera out of walls, and people out of its way.

use f4_core::{maths::direction, settings::settings};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Effect, Moment, View};

settings! {
    /// How large the camera is when it runs into something, and whom it makes invisible.
    pub struct WallSettings {
        /// Radius of the camera in a view from outside.
        size: f32 = Ini("fCameraCasterSize:Camera", 15.0),
        /// Its radius in a dialogue.
        size_in_dialogue: f32 = Ini("fCameraCasterDialogueSize:Camera", 3.0),
        /// Its radius when the player is down, and in V.A.T.S.
        size_when_down: f32 = Ini("fCameraCasterBleedOutSize:Camera", 17.0),
        /// How close to the one it follows it makes them invisible.
        body: f32 = Ini("fCameraCasterTargetSize:Camera", 8.0),
        /// The same for somebody in power armor.
        power_armor: f32 = Ini("fCameraCasterTargetPASize:Camera", 15.0),
        /// The same for somebody who sits.
        seated: f32 = Ini("fCameraCasterTargetFurnitureSize:Camera", 40.0),
        /// How close to the head of somebody whose body collides with nothing.
        head: f32 = Ini("fCameraCasterFadeSittingRadius:HAVOK", 45.0),
        /// For how long somebody stays invisible at least, in seconds.
        invisible_time: f32 = Ini("fMinTimeInvisible:Camera", 0.05),
    }
}

/// The world as far as the camera can run into it.
pub trait Walls {
    /// Moves a ball and says where its center has to stop, and who is close to that place.
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32) -> Sweep;

    /// The first point of something solid on a line.
    fn ray(&self, from: Vec3, to: Vec3) -> Option<Vec3>;

    /// Whether a ball can be moved without running into something other than `ignored`, or the player without that.
    fn is_way_free(&self, from: Vec3, to: Vec3, radius: f32, ignored: Option<ReferenceKey>) -> bool;

    /// Whether a ball touches the one whom the camera follows.
    fn touches_followed(&self, center: Vec3, radius: f32) -> bool;

    /// How well somebody can be seen.
    fn visibility(&self, person: ReferenceKey) -> Visibility;
}

/// What a ball ran into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sweep {
    /// Where its center had to stop, if something was in its way.
    pub stop: Option<Vec3>,
    /// Somebody near the end of the way. People do not stop the camera.
    pub person: Option<ReferenceKey>,
}

/// How well somebody can be seen, as far as the camera changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// As always.
    Visible,
    /// They are fading, one way or the other.
    Changing,
    /// Not at all.
    Hidden,
}

/// What is known from earlier frames about things in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Obstruction {
    /// How much of the way from the one followed to the camera was free, from 0 to 1.
    pub free_part: f32,
    /// For how long the one followed could be seen again, in seconds.
    visible_for: f32,
    /// Who was made invisible.
    person: Option<ReferenceKey>,
    /// Whether they really were, or only known to be in the way.
    hides_people: bool,
}

impl Default for Obstruction {
    fn default() -> Self {
        Self { free_part: 1.0, visible_for: 1.0, person: None, hides_people: true }
    }
}

impl Obstruction {
    /// Lets the one who is in the way be seen again.
    pub fn show_again(&mut self, effects: &mut Vec<Effect>) {
        if let Some(person) = self.person.take() {
            if self.hides_people {
                effects.push(Effect::FadeIn(person));
            }
            self.visible_for = 1.0;
        }
    }
}

impl Moment<'_> {
    /// Moves the camera out of walls, towards `from`, and says whether it had to, and who is near it.
    ///
    /// With `through`, the way is first from there to that point, and then to the camera.
    pub(super) fn keep_out_of_walls(
        &mut self,
        from: Vec3,
        camera: &mut Vec3,
        through: Option<Vec3>,
    ) -> (bool, Option<ReferenceKey>) {
        self.obstruction.free_part = 1.0;
        if self.view == View::Transition {
            return (false, None);
        }
        let sizes = &self.settings.walls;
        let radius = if self.view == View::Bleedout || self.frame.is_vats_on {
            sizes.size_when_down
        } else if self.view == View::Dialogue {
            sizes.size_in_dialogue
        } else {
            sizes.size
        };
        let mut sweep = self.walls.sweep(from, through.unwrap_or(*camera), radius);
        if let (Some(through), None) = (through, sweep.stop) {
            sweep = self.walls.sweep(through, *camera, radius);
        }
        let person = sweep.person;
        let Some(stop) = sweep.stop.filter(|stop| stop != camera) else { return (false, person) };

        let mut back = from - *camera;
        if (from - stop).length_squared() >= back.length_squared() {
            return (false, person);
        }
        let distance_east = if back.x == 0.0 { 0.01 } else { back.x };
        back = direction(back);
        *camera += back * (stop - *camera).dot(back);
        // The original only looks at how far they are apart from west to east.
        let free = (from.x - camera.x) / distance_east;
        self.obstruction.free_part = if free > 1.0 { 1.0 } else { free.max(0.0) };
        (true, person)
    }

    /// Makes those invisible who are so close to the camera that they would fill the picture, and shows the others
    /// again. `person` is who was found near it.
    pub(super) fn fade_who_is_close(&mut self, camera: Vec3, person: Option<ReferenceKey>, hides_people: bool) {
        if self.view == View::Transition {
            return;
        }
        let followed = &*self.followed;
        let mut person = person.filter(|&person| Some(person) != self.frame.mount);
        if followed.is_getting_into_furniture {
            if person != Some(self.frame.player) {
                self.obstruction.visible_for = 1.0;
            }
        } else {
            let sizes = &self.settings.walls;
            let radius = if followed.is_in_furniture {
                sizes.seated
            } else if followed.is_in_power_armor {
                sizes.power_armor
            } else {
                sizes.body
            };
            let touches = self.touches_followed(camera, radius);
            let visible_for = &mut self.obstruction.visible_for;
            if touches || *visible_for < sizes.invisible_time {
                if touches {
                    *visible_for = 0.0;
                }
                *visible_for += self.frame.seconds;
                person = person.or(Some(self.frame.player));
            }
        }
        if self.view == View::Dialogue {
            person = person.filter(|person| !self.frame.talking.contains(&Some(*person)));
        }

        let obstruction = &mut *self.obstruction;
        if obstruction.person == person && obstruction.hides_people == hides_people {
            return;
        }
        if let Some(before) = obstruction.person
            && obstruction.hides_people
            && self.walls.visibility(before) == Visibility::Hidden
        {
            self.effects.push(Effect::FadeIn(before));
        }
        if let Some(person) = person.filter(|&person| self.walls.visibility(person) == Visibility::Visible) {
            if hides_people {
                self.effects.push(Effect::FadeOut(person));
            }
            obstruction.person = Some(person);
        } else if hides_people {
            obstruction.person = None;
        }
        obstruction.hides_people = hides_people;
    }

    /// Whether the camera is so close to the one it follows that it would see into them.
    fn touches_followed(&self, camera: Vec3, radius: f32) -> bool {
        let head_radius = self.settings.walls.head;

        if let Some(head) = self.followed.head_without_body {
            return (camera - head).length_squared() < head_radius * head_radius;
        }
        // The third person view may have moved the one followed out of the camera's way.
        let shift = self.followed.root.map_or(Vec3::ZERO, |root| root.rotation * self.body_shift);
        self.walls.touches_followed(camera - shift, radius)
    }
}
