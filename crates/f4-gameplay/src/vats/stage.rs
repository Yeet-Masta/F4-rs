//! What V.A.T.S. has to know of the world while it shows the shots, and what it wants from others.

use f4_ai::{combat::attacks::AttackState, perks::Place, values::Action as Act};
use f4_forms::{
    Any, Link,
    camera::{CameraPath, CameraShot},
    image::ImageModifier,
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    command::{Aim, Bullets, Command, Deed, Hit},
    news::Mark,
    time::WorldTime,
    warp::{Answer, Search, Wanted},
};
use crate::{camera::View, projectile::ProjectileKey};

/// What has to do with the world around V.A.T.S.
///
/// It calls [`order`](Self::order) in the order of the original. Whoever implements this can do each thing at once, or
/// keep them in a list, as long as the questions are answered as if they were done.
pub trait Stage {
    /// Does one thing, or sees to it that it is done.
    fn order(&mut self, order: Order);

    /// The player.
    fn player(&self) -> ReferenceKey;

    /// Somebody or something, or nothing if it is gone.
    fn body(&self, key: ReferenceKey) -> Option<Body>;

    /// Something that flies, or nothing if it is gone.
    fn projectile(&self, key: ProjectileKey) -> Option<Flying>;

    /// The weapon of somebody and what they do with it.
    fn weapon(&self, who: ReferenceKey) -> Armed;

    /// How many bullets somebody has for their weapon.
    fn bullets(&self, who: ReferenceKey) -> Bullets;

    /// What loading costs the player in action points.
    fn reload_cost(&self) -> f32;

    /// What perks of the player's make of a number. `target` counts for some places only.
    fn perks(&mut self, place: Place, value: f32, target: Option<ReferenceKey>) -> f32;

    /// The spell that perks of somebody's give to a critical blow with bare hands.
    fn spell_of_blow(&mut self, who: ReferenceKey, target: Option<ReferenceKey>) -> Option<Link<Any>>;

    /// A random number from 0 to 1.
    fn random(&mut self) -> f32;

    /// Which path of cameras shows somebody attack a target.
    fn choose_path(&mut self, attacker: ReferenceKey, target: Option<ReferenceKey>) -> Option<Link<CameraPath>>;

    /// What the hit of a command will do, before it happens.
    fn foresee(&mut self, command: &Command) -> Hit;

    /// Begins an animation, or only looks for one that fits if `tries`. Says whether there is one.
    fn animate(&mut self, who: ReferenceKey, target: Option<ReferenceKey>, action: Action, tries: bool) -> bool;

    /// How many seconds are left until the blow of somebody hits, by their animation or, if they are in one together, by
    /// that of their target.
    fn time_until_blow(&self, attacker: ReferenceKey, paired_with: Option<ReferenceKey>) -> Option<f32>;

    /// How many seconds the animation is old in which somebody works the bolt of their gun. Nothing if there is none.
    fn bolt_animation_time(&self, who: ReferenceKey) -> Option<f32>;

    /// Who leads the animation in which somebody is together with others.
    fn leader(&self, who: ReferenceKey) -> Option<ReferenceKey>;

    /// Whether somebody is in an animation together with others.
    fn is_paired(&self, who: ReferenceKey) -> bool;

    /// Whether a target has not noticed somebody.
    fn is_unnoticed(&mut self, who: ReferenceKey, by: ReferenceKey) -> bool;

    /// Where the camera is.
    fn eye(&self) -> Vec3;

    /// Where something is that a shot could be about, or nothing if it does not exist.
    fn spot(&self, spot: Spot) -> Option<Vec3>;

    /// Where that is which the shot looks at now.
    fn looked_at(&self) -> Option<Vec3>;

    /// How likely the Mysterious Stranger comes, from 0 to 1. Nothing if the player does not have their perk.
    fn stranger_chance(&self) -> Option<f32>;

    /// How fast time goes by.
    fn time(&self) -> WorldTime;

    /// Whether the player may still shoot and use V.A.T.S.
    fn may_go_on(&self) -> bool;

    /// Whether a menu is open.
    fn is_open(&self, menu: Menu) -> bool;

    /// Begins a shot of the camera: [`Shots::begin`](crate::camera::shot::Shots::begin). Says whether its model is there.
    fn begin_shot(
        &mut self,
        shot: Link<CameraShot>,
        attacker: Option<ReferenceKey>,
        target: Option<ReferenceKey>,
        seconds: f32,
    ) -> bool;

