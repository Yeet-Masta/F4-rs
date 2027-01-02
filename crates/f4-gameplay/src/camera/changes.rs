//! Going from one view to another.
//!
//! Most views are put on top of the one before, and the camera comes back to that when they end.
//!
//! Some changes are also about whom the camera follows, as [`Camera::follows_mount`] says afterwards: it follows what
//! the player rides from [`Camera::show_third_person`], [`Camera::start_vanity`] and [`Camera::mount`] on, and the
//! player from [`Camera::show_first_person`], [`Camera::stop_vanity`] and [`Camera::dismount`] on. These functions need
//! the new one as [`Surroundings::followed`].

use glam::Vec2;

use super::{
    Camera, CameraSettings, Effect, Eye, Surroundings, View,
    menu::Direction,
    shake::Shake,
    third_person::{Drawn, Press},
    views::Transition,
};

/// What somebody sits on, as far as the camera stands elsewhere for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    /// A chair, a bed and the like.
    Chair,
    /// The same, but it is only used in the first person.
    FirstPerson {
        /// Whether the player already sits in it.
        is_used: bool,
    },
    /// The same, but it is only used in the third person.
    ThirdPerson,
    /// A workbench.
    Workbench,
}

impl Camera {
    /// Ends the view and begins another one.
    pub(super) fn change_to(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, view: View) {
        self.end_view(settings, around);
        self.view = view;
        self.begin_view(settings, around);
    }

    fn begin_view(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let allows_vanity = self.allows_vanity;
        if self.view == View::Seated {
            self.allows_vanity = false;
        }
        let (views, mut moment) = self.parts(settings, around);
        let shows_arms = match moment.view {
            View::FirstPerson => {
                moment.obstruction.show_again(moment.effects);
                views.first_person.begin(moment.frame.player_position);
                true
            }
            View::Sights => true,
            View::Vanity => {
                views.vanity.yaw = moment.followed.heading;
                moment.effects.extend([Effect::ShowArms(false), Effect::Vanity(true)]);
                return;
            }
            View::Bleedout => {
                views.bleedout.begin(moment.random);
                moment.effects.push(Effect::Bleedout(true));
                false
            }
            View::Vats => {
                views.vats.begin();
                false
            }
            View::Menu => return views.menu.begin(&settings.menu, moment.default_width()),
            View::Transition => {
                if let Some(transition) = &mut views.transition {
                    transition.start = moment.frame.clock;
                }
                return;
            }
            View::ThirdPerson => return views.third_person.begin(&moment),
            View::Animated => return views.animated.begin(&moment),
            View::Mounted => return views.mounted.begin(&moment),
            View::Seated => return views.seated.begin(&mut moment, allows_vanity),
            View::Dialogue => {
                moment.fov.is_adjusted = false;
                return;
            }
            View::Free => return,
        };
        moment.effects.push(Effect::ShowArms(shows_arms));
    }

    fn end_view(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let view = self.view;
        let (views, moment) = self.parts(settings, around);
        let is_screen_space = moment.followed.is_screen_space;
        match view {
            View::FirstPerson => moment.fov.adjust(0.0, 0.0),
            View::Vanity => moment.effects.push(Effect::Vanity(false)),
            View::Bleedout => moment.effects.push(Effect::Bleedout(false)),
            View::Menu => views.menu.end(moment.fov),
            View::ThirdPerson => views.third_person.end(is_screen_space),
            View::Animated => views.animated.end(is_screen_space),
            View::Mounted => views.mounted.end(is_screen_space),
            View::Seated => {
                moment.followed.look_to(0.0);
                let allowed = views.seated.allowed_vanity;
                self.allow_vanity(settings, allowed);
            }
            View::Free | View::Sights | View::Transition | View::Vats | View::Dialogue => {}
        }
    }

    /// Puts a view on top of the one that the camera has. While the menu is open, it waits until that closes.
    pub fn push(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, view: View) {
        if self.view == View::Menu {
            self.returns.push(view);
        } else {
            self.returns.push(self.view);
            self.change_to(settings, around, view);
        }
    }

