//! What the player sees the game through: the camera, with what it needs from the rest of the game.

use f4_core::{maths::Transform, random::Random};
use f4_forms::Forms;
use f4_gameplay::camera::{
    self, Bones, CameraSettings, Effect, Eye, Followed, Frame, Surroundings, View,
    first_person::{Arms, Doing},
    free::FreeInput,
    solid::{Bystanders, Ignored, Owner, Solid, SolidSettings},
    third_person::Drawn,
    walls::Visibility,
};
use f4_physics::BodyKey;
use f4_platform::settings::current::CurrentSettings;
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use crate::{body::Body, footing::Footing, hands::Wishes, solids::Solids, viewpoint::Viewpoint};

/// The camera of the player.
pub struct Camera {
    camera: camera::Camera,
    settings: CameraSettings,
    solid: SolidSettings,
    random: Random,
    /// For how long it has moved, in seconds.
    seconds: f64,
    /// Whether it is so close to the player that they would be in its way.
    is_in_player: bool,
}

/// What the player does in a frame, as far as the camera has to know it.
pub struct Situation<'a> {
    /// What their hands want.
    pub wishes: &'a Wishes,
    /// How they stand.
    pub footing: &'a Footing,
    /// Their body, if they have one.
    pub body: Option<&'a Body>,
    /// What is around them.
    pub solids: &'a Solids,
    /// The player, if they are in the world as a reference.
    pub player: Option<ReferenceKey>,
}

impl Camera {
    /// The camera at the start of a game.
    pub fn new(forms: &Forms, settings: &mut CurrentSettings) -> Self {
        /// Any number will do: it only shakes with it.
        const SEED: u32 = 1;
        let mut own: CameraSettings = forms.settings.group();
        settings.apply(&mut own);
        Self {
            camera: camera::Camera::new(&own),
            settings: own,
            solid: settings.group(),
            random: Random::new(SEED),
            seconds: 0.0,
            is_in_player: false,
        }
    }

    /// Where it is, and how it is turned.
    pub fn eye(&self) -> Eye {
        self.camera.eye()
    }

    /// How wide it sees in a picture that is as wide as usual, in degrees.
    pub fn width(&self) -> f32 {
        self.camera.fov.of_world(false)
    }

    /// The heading in which it looks.
    pub fn heading(&self) -> f32 {
        self.camera.heading()
    }

    /// Whether one sees the player from behind.
    pub fn is_behind(&self) -> bool {
        self.camera.view() == View::ThirdPerson
    }

    /// Whether one sees the body of the player.
    pub fn shows_player(&self) -> bool {
        self.camera.view() != View::FirstPerson && !self.is_in_player
    }

    /// The player was brought to a place, so that it does not come after them softly.
    pub fn arrive(&mut self, viewpoint: &Viewpoint) {
        self.camera.arrive(viewpoint.feet());
    }

    /// Whether mouse and sticks turn the player. Otherwise, only the camera turns around them.
    pub fn lets_player_turn(&self, wishes: &Wishes) -> bool {
        self.camera.lets_player_turn(self.looks_around(wishes), false)
    }

    /// Whether the button that changes the view is held down to look around.
    fn looks_around(&self, wishes: &Wishes) -> bool {
        let button = wishes.toggle.filter(|button| button.is_down);
        wishes.speed() == 0.0 && button.is_some_and(|button| button.held >= self.settings.third_person.toggle_delay)
    }

