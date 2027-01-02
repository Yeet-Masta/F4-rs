//! What somebody does with their body, for those who are near the player.

use f4_forms::FormId;

use super::{package::CurrentPackage, work::ActiveEffect};
use crate::{actor::player::HeldItem, fields::fields};

fields! {
    /// What somebody does with their body, in the order of the file. Times are in seconds.
    pub struct Near {
        /// How much one sees of them, from 0 to 1.
        pub alpha: f32,
        /// How much a script lets them bend the light.
        pub refraction: f32,
        /// What they use an item for, by the numbers of the original.
        pub item_use: u32,
        /// Whether somebody attacked them.
        pub was_attacked: bool,
        /// Where they saw last whom they are after.
        pub last_seen_place: [f32; 3],
        /// How heavy all is that they wear and hold.
        pub worn_weight: f32,
        /// The marker of the furniture that they go to.
        pub furniture_marker: u32,
        /// How far they are with their package.
        pub progress: PackageProgress,
        /// The furniture that they use, and how they get into it.
        pub furniture: FurnitureUse,
        /// Until the game no longer waits for an event of their animations.
        pub event_timeout: f32,
        /// Dead people whom they have noticed.
        pub noticed_dead: Vec<FormId>,
        /// A package that they do once before they go on with their own.
        pub single_package: CurrentPackage,
        /// Magic that works on them.
        pub effects: Vec<ActiveEffect>,
        /// Magic that their package lets them cast.
        pub package_magic: FormId,
        /// Things that wait to be put on or taken off. The original reads them in the opposite order.
        pub queue: Vec<QueuedItem>,
        /// How they bleed out, if they do.
        pub bleeding_out: BleedingOut,
        /// How far their ward is, by the numbers of the original.
        pub ward_state: u32,
        /// How strong their ward can be.
        pub most_ward: f32,
        /// How they are. Each of them is on its own.
        pub condition: NearCondition,
        /// The marker of the furniture that they are in.
        pub occupied_marker: u32,
        /// The furniture that they are in.
        pub occupied_furniture: FormId,
        /// How many things want their weapon not to be seen.
        pub weapon_hidden: i8,
        /// Whether an animation wants that.
        pub animation_hides_weapon: bool,
        /// How they change the way in which they move, by the numbers of the original.
        pub archetype_change: i8,
        /// Whether they keep away from the player.
        pub avoids_player: bool,
        /// What they hold or wear in their slots.
        pub held: Vec<HeldItem>,
        /// Where they turn, in radians.
        pub rotation: [f32; 3],
        /// How fast they turn.
        pub rotation_speed: [f32; 3],
        /// How fast they want to go.
        pub wanted_speed: f32,
        /// How fast their animation goes.
        pub animation_speed: f32,
        /// Whether they look where their path leads, as what they look at is too far to the side.
        pub looks_along_path: bool,
        /// The moment at which they play an idle again while they go around in an area.
        pub next_waypoint_idle: f32,
    }

    /// How far somebody is with what their package asks for.
    pub struct PackageProgress {
        /// Whether they did what is only done once.
        pub did_once: bool,
        /// Whether the player picked their pocket.
        pub was_pickpocketed: bool,
        /// Whether they changed their clothes.
        pub changed_clothes: bool,
        /// How long they still follow somebody.
        pub pursuit_seconds: f32,
        /// Whether they were summoned.
        pub is_summoned: bool,
        /// Whether the last action of an animation worked, by the numbers of the original.
        pub action_result: i16,
        /// Which place they have reserved.
        pub reservation: i32,
        /// Whether they aim at somebody.
        pub is_aiming: bool,
        /// Which of the idles of the package comes next.
        pub idle_number: i32,
        /// Until that.
        pub idle_seconds: f32,
        /// Whether they played the idles for the beginning.
        pub played_first_idles: bool,
        /// Whether they played the idles for the end.
        pub played_last_idles: bool,
        /// Whether an idle of the package was chosen.
        pub chose_idle: bool,
        /// The idle that they played last.
        pub last_idle: FormId,
        /// The idle that they play.
        pub idle: FormId,
        /// Who gives them commands.
        pub commander: FormId,
    }

    /// How somebody uses furniture.
    pub struct FurnitureUse {
        /// The furniture that they go to.
        pub furniture: FormId,
        /// The idle with which they get into it.
        pub idle: FormId,
        /// Where they get on their mount.
        pub mount_place: [f32; 3],
        /// Where their way to it ends.
        pub path_end: [f32; 3],
        /// How they are turned there, in radians.
        pub angle: f32,
        /// How far their step is moved so that the right foot comes first.
        pub footstep_delta: f32,
        /// Whether the left foot comes first.
        pub left_foot_first: bool,
        /// Whether they are in it at once, without the animation.
        pub is_instant: bool,
        /// Whether they are only put there.
        pub is_placed_quickly: bool,
    }

    /// Something that waits to be put on or taken off.
    pub struct QueuedItem {
        /// What it is.
        pub item: FormId,
        /// Its stack in the inventory, or [`u32::MAX`].
        pub stack: u32,
        /// Whether it is put on.
        pub is_put_on: bool,
        /// How many.
        pub count: u32,
        /// The slot for it.
        pub slot: FormId,
        /// The slot of what it takes the place of.
        pub replaced_slot: FormId,
        /// Whether it waits its turn.
        pub waits: bool,
        /// Whether it is done although something forbids it.
        pub is_forced: bool,
        /// Whether one hears it.
        pub is_heard: bool,
        /// Whether its model is changed at once.
        pub applies_now: bool,
        /// Whether what made it differ from others is gone.
        pub lost_extra: bool,
    }

    /// How somebody bleeds out.
    pub struct BleedingOut {
        /// How much health they lose in a second.
        pub rate: f32,
        /// How long it has been going on.
        pub seconds: f32,
        /// How much health they had.
        pub most_health: f32,
        /// Who did that to them.
        pub attacker: FormId,
    }

    /// What is true of somebody near the player.
    pub struct NearCondition {
        /// Whether their soul was trapped, which an older game has.
        pub is_soul_trapped: bool,
        /// Whether their death waits, by the numbers of the original.
        pub delayed_death: u32,
        /// Whether what they do hurts nobody.
        pub does_no_damage: bool,
        /// Whether they may not fight.
        pub may_not_fight: bool,
        /// Whether they die from bleeding out.
        pub dies_from_bleeding: bool,
        /// Whether they eat.
        pub is_eating: bool,
        /// Whether they flee.
        pub is_fleeing: bool,
        /// Whether they are a guard who is an enemy of the player.
        pub is_hostile_guard: bool,
        /// Whether the animation of their furniture was played.
        pub played_furniture_animation: bool,
    }
}
