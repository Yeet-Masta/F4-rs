//! Where somebody aims and looks.

use f4_forms::FormId;

use crate::{
    actor::mind::Timer,
    fields::{Text, class, fields, kinds},
};

kinds! {
    /// Says where somebody aims.
    pub enum Aim: u32 {
        /// At a place.
        Fixed(AimBasics) = class("CombatAimController"),
        /// At a target that moves.
        Follow(FollowAim) = class("CombatTrackTargetAimController"),
        /// At a target that they want to strike.
        Strike(StrikeAim) = class("CombatMeleeAimController"),
        /// At a target that they want to shoot.
        Shoot(Box<ShootAim>) = class("CombatProjectileAimController"),
        /// Nowhere.
        Disable(AimBasics) = class("CombatDisableAimController"),
        /// At what somebody else aims at.
        Copy(AimBasics) = class("CombatMatchTargetAimController"),
    }
}

kinds! {
    /// Says where somebody looks.
    pub enum View: u32 {
        /// At the target.
        Target(ViewBasics) = class("CombatViewControllerStandard"),
        /// At something else, for a moment.
        Glance(Glance) = class("CombatViewControllerGlance"),
        /// Where they go to.
        Way(WayView) = class("CombatViewControllerPath"),
    }
}

fields! {
    /// What all aims have.
    pub struct AimBasics {
        /// Where they aim.
        pub place: [f32; 3],
        /// At whom or what.
        pub target: FormId,
        /// How much it matters. Of several, the one with the highest number counts.
        pub rank: u32,
        /// How much it matters at the moment.
        pub current_rank: u32,
        /// The weapon or spell that it is for and its slot, in one number of the original.
        pub purpose: u32,
        /// How it is at the moment. The bits are those of the original.
        pub flags: u32,
        /// Until it thinks again.
        pub timer: Timer,
    }

    /// At a target that moves.
    pub struct FollowAim {
        /// What all aims have.
        pub basics: AimBasics,
        /// How far away the target can be, in game units.
        pub max_distance: f32,
        /// Whether the last place counts after the target is lost.
        pub remembers: bool,
    }

    /// At a target that somebody wants to strike.
    pub struct StrikeAim {
        /// What it has as others that follow a target.
        pub follow: FollowAim,
        /// From which distance on the target is near, in game units.
        pub near: f32,
    }

    /// At a target that somebody wants to shoot.
    pub struct ShootAim {
        /// What all aims have.
        pub basics: AimBasics,
        /// The projectile.
        pub projectile: FormId,
        /// How fast it is, in game units per second. [`f32::MAX`] is for one that hits at once.
        pub speed: f32,
        /// How far around the place that it hits it does damage.
        pub blast_radius: f32,
        /// How long after the shot it begins to fly.
        pub delay: f32,
        /// Where the fighter will be when the shot leaves the weapon.
        pub fighter_place: [f32; 3],
        /// How they will be turned, in radians.
        pub fighter_rotation: [f32; 3],
        /// How they will aim, as two angles in radians.
        pub fighter_aim: [f32; 2],
        /// Where the projectile will leave the weapon.
        pub muzzle: [f32; 3],
        /// Where it should hit.
        pub target_place: [f32; 3],
        /// How far that is from the place where the target stands.
        pub target_offset: [f32; 3],
        /// By how much the fighter misses on purpose.
        pub miss: [f32; 3],
        /// How badly the fighter shoots.
        pub inaccuracy: f32,
        /// How long the projectile will fly.
        pub flight_time: f32,
        /// Until the fighter shoots.
        pub fire_time: f32,
        /// How near and how far the target can be.
        pub range: [f32; 2],
        /// The moment since when something has been in the way.
        pub blocked_at: f32,
        /// The node of the fighter's model that shots come from.
        pub node: Text,
    }

    /// What all views have.
    pub struct ViewBasics {
        /// Where they look.
        pub place: [f32; 3],
        /// How much it matters. Of several, the one with the highest number counts.
        pub rank: u32,
        /// How it is at the moment. The bits are those of the original.
        pub flags: u32,
    }

    /// At something else, for a moment.
    pub struct Glance {
        /// What all views have.
        pub basics: ViewBasics,
        /// At whom or what.
        pub at: FormId,
        /// Until it ends.
        pub timer: Timer,
    }

    /// Where somebody goes to.
    pub struct WayView {
        /// What all views have.
        pub basics: ViewBasics,
        /// Until it thinks again.
        pub timer: Timer,
    }
}
