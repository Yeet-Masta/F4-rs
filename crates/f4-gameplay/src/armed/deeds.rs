//! What others have to do for somebody with a weapon.

use f4_ai::{combat::attacks::EquipIndex, life::Posture};
use f4_forms::{FormId, Link, sound::Sound};
use glam::Vec3;

use super::shooting::Rumble;

/// What the functions here need from the rest of the game.
pub trait Others {
    /// Does one thing. Much of it does not apply to everybody: then nothing happens.
    fn act(&mut self, deed: Deed);

    /// Lets them begin an action of their behavior graph. Returns whether it begins.
    ///
    /// What the animation triggers at once may change the posture, such as to have the weapon out already.
    fn animate(&mut self, action: Action, posture: &mut Posture) -> bool;

    /// Whether the event `Unequip` is what the last action sent to the graph.
    fn is_unequipping(&self) -> bool;
}

/// An action, by what it is for. Plugins can change which animation belongs to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Take the weapon out. While this begins, the graph has to have 1 as `iSyncWeaponDrawState`, and 0 afterwards.
    Draw,
    /// Put the weapon away.
    PutAway,
    /// Have the weapon in the hand without drawing it: `Action Force Equip`.
    HoldAtOnce,
    /// Load the weapon.
    Reload,
    /// Pull the bolt after a shot.
    PullBolt,
    /// Begin to sneak, or stop it.
    ToggleSneaking,
    /// Attack with what is in the right hand, in whatever way it has: a blow, an arrow, a throw.
    Strike,
    /// Fire a gun once.
    FireOnce,
    /// Fire a weapon that has to be charged first.
    FireCharged,
    /// Fire a weapon that gets stronger as long as the trigger is held.
    FireWhileHeld,
    /// Fire as long as the trigger is held.
    FireAutomatic,
    /// Aim down the sights.
    Aim,
}

/// One thing that somebody else has to do. It is about the one who has the weapon unless it says something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    // Drawing.
    /// Work out anew which speeds hold, as somebody with a weapon out walks in another way.
    UpdateMovementType,
    /// Tell the menus that the player has begun to draw or to put away, or has ended it.
    TellWeaponState,
    /// Show or hide the bones of all weapons in all models, except for races that always show them.
    ShowWeapons(bool),
    /// Hang a weapon where it belongs when it is out, or when it is put away.
    HangWeapon {
        /// The weapon.
        index: EquipIndex,
        /// Whether it is out.
        is_out: bool,
    },
    /// Tell those who follow what somebody holds that it is out or away.
    TellDrawn {
        /// The weapon.
        index: EquipIndex,
        /// Whether it is out.
        is_out: bool,
    },
    /// What the player told them to put on or take off is done.
    EndCommand,
    /// Show the shield of the player again.
    ShowShield,
    /// Let the light of the player shine for the view that one has, and only that.
    LightTorch,
    /// Tell the camera that looks at them whether the weapon is out.
    TellCamera {
        /// Whether it is out.
        is_out: bool,
    },
    /// Show or hide the magic in a hand.
    ShowMagic {
        /// 0 for the left hand, 1 for the right one.
        hand: u8,
        /// Whether the hand is ready to cast.
        is_out: bool,
    },
    /// Break off a spell.
    InterruptSpell {
        /// 0 for the left hand, 1 for the right one.
        hand: u8,
    },
    /// Tell the graph whether magic is ready in any hand: `iMagicEquipped`.
    SetMagicReady(bool),
    /// Work out anew how much somebody carries.
    ForgetWeight,
    /// The player gives up in a fight, or takes up their weapon again.
    Yield(bool),

    // Loading.
    /// Load a weapon at once, without any animation.
    Load(EquipIndex),
    /// Hold another stack of the same ammunition, whose cells have more power.
    ChangeCell {
        /// The ammunition.
        ammo: FormId,
        /// The stack that is laid down, by its place.
        from: Option<usize>,
        /// The stack that is taken, by its place.
        to: usize,
    },
    /// Show how many rounds are left, as on the counter of a weapon: `iWeaponChargeCount`.
    ShowRounds(u32),
    /// Show how strong the next shot would be, from 0 to 1, as by the turns of a crank: `fWeaponPower`.
    ShowPower {
        /// The weapon.
        index: EquipIndex,
        /// How strong.
        power: f32,
    },
    /// Lay down the ammunition of which nothing is left.
    LayDownAmmo(Option<FormId>),
    /// Tell the fight that the weapon is of no use any more.
    Disarm,
    /// Take ammunition, or the weapon itself if it is thrown, out of what they have.
    Spend {
        /// What.
        what: FormId,
        /// How many.
        count: u32,
    },
    /// Set how much power is left in the cell that is used, from 0 to 1.
    DrainCell {
        /// The ammunition.
        ammo: FormId,
        /// How much is left.
        left: f32,
    },
    /// Throw the cell that is used away, as it is empty.
    RemoveCell {
        /// The ammunition.
        ammo: FormId,
        /// Its stack, by its place.
        stack: usize,
    },
    /// Give them ammunition for nothing.
    Give {
        /// The ammunition.
        ammo: FormId,
        /// How many.
        count: u32,
    },
    /// Hold ammunition for the weapon if none is held.
    TakeAmmo(EquipIndex),
    /// Tell the menus that what the player has is another number now.
    TellInventory,
    /// Tell the menus that the weapon was loaded.
    TellReloaded,
    /// Open the menu in which the player chooses what the weapon shoots.
    OpenAmmoMenu,

    // Attacking.
    /// End the shots or the throw with a weapon at the next moment that suits.
    StopAttack(EquipIndex),
    /// The sounds of a shot, as [`Firing::play`](super::sounds::Firing::play).
    PlayShot,
    /// Tell everybody that the weapon was fired, with the projectiles.
    TellFired,
    /// The weapon kicks, and spreads its next shots more.
    Kick,
    /// Shake the gamepad.
    Rumble(Rumble),
    /// Take what was thrown from the hand.
    RemoveThrown,
    /// Others hear it, as loud as the [record](f4_forms::equipment::WeaponStats::loudness) says.
    MakeNoise(u32),
    /// Let an empty case fall.
    EjectCase,

    // Aiming.
    /// Move the player by this much, as seen from their body, in these seconds.
    Step {
        /// To the right, ahead and up.
        step: Vec3,
        /// For how long.
        seconds: f32,
    },
    /// The sound of a weapon that goes up to look out, or down before a wall. Some weapons have their own
    /// (`PlayerCoverSoundWeaponA`).
    PlayCoverSound {
        /// Whether it goes up.
        raises: bool,
    },
    /// End a sprint.
    StopSprinting,
    /// Tell the graph whether somebody aims: `iSyncSightedState`.
    SetSighted(bool),
    /// Open the menu for a scope that fills the screen.
    OpenScope,
    /// Tell that menu whether the player aims.
    TellScope {
        /// Whether they do.
        is_sighted: bool,
    },
    /// The sound of sights that come before the eyes, or leave them.
    PlaySightSound {
        /// Whether they come.
        is_sighted: bool,
    },
    /// Show on the screen only what one needs while one aims, or all again.
    ShowSights(bool),
    /// Everything is in focus again.
    EndBlur,

    // While nothing happens.
    /// The sound of a weapon that is idle begins anew, as it depends on the rounds.
    RenewHum(EquipIndex),
    /// The sound of a weapon that is idle begins.
    StartHum {
        /// The weapon.
        index: EquipIndex,
        /// The sound.
        sound: Link<Sound>,
    },
    /// The sound of a weapon that is idle ends.
    EndHum(EquipIndex),
}
