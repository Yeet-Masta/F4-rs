//! Where the eye is and where it looks: out of the player's eyes, from behind, and in all other ways.
//!
//! [`Camera`] knows nothing of actors, graphs or cells. Each frame, it gets plain numbers about the one that it
//! [follows](Followed), about what the player does ([`Frame`]) and about [bones](Bones), and it asks the trait
//! [`Walls`] what is in its way. It gives back where the [eye](Eye) is, and a list of [what it wants](Effect) from
//! others.
//!
//! Angles are in radians if nothing else is said, and turn clockwise, as everywhere (`f4_core::maths`).

pub mod bleedout;
pub mod bones;
pub mod changes;
pub mod dialogue;
pub mod field_of_view;
pub mod first_person;
pub mod free;
pub mod menu;
pub mod mounted;
pub mod path;
pub mod picking;
pub mod seated;
pub mod shake;
pub mod shot;
pub mod solid;
pub mod spring;
pub mod staged;
pub mod talking;
pub mod third_person;
pub mod vanity;
mod views;
pub mod walls;

use f4_core::{
    maths::{AngleOrder, Transform, direction, rotation},
    random::Random,
    settings::{Settings, Source, Value},
};
use f4_world::ReferenceKey;
use glam::{Mat3, Quat, Vec2, Vec3};

use self::{
    bleedout::BleedoutSettings,
    bones::Control,
    field_of_view::{FieldOfView, Widths},
    first_person::{Arms, Doing, FirstPerson, FirstPersonSettings},
    free::{Free, FreeInput, FreeSettings},
    menu::MenuSettings,
    mounted::{Mount, Mounted, MountedSettings},
    seated::SeatedSettings,
    shake::{Blow, Movement, Shake, ShakeSettings},
    shot::ShotSettings,
    staged::{Staged, StagedSettings},
    third_person::{Drawn, ThirdPerson, ThirdPersonSettings},
    vanity::VanitySettings,
    views::{Next, Views},
    walls::{Obstruction, WallSettings},
};
pub use self::{bones::Bones, walls::Walls};

/// Where the camera is, and how it is turned. It looks along its y axis, and z is up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Eye {
    /// Where it is in the world.
    pub position: Vec3,
    /// How it is turned.
    pub turn: Quat,
}

/// A way to look at the world. The numbers are those in saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum View {
    /// Out of the player's own eyes.
    FirstPerson = 0,
    /// Around the player, after a while without input.
    Vanity = 1,
    /// The shots of V.A.T.S.
    Vats = 2,
    /// From anywhere.
    Free = 3,
    /// Out of the player's own eyes, exactly as the arms are turned. The game never uses it.
    Sights = 4,
    /// On the way from one view to another.
    Transition = 5,
    /// While the menu with the four directions is open.
    Menu = 6,
    /// As an animation moves the camera.
    Animated = 7,
    /// From behind.
    ThirdPerson = 8,
    /// From behind somebody who sits.
    Seated = 9,
    /// From behind somebody who rides.
    Mounted = 10,
    /// Somebody who is down.
    Bleedout = 11,
    /// The shots of a dialogue.
    Dialogue = 12,
}

impl View {
    /// All of them, in the order of their numbers.
    pub const ALL: [Self; 13] = [
        Self::FirstPerson,
        Self::Vanity,
        Self::Vats,
        Self::Free,
        Self::Sights,
        Self::Transition,
        Self::Menu,
        Self::Animated,
        Self::ThirdPerson,
        Self::Seated,
        Self::Mounted,
        Self::Bleedout,
        Self::Dialogue,
    ];

    /// Whether it shows the body of the player from behind, or something like that.
    pub fn is_from_behind(self) -> bool {
        self as u32 >= Self::ThirdPerson as u32
    }
}

/// The settings of all views.
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraSettings {
    /// See there.
    pub widths: Widths,
    /// See there.
    pub first_person: FirstPersonSettings,
    /// See there.
    pub third_person: ThirdPersonSettings,
    /// See there.
    pub walls: WallSettings,
    /// See there.
    pub shake: ShakeSettings,
    /// See there.
    pub seated: SeatedSettings,
    /// See there.
    pub mounted: MountedSettings,
    /// See there.
    pub bleedout: BleedoutSettings,
    /// See there.
    pub vanity: VanitySettings,
    /// See there.
    pub menu: MenuSettings,
    /// See there.
    pub free: FreeSettings,
    /// See there.
    pub changes: ChangeSettings,
    /// See there.
    pub shots: ShotSettings,
    /// See there.
    pub staged: StagedSettings,
}

