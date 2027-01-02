//! What the rest of the game has to do for a journey, and what it is asked.

use f4_forms::{Link, world_location::WorldLocation};
use f4_world::{ReferenceKey, cells::Place};
use glam::{Vec2, Vec3};

use super::{Jail, Request, Stage};

/// Where something stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// The cell that it belongs to. For markers outside, that is the one with all that is always there, which the
    /// original counts as the square 0, 0.
    pub place: Option<Place>,
    /// Where it is.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub angle: Vec3,
}

/// Where somebody who flies can land near a marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LandingSpot {
    /// What the marker is linked to for landing, or else with any link, or the marker itself.
    pub at: ReferenceKey,
    /// Whether that is furniture, such as the edge of a roof. It has to be reserved.
    pub is_furniture: bool,
}

/// Something that has to be done for a journey, at once and in this order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// The rest of the game hears how far the journey is. [`Stage::orders`] says who has to do what.
    Tell {
        /// How far.
        stage: Stage,
        /// Whether it is one without a break, by way of a [small room in between](Carrier::is_transition_room).
        is_seamless: bool,
    },

    // Before somebody leaves.
    /// Water runs off the camera.
    DryCamera,
    /// What the player flies with lands there, as fast as `iFlyMountedFastTravelPreferredSpeed` says.
    Land(LandingSpot),
    /// What the player flies with starts.
    TakeOff,
    /// Everything that other threads have asked for is done.
    FinishTasks,
    /// The player can press buttons again, as the door that took them away is behind them.
    AllowControls,
    /// What goes on in the world ends, as before a save is loaded.
    EndWhatGoesOn,
    /// The player gets up from furniture at once.
    GetUp,
    /// The game saves by itself.
    Save,
    /// The player counts as being there, without anything else.
    Count(Vec3),
    /// The loading screen opens, or says where the player goes now if it is open.
    ShowLoading {
        /// What it shows something about.
        location: Option<Link<WorldLocation>>,
        /// Whether all is loaded there. Then the screen is short.
        is_loaded: bool,
        /// Whether only other menus close, and there is no screen.
        is_hidden: bool,
    },
    /// All cells are unloaded.
    UnloadCells,
    /// Quests that run from the start begin, if they have not.
    StartQuests,
    /// From now on the sky changes slowly to the next one.
    BlendSky,

    // Over the map.
    /// Effects with the keyword `RemoveBeforeFastTravel_DO` end.
    EndHinderingEffects,
    /// The player gives nobody orders any more.
    StopCommanding,
    /// The player does not swim or jump any more.
    StopSwimming,
    /// So many seconds outside of the game go by at once: for the clock, for effects on the player, and for what
    /// everybody else does, near and far. The player counts as resting meanwhile.
    PassTime(f32),
    /// The player gets better for so many seconds: health and limbs.
    Heal(f32),
    /// What the player rides is taken out of its cell, to come along.
    LeadAway(ReferenceKey),
    /// The player gets off at once, with their weapon away.
    GetOff,
    /// Followers and others who travel with the player come to a marker.
    BringFollowers {
        /// The marker that the player traveled to.
        to: ReferenceKey,
        /// The marker of its location, if it is in one. That may have none.
        location: Option<Option<ReferenceKey>>,
    },
    /// Somebody is put there, looking that way.
    Bring {
        /// Who.
        who: ReferenceKey,
        /// Where to.
        position: Vec3,
        /// Which way they look, in radians.
        heading: f32,
    },
    /// A mount is put to the nearest marker for mounts.
    BringToMountMarker(ReferenceKey),
    /// Everybody near who does not move by themselves gets a place where they can stand.
    SpreadOut,
    /// Everybody near chooses what to do.
    DecideAgain,
    /// Everybody near is shown as they are now.
    ShowChanges,
    /// The player fights nobody and is not known to anybody any more. Groups forget them if nobody of theirs is near.
    EndFights,

    // Being put somewhere.
    /// Buttons that are held count as released.
    ReleaseButtons,
    /// Attacks of the player end.
    StopAttack,
    /// Effects that show the way end.
    EndGuides,
    /// Nobody hears any more what they could hear before.
    ForgetSounds,
    /// The sky changes between that of a room and the open one.
    SwitchSky,
    /// The player comes to the area with enemies that this cell belongs to. For a square of land, that of its world
    /// comes first, and its own after that.
    EnterZone(Zone),
    /// The player is taken out of their cell. They are in none then.
    LeaveCell,
    /// The player stands there.
    StandAt(Vec3),
    /// The player is turned.
    Turn(Vec3),
    /// What one hears is heard from there.
    Listen {
        /// Where the ears are.
        from: Vec3,
        /// Which way they are turned.
        ahead: Vec2,
    },
    /// On which triangle of the navigation mesh the player stands is not known any more.
    ForgetTriangle,
    /// The cell is loaded, or the squares around it.
    Load(Place),
    /// The weather is chosen anew.
    ResetWeather,
    /// The player is in this cell.
    Enter(Place),
    /// Everything that is being read has to be there.
    FinishReading,
    /// The model of the player is turned around its axis from left to right alone, by this angle in radians. As with all
    /// angles of the game, the front goes down if it is greater than 0.
    Tilt(f32),
    /// Model, animations and camera of the player are brought up to date.
    ShowPlayer,
    /// Lamps that the player has are lit again.
    AddLights,
    /// All followers are put around the player.
    GatherFollowers(Place),

    // Having arrived.
    /// A script that has waited goes on.
    Wake(u64),
    /// The player is on furniture at once.
    Use(ReferenceKey),
    /// Greetings that wait to be said are forgotten.
    ForgetGreetings,
    /// How closely everybody is looked at is decided anew.
    SortPeople,
    /// Quests start that wait for something that happened.
    FindQuests,
    /// Nothing goes on until everybody knows where their package wants them.
    AwaitPackages,
    /// What is behind the next door is loaded ahead.
    Preload(Place),
    /// Running quests go on.
    UpdateQuests,
    /// People near are visible at once, and do not fade in.
    ShowPeople,
    /// The game saves by itself in the next frame, as soon as triggers know where the player is.
    SaveAtDoor,
    /// The loading screen closes.
    HideLoading {
        /// Where the player is.
        location: Option<Link<WorldLocation>>,
        /// Whether the picture stays dark, as somebody had made it so before.
        stays_dark: bool,
    },
    /// The player walks out of a door by themselves. [`walk_out_of`](super::walk_out_of) says how.
    WalkOutOf(ReferenceKey),
    /// The sky is that of the new place at once.
    SkipSkyChange,
    /// The sky is brought up to date.
    UpdateSky,
    /// Nobody minds any more that the player was where they should not be.
    ForgetTrespass,
    /// The player does not rest any more, if they did.
    EndRest,
    /// Who is near the player is found out anew.
    FindNeighbors,
    /// People do not chat just because the player stands there.
    EndChatter,
    /// The camera is not under water.
    LeaveWater,
    /// The player holds their weapon as if they had never attacked.
    ForgetAttacks,
    /// Quests look whether the player reached a goal.
    CheckGoals,
}