    /// Lets some seconds pass. In the third person, the camera can turn the player.
    pub fn go_on(&mut self, viewpoint: &mut Viewpoint, situation: &Situation<'_>, seconds: f32) {
        let &Situation { wishes, footing, body, solids, player } = situation;
        self.seconds += f64::from(seconds);
        let feet = viewpoint.feet();
        let limits = [self.settings.first_person.look_up, self.settings.first_person.look_down];
        let mut followed = Followed {
            is_player: true,
            position: feet,
            root: Some(viewpoint.stand()),
            heading: viewpoint.heading,
            body_heading: viewpoint.heading,
            pitch: viewpoint.pitch,
            pitch_limits: limits.map(|limit| -limit.to_radians()),
            slope: 0.0,
            eye_height: Viewpoint::HEIGHT,
            head_without_body: None,
            pivots_to_face_camera: false,
            is_screen_space: !footing.flies(),
            desired_speed: wishes.speed(),
            is_bleeding_out: false,
            is_in_power_armor: false,
            is_in_furniture: false,
            is_getting_into_furniture: false,
            has_special_seat: false,
        };
        let arms = arms(viewpoint);
        let player = player.unwrap_or_default();
        let frame = Frame {
            seconds,
            real_seconds: seconds,
            player_time: 1.0,
            clock: (self.seconds * 1000.0) as u64,
            holds_pitch: false,
            look: wishes.look,
            free: FreeInput::default(),
            uses_gamepad: wishes.uses_gamepad,
            is_toggle_held: self.looks_around(wishes),
            is_vanity_allowed: true,
            can_change_view: true,
            is_vats_on: false,
            is_aiming: false,
            drawn: Drawn::Nothing,
            is_player_knocked_down: false,
            player_position: feet,
            doing: Doing { may_look: true, walks_freely: footing.is_standing(), ..Doing::default() },
            arms: Some(&arms),
            bones: body.map_or_else(Bones::default, Body::for_camera),
            middle: None,
            riding: None,
            player,
            mount: None,
            talking: [None; 2],
            shot: None,
            turned_aside: 0.0,
            watched: Vec3::ZERO,
            shaking: None,
        };
        let others = Others { solids, footing, feet, is_player_hidden: self.is_in_player };
        let world = &solids.world;
        let walls = Solid {
            physics: world,
            bystanders: &others,
            settings: &self.solid,
            layers: world.layers().collides[usize::from(Solid::LAYER)],
            ignored: Ignored { player: Some(player), ..Ignored::default() },
        };
        let mut effects = Vec::new();
        let mut around = Surroundings {
            frame: &frame,
            followed: &mut followed,
            walls: &walls,
            random: &mut self.random,
            effects: &mut effects,
        };
        for press in wishes.toggle.map(camera::third_person::Press::Toggle).into_iter().chain(wishes.zoom) {
            self.camera.press(&self.settings, &mut around, press);
        }
        self.camera.update(&self.settings, &mut around);
        (viewpoint.heading, viewpoint.pitch) = (followed.heading.rem_euclid(std::f32::consts::TAU), followed.pitch);
        effects.into_iter().for_each(|effect| self.obey(effect));
    }

    fn obey(&mut self, effect: Effect) {
        match effect {
            Effect::FadeOut(_) => self.is_in_player = true,
            Effect::FadeIn(_) => self.is_in_player = false,
            // The player is turned already. There are no arms, no HUD and nothing that changes the whole picture yet.
            Effect::TurnPlayer(_)
            | Effect::ShowArms(_)
            | Effect::Picture { .. }
            | Effect::Vanity(_)
            | Effect::Bleedout(_) => {}
        }
    }
}

/// Stands for the player's own arms, which will have the camera on a bone: it is where the eyes are.
fn arms(viewpoint: &Viewpoint) -> Arms {
    let rotation = Mat3::from_quat(viewpoint.eye().turn);
    let camera = Transform { rotation, translation: viewpoint.place - viewpoint.feet(), scale: 1.0 };
    Arms { camera, control: None, pitch_offset: 0.0, weapon_offset: None, sights: None }
}

/// What the camera meets, besides what physics knows.
struct Others<'a> {
    solids: &'a Solids,
    footing: &'a Footing,
    feet: Vec3,
    is_player_hidden: bool,
}

impl Bystanders for Others<'_> {
    fn owner(&self, body: BodyKey) -> Option<Owner> {
        self.solids.owner(body)
    }

    fn touches_followed(&self, center: Vec3, radius: f32) -> bool {
        self.footing.touches(self.feet, center, radius)
    }

    /// Only the player can be in the way, as nobody else has a body yet.
    fn visibility(&self, _: ReferenceKey) -> Visibility {
        if self.is_player_hidden { Visibility::Hidden } else { Visibility::Visible }
    }
}