    /// Takes the view to come back to.
    fn pop(&mut self) -> View {
        self.returns.pop().unwrap_or(View::FirstPerson)
    }

    /// Ends the view and comes back to the one before.
    pub fn come_back(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let view = self.pop();
        self.change_to(settings, around, view);
    }

    /// Allows the view around the player, if the settings do that, or not.
    pub fn allow_vanity(&mut self, settings: &CameraSettings, is_allowed: bool) {
        self.allows_vanity = is_allowed && !settings.vanity.is_disabled;
    }

    /// Changes to the first person, unless the camera has it. Ask before whether there should be a dialogue view.
    ///
    /// If the camera follows what the player rides, it follows the player from now on.
    pub fn show_first_person(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        self.follows_mount = false;
        if self.view != View::FirstPerson {
            self.change_to(settings, around, View::FirstPerson);
        }
    }

    /// Changes to the view from behind, unless the camera has one of these. Ask before whether there should be a
    /// dialogue view.
    ///
    /// The camera moves back to where it was before, or stays at the head until the player zooms out.
    pub fn show_third_person(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, moves_back: bool) {
        if self.view.is_from_behind() {
            return;
        }
        self.follows_mount |= around.frame.riding.is_some();
        self.views.third_person.come_from_first_person(&settings.third_person, moves_back);
        self.change_to(settings, around, View::ThirdPerson);
    }

    /// The view from behind has come as close as it can while it was updated, and has already told everybody else.
    /// `looked` is where one looked then, to the side and down.
    pub(super) fn end_zooming_in(&mut self, around: &mut Surroundings<'_>, looked: Vec2) {
        self.follows_mount = false;
        self.view = View::FirstPerson;
        self.views.first_person.begin(around.frame.player_position);
        self.sit_in_first_person(around, looked);
    }

    /// The player turns the wheel so that the view from behind comes as close as it can.
    pub(super) fn zoom_into_first_person(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let view = self.view;
        self.show_first_person(settings, around);
        // The view from behind has just forgotten where one looked, except for some ways to move.
        let side = self.views.body(view).map_or(0.0, |body| body.free.x);
        let down = around.followed.looking();
        self.sit_in_first_person(around, Vec2::new(side, down));
    }

    /// Takes over where one looked while sitting, after the view changed to the first person.
    fn sit_in_first_person(&mut self, around: &mut Surroundings<'_>, looked: Vec2) {
        if !around.frame.doing.is_seated || self.view != View::FirstPerson {
            return;
        }
        let side = looked.x - around.followed.heading;
        self.views.first_person.seated_yaw = if side > std::f32::consts::PI {
            side - std::f32::consts::TAU
        } else if side < -std::f32::consts::PI {
            side + std::f32::consts::TAU
        } else {
            side
        };
        self.views.first_person.seated_pitch = looked.y;
        around.followed.look_to(0.0);
    }

    /// Takes over where one looked while sitting, after the view changed from the first to the third person.
    fn sit_in_third_person(&mut self, around: &mut Surroundings<'_>) {
        let first_person = &mut self.views.first_person;
        let (side, pitch) = (first_person.seated_yaw, first_person.seated_pitch);
        (first_person.seated_yaw, first_person.seated_pitch) = (0.0, 0.0);
        if around.frame.doing.is_seated && self.view.is_from_behind() {
            self.views.third_person.free = Vec2::new(around.followed.heading + side, 0.0);
            around.followed.look_to(pitch);
        }
    }

    /// A button for the view.
    pub fn press(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, press: Press) {
        match self.view {
            View::FirstPerson => self.press_in_first_person(settings, around, press),
            View::ThirdPerson | View::Seated | View::Mounted => {
                let view = self.view;
                let (views, moment) = self.parts(settings, around);
                let Some(body) = views.body_mut(view) else { return };
                let zooms_in = if view == View::Mounted {
                    body.press_on_mount(&moment, press)
                } else {
                    body.press(&moment, press)
                };
                if zooms_in {
                    self.zoom_into_first_person(settings, around);
                }
            }
            View::Vanity
            | View::Vats
            | View::Free
            | View::Sights
            | View::Transition
            | View::Menu
            | View::Animated
            | View::Bleedout
            | View::Dialogue => {}
        }
    }

