//! What a save says about the player's camera.

use f4_forms::FormId;
use f4_save::{LongList, Text};

use super::stored::stored;

stored! {
    /// The camera, with what each view keeps while another one is in use.
    ///
    /// The views that only look at something for a moment (V.A.T.S., menus, changes from one view to another) keep
    /// nothing.
    pub struct Views {
        /// Whether the camera may begin to turn around the player when nothing happens.
        pub allows_vanity: bool = true,
        /// Whether the camera can be turned around the player at once.
        pub can_turn_freely: bool = true,
        /// The field of view for the world, in degrees. The setting `fDefaultWorldFOV:Display` can change what it
        /// starts with.
        pub field_of_view: f32 = 70.0,
        /// The field of view for the player's own hands, in degrees. The setting `fDefault1stPersonFOV:Display` can
        /// change what it starts with.
        pub field_of_view_of_hands: f32 = 80.0,
        /// What the camera goes through, as something would be in its way all the time.
        pub ignored: FormId = FormId(0),
        /// The group of collision of the furniture that the camera goes through, or [`u32::MAX`].
        pub ignored_furniture: u32 = u32::MAX,
        /// From the player's eyes.
        pub first_person: FirstPersonView = FirstPersonView::default(),
        /// From behind.
        pub third_person: ThirdPersonView = ThirdPersonView::default(),
        /// Without a body.
        pub free: FreeView = FreeView::default(),
        /// While the player uses furniture.
        pub furniture: ThirdPersonView = ThirdPersonView::default(),
        /// While the player rides.
        pub mounted: MountedView = MountedView::default(),
        /// While the player is down.
        pub bleeding_out: ThirdPersonView = ThirdPersonView::default(),
        /// While an animation moves the camera.
        pub animated: ThirdPersonView = ThirdPersonView::default(),
        /// While the player talks with somebody.
        pub dialogue: DialogueView = DialogueView::default(),
        /// The number of the [view](crate::camera::View) in use.
        pub current: u32 = 0,
        /// The numbers of the views that come back when the one in use ends, the next one last.
        pub returns_to: LongList<u32> = LongList::default(),
        /// For how long the camera has been turning back to the horizon, in seconds.
        pub leveling_seconds: f32 = 0.0,
        /// From which angle it does so, in radians.
        pub leveling_from: f32 = 0.0,
        /// Whether it does so.
        pub is_leveling: bool = false,
    }

    /// What the view from the player's eyes keeps.
    pub struct FirstPersonView {
        /// How far the player looks to the side while they sit, in radians.
        pub sitting_turn: f32 = 0.0,
        /// How far they look up or down while they sit, in radians.
        pub sitting_pitch: f32 = 0.0,
        /// How much of the offset for looking up and down counts now.
        pub pitch_offset_share: f32 = 1.0,
        /// How much of it counted in the last frame.
        pub last_pitch_offset_share: f32 = 1.0,
        /// Whether an animation leads the camera.
        pub is_led: bool = false,
        /// Whether an animation leads how far the camera looks up or down.
        pub is_pitch_led: bool = false,
        /// Whether looking up and down moves the arms.
        pub offsets_pitch: bool = true,
    }

    /// What a view from behind keeps.
    pub struct ThirdPersonView {
        /// Where the camera goes, seen from the player's shoulder.
        pub shoulder: [f32; 3] = [0.0; 3],
        /// To which zoom the camera goes.
        pub zoom: f32 = 0.0,
        /// How far the camera is turned around the player, in radians: to the side, and up.
        pub turn: [f32; 2] = [0.0; 2],
        /// Whether the camera turns around the player without turning them.
        pub turns_freely: bool = true,
        /// The zoom to come back to.
        pub zoom_before: f32 = 0.0,
        /// The bone that the camera follows, if it is not the usual one.
        pub followed_bone: Text = Text::default(),
        /// Whether the camera used places on the screen in the last frame.
        pub used_screen_space: bool = false,
    }

    /// What the view without a body keeps.
    pub struct FreeView {
        /// Where the camera is.
        pub position: [f32; 3] = [0.0; 3],
        /// How far it looks up or down, and to which side, in radians. Which is first is not known yet.
        pub rotation: [f32; 2] = [0.0; 2],
        /// How it goes up and down.
        pub rise: [f32; 2] = [0.0; 2],
        /// Whether it goes up or down in the world: 0 for neither.
        pub vertical_direction: u16 = 0,
        /// Whether it goes fast.
        pub is_fast: bool = false,
        /// Whether it stays at its height.
        pub keeps_height: bool = false,
    }

    /// What the view from behind a mount keeps.
    pub struct MountedView {
        /// What it has in common with the others from behind.
        pub behind: ThirdPersonView = ThirdPersonView::default(),
        /// Whether the camera is turned as far as it can be.
        pub is_at_limit: bool = false,
        /// The mount.
        pub mount: FormId = FormId(0),
        /// Where the mount headed in the last frame, in radians.
        pub heading: f32 = 0.0,
    }

    /// What the view of a talk keeps.
    pub struct DialogueView {
        /// What it has in common with the others from behind.
        pub behind: ThirdPersonView = ThirdPersonView::default(),
        /// The number of what it forbids the player to do, in
        /// [`Part::InputLayers`](f4_save::Part::InputLayers), or [`NO_LAYER`](Self::NO_LAYER).
        pub input_layer: u32 = DialogueView::NO_LAYER,
    }
}

impl DialogueView {
    /// Nothing is forbidden.
    pub const NO_LAYER: u32 = 0x7fff_ffff;
}
