//! What the menu needs of the game, and what it asks it to do.

use std::sync::Arc;

use f4_platform::input::layers::Layers;
use f4_world::ReferenceKey;

use super::{Settings, key::Standing, stick::Push};
use crate::{menus::lock::BarHost, stack::Surroundings};

/// What the menu needs of the game.
///
/// The rules are not here: who is a target, what a shot costs and how likely it hits. Parts of a target are counted in the
/// order in which [`Host::describe`] gives them.
pub trait Host: Surroundings + BarHost {
    /// The settings.
    fn settings(&self) -> &Settings;

    /// What the player may do.
    fn layers(&mut self) -> &mut Layers;

    /// Plays a sound of menus.
    fn play(&mut self, sound: &'static str);

    /// Does something.
    fn order(&mut self, order: Order);

    /// What the player does, as far as they can use V.A.T.S. meanwhile. Nothing if there is no player.
    fn standing(&self) -> Option<Standing>;

    /// Whether the player can use V.A.T.S. at all.
    fn can_choose(&mut self) -> bool {
        self.standing().is_some_and(|standing| standing.allows(self.layers()))
    }

    /// Whether the player lifts or lowers the Pip-Boy.
    fn pipboy_is_busy(&self) -> bool;

    /// What the player is like at the moment.
    fn player(&self) -> Player;

    /// How fast time goes, where 1 is usual.
    fn time_factor(&self) -> f32;

    /// How large the screen is, in pixels.
    fn screen(&self) -> [u32; 2];

    /// What the player did with the sticks since this was last asked, in this order.
    fn take_pushes(&mut self) -> Vec<Push>;

    /// What the player used up since this was last asked.
    fn take_uses(&mut self) -> Vec<Use>;

    /// A picture that the HUD's perks want to have shown here, once.
    fn take_celebration(&mut self) -> Option<Celebration>;

    /// Whether the next critical hit that is ready is heard. It is not heard again before the player has used it.
    fn announces_critical(&mut self) -> &mut bool;

    /// Whether there is somebody in the picture who can be a target.
    fn sees_target(&self) -> bool;

    /// Begins to look for targets, which can take some frames. With `only_drawn`, they have to be in the picture.
    fn search(&mut self, only_drawn: bool);

    /// How far that is. [`Pixels::show_target`](super::Pixels::show_target) decides whom the player sees.
    fn search_state(&mut self) -> Search;

    /// Forgets whom it has found.
    fn end_search(&mut self);

    /// Takes over whom the search has found, and ends it. `chosen` stays a target also if nobody sees them, and so does
    /// everybody for whom something is planned. They are in order, from left to right.
    fn take_targets(&mut self, chosen: Option<ReferenceKey>) -> Vec<Target>;

    /// Whether somebody can still be a target.
    fn is_valid(&self, target: ReferenceKey) -> bool;

    /// The target to begin with.
    fn first_target(&self) -> Option<usize>;

    /// The target in the middle of the picture, if any is in front of the camera.
    fn faced_target(&self) -> Option<usize>;

    /// The target in a direction on the screen from the one that is `chosen`, to the right and up.
    fn target_towards(&self, chosen: usize, direction: [f32; 2]) -> Option<usize>;

    /// The nearest target behind a place on the screen, in pixels.
    fn target_at(&self, place: [i32; 2]) -> Option<usize>;

    /// Describes a target, and finds the parts at which the player can aim.
    fn describe(&mut self, target: ReferenceKey) -> Portrait;

    /// Where a part is on the screen. Nothing if the model has nothing for it.
    fn place_of(&self, part: usize) -> Option<Place>;

    /// How near a part is to a place on the screen, in pixels: the cosine of the angle between both, as the camera sees
    /// them.
    fn nearness(&self, part: usize, place: [i32; 2]) -> f32;

    /// How well the player can hit a part now. See [`Pixels::share`](super::Pixels::share) for how much they see of it.
    fn aim(&mut self, part: usize) -> Aim;

    /// Plans an attack at a part, for which the chance is `chance`.
    ///
    /// # Errors
    ///
    /// If the player cannot do it. Then nothing is planned.
    fn plan(&mut self, part: usize, chance: f32) -> Result<(), Refused>;

    /// Takes back what was planned last. Says whether there was anything.
    fn take_back(&mut self) -> bool;

    /// Takes back what is planned for those who are no targets any more, or too far away for a blow.
    fn drop_lost(&mut self) -> Dropped;

    /// What is planned: one attack for each time that the player chose something.
    fn planned(&self) -> Vec<Planned>;

    /// What each step of the plan costs, loading among them.
    fn costs(&self) -> Vec<f32>;

    /// How much health the chosen target will have after all that is planned for it, in percent. With a part, also after
    /// one more attack at that.
    fn foresee(&mut self, next: Option<usize>) -> f32;

    /// Begins to carry out the plan. Without the menu's light, and through the player's eyes if they look around a corner.
    fn begin_playback(&mut self, peeks: bool);

    /// Forgets all that is planned.
    fn clear_plan(&mut self);

    /// What is left of it.
    fn playback(&self) -> Playback;

    /// Stops it, as the player wishes.
    fn quit_playback(&mut self);

    /// How many critical hits the player has.
    fn critical(&self) -> Critical;

    /// Makes an attack that is carried out a critical hit, if one of them can be. Says whether it did.
    fn use_critical(&mut self) -> bool;
}

/// What the player is like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Player {
    /// Whether they strike with what they have, and do not shoot.
    pub strikes: bool,
    /// Whether they look around a corner.
    pub peeks: bool,
    /// Whether they look through the sights, or shoot that way.
    pub is_sighted: bool,
    /// How many action points they have.
    pub action_points: f32,
    /// How many they can have.
    pub most_action_points: f32,
}