    fn press_in_first_person(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, press: Press) {
        let button = match press {
            Press::ZoomIn => return,
            Press::ZoomOut => {
                self.show_third_person(settings, around, false);
                return self.sit_in_third_person(around);
            }
            Press::Toggle(button) => button,
        };
        if !around.frame.is_vanity_allowed {
            return;
        }
        // The first time that it is seen here, the button counts as pressed, even if it went down in another view.
        self.views.first_person.is_toggle_down = true;
        let third_person = &settings.third_person;
        if !button.is_down && button.held >= third_person.toggle_delay {
            // Only here, the original asks whether the view may change.
            if around.frame.can_change_view {
                self.show_third_person(settings, around, true);
            }
            self.sit_in_third_person(around);
        } else if button.is_down && button.held >= third_person.switch_delay {
            self.show_third_person(settings, around, false);
            self.sit_in_third_person(around);
        }
        if !button.is_down {
            self.views.first_person.is_toggle_down = false;
        }
    }

    /// Something is drawn or put away, so the camera takes another place over the shoulder.
    pub fn hold(&mut self, settings: &CameraSettings, riding: Option<super::mounted::Mount>, drawn: Drawn) {
        if riding.is_some() {
            self.views.mounted.hold(&settings.mounted, riding, drawn);
        } else {
            self.views.third_person.hold(&settings.third_person, drawn);
        }
    }

    /// The player did nothing for a while.
    pub fn start_vanity(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view != View::Vanity && self.allows_vanity && around.frame.can_change_view {
            self.follows_mount |= around.frame.riding.is_some();
            self.push(settings, around, View::Vanity);
        }
    }

    /// The player does something again.
    pub fn stop_vanity(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view == View::Vanity {
            self.follows_mount = false;
            self.come_back(settings, around);
        }
    }

    /// Where the camera is for a view that begins there: without the shaking, and in the first person without coming
    /// after the player softly.
    fn eye_to_leave(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) -> Eye {
        let view = self.view;
        let (views, mut moment) = self.parts(settings, around);
        let Eye { position, turn } = views.eye(&mut moment, view);
        let stands = !moment.frame.doing.is_seated && !moment.followed.is_in_furniture;
        let position = if view == View::FirstPerson && stands {
            position + moment.frame.player_position
        } else {
            moment.last_eye.position
        };
        Eye { position, turn }
    }

    /// Flies away from where the camera is, or comes back.
    pub fn toggle_free(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view == View::Free {
            return self.come_back(settings, around);
        }
        let eye = self.eye_to_leave(settings, around);
        self.push(settings, around, View::Free);
        self.views.free.take_over(eye);
    }

    /// Opens the menu with the four directions.
    pub fn open_menu(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view == View::Menu {
            return;
        }
        self.allows_vanity = false;
        if let Some(body) = self.views.body_mut(self.view) {
            body.keeps_free = true;
        }
        let start = self.eye_to_leave(settings, around).turn;
        self.push(settings, around, View::Menu);
        self.views.menu.start = start;
    }

    /// Something is chosen in that menu.
    pub fn choose_in_menu(&mut self, settings: &CameraSettings, direction: Direction) {
        self.views.menu.choose(&settings.menu, direction);
    }

    /// Closes that menu. The camera first comes back to where it was.
    pub fn close_menu(&mut self) {
        self.views.menu.close();
    }

    pub(super) fn leave_menu(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view == View::Menu {
            self.come_back(settings, around);
            self.allow_vanity(settings, true);
        }
    }

    /// The player looks at the Pip-Boy, which needs the first person. In power armor and the like, that is not needed,
    /// unless the game `insists`.
    pub fn open_pip_boy(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, insists: bool) {
        self.fov.reset_adjustment();
        if self.view == View::Dialogue {
            self.come_back(settings, around);
        }
        if self.view == View::FirstPerson {
            let first_person = &mut self.views.first_person;
            (first_person.seated_yaw, first_person.seated_pitch) = (0.0, 0.0);
        }
        let is_behind = self.view.is_from_behind();
        if is_behind {
            self.follows_mount = false;
            self.push(settings, around, View::FirstPerson);
        }
        self.shows_pip_boy |= is_behind || insists;
    }

