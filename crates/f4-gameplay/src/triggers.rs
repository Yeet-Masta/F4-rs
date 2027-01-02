//! What happens when an animation says so: a shot is fired, a blow hits, somebody sits down.
//!
//! A behavior graph sends events, each with a name and sometimes a [payload](Animated::trigger). [`Answers`], from the
//! game's text files, say which of the 144 [`Trigger`]s belongs to an event. [`Animated`] is somebody for a moment, and
//! does what the trigger says. What others have to do for it goes to [`Others`] as [`Deed`]s, in the order of the
//! original, as some depend on others.
//!
//! [`props`] has what people only hold during an animation, such as cups and cigarettes.
//!
//! If nothing answers an event, or [`Animated::trigger`] returns false, it may still be a step of a foot, and
//! [`Props::hear`](props::Props::hear) has to hear of it, as events take away what somebody holds.

mod answers;
mod attacks;
mod deeds;
mod falls;
mod flight;
mod furniture;
mod magic;
mod payload;
pub mod props;
#[cfg(test)]
mod tests;
mod things;
mod trigger;

use f4_ai::{
    combat::attacks::{AttackState, EquipIndex},
    life::{Flight, Gun, Posture, Recoil},
    movement::body::fall::Jumps,
    packages::tree::use_object::activation::Rest,
};
use f4_core::{name::Name, settings::settings};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use self::payload::Change;
pub use self::{
    answers::Answers,
    deeds::{
        Animation, AwakeSound, Casting, Channel, Deed, Furniture, Mover, Others, Prey, View, VoiceStep, Walker, Weapon,
    },
    trigger::Trigger,
};

settings! {
    /// Throwing somebody over by an animation.
    pub struct Knockdown {
        /// How strongly somebody throws over whom they fight.
        force: f32 = Ini("fKnockdownTargetMagnitude:Gameplay", 100.0),
    }
}

/// The settings that triggers need.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// Throwing somebody over.
    pub knockdown: Knockdown,
    /// Jumping.
    pub jumps: Jumps,
}

/// What one has to know about somebody who is animated.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    /// Who it is.
    pub key: ActorKey,
    /// Whether it is the player.
    pub is_player: bool,
    /// How closely the game looks at them, if they think at all.
    pub attention: Option<Attention>,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are dead for good, and not only down, as essential people can be.
    pub is_dead_for_good: bool,
    /// Whether their death has to wait for something.
    pub is_death_held: bool,
    /// Whether the camera looks at them, as it mostly does at the player.
    pub is_watched: bool,
    /// Whether they ride.
    pub is_on_mount: bool,
    /// Whom they ride, or who rides them.
    pub mount: Option<ActorKey>,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether they are in a place with physics.
    pub has_physics: bool,
    /// Whether they have a capsule that walks.
    pub has_walker: bool,
    /// Whether that stands on something.
    pub is_supported: bool,
    /// Whether that swims.
    pub is_swimming: bool,
    /// Whether others can ride them.
    pub is_mount: bool,
    /// How large they are. 1 is the size of their model.
    pub scale: f32,
    /// Whether it is in physics.
    pub is_walker_in_physics: bool,
    /// Whether their behavior graph has a ragdoll.
    pub has_ragdoll: bool,
    /// Whether that ragdoll is in physics.
    pub is_ragdoll_in_physics: bool,
    /// Whether their behavior graph was told of the physics of the place.
    pub knows_physics: bool,
    /// Whether their behavior graph goes on by itself.
    pub graph_runs: bool,
    /// What the graph's variable `GetUpType` has: 0 for who was dead, 1 for who lay on the ground, 2 for who was in
    /// water.
    pub get_up_type: i32,
    /// What the graph's variable `SyncSightedState` has, if it has one: whether they should aim.
    pub should_aim: Option<bool>,
    /// What moves them. Nobody knows if they have nothing that moves them.
    pub mover: Option<Mover>,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether they wear a power armor.
    pub wears_power_armor: bool,
    /// Whether they have a power armor already.
    pub has_own_power_armor: bool,
    /// Whether their race swims, and does nothing else.
    pub only_swims: bool,
    /// Whether they float above the ground and do not walk.
    pub floats: bool,
    /// Whether they stay in their furniture when they die.
    pub stays_in_furniture: bool,
    /// Whether they sit, sleep or stand.
    pub rest: Rest,
    /// Whether a save is being loaded.
    pub is_loading: bool,
    /// Whether something can throw them over.
    pub can_fall: bool,
    /// The slot of a weapon that has no name for it in the payload.
    pub weapon_slot: u32,
    /// The slot of the weapon with which they strike now.
    pub striking_slot: Option<u32>,
    /// Somebody with whom they share an animation.
    pub partner: Option<ActorKey>,
    /// The first actor with whom they are in a scene of several people.
    pub scene_partner: Option<ActorKey>,
    /// Whom they fight.
    pub opponent: Option<Opponent>,
    /// Where they are going to fall to the ground, if they fly there now.
    pub landing: Option<Landing>,
    /// How far a shout has come.
    pub voice: VoiceStep,
    /// The shout, if there is one.
    pub shout: Option<Shout>,
    /// The door that they want to open.
    pub door: Option<ReferenceKey>,
    /// What they fetch.
    pub fetched: Option<Fetched>,
    /// Whether nothing may interrupt what they do.
    pub is_uninterruptible: bool,
    /// Whether the player waits for an end of what they say.
    pub is_to_be_interrupted: bool,
    /// Whether they do something else with the hands and the head.
    pub has_idle: bool,
    /// Whether they have a stimpak.
    pub has_stimpak: bool,
    /// Whether they have a Stealth Boy.
    pub has_stealth_boy: bool,
    /// What only counts for the player.
    pub player: Player,
}