impl Settings for CameraSettings {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        let Self {
            widths,
            first_person,
            third_person,
            walls,
            shake,
            seated,
            mounted,
            bleedout,
            vanity,
            menu,
            free,
            changes,
            shots,
            staged,
        } = self;
        let groups: [&mut dyn Visited; 14] = [
            widths,
            first_person,
            third_person,
            walls,
            shake,
            seated,
            mounted,
            bleedout,
            vanity,
            menu,
            free,
            changes,
            shots,
            staged,
        ];
        for group in groups {
            group.visit_all(visit);
        }
    }
}

/// [`Settings`] for groups of any type.
trait Visited {
    fn visit_all(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>));
}

impl<T: Settings> Visited for T {
    fn visit_all(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.visit(visit);
    }
}

f4_core::settings! {
    /// How views change.
    pub struct ChangeSettings {
        /// How long it takes until an animation alone moves the camera, in milliseconds.
        animation_time: i32 = Ini("iAnimatedTransitionMillis:Camera", 1000),
        /// How long it takes to look straight ahead where the game asks for that, in seconds.
        level_time: f32 = Ini("fPitchZeroBlendTime:Camera", 0.75),
    }
}

/// The one that the camera follows: the player, or what carries them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followed {
    /// Whether it is the player.
    pub is_player: bool,
    /// Where they stand.
    pub position: Vec3,
    /// Where their body is drawn, if it is there.
    pub root: Option<Transform>,
    /// The heading by which they move.
    pub heading: f32,
    /// The heading that the reference itself has.
    pub body_heading: f32,
    /// How far they look down by themselves. The camera changes it with [`look_to`](Self::look_to).
    pub pitch: f32,
    /// How far they look up and down at most, so the first is negative.
    pub pitch_limits: [f32; 2],
    /// How much farther down they look because of the slope that they stand on.
    pub slope: f32,
    /// How high the eyes are above [`position`](Self::position).
    pub eye_height: f32,
    /// Where the head is, if the body collides with nothing, as it is for those who sit.
    pub head_without_body: Option<Vec3>,
    /// Whether they turn on the spot so that the camera sees their face.
    pub pivots_to_face_camera: bool,
    /// Whether they move by the directions of the screen, and not ahead and to their side.
    pub is_screen_space: bool,
    /// How fast they want to move.
    pub desired_speed: f32,
    /// Whether they are down, but not dead.
    pub is_bleeding_out: bool,
    /// Whether they wear power armor.
    pub is_in_power_armor: bool,
    /// Whether they use furniture.
    pub is_in_furniture: bool,
    /// Whether they are on the way into it or out of it.
    pub is_getting_into_furniture: bool,
    /// Whether that is where the face of the player is made (the keyword of the default object for that).
    pub has_special_seat: bool,
}

impl Followed {
    /// How far they look down.
    pub fn looking(&self) -> f32 {
        self.slope + self.pitch
    }

    /// Looks up or down, as far as they can.
    pub fn look_to(&mut self, angle: f32) {
        let [up, down] = self.pitch_limits;
        self.pitch = third_person::limited(angle, up, down);
    }
}