    /// Looks for a way for somebody to get near their target. The answer comes with [`found_way`](Self::found_way).
    fn look_for_way(&mut self, way: Wanted, goal: Vec3) -> Search;

    /// The way that was looked for.
    fn found_way(&mut self) -> Answer;

    /// A safe place on the straight line to a target, as near to it as this. Nothing stands for any distance.
    fn straight_way(&self, who: ReferenceKey, target: ReferenceKey, near: Option<f32>) -> Option<Vec3>;

    /// The height of the ground under somebody who flies, if it is not farther above or below them than this.
    fn ground_near(&self, who: ReferenceKey, limits: [f32; 2]) -> Option<f32>;
}

/// Somebody or something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// Where it is.
    pub position: Vec3,
    /// Whether it is an actor.
    pub is_actor: bool,
    /// Whether it is dead. Things are not.
    pub is_dead: bool,
    /// Whether it flies or swims and may have no ground near it.
    pub floats: bool,
    /// Whether it has a model now.
    pub has_model: bool,
    /// Its health.
    pub health: f32,
    /// Which part of its full health that is, from 0 to 1.
    pub health_part: f32,
    /// Half of its length from front to back.
    pub half_length: f32,
    /// How well it can be seen, from 0 to 1.
    pub alpha: f32,
}

/// Something that flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flying {
    /// Where it is.
    pub position: Vec3,
    /// How fast it is.
    pub speed: f32,
    /// Whether it came [near](CameraShot::near_distance) what the camera looks at.
    pub is_near: bool,
    /// Whether it has hit something, or is at the end of its way.
    pub has_ended: bool,
    /// Whether it finds what it hits with a line, as lasers do. The camera does not follow such.
    pub is_line: bool,
    /// Whether it has an effect that it hides until it has flown some way.
    pub hides_trail: bool,
    /// Whether it has a model now.
    pub has_model: bool,
}

/// What somebody attacks with and how far they are with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Armed {
    /// The weapon, or nothing for bare hands.
    pub weapon: Option<Handling>,
    /// How far the attack is.
    pub swing: AttackState,
    /// The same for the weapon in the hand that attacks first.
    pub first_swing: AttackState,
    /// Whether they attack with anything.
    pub is_attacking: bool,
    /// Whether they load it now.
    pub is_reloading: bool,
    /// Whether they have drawn it, or are about to.
    pub is_drawn: bool,
    /// Whether they look through its sights, or shoot that way.
    pub is_sighted: bool,
    /// The action with which they attack. Nothing if there is none for the weapon.
    pub attack: Option<Action>,
    /// How far they reach with it.
    pub reach: f32,
}

impl Armed {
    /// What somebody does with it in a fight. With bare hands, they have nothing to show.
    pub(super) fn deed(&self) -> Deed {
        let kind = self.weapon.and_then(|weapon| weapon.kind);
        kind.map_or(Deed::Nothing, |kind| Deed::Act(Act::attack(kind)))
    }
}

/// How fast a weapon is, and what it has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Handling {
    /// Its [flags](f4_forms::equipment::WeaponStats::flags).
    pub flags: u32,
    /// Its kind.
    pub kind: Option<f4_forms::equipment::WeaponKind>,
    /// How long one shot takes, in seconds.
    pub shot_seconds: f32,
    /// How many shots it fires in a second.
    pub shots_per_second: f32,
    /// How long it takes to work its bolt, in seconds.
    pub bolt_seconds: f32,
}

/// An action that animations answer to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Attacks with the right hand.
    Attack,
    /// Ends that.
    EndAttack,
    /// Ends it without any transition.
    ResetAttack,
    /// Strikes with all power.
    PowerAttack,
    /// Kills somebody in an animation with them.
    Kill,
    /// Loads the weapon.
    Reload,
    /// Looks through the sights.
    Sight,
    /// Begins to charge a gun.
    ChargeGun,
    /// Fires once.
    Fire,
    /// Charges a weapon and fires.
    FireCharged,
    /// Holds a weapon charged.
    HoldCharge,
    /// Fires on and on.
    FireOn,
}

/// What a shot of the camera is at or looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The one who attacks: the middle of their body.
    Attacker(ReferenceKey),
    /// The weapon in their hand.
    Weapon(ReferenceKey),
    /// Something that flies.
    Projectile(ProjectileKey),
    /// Where a command aims.
    Aim(ReferenceKey, Aim),
    /// The middle of the body of the one who is attacked.
    Torso(ReferenceKey),
    /// All of it.
    Target(ReferenceKey),
}