    /// The player puts the Pip-Boy away. If they ride, [`Surroundings::followed`] is the mount.
    pub fn close_pip_boy(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if !std::mem::take(&mut self.shows_pip_boy) {
            return;
        }
        if self.returns.is_empty() {
            self.show_third_person(settings, around, false);
        } else {
            self.come_back(settings, around);
        }
        if self.view != View::FirstPerson {
            if self.view.is_from_behind() {
                self.follows_mount |= around.frame.riding.is_some();
            }
            self.update_view(settings, around);
        }
    }

    /// Ends a view from behind that somebody has [put](Self::push) on top of another one for a while.
    pub fn leave_third_person(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let next = self.pop();
        if self.view == View::ThirdPerson {
            self.change_to(settings, around, next);
        }
    }

    /// Whether the player can turn now. Otherwise, mouse and sticks only move the camera.
    pub fn lets_player_turn(&self, is_toggle_held: bool, is_screen_space: bool) -> bool {
        if self.view == View::Free {
            return false;
        }
        let Some(body) = self.views.body(self.view) else {
            // The view of dialogues is one of those from behind, and can always be turned.
            return self.view != View::Dialogue || !is_toggle_held && is_screen_space;
        };
        !is_toggle_held && !body.is_for_animators && (!body.is_free || is_screen_space)
    }

    /// Whether the player sits or uses a workbench, by the views.
    pub fn is_seated(&self) -> bool {
        self.view == View::Seated || self.returns.contains(&View::Seated)
    }

    /// The player begins to use a seat or a workbench.
    pub fn sit_down(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, seat: Seat) {
        if self.is_seated() || self.view == View::Animated {
            return;
        }
        match seat {
            Seat::Workbench => {
                self.push(settings, around, View::ThirdPerson);
                self.views.seated.stays_for_next = true;
                self.allows_vanity = false;
            }
            Seat::FirstPerson { is_used } => {
                if !is_used {
                    self.push(settings, around, View::FirstPerson);
                }
                self.views.seated.sit_on(&settings.seated, false);
            }
            Seat::Chair | Seat::ThirdPerson => {
                around.effects.push(Effect::ShowArms(false));
                self.views.seated.stays_for_next = seat == Seat::ThirdPerson;
                self.push(settings, around, View::Seated);
                self.views.seated.sit_on(&settings.seated, false);
            }
        }
    }

    /// The player gets up, or goes on to the next seat.
    pub fn get_up(
        &mut self,
        settings: &CameraSettings,
        around: &mut Surroundings<'_>,
        seat: Option<Seat>,
        goes_on: bool,
    ) {
        if self.view == View::Animated && !goes_on {
            self.stop_animation(settings, around);
        }
        if self.is_seated() {
            if goes_on && self.views.seated.stays_for_next {
                return;
            }
            if self.view == View::Seated {
                self.come_back(settings, around);
            } else if let Some(index) = self.returns.iter().position(|&view| view == View::Seated) {
                self.returns.remove(index);
            }
        } else if !goes_on {
            self.follows_mount = false;
            if seat == Some(Seat::Workbench) {
                self.come_back(settings, around);
                self.allow_vanity(settings, true);
            }
        }
    }

    /// The player begins to ride.
    pub fn mount(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view == View::Mounted {
            return;
        }
        self.follows_mount = true;
        self.views.mounted.mount(&settings.mounted, around.frame.riding);
        self.push(settings, around, View::Mounted);
    }

    /// The player gets down.
    pub fn dismount(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.returns.contains(&View::Mounted) {
            loop {
                match self.view {
                    View::Vanity => self.stop_vanity(settings, around),
                    View::Menu => self.leave_menu(settings, around),
                    _ => break,
                }
            }
        }
        if self.view != View::Mounted {
            return;
        }
        let next = self.pop();
        self.follows_mount = false;
        if next == View::ThirdPerson {
            self.views.third_person.free = Vec2::new(settings.mounted.dismount_yaw, 0.0);
        }
        if around.frame.is_player_knocked_down {
            self.change_to(settings, around, View::ThirdPerson);
        } else {
            self.go_over(settings, around, next, settings.mounted.dismount_time.cast_unsigned(), false);
        }
    }