/// What the camera gets for one frame, besides the one that it follows.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// How much time has passed in the game, in seconds.
    pub seconds: f32,
    /// How much time has really passed.
    pub real_seconds: f32,
    /// How much faster or slower time goes by for the player than for the game, such as in V.A.T.S.
    pub player_time: f32,
    /// A clock in milliseconds that runs with the time of the game.
    pub clock: u64,
    /// Whether the player does not look where an animation turns their own eyes. That is so while the animation lets go
    /// of them.
    pub holds_pitch: bool,
    /// How mouse or stick are moved: to the right, and up.
    pub look: Vec2,
    /// For the free camera.
    pub free: FreeInput,
    /// Whether the player uses a gamepad.
    pub uses_gamepad: bool,
    /// Whether the button that switches the view is held down, so that one looks around.
    pub is_toggle_held: bool,
    /// Whether one may look around like that.
    pub is_vanity_allowed: bool,
    /// Whether the view may change between the first and the third person.
    pub can_change_view: bool,
    /// Whether V.A.T.S. is on.
    pub is_vats_on: bool,
    /// Whether the player aims.
    pub is_aiming: bool,
    /// What the player has in their hands.
    pub drawn: Drawn,
    /// Whether the player lies on the ground.
    pub is_player_knocked_down: bool,
    /// Where the player stands.
    pub player_position: Vec3,
    /// What the player does.
    pub doing: Doing,
    /// The player's own arms, if they are there.
    pub arms: Option<&'a Arms>,
    /// The bones of the one followed.
    pub bones: Bones,
    /// The bone in the middle of the player's body, in the world, for the view of somebody who is down.
    pub middle: Option<Vec3>,
    /// What the player rides.
    pub riding: Option<Mount>,
    /// The player.
    pub player: ReferenceKey,
    /// What the player rides, which the camera does not make invisible.
    pub mount: Option<ReferenceKey>,
    /// Who speaks in the scene of the player, and to whom.
    pub talking: [Option<ReferenceKey>; 2],
    /// The shot that V.A.T.S. or a dialogue shows now.
    pub shot: Option<&'a Staged>,
    /// How far to the side the player has turned the camera in a dialogue: see
    /// [`Director::turned_aside`](dialogue::Director::turned_aside).
    pub turned_aside: f32,
    /// What V.A.T.S. is about in a moment without a shot.
    pub watched: Vec3,
    /// How the animation that shakes the camera has it turned now.
    pub shaking: Option<Movement>,
}

/// What others have to do for the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Show the player's own arms in place of the whole body, or the other way around.
    ShowArms(bool),
    /// Somebody is so close to the camera that they have to become invisible.
    FadeOut(ReferenceKey),
    /// They can be seen again.
    FadeIn(ReferenceKey),
    /// A change of the whole picture that an animation asks for. See [`Control`].
    Picture {
        /// See there.
        number: u16,
        /// See there.
        strength: f32,
    },
    /// The player turns to this heading.
    TurnPlayer(f32),
    /// The view around the player begins or ends, so the HUD goes away or comes back.
    Vanity(bool),
    /// The player is down, or not any more: another HUD, a sound, and time that goes by more slowly.
    Bleedout(bool),
}

/// Everything that a view works with in one frame.
struct Moment<'a> {
    settings: &'a CameraSettings,
    frame: &'a Frame<'a>,
    followed: &'a mut Followed,
    walls: &'a dyn Walls,
    random: &'a mut Random,
    effects: &'a mut Vec<Effect>,
    /// The view that the camera has now.
    view: View,
    /// Where the camera was after the last frame.
    last_eye: Eye,
    fov: &'a mut FieldOfView,
    shake: &'a mut Shake,
    obstruction: &'a mut Obstruction,
    level: &'a mut Option<Level>,
    /// How far the body of the one followed is moved out of the way of the third person view.
    body_shift: Vec3,
    /// Where one looked, to the side and down, if the view has to change to the first person.
    asks_for_first_person: Option<Vec2>,
}

/// The game makes the player look straight ahead, slowly.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Level {
    /// How far they looked down before.
    from: f32,
    /// For how long this goes on, in seconds.
    time: f32,
}

impl Moment<'_> {
    /// How the shaking turns the camera now. Time passes for it with each call.
    fn shake(&mut self) -> Quat {
        self.shake.turn(&self.settings.shake, self.frame.shaking, self.frame.seconds)
    }

    /// How wide one sees without any change.
    fn default_width(&self) -> f32 {
        default_width(&self.settings.widths, self.view)
    }

    /// Does what an animation wants the camera to do.
    fn obey(&mut self, control: Control) {
        self.fov.animated = control.width;
        self.effects.push(Effect::Picture { number: control.picture, strength: control.strength });
    }

    fn animate_picture(&mut self, bones: &Bones) {
        if let Some(control) = bones.control {
            self.obey(control);
        }
    }

    /// Turns the player to a heading.
    fn turn_player(&mut self, heading: f32) {
        self.effects.push(Effect::TurnPlayer(heading));
        if self.followed.is_player {
            (self.followed.heading, self.followed.body_heading) = (heading, heading);
        }
    }

    /// Lets the one followed look where an animation has turned their own eyes, or back to straight ahead if the game
    /// asks for it.
    fn update_looking(&mut self, leading_arms: Option<&Arms>) {
        if let Some(arms) = leading_arms {
            if !self.frame.holds_pitch {
                self.followed.look_to(FirstPerson::pitch_of(arms));
            }
        } else if let Some(level) = self.level {
            level.time += self.frame.seconds * self.frame.player_time;
            let whole = self.settings.changes.level_time;
            let from = level.from;
            let part = if level.time >= whole {
                *self.level = None;
                1.0
            } else {
                smooth(level.time / whole).clamp(0.0, 1.0)
            };
            self.followed.look_to((1.0 - part) * from);
        }
    }
}

