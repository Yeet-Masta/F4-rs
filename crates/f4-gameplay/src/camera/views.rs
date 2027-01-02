//! All views, and which of them does the work in a frame.

use f4_core::maths::{direction, rotation};
use glam::{Quat, Vec2, Vec3};

use super::{
    CameraSettings, Eye, Moment, View,
    bleedout::Bleedout,
    first_person::{FirstPerson, plain_eye},
    free::Free,
    menu::Menu,
    mounted::Mounted,
    seated::Seated,
    smooth,
    staged::Stage,
    third_person::ThirdPerson,
    vanity::Vanity,
};

/// A change from one view to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Transition {
    pub from: View,
    pub to: View,
    /// When it began, in milliseconds.
    pub start: u64,
    /// How long it takes, in milliseconds.
    pub time: u32,
    /// Whether the new view already goes on.
    pub updates_goal: bool,
    /// Whether it begins and ends softly.
    pub is_smooth: bool,
}

impl Transition {
    /// How much of it is done at a time, from 0 to 1.
    fn part(&self, clock: u64) -> f32 {
        if self.time == 0 {
            return 1.0;
        }
        let part = (clock.wrapping_sub(self.start) as f32 / self.time as f32).min(1.0);
        if self.is_smooth { smooth(part) } else { part }
    }
}

/// What has to happen after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Next {
    /// The view from behind has come so close that it becomes the first person.
    FirstPerson {
        /// Where one looked, to the side and down.
        looked: Vec2,
    },
    /// The menu has closed.
    Return,
    /// A transition is over.
    To(View),
}

/// The state of each view.
#[derive(Clone, Debug)]
pub(super) struct Views {
    pub first_person: FirstPerson,
    pub third_person: ThirdPerson,
    pub animated: ThirdPerson,
    pub seated: Seated,
    pub mounted: Mounted,
    pub bleedout: Bleedout,
    pub vanity: Vanity,
    pub menu: Menu,
    pub free: Free,
    pub vats: Stage,
    pub dialogue: Stage,
    pub transition: Option<Transition>,
}

impl Views {
    pub fn new(settings: &CameraSettings) -> Self {
        Self {
            first_person: FirstPerson::new(),
            third_person: ThirdPerson::new(&settings.third_person, View::ThirdPerson),
            animated: ThirdPerson::new(&settings.third_person, View::Animated),
            seated: Seated::new(&settings.third_person),
            mounted: Mounted::new(&settings.third_person),
            bleedout: Bleedout::new(&settings.third_person),
            vanity: Vanity::default(),
            menu: Menu::default(),
            free: Free::default(),
            vats: Stage::default(),
            dialogue: Stage::default(),
            transition: None,
        }
    }

    /// The part of a view that it shares with the one from behind, if the view is [one of those](View::is_from_behind).
    pub fn body(&self, view: View) -> Option<&ThirdPerson> {
        match view {
            View::ThirdPerson => Some(&self.third_person),
            View::Seated => Some(&self.seated.body),
            View::Mounted => Some(&self.mounted.body),
            View::Bleedout => Some(&self.bleedout.body),
            View::FirstPerson
            | View::Vanity
            | View::Vats
            | View::Free
            | View::Sights
            | View::Transition
            | View::Menu
            | View::Animated
            | View::Dialogue => None,
        }
    }

    /// The same, to change it.
    pub fn body_mut(&mut self, view: View) -> Option<&mut ThirdPerson> {
        match view {
            View::ThirdPerson => Some(&mut self.third_person),
            View::Seated => Some(&mut self.seated.body),
            View::Mounted => Some(&mut self.mounted.body),
            View::Bleedout => Some(&mut self.bleedout.body),
            View::FirstPerson
            | View::Vanity
            | View::Vats
            | View::Free
            | View::Sights
            | View::Transition
            | View::Menu
            | View::Animated
            | View::Dialogue => None,
        }
    }