/// How far the search for targets is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Search {
    /// Nobody was found, or nobody has looked.
    #[default]
    Empty,
    /// It is not known yet whom the player sees.
    Waiting,
    /// It is over.
    Done {
        /// Whether the player sees anybody.
        sees_anybody: bool,
    },
}

/// Somebody or something that the player can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// Who or what it is.
    pub key: ReferenceKey,
    /// The place in which the search has found it.
    pub found: usize,
}

/// What the menu shows of a target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portrait {
    /// Whether the player can only look at them, such as at a companion.
    pub is_restricted: bool,
    /// Whether they are an enemy.
    pub is_hostile: bool,
    /// The parts at which the player can aim. If they strike, that is the whole.
    pub parts: Vec<Part>,
    /// What a perk tells the player about them.
    pub insight: Option<Insight>,
}

/// A part of a target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Its kind, if it is a part of a body.
    pub kind: Option<u8>,
    /// Its name, or that of the whole.
    pub name: Arc<str>,
    /// How much of its health is left, from 0 to 1. It is 1 for what has none of its own.
    pub health: f32,
}

/// What a perk tells the player about a target.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Insight {
    /// The level.
    pub level: u32,
    /// Those that are not 0, in the order of the game's list.
    pub resistances: Vec<Resistance>,
}

/// What protects somebody from a kind of damage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resistance {
    /// The number by which movies know the kind.
    pub kind: u32,
    /// How much it is.
    pub amount: f32,
    /// Whether nothing of this kind hurts them.
    pub is_immune: bool,
}

/// Where something is as the camera sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// To the right and up, where the screen goes from 0 to 1.
    pub position: [f32; 2],
    /// Whether it is in front of the camera.
    pub is_ahead: bool,
}

/// How well the player can hit something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aim {
    /// Whether it is known how much of it the player sees.
    pub is_measured: bool,
    /// The chance to hit it, from 0, which can be above 1. Nothing if it is out of reach or nobody can know.
    pub chance: Option<f32>,
    /// What perks, earlier shots at the same part and a dog add to it.
    pub bonus: f32,
}

/// Why nothing was planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The reason. Nothing if there are only too few action points.
    pub reason: Option<Reason>,
    /// Whether the player has too few action points.
    pub is_too_expensive: bool,
}

/// What keeps the player from planning an attack, whatever it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// There is no room for more. The player does not learn of this.
    Full,
    /// No bullets are left.
    NoBullets,
    /// They cannot hit at all.
    NoChance,
}

/// What was taken back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    /// Whether it was anything.
    pub is_any: bool,
    /// How much of it was for somebody who is too far away for a blow now.
    pub too_far: usize,
}

/// An attack that is planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planned {
    /// At whom or what.
    pub target: ReferenceKey,
    /// At which part, by its kind.
    pub part: Option<u8>,
}

/// What is left of the plan while it is carried out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playback {
    /// The attack that one sees now.
    pub shown: Option<Shown>,
    /// How many commands are left, the one that one sees among them.
    pub count: usize,
    /// How many of them are attacks at somebody who is not dead.
    pub useful: usize,
    /// Whether any of them can become a critical hit.
    pub can_be_critical: bool,
}

/// An attack that one sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// A number that no other attack of this plan has.
    pub number: u32,
    /// Who is attacked.
    pub target: Option<ReferenceKey>,
    /// Whether it is critical without the player having used one of their critical hits for it.
    pub is_free_critical: bool,
}