/// The camera, with all its views.
#[derive(Clone, Debug)]
pub struct Camera {
    view: View,
    /// The views to come back to, the next one last.
    returns: Vec<View>,
    eye: Eye,
    heading: f32,
    /// Whether it follows what the player rides, and not the player.
    follows_mount: bool,
    allows_vanity: bool,
    /// Whether the player may look around in the third person without turning.
    pub allows_free_view: bool,
    /// Whether the player looks at the Pip-Boy.
    shows_pip_boy: bool,
    /// How wide it sees.
    pub fov: FieldOfView,
    shake: Shake,
    obstruction: Obstruction,
    level: Option<Level>,
    views: Views,
}

/// What surrounds the camera and the player in one frame.
pub struct Surroundings<'a> {
    /// The numbers of this frame.
    pub frame: &'a Frame<'a>,
    /// The one followed: the player, or what they ride if [`Camera::follows_mount`] says so.
    pub followed: &'a mut Followed,
    /// What the camera can run into.
    pub walls: &'a dyn Walls,
    /// Random numbers.
    pub random: &'a mut Random,
    /// What others have to do. This only adds to it.
    pub effects: &'a mut Vec<Effect>,
}

impl Camera {
    /// The camera at the start of the game: in the first person.
    pub fn new(settings: &CameraSettings) -> Self {
        Self {
            view: View::FirstPerson,
            returns: Vec::new(),
            eye: Eye::default(),
            heading: 0.0,
            follows_mount: false,
            allows_vanity: !settings.vanity.is_disabled,
            allows_free_view: true,
            shows_pip_boy: false,
            fov: FieldOfView::new(&settings.widths),
            shake: Shake::default(),
            obstruction: Obstruction::default(),
            level: None,
            views: Views::new(settings),
        }
    }

    /// The view that it has.
    pub fn view(&self) -> View {
        self.view
    }

    /// The views that it comes back to, the next one last. After them comes the first person.
    pub fn returns(&self) -> &[View] {
        &self.returns
    }

    /// Where it was after the last frame, and how it was turned.
    pub fn eye(&self) -> Eye {
        self.eye
    }

    /// The heading of the camera, from the view that it has.
    pub fn heading(&self) -> f32 {
        self.heading
    }

    /// Whether it follows what the player rides, and not the player.
    pub fn follows_mount(&self) -> bool {
        self.follows_mount
    }

    /// Whether the view around the player may begin.
    pub fn allows_vanity(&self) -> bool {
        self.allows_vanity
    }

    /// The view out of the player's own eyes.
    pub fn first_person(&self) -> &FirstPerson {
        &self.views.first_person
    }

    /// The view from behind.
    pub fn third_person(&self) -> &ThirdPerson {
        &self.views.third_person
    }

    /// The view of somebody who rides.
    pub fn mounted(&self) -> &Mounted {
        &self.views.mounted
    }

    /// The free camera.
    pub fn free(&mut self) -> &mut Free {
        &mut self.views.free
    }

    /// Whether one can use things in this view.
    pub fn can_activate(&self, is_riding: bool) -> bool {
        match self.view {
            View::FirstPerson | View::Mounted => true,
            View::ThirdPerson => !is_riding,
            View::Vanity
            | View::Vats
            | View::Free
            | View::Sights
            | View::Transition
            | View::Menu
            | View::Animated
            | View::Seated
            | View::Bleedout
            | View::Dialogue => false,
        }
    }

    /// The player was brought to a place, and did not go there. So the first person is there at once.
    pub fn arrive(&mut self, player: Vec3) {
        self.views.first_person.begin(player);
    }

    /// Something shakes the camera.
    pub fn shake(&mut self, settings: &ShakeSettings, blow: Blow) {
        self.shake.begin(settings, blow);
    }

    /// How much it shakes.
    pub fn shaking(&self) -> Shake {
        self.shake
    }

    /// Lets animations alone move the camera in the first person, or stops that.
    pub fn lead_first_person(&mut self, is_led: bool) {
        self.views.first_person.is_led = is_led;
    }