    /// What all views from behind do before each frame, also those that are not seen.
    pub fn prepare(&mut self, moment: &mut Moment<'_>, is_free: bool) {
        let (zoom, distance) = (self.third_person.zoom, self.third_person.pitch_distance);
        for body in [&mut self.seated.body, &mut self.mounted.body, &mut self.bleedout.body] {
            (body.zoom, body.pitch_distance) = (zoom, distance);
        }
        self.third_person.set_free(moment, is_free, moment.view == View::ThirdPerson);
        self.seated.body.set_free(moment, false, false);
        self.bleedout.body.set_free(moment, is_free, moment.view == View::Bleedout);
        if moment.view == View::Transition {
            self.third_person.stand_still(moment);
            moment.body_shift = self.third_person.body_shift();
        }
    }

    /// Lets a frame pass for the view that is seen. Gives where the camera is, if it is somewhere else than before.
    pub fn update(&mut self, moment: &mut Moment<'_>) -> (Option<Eye>, Option<Next>) {
        let frame = moment.frame;
        let eye = match moment.view {
            View::FirstPerson => self.first_person.update(moment, frame.arms),
            View::Vanity => self.vanity.update(moment),
            View::Free => self.free.update(&moment.settings.free, frame),
            View::Sights => plain_eye(frame.arms),
            View::Vats => self.vats.update_vats(moment),
            View::Dialogue => return (self.dialogue.update_dialogue(moment), None),
            View::Menu => {
                let (turn, is_over) = self.menu.update(&moment.settings.menu, frame, moment.fov);
                return (Some(Eye { turn, ..moment.last_eye }), is_over.then_some(Next::Return));
            }
            View::Bleedout => return (self.bleedout.update(moment, frame.middle), None),
            View::Transition => return self.update_transition(moment),
            View::ThirdPerson => self.third_person.update(moment, &frame.bones),
            View::Animated => self.animated.update(moment, &frame.bones),
            View::Mounted => self.mounted.update(moment, &frame.bones),
            View::Seated => self.seated.update(moment, &frame.bones),
        };
        (Some(eye), moment.asks_for_first_person.map(|looked| Next::FirstPerson { looked }))
    }

    fn update_transition(&mut self, moment: &mut Moment<'_>) -> (Option<Eye>, Option<Next>) {
        let Some(transition) = self.transition else { return (None, None) };
        let part = transition.part(moment.frame.clock);
        if transition.updates_goal && transition.to == View::Animated {
            self.animated.update(moment, &moment.frame.bones);
        }
        let start = self.eye(moment, transition.from);
        let end = self.eye(moment, transition.to);
        if part == 1.0 {
            return (Some(end), Some(Next::To(transition.to)));
        }
        let turn = if start.turn.dot(end.turn) < 0.0 { -start.turn } else { start.turn };
        let way = end.position - start.position;
        let eye = Eye {
            position: start.position + direction(way) * (way.length() * part),
            turn: rotation::blend(turn, end.turn, part),
        };
        (Some(eye), None)
    }

    /// Where the camera is in a view, without letting time pass.
    pub fn eye(&self, moment: &mut Moment<'_>, view: View) -> Eye {
        match view {
            // The original forgets here that this place is measured from the player.
            View::FirstPerson => match moment.frame.arms {
                Some(arms) => self.first_person.eye(moment, Some(arms)),
                None => Eye::default(),
            },
            View::Sights => plain_eye(moment.frame.arms),
            View::Vanity => self.vanity.eye(moment),
            View::Vats => self.vats.eye(moment),
            View::Dialogue => self.dialogue.eye(moment),
            View::Free => self.free.eye(),
            View::Transition => moment.last_eye,
            View::Menu => Eye { position: Vec3::ZERO, turn: self.menu.turn() },
            View::ThirdPerson => self.third_person.eye,
            View::Animated => self.animated.eye,
            View::Mounted => self.mounted.body.eye,
            View::Seated => self.seated.eye(moment),
            // The original does not say how this view is turned.
            View::Bleedout => Eye { position: self.bleedout.position(), turn: Quat::IDENTITY },
        }
    }
}