/// What one has to know about the player, whoever is animated.
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    /// Whether the view is changing between their eyes and outside.
    pub is_switching_view: bool,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether one sees through their eyes.
    pub is_first_person: bool,
    /// At whom the help with aiming aims.
    pub aimed_at: Option<ActorKey>,
    /// How fast time goes while they draw a bow: the actor value `BowSpeedBonus` of who draws it.
    pub bow_time_factor: f32,
    /// Whether V.A.T.S. or magic already say how fast time goes.
    pub is_time_taken: bool,
    /// Whether the camera looks closer along a bow.
    pub is_bow_zoomed: bool,
    /// Whether the Pip-Boy starts for the first time.
    pub is_pipboy_starting: bool,
    /// Whether the player told somebody to heal them or somebody else.
    pub orders_healing: bool,
    /// Who does what the player told them.
    pub helper: Option<ActorKey>,
    /// Whether that one has a Stealth Boy.
    pub helper_has_stealth_boy: bool,
    /// Whether this is only the animation for a stimpak that the player has used in the Pip-Boy.
    pub has_chosen_stimpak: bool,
}

/// Whom somebody fights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opponent {
    /// Who it is.
    pub key: ActorKey,
    /// Whether something can throw them over.
    pub can_fall: bool,
    /// How closely the game looks at them.
    pub attention: Option<Attention>,
}

/// Where somebody falls out of the sky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// Where they meet the ground.
    pub place: Vec3,
    /// Where they look then, in radians.
    pub heading: f32,
    /// The marker for it, if there is one.
    pub marker: Option<ReferenceKey>,
}

/// A shout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shout {
    /// Which of its three variations. Nobody knows if it was never chosen.
    pub variation: Option<u32>,
    /// For how many seconds the voice rests after each.
    pub recovery: [f32; 3],
    /// The actor value `ShoutRecoveryMult` of who shouts.
    pub recovery_factor: f32,
}

/// Something that a dog fetches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// What it is.
    pub key: ReferenceKey,
    /// Whether the player has one already, so that nobody has to bring it.
    pub is_with_player: bool,
    /// Whether nobody may fetch it with the mouth.
    pub resists: bool,
}