/// Whose area with enemies counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// That of a cell.
    OfCell(Place),
    /// That of a whole world.
    OfWorld(Link<f4_forms::world::World>),
}

/// Who knows the world and does the [`Deed`]s.
pub trait Carrier {
    /// Does something. What is asked afterwards has to fit.
    fn carry_out(&mut self, deed: Deed);

    // The player.

    /// Whether the player has to answer a question in a box. They stay until then.
    fn has_question_open(&self) -> bool;
    /// The cell that they are in.
    fn player_place(&self) -> Option<Place>;
    /// Where they are.
    fn player_position(&self) -> Vec3;
    /// Which way they look, in radians.
    fn player_heading(&self) -> f32;
    /// How high their eyes are above their feet.
    fn eye_height(&self) -> f32;
    /// Whether there is a model of them, which there is not before the game begins.
    fn has_model(&self) -> bool;
    /// Whether that model has parts for what they wear.
    fn has_body(&self) -> bool;
    /// How fast they walk, in game units in a second.
    fn walking_speed(&self) -> f32;
    /// Whether they carry too much to travel, and the actor value `FastTravelSkipEncumberanceTest_DO` is 0.
    fn is_overloaded(&self) -> bool;
    /// Whether they sit or lie on something that they cannot take along.
    fn has_to_get_up(&self) -> bool;
    /// Whether somebody waits for their orders.
    fn is_commanding(&self) -> bool;
    /// What they ride or fly on.
    fn mount(&self) -> Option<ReferenceKey>;
    /// Brings them to jail or out of it, with all that belongs to that, and says where they have to be then.
    fn serve(&mut self, jail: Jail) -> Option<Request>;
    /// Puts them onto the ground below, and says whether there is some.
    fn settle(&mut self) -> bool;
    /// Lets them have a place on furniture, and says whether there is one.
    fn take_seat(&mut self, furniture: ReferenceKey) -> bool;