/// The critical hits of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Critical {
    /// How far the meter is charged.
    pub charge: f32,
    /// How many are put aside.
    pub saved: u32,
    /// The charge that one needs.
    pub full: f32,
}

impl Critical {
    /// Whether the player has one.
    pub fn is_ready(&self) -> bool {
        self.charge >= self.full || self.saved > 0
    }
}

/// Something that costs action points while the player chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// The player has thrown a grenade or placed a mine.
    Thrown,
    /// A stimpak is gone.
    Stimpak,
}

/// A picture for a perk, which the movie plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Celebration {
    /// A critical hit.
    Critical,
    /// The perk Four Leaf Clover has filled the meter.
    FourLeafClover,
}

/// What the HUD tells the player. Each is a game setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// One does not attack this target.
    Restricted,
    /// No bullets are left.
    NoBullets,
    /// The chance is 0.
    NoChance,
    /// Somebody went away for whom blows were planned.
    TooFar,
}

impl Notice {
    /// The name of the game setting with the text.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Restricted => "sVATSFollowerTarget",
            Self::NoBullets => "sNoAmmo",
            Self::NoChance => "sVATSMessageZeroChance",
            Self::TooFar => "sVATSMsgRemoveMeleeCommand",
        }
    }
}

/// What the camera of the menu looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// All of a target.
    Target(ReferenceKey),
    /// One of its parts.
    Part(usize),
    /// What the player looks at. `closer` says how much of the usual angle one sees at least.
    Around {
        /// From 0 to 1.
        closer: f32,
    },
}

/// Something that the menu wants of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// A companion who waits for a command does not wait any more.
    EndCommand,
    /// There is a lamp for the target, or none any more.
    Light(bool),
    /// The lamp shines on this target, seen from the player.
    LightTarget(ReferenceKey),
    /// The player lowers the weapon from their eye.
    EndSighting,
    /// The player loads their weapon if it is empty and they have bullets, unless each shot is loaded by itself.
    LoadIfEmpty,
    /// Keeps in mind how wide one sees, whether the player's own body is drawn, and blood on the screen. Then the camera
    /// does not follow the player any more. Their arms are drawn and their body is not, they stop walking by themselves, and
    /// they draw their weapon.
    HoldCamera,
    /// Takes all of that back.
    ReleaseCamera,
    /// Draws the player's own body again if one saw it before, and their arms otherwise.
    ShowPlayer,
    /// The camera follows the player again, and shows the attacks, unless they look around a corner.
    HandOverCamera {
        /// Whether it shows the attacks.
        shows_attacks: bool,
    },
    /// Lets the camera of the menu and the glow of targets go on.
    Advance(f32),
    /// The camera turns to something else within so many seconds. It does so from where the player's eyes are.
    Look(Look, f32),
    /// The player looks where the camera does.
    TurnPlayer,
    /// The player turns to where the first attack of the plan goes.
    AimAtPlan,
    /// The base of the actor value `ActionPointsRateMult`, in percent. Nothing brings back what it was before.
    RestoreRate(Option<f32>),
    /// Everybody stops what they were about to do: keys that are held count as let go, the player does not attack any more,
    /// weapons that fire on and on fall silent, and effects on the screen end.
    Calm,
    /// Time goes this fast for all but the player, or as usual.
    SlowTime(Option<f32>),
    /// The picture changes as `VATSMenuImageSpaceModifier` says, within so many seconds.
    BeginPicture(f32),
    /// It ends within so many seconds.
    EndPicture(f32),
    /// It is sharp at this target.
    Focus(ReferenceKey),
    /// What a used critical hit looks like: the HUD shows it, and the picture changes for a moment.
    ShowCritical,
    /// A part of the target glows, or nothing does.
    Highlight(Option<usize>),
    /// The glow is brighter for a moment.
    Burst,
    /// Finds out how much of each part the player sees, and whether anything is in between.
    Measure,
    /// The way to the quest's goal is shown, if the player has the perk for it.
    ShowWay(bool),
    /// The player can use a stimpak now, or has too few action points for it.
    AllowStimpaks(bool),
    /// The player has so many action points less.
    Pay(f32),
    /// The meter of action points blinks.
    FlashActionPoints,
    /// The meter of action points marks what is planned, from [`Host::costs`]. Without a plan, it marks nothing.
    MarkCosts {
        /// Whether there is anything to mark.
        is_planning: bool,
    },
    /// The HUD shows the health of this target.
    ShowTarget(Option<ReferenceKey>),
    /// It shows so many percent of it, and not what is there now.
    ShowHealth(Option<f32>),
    /// The HUD tells the player something.
    Tell(Notice),
    /// Whether the movie plays a [`Celebration`] now. The HUD waits for its end.
    Celebrating(bool),
}