/// Somebody whose animation triggers something, and everybody who has to do something about it.
#[derive(Debug)]
pub struct Animated<'a, O> {
    /// The settings.
    pub rules: &'a Rules,
    /// What one has to know about them.
    pub body: &'a Body,
    /// What they do with their body.
    pub posture: &'a mut Posture,
    /// Those who act on it.
    pub others: &'a mut O,
}

impl<O: Others> Animated<'_, O> {
    /// Does what an event triggers. The `payload` is what the event has beside its name, such as a slot, a bone, or
    /// `Enter` and `Exit` for the states of a graph.
    ///
    /// Returns whether that answered the event. Otherwise it may still mean something to others.
    pub fn trigger(&mut self, trigger: Trigger, payload: &str) -> bool {
        match trigger {
            Trigger::WeaponSwing => self.swing(payload),
            Trigger::NextAttackBegins => self.allow_next_attack(payload),
            Trigger::NextAttackEnds => self.follow_through(payload),
            Trigger::AttackStop => self.stop_attack(payload),
            Trigger::RecoilStop => self.posture.recoil = Recoil::None,
            Trigger::BeginDraw => self.begin_draw(),
            Trigger::BeginSheathe => self.begin_sheathe(),
            Trigger::WeaponDrawn => self.act(Deed::FinishWeapon { is_out: true }),
            Trigger::WeaponSheathed => self.act(Deed::FinishWeapon { is_out: false }),
            Trigger::CameraOverrideStart => self.override_camera(true),
            Trigger::CameraOverrideStop => self.override_camera(false),
            Trigger::AnticipateAttack => self.announce_strike(payload),
            Trigger::StaggerStop => self.posture.is_staggered = false,
            Trigger::Sit => self.sit(),
            Trigger::Sleep => self.sleep(),
            Trigger::PlayerSits => self.sit_as_player(),
            Trigger::PlayerSleeps => self.sleep_as_player(),
            Trigger::PlayerLeavesFurniture => self.leave_as_player(),
            Trigger::Kill => self.be_killed(),
            Trigger::TakeOff => self.act(Deed::Fly(Flight::TakingOff)),
            Trigger::Cruise => self.act(Deed::Fly(Flight::Cruising)),
            Trigger::Hover => self.act(Deed::Fly(Flight::Hovering)),
            Trigger::Land => self.act(Deed::Fly(Flight::Landing)),
            Trigger::Perch => self.act(Deed::Fly(Flight::Perching)),
            Trigger::Landed => self.act(Deed::Fly(Flight::None)),
            Trigger::LandingEnds => self.act(Deed::HoldDeath(false)),
            Trigger::FlightAction => self.begin_flight_action(),
            Trigger::FlightActionBegins => self.act(Deed::BeginFlightAction),
            Trigger::FlightActionEnds => self.act(Deed::TouchAsGrabber(false)),
            Trigger::Grab => self.grab(payload, true),
            Trigger::LetGo => self.grab(payload, false),
            Trigger::CrashLand => self.crash(),
            Trigger::HeadTrackingOn => self.posture.tracks_with_head = true,
            Trigger::HeadTrackingOff => self.act(Deed::ForgetLookTarget),
            Trigger::BowDrawn => self.set_bow(payload, AttackState::BowDrawn),
            Trigger::BowRelease => self.set_bow(payload, AttackState::BowReleasing),
            Trigger::ArrowAttach => self.attach_arrow(payload),
            Trigger::ArrowDetach => self.detach_arrow(payload),
            Trigger::BowZoomStart => self.zoom_bow(payload),
            Trigger::BowZoomStop => self.end_bow_zoom(),
            Trigger::InterruptCast => self.act(Deed::InterruptCast { refunds: !self.posture.is_staggered }),
            Trigger::SummonEnds => self.act(Deed::ObeySummoner),
            Trigger::PickNewIdle => self.pick_idle(),
            Trigger::DeathStop => self.act(Deed::FinishDying),
            Trigger::ActivationDone => self.open_door(),
            Trigger::StopMountCamera => self.stop_riding(),
            Trigger::KillMoveStart | Trigger::IdleDialogueLock => {}
            Trigger::KillMoveEnd => self.act(Deed::EndKillMove),
            Trigger::PairedStop => self.stop_pairing(),
            Trigger::CameraShake => self.shake_camera(payload),
            Trigger::DeathEmote => self.act_if_thinking(Deed::CryDying),
            Trigger::MotionDriven => self.move_by(Mover::Steps),
            Trigger::AnimationDriven => self.move_by(Mover::Animation),
            Trigger::AllowRotation => self.move_by(Mover::AnimationWithTurning),
            Trigger::AddRagdoll => self.add_ragdoll(),
            Trigger::RemoveRagdoll => self.remove_ragdoll(),
            Trigger::TurnLimp => self.turn_limp(),
            Trigger::GetUpStart => self.begin_to_get_up(),
            Trigger::GetUpEnd => self.finish_getting_up(),
            Trigger::RagdollAndGetUp => self.get_up_after_ragdoll(payload),
            Trigger::MountEnd => self.end_mounting(),
            Trigger::EnableBumper => self.act(Deed::SetBumper(true)),
            Trigger::DisableBumper => self.act(Deed::SetBumper(false)),
            Trigger::EnableCollision => self.act(Deed::SetCollision(true)),
            Trigger::DisableCollision => self.act(Deed::SetCollision(false)),
            Trigger::StartFloating => self.act(Deed::Float(true)),
            Trigger::StopFloating => self.act(Deed::Float(false)),
            Trigger::LoadObject => self.act_on_object(payload, Deed::LoadObject),
            Trigger::DrawObject => self.act_on_object(payload, Deed::DrawObject),
            Trigger::EnablePitch => self.allow_pitch(true),
            Trigger::DisablePitch => self.allow_pitch(false),
            Trigger::Jump => self.jump(),
            Trigger::IdleDialogueUnlock => self.repeat_idle(),
            Trigger::AnimatedCameraStart => {
                self.act(Deed::AnimateCamera { name: Name::new(payload), from_here: false })
            }
            Trigger::AnimatedCameraDeltaStart => {
                self.act(Deed::AnimateCamera { name: Name::new(payload), from_here: true })
            }
            Trigger::AnimatedCameraEnd => self.act(Deed::EndCameraAnimation),
            Trigger::AttachToFurniture => self.attach_to_furniture(payload),
            Trigger::DetachFromFurniture => self.act(Deed::Detach),
            Trigger::PitchOverrideStart => self.override_pitch(true),
            Trigger::PitchOverrideEnd => self.override_pitch(false),
            Trigger::ZeroPitch => self.act(Deed::LevelCamera),
            Trigger::WeaponFire => self.fire(payload),
            Trigger::ReloadState => self.change_reload(payload),
            Trigger::ReloadComplete => self.reload(payload),
            Trigger::SightedState => self.change_sights(payload),
            Trigger::PlayerSightedState => self.change_players_sights(payload),
            Trigger::AttackState => self.change_attack(payload, EquipIndex(self.body.weapon_slot)),
            Trigger::AttackState0 => self.change_attack(payload, EquipIndex(0)),
            Trigger::AttackState1 => self.change_attack(payload, EquipIndex(1)),
            Trigger::AttackState2 => self.change_attack(payload, EquipIndex(2)),
            Trigger::AttackState3 => self.change_attack(payload, EquipIndex(3)),
            Trigger::AttackState4 => self.change_attack(payload, EquipIndex(4)),
            Trigger::RelaxedState => self.change_gun(payload, Gun::Relaxed),
            Trigger::AlertState => self.change_gun(payload, Gun::Alert),
            Trigger::ReadyState => self.change_gun(payload, Gun::Ready),
            Trigger::GunDownState => self.change_gun(payload, Gun::Down),
            Trigger::SneakState => self.change_sneaking(payload),
            Trigger::PlayerSneakState => self.change_players_sneaking(payload),
            Trigger::LoopingActivate => self.go_on_activating(),
            Trigger::TurnToLookOn => self.posture.turns_to_look = true,
            Trigger::TurnToLookOff => self.posture.turns_to_look = false,
            Trigger::PerformActivation => self.act_if_thinking(Deed::AllowActivation),
            Trigger::AttachReference => self.take_fetched(),
            Trigger::PipboyBoot => self.act(Deed::ShowPipboyBoot),
            Trigger::HolotapeLoaded => self.act(Deed::PlayHolotape),
            Trigger::FadeAwakeSound => self.fade_awake_sound(payload),
            Trigger::StopAwakeSound => self.act(Deed::AwakeSound(AwakeSound::Stop)),
            Trigger::PauseAwakeSound => self.act(Deed::AwakeSound(AwakeSound::Pause)),
            Trigger::ResumeAwakeSound => self.act(Deed::AwakeSound(AwakeSound::Resume)),
            Trigger::PairedAttackLine => self.say_paired_attack(),
            Trigger::WeaponAttach => self.attach_weapon(payload),
            Trigger::WeaponDetach => self.detach_weapon(payload),
            Trigger::StartVoice => self.act_if_thinking(Deed::StartVoice),
            Trigger::EjectShell => self.eject_shell(payload),
            Trigger::SandmanKill => self.act_if_thinking(Deed::KillSleeper),
            Trigger::Knockdown => self.be_knocked_down(),
            Trigger::KnockdownTarget => self.knock_down_opponent(),
            Trigger::HoldDeath => self.hold_death(payload),
            Trigger::EarlyExit => self.act(Deed::AllowEarlyExit),
            Trigger::DoNotInterrupt => self.switch_interruptible(),
            Trigger::FastEquipSound => self.play_fast_equip(),
            Trigger::DesyncInteraction => self.act(Deed::LeaveInteraction),
            Trigger::UpdateSighted => self.update_sights(),

            // These say themselves whether they answered the event.
            Trigger::ReleaseLeft => return self.release(Channel::Left),
            Trigger::ReleaseRight => return self.release(Channel::Right),
            Trigger::ReleaseVoice => return self.release_shout(),
            Trigger::ChargeLeft => return self.charge(Channel::Left),
            Trigger::ChargeRight => return self.charge(Channel::Right),
            Trigger::ChargeVoice => return self.charge_shout(),
            Trigger::HitFrame => return self.hit(payload),
            Trigger::LeaveSeat => return self.leave_seat(),
            Trigger::LeaveBed => return self.leave_bed(),
            Trigger::PlayerUsesTerminal => return self.use_terminal(),
            Trigger::ReevaluateGraph => return self.others.animate(Animation::Base),
            Trigger::UncullBone => return self.others.hide_bone(self.body.key.into(), Name::new(payload), false),
            Trigger::CullFurnitureBone => return self.hide_furniture_bone(payload, true),
            Trigger::UncullFurnitureBone => return self.hide_furniture_bone(payload, false),
            Trigger::CullWeapons => return self.hide_weapons(true),
            Trigger::UncullWeapons => return self.hide_weapons(false),
            Trigger::IdleFlavor => return self.make_gesture(payload),
            Trigger::FaceEmotion => return self.show_feeling(),
            Trigger::UseStimpak => return self.use_stimpak(),
            Trigger::UseStealthBoy => return self.use_stealth_boy(),
        }
        true
    }

    /// Lets others do one thing.
    fn act(&mut self, deed: Deed) {
        self.others.act(deed);
    }

    /// The same, but only for those who think.
    fn act_if_thinking(&mut self, deed: Deed) {
        if self.thinks() {
            self.act(deed);
        }
    }

    /// Whether they think.
    fn thinks(&self) -> bool {
        self.body.attention.is_some()
    }

    /// Whether the game looks at them closely enough that all that belongs to furniture follows.
    fn is_near(&self) -> bool {
        matches!(self.body.attention, Some(Attention::High | Attention::MiddleHigh))
    }
}