    // What they ride.

    /// Whether the player can fly to a marker with what they fly with.
    fn can_fly_to(&self, marker: ReferenceKey) -> bool;
    /// Whether a mount is in the air.
    fn is_flying(&self, mount: ReferenceKey) -> bool;
    /// Where one can land near a marker.
    fn landing_spot(&self, marker: ReferenceKey) -> Option<LandingSpot>;
    /// Reserves furniture to land on. Says whether that worked.
    fn reserve(&mut self, mount: ReferenceKey, furniture: ReferenceKey) -> bool;
    /// Whether a mount is alive and belongs to the player.
    fn is_own_mount(&self, mount: ReferenceKey) -> bool;
    /// Whether a mount is in a cell.
    fn is_in_cell(&self, mount: ReferenceKey) -> bool;

    // The world.

    /// Whether something is still in the world. Nothing else is asked about what is not.
    fn is_there(&self, key: ReferenceKey) -> bool;
    /// Where something stands.
    fn stand(&self, key: ReferenceKey) -> Stand;
    /// What something is linked to without a keyword.
    fn linked(&self, key: ReferenceKey) -> Option<ReferenceKey>;
    /// How long the way of the player to something is, through doors. Nothing if there is none.
    fn way_length(&self, to: ReferenceKey) -> Option<f32>;
    /// The location that something is in.
    fn location_of(&self, key: ReferenceKey) -> Option<Link<WorldLocation>>;
    /// The location of a cell, or of a point of a world.
    fn location_at(&self, place: Place, position: Vec3) -> Option<Link<WorldLocation>>;
    /// The marker on the map of a location.
    fn marker_of(&self, location: Link<WorldLocation>) -> Option<ReferenceKey>;
    /// Whether something is furniture.
    fn is_furniture(&self, key: ReferenceKey) -> bool;
    /// Where a door leads to: the cell, or the square of a world.
    fn behind(&self, door: ReferenceKey) -> Option<Place>;
    /// The square in the middle of a world that has a fixed size, if a point is outside of it.
    fn middle_if_outside(&self, world: Link<f4_forms::world::World>, point: Vec3) -> Option<[i16; 2]>;
    /// A point of a world as its map shows it, which may be that of another world.
    fn on_map(&self, world: Link<f4_forms::world::World>, point: Vec3) -> Vec3;
    /// Whether a room is loaded, or all squares that have to be there for a player in this one.
    fn is_loaded(&self, place: Place) -> bool;
    /// Whether the models of a square of land are there.
    fn is_shown(&self, place: Place) -> bool;
    /// Whether a room only joins two others, so that one gets from one to the other without a loading screen.
    fn is_transition_room(&self, place: Place) -> bool;
    /// Whether followers can come along to a cell. Its world can forbid that too.
    fn admits_followers(&self, place: Place) -> bool;
    /// How high the land is at a point.
    fn land_height(&self, place: Place, point: Vec3) -> Option<f32>;
    /// Whether the picture is dark because a script or a menu wants it so.
    fn is_dark(&self) -> bool;
    /// Whether a save is being loaded.
    fn is_loading_save(&self) -> bool;
}