    /// Lets the arms take over all of the pitch in the first person, or stops that.
    pub fn lead_arms(&mut self, is_led: bool) {
        self.views.first_person.leads_pitch = is_led;
    }

    /// Makes the one followed look straight ahead, slowly, from how far they look down now. Nothing stops that.
    pub fn look_level(&mut self, looking: Option<f32>) {
        self.level = looking.map(|from| Level { from, time: 0.0 });
    }

    /// Lets a frame pass, and gives where the camera is now.
    pub fn update(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) -> Eye {
        let is_free = self.allows_free_view;
        let (views, mut moment) = self.parts(settings, around);
        views.prepare(&mut moment, is_free);
        moment.fov.advance(moment.frame.player_time * moment.frame.seconds);
        self.update_view(settings, around);
        self.update_heading(around);
        self.eye
    }

    /// Lets a frame pass only for the view that is seen.
    fn update_view(&mut self, settings: &CameraSettings, around: &mut Surroundings<'_>) {
        let view = self.view;
        let (views, mut moment) = self.parts(settings, around);
        let (eye, next) = views.update(&mut moment);
        if let Some(eye) = eye {
            self.eye = eye;
        }
        match next {
            Some(Next::FirstPerson { looked }) => self.end_zooming_in(around, looked),
            Some(Next::Return) => self.leave_menu(settings, around),
            Some(Next::To(next)) if self.view == view => self.change_to(settings, around, next),
            Some(Next::To(_)) | None => {}
        }
    }

    /// The views, and all that they share.
    fn parts<'a>(
        &'a mut self,
        settings: &'a CameraSettings,
        around: &'a mut Surroundings<'_>,
    ) -> (&'a mut Views, Moment<'a>) {
        let moment = Moment {
            settings,
            frame: around.frame,
            followed: &mut *around.followed,
            walls: around.walls,
            random: &mut *around.random,
            effects: &mut *around.effects,
            view: self.view,
            last_eye: self.eye,
            fov: &mut self.fov,
            shake: &mut self.shake,
            obstruction: &mut self.obstruction,
            level: &mut self.level,
            body_shift: self.views.third_person.body_shift(),
            asks_for_first_person: None,
        };
        (&mut self.views, moment)
    }

    fn update_heading(&mut self, around: &Surroundings<'_>) {
        let followed = &*around.followed;
        if self.view == View::FirstPerson {
            self.heading = followed.heading + self.views.first_person.seated_yaw;
            return;
        }
        let aside = if self.view == View::Dialogue {
            around.frame.turned_aside
        } else if let Some(body) = self.views.body(self.view) {
            body.free.x
        } else {
            return;
        };
        let own = if followed.is_screen_space { 0.0 } else { followed.heading };
        self.heading = if followed.pivots_to_face_camera { 0.0 } else { own + aside };
    }
}

/// How wide one sees in a view without any change.
fn default_width(widths: &Widths, view: View) -> f32 {
    if view == View::FirstPerson { widths.first_person } else { widths.world }
}

/// The rotation for a pitch, a roll and a heading, as the original makes its quaternions: the roll turns the other way
/// than elsewhere.
fn turned(pitch: f32, roll: f32, yaw: f32) -> Quat {
    Quat::from_mat3(&rotation::from_angles(AngleOrder::Zyx, Vec3::new(pitch, -roll, yaw)))
}

/// The rotation of a camera that looks in a direction. Straight up and down have none that could be used.
fn looking_along(way: Vec3) -> Mat3 {
    let right = direction(way.cross(Vec3::Z));
    Mat3::from_cols(right, way, direction(right.cross(way)))
}

/// The turn of a camera that looks along a heading and a pitch, and is not rolled.
fn looking_along_angles(Vec2 { x: heading, y: pitch }: Vec2) -> Quat {
    Quat::from_mat3(&rotation::from_angles(AngleOrder::Zxy, Vec3::new(-pitch, 0.0, heading)))
}

/// Brings a number into a range by taking whole lengths of the range away.
fn wrapped(value: f32, min: f32, max: f32) -> f32 {
    if value > max {
        (value - min) % (max - min) + min
    } else if value < min {
        (value - min) % (max - min) + max
    } else {
        value
    }
}

/// From 0 to 1 with a soft start and end.
fn smooth(part: f32) -> f32 {
    (3.0 - 2.0 * part) * (part * part)
}

#[cfg(test)]
mod tests;
