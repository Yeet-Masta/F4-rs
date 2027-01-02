//! What somebody notices, says and means to do, for those who are close to the player.

use f4_forms::FormId;

use super::{
    Timer,
    notice::{Knowledge, Noise},
    talk::{ChosenLine, QueuedTalk},
};
use crate::{
    actor::movement::{body::Body, path::AvoidedPlace},
    fields::{LongList, Measured, Text, fields},
};

fields! {
    /// What somebody notices, says and means to do, in the order of the file. Times are in seconds.
    pub struct Close {
        /// How they greet others, and until when.
        pub greetings: Greetings,
        /// Whether their weapon is drawn because something alarmed them.
        pub weapon_is_drawn_alert: bool,
        /// Where the weapon in the right hand was in the last frame.
        pub right_weapon_place: [f32; 3],
        /// Where the weapon in the left hand was.
        pub left_weapon_place: [f32; 3],
        /// Whether they appear or go, by the numbers of the original.
        pub fade_state: u32,
        /// How much one sees of them meanwhile.
        pub fade_alpha: f32,
        /// How long their breath lasts.
        pub breath_seconds: f32,
        /// Until they speak again.
        pub talk_seconds: f32,
        /// When a package ends that a script gave them, in hours since the game began.
        pub script_package_end: f32,
        /// How they go on with what they do.
        pub business: Business,
        /// Whom and what they look at, go to and speak with.
        pub targets: Targets,
        /// A line with which they greet somebody.
        pub greeting: Option<ChosenLine>,
        /// Places that they avoid.
        ///
        /// The original writes 0 as their number, so after saving somebody who has some it cannot read the rest.
        pub avoided_places: Vec<AvoidedPlace>,
        /// The last thing that they did and others can notice.
        pub noise: Option<Noise>,
        /// The version of the layout of the next field.
        pub body_layout: u8,
        /// How their body moves, if they have one.
        pub body: Measured<Body>,
        /// Whether they cast with both hands.
        pub casts_with_both_hands: bool,
        /// What they are asked to say.
        pub queued_talks: Vec<QueuedTalk>,
        /// What they know of others.
        pub knowledge: Vec<Knowledge>,
        /// How their voice and what comes back by itself are doing.
        pub recovery: Recovery,
        /// Whether somebody bumped into them, by the numbers of the original.
        pub bump: u32,
        /// The moment of that.
        pub bumped_at: f32,
        /// The moment at which they react to it.
        pub bump_reaction_at: f32,
        /// A package that somebody commands them to do.
        pub commanded_package: FormId,
        /// The last door to the outside that they used.
        pub last_outer_door: FormId,
        /// The event with which their blow began, or nothing.
        pub attack_event: Text,
        /// Their idles, if the game saves animations of them.
        pub idles: Option<Idles>,
        /// How they are. Each of them is on its own.
        pub condition: CloseCondition,
        /// Until they look for others again.
        pub detection_timer: Timer,
        /// What they talk about, and whether.
        pub talk: TalkState,
        /// How much light falls on them.
        pub light_level: f32,
        /// The moment when that was found out.
        pub light_level_at: f32,
        /// Whether they begin with those who come too near.
        pub starts_aggression: bool,
        /// Whether their procedure puts something on.
        pub procedure_equips: bool,
        /// Until the state of their gun is looked at again.
        pub gun_timer: Timer,
        /// The moment when it changed.
        pub gun_changed_at: f32,
        /// How many shots they fired since the last tracer.
        pub shots_since_tracer: u8,
        /// How they moved in the last frame.
        pub motion: LastMotion,
        /// The actor value of the limb that was crippled last.
        pub last_crippled: FormId,
        /// How their voice sounds.
        pub voice_output: FormId,
        /// What they are commanded to do.
        pub command: Command,
    }

    /// How somebody greets others, and until when they do what.
    pub struct Greetings {
        /// Whether they greet somebody.
        pub is_greeting: bool,
        /// Whether they go on with their package while they speak with the player.
        pub goes_on_for_player: bool,
        /// Whether an animation for using something plays.
        pub plays_activation: bool,
        /// How well they noticed the player last.
        pub last_detection: i16,
        /// Until they choose a package again.
        pub package_seconds: f32,
        /// Until they make a sound.
        pub sound_seconds: f32,
        /// Until they greet somebody.
        pub greeting_seconds: f32,
        /// Until they play an idle.
        pub idle_seconds: f32,
        /// Until they look whom they can greet.
        pub look_for_greeting_seconds: f32,
        /// Until they no longer are aware of the player.
        pub aware_of_player_seconds: f32,
        /// Until they go through those whom they noticed.
        pub noticed_list_seconds: f32,
        /// Until they use an item.
        pub item_seconds: f32,
        /// Until they chat.
        pub chatter_seconds: f32,
    }

    /// How somebody goes on with what they do.
    pub struct Business {
        /// Whether they stop.
        pub stops: bool,
        /// How many guards are after them.
        pub pursuing_guards: i32,
        /// Whether they took off armor to swim.
        pub took_off_armor_to_swim: bool,
        /// Until they put it on again.
        pub armor_seconds: f32,
        /// Whether they have to turn.
        pub must_turn: bool,
        /// How much better or worse others notice them.
        pub detection_modifier: f32,
        /// For how long.
        pub detection_modifier_seconds: f32,
        /// Whether they look for a dead person to speak about.
        pub checks_for_dead: bool,
        /// How far they are in the movement of their lips.
        pub lip_seconds: f32,
        /// Until they go on after something was in the way.
        pub delay_seconds: f32,
        /// How far they have come, in game units.
        pub distance_moved: f32,
        /// How long they have been turning.
        pub turn_seconds: f32,
        /// To which side they turned last, by the numbers of the original.
        pub last_turn: u8,
        /// In which direction, by the numbers of the original.
        pub last_turn_direction: u8,
        /// Until they look again for what they want to get.
        pub acquire_seconds: f32,
        /// Until they raise their voice again.
        pub voice_seconds: f32,
        /// The direction of their turn twice more. The original writes it in place of something else.
        pub last_turn_direction_again: [u8; 2],
        /// Which part of those around them they look at next.
        pub detection_counter: u32,
        /// Until they take something back.
        pub take_back_seconds: f32,
        /// Whether they greet somebody because of a command to say something.
        pub greets_to_say: bool,
        /// How much one sees of them at most.
        pub most_alpha: f32,
        /// Until they look whether they can speak with somebody.
        pub check_talk_seconds: f32,
        /// Until they look at something else.
        pub look_seconds: f32,
        /// How far their tail was up or down in the last frame.
        pub last_tail_pitch: f32,
        /// Whether they placed an explosive on somebody.
        pub planted_explosive: bool,
        /// Whether they come near a door that opens by itself.
        pub approaches_door: bool,
        /// Whether they were arrested.
        pub is_arrested: bool,
        /// How long they wait to avoid somebody.
        pub avoid_seconds: f32,
        /// Whether they hide.
        pub is_hiding: bool,
        /// Whether they say something because of a command.
        pub is_saying: bool,
        /// Until they forget with whom they spoke.
        pub forget_talks_seconds: f32,
        /// Something that the original never writes as on.
        pub unused: bool,
        /// Whether their lips move.
        pub moves_lips: bool,
    }

    /// Whom and what somebody looks at, goes to and speaks with.
    pub struct Targets {
        /// Whom they greet.
        pub greeted: FormId,
        /// Through what they come or go.
        pub faded_by: FormId,
        /// Their last target.
        pub last: FormId,
        /// With whom they speak.
        pub partner: FormId,
        /// The idle that they are to play.
        pub next_idle: FormId,
        /// To whom or what they play it.
        pub idle_target: FormId,
        /// What they look at on their path.
        pub path_target: FormId,
        /// What they look at, by reason.
        pub looked_at: [LookTarget; 6],
    }

    /// Something that somebody looks at for one reason.
    #[derive(Copy, Default)]
    pub struct LookTarget {
        /// What.
        pub target: FormId,
        /// Whether the reason counts.
        pub is_on: bool,
    }

    /// How the voice of somebody and what comes back by itself are doing. Times are in seconds.
    pub struct Recovery {
        /// What their voice does, by the numbers of the original.
        pub voice_state: u32,
        /// The shout that they use, which an older game has.
        pub shout: FormId,
        /// Which part of it, by the numbers of the original.
        pub shout_variation: u32,
        /// How long they have used their voice.
        pub voice_used: f32,
        /// How long it takes until they can use it again.
        pub voice_recovery: f32,
        /// Until health comes back.
        pub health_delay: f32,
        /// Until limbs heal.
        pub condition_delay: f32,
        /// Until stamina comes back.
        pub stamina_delay: f32,
        /// Until action points come back.
        pub action_point_delay: f32,
        /// Until radiation goes away.
        pub radiation_delay: f32,
        /// Whether somebody has to end the sound of the shout.
        pub must_end_shout: bool,
        /// Until others may speak, as only one does.
        pub exclusive_seconds: f32,
    }

    /// Idles of somebody that the game itself cannot find again.
    pub struct Idles {
        /// Whether they look for a new idle.
        pub needs_idle: bool,
        /// The project of the files that were loaded for idles.
        pub project: Text,
        /// The files.
        pub files: LongList<Text>,
        /// Behaviors that are in use although nothing needs them any more.
        pub released: LongList<Behavior>,
        /// Behaviors that are loaded and will be replaced.
        pub replaced: LongList<ReplacedBehavior>,
    }

    /// A behavior of somebody, with where its animations come from.
    pub struct Behavior {
        /// The file of the behavior.
        pub graph: Text,
        /// The folders of its animations, the first one that counts first.
        pub folders: LongList<Text>,
        /// Whether it is for the view from the player's eyes.
        pub is_first_person: bool,
    }

    /// A behavior that will be replaced.
    pub struct ReplacedBehavior {
        /// What it is for, by the numbers of the original.
        pub role: u32,
        /// The behavior.
        pub behavior: Behavior,
    }

    /// What is true of somebody close to the player.
    pub struct CloseCondition {
        /// Whether they say their last words.
        pub says_last_words: bool,
        /// Whether their fists are up.
        pub has_fists_up: bool,
        /// Whether the values for moving of their animation stay as they are.
        pub freezes_locomotion: bool,
        /// Whether events for moving are held back from their animation.
        pub freezes_locomotion_events: bool,
        /// Whether their animation let them turn in the last frame.
        pub animation_allowed_turning: bool,
        /// Whether their animation moved them in the last frame.
        pub animation_moved: bool,
        /// How long they have been dying, in seconds.
        pub dying_seconds: f32,
        /// Whether they use a door.
        pub uses_door: bool,
        /// Whether somebody gives them commands.
        pub takes_commands: bool,
        /// The number of an event of chance, by the numbers of the original.
        pub random_event: u32,
        /// Whom they bring back to life.
        pub reanimated: FormId,
        /// With which magic.
        pub reanimating_magic: FormId,
    }

    /// What somebody talks about, and whether.
    pub struct TalkState {
        /// Whether they began a conversation.
        pub has_begun: bool,
        /// Whether an idle could not be stopped.
        pub could_not_stop_idle: bool,
        /// The topic for using them.
        pub activation_topic: FormId,
        /// Whether they have to greet somebody.
        pub must_greet: bool,
        /// Whether somebody uses them next.
        pub is_used_next: bool,
    }

    /// How somebody moved in the last frame.
    pub struct LastMotion {
        /// How fast they went, in game units per second.
        pub speed: f32,
        /// In which direction, as an angle around each axis.
        pub direction: [f32; 3],
        /// How fast they turned around each axis.
        pub turn_speed: [f32; 3],
        /// Their velocity.
        pub velocity: [f32; 3],
        /// How fast they turned.
        pub angular_velocity: [f32; 3],
    }

    /// What somebody is commanded to do.
    pub struct Command {
        /// Whether they do it.
        pub is_done: bool,
        /// What they have to bring.
        pub retrieved: FormId,
        /// What kind of command it is, by the numbers of the original.
        pub kind: u32,
        /// Whether a line with an animation of its own began.
        pub animated_line_began: bool,
        /// Until they no longer wait for it, in seconds.
        pub animated_line_seconds: f32,
        /// Whether they are commanded in a settlement.
        pub is_in_settlement: bool,
        /// Until they try an idle for talking again, in seconds.
        pub talk_idle_seconds: f32,
        /// How often they tried to speak.
        pub talk_tries: u16,
        /// Whether something is put on that they cannot refuse.
        pub is_forced_to_equip: bool,
        /// Whether that line plays.
        pub animated_line_plays: bool,
        /// Who waits for them to speak.
        pub next_partner: FormId,
        /// Whether nothing may interrupt their animation.
        pub animation_goes_on: bool,
        /// Whether their talk will be interrupted.
        pub talk_is_interrupted: bool,
        /// Whether that line failed.
        pub animated_line_failed: bool,
        /// Whether something waits to be put on.
        pub waits_for_item: bool,
    }
}