    /// The player is down.
    pub fn start_bleedout(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if self.view != View::Bleedout {
            self.push(settings, around, View::Bleedout);
        }
    }

    /// The player gets up again, slowly or at once.
    pub fn stop_bleedout(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, at_once: bool) {
        if self.view == View::Bleedout {
            let next = self.pop();
            let time = if at_once { 0 } else { settings.bleedout.end_time.cast_unsigned() };
            self.go_over(settings, around, next, time, false);
        } else if let Some(index) = self.returns.iter().position(|&view| view == View::Bleedout) {
            self.returns.remove(index);
        }
    }

    /// Moves from this view to another one within some milliseconds.
    fn go_over(
        &mut self,
        settings: &CameraSettings,
        around: &mut Surroundings<'_>,
        to: View,
        time: u32,
        updates_goal: bool,
    ) {
        self.views.transition =
            Some(Transition { from: self.view, to, start: 0, time, updates_goal, is_smooth: false });
        self.change_to(settings, around, View::Transition);
    }

    /// An animation begins to move the camera by a bone: alone, or in addition to the view from behind.
    pub fn start_animation(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, alone: bool) {
        if matches!(self.view, View::Transition | View::Free) {
            return;
        }
        if !alone {
            if let Some(body) = self.views.body_mut(self.view) {
                body.follow_bone(true, true);
            }
            return;
        }
        self.views.animated.follow_bone(true, false);
        if self.view != View::Animated {
            let time = settings.changes.animation_time.cast_unsigned();
            let from = self.view;
            self.views.transition =
                Some(Transition { from, to: View::Animated, start: 0, time, updates_goal: true, is_smooth: false });
            let (views, moment) = self.parts(settings, around);
            views.animated.begin(&moment);
            self.push(settings, around, View::Transition);
        }
        self.allows_vanity = false;
    }

    /// The animation lets go of the camera.
    pub fn stop_animation(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        if let Some(body) = self.views.body_mut(self.view) {
            body.follow_bone(false, true);
        } else if self.view == View::Animated {
            self.views.animated.follow_bone(false, false);
            self.allow_vanity(settings, true);
            self.come_back(settings, around);
        }
    }

    /// Shows the shots of V.A.T.S. or of a dialogue, which are in [`Frame::shot`](super::Frame::shot).
    pub fn start_shots(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>, view: View) {
        if !self.view_is_or_returns_to(view) {
            let from = self.view;
            let (views, mut moment) = self.parts(settings, around);
            let position = views.eye(&mut moment, from).position;
            let stage = if view == View::Dialogue { &mut views.dialogue } else { &mut views.vats };
            stage.position = position;
            stage.follows_first_person = !from.is_from_behind();
            if view == View::Dialogue {
                self.allows_vanity = false;
            }
            self.push(settings, around, view);
        }
    }

    /// Ends the view of a dialogue. The camera comes back to the view before, or goes to the first person if the player
    /// asks for that.
    pub fn stop_dialogue(
        &mut self,
        settings: &CameraSettings,
        around: &mut Surroundings<'_>,
        wants_first_person: bool,
    ) {
        if wants_first_person && !self.views.dialogue.follows_first_person {
            self.pop();
            if around.frame.can_change_view {
                self.show_first_person(settings, around);
            }
        } else {
            self.come_back(settings, around);
        }
        self.allow_vanity(settings, true);
        self.fov.is_adjusted = true;
    }

    fn view_is_or_returns_to(&self, view: View) -> bool {
        self.view == view || self.returns.contains(&view)
    }

    /// Goes back to how the camera is before a save is loaded, or for a new game: in the first person.
    pub fn revert(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        *self = Self { shake: Shake::default(), obstruction: self.obstruction, ..Self::new(settings) };
        self.begin_view(settings, around);
    }
}