/// A menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The one in which the player chooses targets.
    Vats,
    /// The view through a scope.
    Scope,
}

/// A sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// The camera goes near.
    CameraIn,
    /// It goes away again.
    CameraOut,
    /// The music of the Mysterious Stranger.
    Stranger,
    /// The music when they have killed somebody.
    StrangerKills,
    /// What is heard with the picture of their perk.
    StrangerPerk,
}

impl Sound {
    /// The name of its record.
    pub fn name(self) -> &'static str {
        match self {
            Self::CameraIn => "UIVATSCameraIn",
            Self::CameraOut => "UIVATSCameraOut",
            Self::Stranger => "MUSMysteriousStrangerA",
            Self::StrangerKills => "MUSMysteriousStrangerB",
            Self::StrangerPerk => "UIPerkMenuMysteriousStranger",
        }
    }
}

/// A change of the whole picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    /// That of a shot, which blends over from the one before within some seconds.
    Shot(Option<Link<ImageModifier>>),
    /// Takes that away.
    EndShot,
    /// What a critical hit looks like.
    Critical,
    /// Has the picture's middle at somebody else.
    Center(ReferenceKey),
}

/// Something that others have to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// The shots are shown from now on. The HUD hides, and buttons that are held down are let go.
    Begin,
    /// They are no longer.
    End,
    /// The player dies, and the camera goes around them.
    ShowDeath,
    /// The time of the whole world gets a factor.
    Time(f32),
    /// Plays a sound of the menus.
    Play(Sound),
    /// Changes the picture.
    Picture(Picture),
    /// Shows the world so.
    View(View),
    /// Opens the scope, if `true`, or closes it.
    Scope(bool),
    /// Whether shots of the camera change how wide one sees.
    KeepWidth,
    /// Forgets how shots of the camera went on from each other.
    ForgetShots,
    /// The path of cameras is another one.
    NewPath,
    /// Ends the shot of the camera.
    EndShot,
    /// The shot is there. Without a spot, nowhere.
    StandAt(Option<Spot>),
    /// It looks there.
    LookAt(Option<Spot>),
    /// Lets the shot go on: how old this is, in seconds.
    MoveShot(f32),
    /// Has the camera somewhere between two shots.
    PlaceCamera(Vec3),
    /// Hides the line that a bullet leaves behind it.
    HideTracer(ProjectileKey),
    /// Shows its trail at once.
    ShowTrail(ProjectileKey),
    /// Somebody breaks their attack off.
    InterruptAttack(ReferenceKey),
    /// Somebody takes their weapon out, if `true`, or puts it away.
    Draw(ReferenceKey, bool),
    /// Turns somebody so that they aim there, for a blow if `true`.
    Turn(ReferenceKey, Spot, bool),
    /// The attack begins, and costs action points.
    Spend(ReferenceKey, f32),
    /// Everybody who is interested hears of a command that begins.
    Tell,
    /// The player's meter for critical hits changes: a hit charges it.
    ChargeMeter,
    /// It is full now.
    FillMeter,
    /// A critical hit takes it from there.
    SpendMeter,
    /// The player has all of their action points again.
    RestoreActionPoints,
    /// Gives somebody a spell, as if the weapon of somebody had hit them.
    Cast {
        /// The spell.
        spell: Link<Any>,
        /// Whom it hits.
        target: ReferenceKey,
        /// Who did it.
        by: ReferenceKey,
    },
    /// Changes a shot that has just left its weapon.
    Mark(ProjectileKey, Mark),
    /// The Mysterious Stranger is there, but nobody sees them yet.
    CallStranger(ReferenceKey),
    /// They fight somebody from now on.
    SendStranger(ReferenceKey, ReferenceKey),
    /// They appear.
    ShowStranger(ReferenceKey),
    /// They go again. `true` if somebody saw them.
    DismissStranger(ReferenceKey, bool),
    /// Somebody stands elsewhere from now on, and looks at their target.
    Warp {
        /// Who.
        who: ReferenceKey,
        /// Where.
        to: Vec3,
        /// At whom they look.
        target: ReferenceKey,
    },
    /// Closes the menu in which the player chose the targets.
    CloseMenu,
    /// Whoever is lit follows the target: where the attacker is, and who the target is.
    Light(Vec3, ReferenceKey),
    /// The faces of these look as always again.
    CalmFace(ReferenceKey),
}
