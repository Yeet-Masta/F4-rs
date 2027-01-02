//! What others have to give so that a person can do any procedure.
//!
//! [`World`] knows everything around the person, and does not change while they do a procedure. What is true of the person
//! themselves is in [`Facts`]. Most of what they do is a [`Deed`]. The rest are questions, and deeds with an answer that
//! matters at once, by what they are about: [`Mind`], [`Legs`], [`Seats`], [`Hands`], [`Magic`] and [`Speech`].

use f4_core::{formulas::activities::Wandering, random::Random};
use f4_forms::{
    Any, Forms, Link, faction::Faction, furnishing::IdleMarker, idle::Idle, keyword::Action as ActionRecord,
};
use f4_navigation::{Path, PathPoint, follow::track::Mark, walk::Body};
use f4_world::{ReferenceKey, furniture::Place, time::Clock};
use glam::Vec3;

use super::{
    deeds::{Deed, Warp},
    journey::Journey,
};
use crate::{
    conversation::steps::{SayStep, SeekTalk, TalkStep, orders::SayOrders},
    detection::{Awareness, BodyPart},
    life::{Flight, Gun, Interacting, Movement, Weapon},
    packages::{
        choose::Closeness,
        places::{Area, Kind, Nearness},
        rules::{flags::Manner, objects::ObjectKind},
        tree::{
            Outcome,
            guard::{
                flee::{Doorway, Panic},
                stay_away::Margin,
                suspicion::Strangers,
                watch::Vigilance,
            },
            live::{Animation, FoundPath, Habits as Pastimes, Posture, Purpose},
            use_object::{
                activation::{Habits, Thing, WayIn},
                aiming::Aim,
                attention::Facing,
                doors::{Guest, LastLook, Notice, Room},
                idles::CannotAct,
                magic::{CastProblem, Grip, Hand, Progress},
                search::{Candidate, Item},
                weapon::{Action, AttackStep, Blow, Handling, Held, Slot},
            },
            walk::{
                escort::EscortSettings,
                follow::{FollowSettings, InWater, LeadingPerson},
                order::{OnWay, WayKey, Where},
                patrol::{PatrolSettings, Post},
                travel::TravelSettings,
                wander::{Search, WanderSettings},
                warp::Patience,
            },
        },
    },
};

/// All settings that decide how people do procedures.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// How near is near, for places.
    pub nearness: Nearness,
    /// How people travel.
    pub travel: TravelSettings,
    /// How they follow.
    pub follow: FollowSettings,
    /// How they escort others.
    pub escort: EscortSettings,
    /// How they patrol.
    pub patrol: PatrolSettings,
    /// How they wander.
    pub wander: WanderSettings,
    /// How long they pause while they wander.
    pub pauses: Wandering,
    /// How they spend time.
    pub pastimes: Pastimes,
    /// How near they come to use something.
    pub using: Habits,
    /// When they see somebody before they lock doors.
    pub last_look: LastLook,
    /// How exactly they turn to what they look at.
    pub facing: Facing,
    /// How exactly they aim.
    pub aim: Aim,
    /// How they handle weapons.
    pub handling: Handling,
    /// How they flee.
    pub panic: Panic,
    /// How they stay away.
    pub margin: Margin,
    /// How guards watch.
    pub vigilance: Vigilance,
}

/// What is true of a person now.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    // How the game looks at them, and the time.
    /// How closely the game looks at them. Nothing if it does not think for them at all.
    pub closeness: Option<Closeness>,
    /// The time on the clock of the AI, in seconds. It stands still while the game is paused.
    pub now: f32,
    /// The same clock for what they know of others.
    pub clock: Clock,
    /// The hour of the day.
    pub hour: f32,
    /// How many midnights have passed since the game began.
    pub day: u32,
    /// For how many seconds of the game the player sleeps or waits. 0 if they do not.
    pub player_sleeps: u32,
    /// How many seconds it is since the game has last looked after them. This matters far away from the player.
    pub seconds_since: f32,

    // Who they are.
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they are a child.
    pub is_child: bool,
    /// Whether their race never moves.
    pub is_immobile: bool,
    /// Whether their race flies, and does not only walk.
    pub has_wings: bool,
    /// Whether they float in the water or the air.
    pub floats: bool,
    /// How high above the ground they float.
    pub float_height: f32,
    /// In which water they can be.
    pub water: InWater,
    /// Whether they are a dog, or somebody else who fetches things with the mouth.
    pub fetches: bool,
    /// Whether their race cannot open doors.
    pub cannot_open_doors: bool,
    /// Whether the game keeps them wherever they are.
    pub is_persistent: bool,
    /// How much energy they have, as their record says it.
    pub energy: u8,
    /// Whether they stay off roads.
    pub avoids_roads: bool,

    // Where and how they are.
    /// Where they are.
    pub place: Where,
    /// How they stand and move. Who rides counts as one with what they ride, also for the next ones.
    pub body: Body,
    /// How much room there is around them.
    pub room: f32,
    /// How much room they need on a way.
    pub path_radius: f32,
    /// How much room they need to walk, as a radius in game units.
    pub body_radius: f32,
    /// How many times as large as usual they are.
    pub scale: f32,
    /// How they move.
    pub movement: Movement,
    /// The pace that belongs to that, where 1 is walking and 2 is running.
    pub pace: f32,
    /// Whether they really get ahead.
    pub is_moving: bool,
    /// Whether they stop right now.
    pub is_stopping: bool,
    /// How fast they get faster, as a part of their running speed per second.
    pub acceleration: f32,
    /// How far they still get if they stop now.
    pub stop_distance: f32,
    /// Whether they can run.
    pub can_run: bool,
    /// Whether a script wants them to run.
    pub must_run: bool,
    /// Whether they carry too much to run.
    pub is_overburdened: bool,
    /// Whether anything keeps them from moving.
    pub can_move: bool,
    /// Whether they turn already, as somebody has asked for it.
    pub is_turning: bool,
    /// Whether an animation moves them.
    pub is_animated: bool,
    /// Whether they sneak now. Nobody does who rides, or who swims without power armor.
    pub is_sneaking: bool,
    /// Whether they are in water, and live only there.
    pub is_bound_to_water: bool,
    /// Whether and how they fly.
    pub flight: Flight,
    /// Whether they can fly now: nothing forbids it, and their wings are not hurt.
    pub can_fly: bool,
    /// Whether they are paralyzed.
    pub is_paralyzed: bool,
    /// Whether they are deleted.
    pub is_deleted: bool,
    /// Whether they have a model. Without one, nobody sees them.
    pub has_model: bool,
    /// Whether they attack, cast, recoil, or play an animation that should not end.
    pub is_busy: bool,

    // Furniture and power armor.
    /// How far they are in sitting or lying down.
    pub posture: Posture,
    /// Whether they are on furniture, or on the way to it. Mounts do not count.
    pub is_resting: bool,
    /// Whether an animation is about to lead them into furniture, and how.
    pub interacting: Interacting,
    /// The furniture that they use, or are on the way to.
    pub furniture: Option<ReferenceKey>,
    /// The furniture that they are in.
    pub occupied_furniture: Option<ReferenceKey>,
    /// Which place of their furniture they want. Nothing if they did not choose one.
    pub place_in_furniture: Option<u32>,
    /// Whether they sit on a mount.
    pub is_mounted: bool,
    /// Whether they sit there behind somebody else.
    pub is_passenger: bool,
    /// Whether they wear power armor.
    pub wears_power_armor: bool,
    /// Whether something that they wear does not let them out of power armor.
    pub is_locked_in_armor: bool,

    // What they do and have in mind.
    /// Whether they are in a fight.
    pub is_in_combat: bool,
    /// Whether they take part in it, and not only because of a package.
    pub is_fighting: bool,
    /// Whether they follow the player.
    pub follows_player: bool,
    /// Whether they speak, or want to greet somebody.
    pub is_talking: bool,
    /// Whether they look at anything special.
    pub looks_at_something: bool,
    /// Where they remember what they go to.
    pub remembered: Option<Vec3>,
    /// Whether their package has said where they spend time.
    pub has_area: bool,
    /// Whether they count as a guard who suspects the player.
    pub suspects_player: bool,
    /// Whether the player has sent them.
    pub has_command: bool,
    /// The idle that they play now.
    pub idle: Option<Link<Idle>>,
    /// Whether it is time for another one.
    pub wants_new_idle: bool,
    /// Whether their package has animations for when they stand.
    pub has_idles: bool,
    /// Whether they eat now.
    pub is_eating: bool,
    /// Where their weapon is, or their hands if they have none.
    pub weapon: Weapon,
}

/// Everything around the person.
pub trait World: Strangers {
    /// All forms.
    fn forms(&self) -> &Forms;
    /// What is known of something that somebody can use, if it is still there.
    fn thing(&self, reference: ReferenceKey) -> Option<Thing>;
    /// How far somebody is in sitting or lying down.
    fn posture(&self, who: ReferenceKey) -> Posture;
    /// Whether somebody is on furniture, or on the way to it. Mounts do not count.
    fn is_resting(&self, who: ReferenceKey) -> bool;
    /// Whether somebody is in a fight.
    fn is_in_combat(&self, who: ReferenceKey) -> bool;
    /// Whether an animation is about to lead somebody into furniture.
    fn is_entering_furniture(&self, who: ReferenceKey) -> bool;
    /// How much room there is around somebody or something.
    fn room_around(&self, reference: ReferenceKey) -> f32;
    /// Who leads others, as a person. Nothing for things.
    fn leading(&self, leader: ReferenceKey, follower: ReferenceKey) -> Option<LeadingPerson>;
    /// Whether somebody already follows another one because of a package that the game has made for that.
    fn follows_escort(&self, who: ReferenceKey, leader: ReferenceKey) -> bool;
    /// Whether others have to leave the cell in which somebody is.
    fn is_cell_private(&self, who: ReferenceKey) -> bool;
    /// Whether a marker is one for those who fly.
    fn is_sky_marker(&self, reference: ReferenceKey) -> bool;
    /// What a point of a patrol is, if it is still there.
    fn post(&self, point: ReferenceKey) -> Option<Post>;
    /// What is inside of a reference, or what somebody has, in its order.
    fn items(&self, reference: ReferenceKey) -> Vec<Item>;
    /// How many of an object are inside of a reference.
    fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32;
    /// Who is near enough for the game to have them loaded, if they live and are not disabled.
    fn people(&self) -> Vec<ReferenceKey>;
    /// All references that are loaded and in the radius around the middle of an area, in the order of their cells.
    fn references_in(&self, area: &Area) -> Vec<ReferenceKey>;
    /// All furniture or idle markers that are loaded and around a position, in the order of the cells.
    fn objects_near(&self, position: Vec3, radius: f32, kind: Kind) -> Vec<ReferenceKey>;
    /// The doors to other places around a position, in the order in which the game has them. Doors that only exist in part
    /// are left out, and so is what marks a prison.
    fn doors_near(&self, position: Vec3, reach: f32, who: ReferenceKey) -> Vec<Doorway>;
    /// Whether an object is locked.
    fn is_locked(&self, object: ReferenceKey) -> bool;
    /// What some furniture is for. Nothing if it has no places.
    fn purpose(&self, furniture: ReferenceKey) -> Option<Purpose>;
    /// The record of an idle marker.
    fn idle_marker(&self, object: ReferenceKey) -> Option<&IdleMarker>;
    /// The room that an area is in. Nothing if it is outdoors.
    fn room(&self, area: &Area) -> Option<Room>;
    /// How high the water is at a position, by the person or wherever they want to go.
    fn water_height(&self, position: Vec3) -> f32;
    /// The factions in which somebody is.
    fn factions_of(&self, who: ReferenceKey) -> Vec<Link<Faction>>;
    /// The factions of whoever owns a thing: the one faction, or those of the person. Nothing if nobody does.
    fn factions_of_owner(&self, thing: ReferenceKey) -> Option<Vec<Link<Faction>>>;
    /// Whether the members of two factions are friends or allies.
    fn are_friends(&self, faction: Link<Faction>, other: Link<Faction>) -> bool;
    /// Whether an object is magic.
    fn is_magic(&self, object: Link<Any>) -> bool;
    /// Whether an object is something that one can have, such as a weapon.
    fn is_item(&self, object: Link<Any>) -> bool;
    /// Whether a menu is open that stops the game, such as the one that is shown while it loads.
    fn is_stopped(&self) -> bool;
    /// Whether the player is in a conversation that nobody should disturb.
    fn is_player_talking(&self) -> bool;
    /// Whether so much happens around the player that nobody looks for anything.
    fn is_busy(&self) -> bool;
    /// What people eat who have nothing particular in mind: a food or a list. It is a default object of the game,
    /// `EatPackageDefaultFood`.
    fn usual_food(&self) -> Option<Link<Any>>;
}

/// What somebody does a procedure with, as a whole.
pub trait Somebody: Mind + Legs + Seats + Hands + Magic + Speech {}

impl<P: Mind + Legs + Seats + Hands + Magic + Speech> Somebody for P {}

/// What somebody knows, what they think of others, and what they do.
pub trait Mind {
    /// How they behave now.
    fn manner(&self) -> &Manner;
    /// The same, as steps change it.
    fn manner_mut(&mut self) -> &mut Manner;
    /// What is true of them now.
    fn facts(&self) -> Facts;
    /// The best food that they have.
    fn best_food(&self) -> Option<Link<Any>>;
    /// Whether they were loaded from a save, and not made anew.
    fn is_restored(&self) -> bool;
    /// Decides what comes by chance.
    fn random(&mut self) -> &mut Random;
    /// Does one thing that needs no answer.
    fn act(&mut self, deed: Deed);

    /// Everybody of whom they know, in the order in which they got to know them.
    fn known(&self) -> Vec<ReferenceKey>;
    /// Asks for a look at somebody, and gives what they know of them, if they know them at all.
    fn notice(&mut self, who: ReferenceKey) -> Option<Awareness>;
    /// The same for somebody in their room who has to leave before they lock the doors: how well they notice them.
    fn notice_guest(&mut self, who: ReferenceKey) -> Option<Notice>;
    /// What is known of somebody in their room, if they are still there.
    fn guest(&self, who: ReferenceKey) -> Option<Guest>;
    /// Whether they can see somebody, as far as detection knows it already.
    fn detects(&mut self, who: ReferenceKey) -> Option<bool>;
    /// Whether they can see somebody.
    fn sees(&mut self, who: ReferenceKey) -> bool;
    /// Whether they would attack somebody.
    fn would_attack(&self, who: ReferenceKey) -> bool;
    /// Whether they would fight somebody who attacks them.
    fn would_fight_back(&self, who: ReferenceKey) -> bool;
    /// Fights whoever attacks the leader, and says whether there is somebody.
    fn protect(&mut self, leader: ReferenceKey) -> bool;
    /// Whether somebody fights, or cannot move. Nobody flees to them then.
    fn is_no_refuge(&self, who: ReferenceKey) -> bool;
    /// Whether the player can be greeted by them now.
    fn can_greet_player(&self) -> bool;
    /// Whether the player can be woken, if they sleep.
    fn can_wake_player(&self) -> bool;

    /// Whether the player can be warned again by now.
    fn may_warn(&self) -> bool;
    /// Looks for something to say to somebody who has to leave, and whether there is anything.
    fn finds_warning(&mut self, leader: ReferenceKey) -> bool;
    /// Says it.
    fn warn(&mut self);
    /// The cell that they are in is not one any more that others have to leave.
    fn stop_to_warn(&mut self);
    /// Locks or unlocks all doors in the room of an area that they may use.
    fn turn_locks(&mut self, area: &Area, locks: bool);
    /// Tells somebody to leave the room of an area. From now on, everybody who is there is told to.
    fn warn_to_leave(&mut self, who: ReferenceKey, area: &Area);

    /// Whether they can look around in this frame. Only so many people do in each.
    fn may_look_around(&self) -> bool;
    /// Counts somebody who looks around in this frame.
    fn count_look(&mut self);
    /// What is known of something that they may take or use.
    fn candidate(&self, reference: ReferenceKey) -> Candidate;
    /// Whether they may use an object without stealing it. With `needs_owner`, only what belongs to somebody counts.
    fn may_use(&self, object: ReferenceKey, needs_owner: bool) -> bool;
    /// Whether they can use an activator or furniture: it stands upright, and its conditions are true for them.
    fn can_interact(&self, reference: ReferenceKey) -> bool;
    /// Whether a sandbox may offer an object to them. It does not if the object is ignored, if its data say that sandboxes
    /// ignore it, or if it is nothing for a child.
    fn is_offered(&self, object: ReferenceKey) -> bool;
    /// Plays the animation of using something. Returns whether there is one.
    fn play_use(&mut self, target: ReferenceKey) -> bool;
    /// Uses or takes something. Returns whether that was possible.
    fn activate(&mut self, target: ReferenceKey, object: Option<Link<Any>>, count: i32) -> bool;

    /// Which idles of a marker they can play now, in the order of its record.
    fn possible_idles(&self, marker: ReferenceKey) -> Vec<Link<Idle>>;
    /// Whether they can play any idle of a marker. Without idles, anybody can.
    fn has_idle_for(&self, marker: ReferenceKey) -> bool;
    /// Plays an idle, or any that fits if none is named. Returns whether it began.
    fn play(&mut self, idle: Option<Link<Idle>>) -> bool;
    /// Plays the animation of eating something. Returns whether there is one.
    fn play_eating(&mut self, food: Link<Any>) -> bool;
    /// Does an action. Returns the idle that was chosen for it, if it is known.
    ///
    /// # Errors
    ///
    /// If they cannot do it now.
    fn act_out(&mut self, action: Link<ActionRecord>) -> Result<Option<Link<Idle>>, CannotAct>;
    /// Where their head is, and its heading. Nothing if they have no model.
    fn head(&self) -> Option<(Vec3, f32)>;
    /// What a script or a scene wants them to look at, if their body follows their head.
    fn turns_to(&self) -> Option<Vec3>;
    /// How many seconds are left until they look for a door again while they flee. The original uses the time for it that
    /// somebody lies on the ground who cannot die.
    fn door_timer(&mut self) -> &mut f32;
}

/// How somebody gets somewhere.
pub trait Legs: Mind {
    /// The way that they go now, or wait for, whoever has asked for it.
    fn way(&self) -> Option<WayKey>;
    /// How far they are with it.
    fn on_way(&self) -> OnWay;
    /// Whether it is still good.
    fn is_way_valid(&self) -> bool;
    /// What was asked for a way. Nothing if it was not asked for with [`go`](Self::go), or is long gone.
    fn journey(&self, way: WayKey) -> Option<&Journey>;
    /// The same to change it. Who goes that way already has to follow the change.
    fn journey_mut(&mut self, way: WayKey) -> Option<&mut Journey>;
    /// Whether a way does not lead anywhere, as they only stop or turn for it. So it is without a way.
    fn is_only_turning(&self, way: Option<WayKey>) -> bool;
    /// Whether a way is only a [search](Self::search_place) for a place.
    fn is_place_search(&self, way: WayKey) -> bool;
    /// Where they go, if they know it.
    fn destination(&self) -> Option<Vec3>;

    /// Whether there may be another search for a way in this frame. If so, it counts as done.
    fn may_search(&mut self) -> bool;
    /// The same, but without counting.
    fn has_time_to_search(&mut self) -> bool;
    /// Counts a search for a way, whether it is allowed or not.
    fn count_search(&mut self);
    /// Asks for a way, and sets out for it. Returns whether that can be. The key is new in any case. With `again`, that is
    /// the way that changes, of which nothing is left.
    fn go(&mut self, journey: Journey, again: Option<WayKey>) -> (WayKey, bool);
    /// Looks for a way from where they will be in so many seconds, and takes it when it is found.
    fn go_soon(&mut self, journey: Journey, seconds: f32) -> (WayKey, bool);
    /// Takes the way from [`go_soon`](Self::go_soon), if it was found by now.
    fn take_late_way(&mut self);
    /// Goes to something that is far away from the player. Returns whether there is a way.
    fn go_far(&mut self, target: ReferenceKey) -> bool;
    /// Goes straight from point to point, and leaves out those that are gone. Nothing if that cannot be.
    fn go_straight(&mut self, points: &[ReferenceKey]) -> Option<WayKey>;
    /// Begins a search for a random place that they can get to, which takes the place of their way.
    fn search_place(&mut self, search: &Search) -> WayKey;
    /// The place that a search has found.
    fn found_place(&self, search: WayKey) -> Option<Vec3>;
    /// Turns to a heading, as exactly as `tolerance`, in radians. Returns whether they do.
    fn turn(&mut self, heading: f32, tolerance: f32) -> bool;

    /// Looks for a way while they are still on another one.
    fn look_for(&mut self, journey: Journey) -> WayKey;
    /// What came of a search: of this one, or of the next that is ready. Each answer is given once.
    fn answer(&mut self, search: Option<WayKey>) -> Option<(WayKey, Option<Found>)>;
    /// Goes another way from now on, which was found already. If `joins_at` is given, it is the place on the old way from
    /// which the new one leads.
    fn change_to(&mut self, journey: Journey, path: Option<Path>, joins_at: Option<Mark>) -> WayKey;

    /// Whether the way that they are on now was tried for long enough to say that it does not work.
    fn had_time(&self) -> bool;
    /// The points of the way that they are on.
    fn points(&self) -> &[PathPoint];
    /// At which place of their way they are.
    fn place_on_way(&self) -> Mark;
    /// The place on their way which is the closest to a position, and where the way leads from there.
    fn closest_on_way(&self, position: Vec3) -> Option<(Mark, Vec3)>;
    /// Where they will be on their way after so many units, and where it leads from there.
    fn after(&self, distance: f32) -> Option<(Vec3, Vec3)>;
    /// How much is left of their way, in game units.
    fn way_left(&self) -> Option<f32>;
    /// Where their way ends.
    fn way_end(&self) -> Option<Vec3>;
    /// How fast they are to go on their way, where 1 is walking and 2 is running. It is 0 if nobody has said it yet.
    fn way_pace(&self) -> f32;

    /// Whether they can go straight to a position in the same space.
    fn can_go_straight_to(&self, position: Vec3) -> bool;
    /// Whether there is a way to the other side of a door.
    fn can_get_behind(&self, door: ReferenceKey) -> bool;
    /// How long the way to a place is by what is known of cells that are not loaded, from somebody.
    fn rough_distance(&self, from: ReferenceKey, goal: Where) -> f32;
    /// How long the way to a reference is through doors, if there is one.
    fn distance_through_doors(&self, to: ReferenceKey) -> Option<f32>;
    /// Begins to measure how long the ways to a goal are, for them and for somebody else, who have to get so close. Both
    /// ways have to be wide enough for both. Nothing for `radius` stands for any distance.
    fn measure(&mut self, other: ReferenceKey, goal: Where, radius: Option<f32>);
    /// What was measured, once both are known: the own way first. Nothing stands for no way.
    fn measured(&mut self) -> Option<[Option<f32>; 2]>;

    /// How they move for an errand.
    fn movement_for(&self, errand: Errand) -> Movement;
    /// Gets on a horse, or down from it, if they do not ride as the package says. Says whether they are busy with that.
    fn mount(&mut self, rides: bool) -> bool;
    /// Is at a reference at once, with everybody who follows them. Says whether they are still there then.
    fn warp_to(&mut self, reference: ReferenceKey, kind: Warp) -> bool;
    /// Looks whether they have to be put beside the player, and does so. Says whether their way is lost.
    fn catch_up(&mut self, patience: &mut Patience) -> bool;
    /// How much further away from a leader they are because others follow as well, see
    /// [`behind_others`](crate::packages::tree::walk::follow::distance::behind_others).
    fn behind_others(&self, leader: ReferenceKey) -> f32;

    /// Notes that they go to a point of a patrol, so that it stays in the world.
    fn keep_post(&mut self, point: ReferenceKey);
    /// Whether they can use a point. Nobody else can have taken it. Those who are dead, tied up, unconscious, disabled or
    /// far away lose theirs.
    fn is_post_free(&mut self, point: ReferenceKey) -> bool;
    /// Takes a point for them, and says whether nobody else has it.
    fn take_post(&mut self, point: ReferenceKey) -> bool;
    /// Gives a point back, whoever has it.
    fn give_back_post(&mut self, point: ReferenceKey);
}

/// For what somebody moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Errand {
    /// They only travel. That is walking, but for those who fight or have to run.
    Travel,
    /// They go to something: they begin to run beyond the second limit, and to walk before the first. All are squares.
    Approach {
        /// How far away it is.
        distance: f32,
        /// The limits.
        limits: [f32; 2],
    },
}

/// What came of a search for a way.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The way.
    pub path: Path,
    /// Where it could begin, see [`FoundPath::starts`].
    pub starts: Vec<(Vec3, Option<f32>)>,
}

impl From<Found> for FoundPath {
    fn from(found: Found) -> Self {
        Self { points: found.path.points, starts: found.starts }
    }
}

/// How somebody gets into furniture and power armor.
pub trait Seats: Mind {
    /// Chooses a place in their furniture and the animation into it. With `standing`, it has to be one that begins while
    /// they stand. Returns whether there is one.
    fn choose_place(&mut self, standing: bool) -> bool;
    /// The animation into the place that they chose.
    fn way_in(&self) -> WayIn;
    /// From where they can get into the free places of some furniture.
    fn ways_in(&self, furniture: ReferenceKey) -> Vec<Place<Animation>>;
    /// The places of furniture that they can get out of, and so can be in.
    fn ways_out(&self, furniture: ReferenceKey) -> Vec<u32>;
    /// Who uses a place, or has reserved it if `counts_reserved` says so.
    fn user_of_place(&self, furniture: ReferenceKey, place: u32, counts_reserved: bool) -> Option<ReferenceKey>;
    /// The first place that they can have. Without `counts_reserved`, those count that others only have reserved.
    fn free_place(&self, furniture: ReferenceKey, counts_reserved: bool) -> Option<u32>;
    /// Uses the first place that nobody else uses, even if they have reserved it.
    fn use_free_place(&mut self, furniture: ReferenceKey) -> Option<u32>;
    /// Reserves a place for them, or frees it. Returns whether that was possible.
    fn reserve(&mut self, furniture: ReferenceKey, place: u32, is_reserved: bool) -> bool;
    /// Reserves the first place that they can have, and says which one it is.
    fn reserve_free(&mut self, furniture: ReferenceKey) -> Option<u32>;
    /// Whether they would fill furniture that several people use together.
    fn completes_group(&self, furniture: ReferenceKey) -> bool;
    /// Whether they have animations for some furniture, and nothing forbids them to use it.
    fn can_use(&self, furniture: ReferenceKey) -> bool;
    /// Whether people can use some furniture while they fight.
    fn is_for_fights(&self, furniture: ReferenceKey) -> bool;
    /// Whether somebody has a free place for them on their back, if they are a mount.
    fn can_mount(&self, mount: ReferenceKey) -> bool;
    /// Rides their horse at once.
    fn ride_at_once(&mut self);
    /// Whether there is room to get out of power armor.
    fn has_room_to_leave_armor(&self) -> bool;
    /// Whether they could use some furniture if they wore no power armor: there is an animation for that.
    fn could_use_without_armor(&self, furniture: Option<ReferenceKey>) -> bool;
}

/// What somebody does with weapons, and whom they aim at.
pub trait Hands: Mind {
    /// Turns to a part of a target with what they have in their hands. Returns whether they would hit it, if they have to
    /// be as exact as `tolerance`, in radians.
    fn aim_at(&mut self, target: ReferenceKey, part: Option<BodyPart>, tolerance: f32) -> bool;
    /// Lets them always sneak, or not any more.
    fn sneak(&mut self, sneaks: bool);
    /// Where they have the weapon that they use first.
    fn first_slot(&self) -> Slot;
    /// The weapon in a slot.
    fn in_slot(&self, slot: Slot) -> Option<Held>;
    /// All slots with a weapon.
    fn slots(&self) -> Vec<Slot>;
    /// The first object of a kind that they have with them.
    fn carried(&self, kind: ObjectKind) -> Option<Link<Any>>;
    /// Whether they have a weapon or ammunition with them: this object, or any of a kind.
    fn has(&self, object: Option<Link<Any>>, kind: ObjectKind) -> bool;
    /// Takes an object into the hands. Returns whether they can.
    fn equip(&mut self, object: Link<Any>) -> bool;
    /// Puts away what is in a slot. Returns whether they can.
    fn unequip(&mut self, slot: Slot) -> bool;
    /// How far somebody is with an attack, by what is in this slot.
    fn attack_step(&self, who: ReferenceKey, slot: Slot) -> AttackStep;
    /// Does an action with a weapon, which can begin an animation. Returns whether that was possible.
    fn attack(&mut self, action: Action, target: Option<ReferenceKey>, slot: Slot) -> bool;
    /// What they do with the gun.
    fn gun(&self) -> Gun;
    /// Whether there is an animation for a gun in this state.
    fn can_hold_gun(&self, gun: Gun) -> bool;
    /// Whether nothing else keeps them from shooting.
    fn can_shoot(&self, slot: Slot) -> bool;
    /// Whether they have chosen ammunition for a weapon.
    fn has_ammo(&self, slot: Slot) -> bool;
    /// Chooses ammunition for a weapon.
    fn choose_ammo(&mut self, slot: Slot);
    /// Whether the magazine is empty.
    fn is_empty(&self, slot: Slot) -> bool;
    /// Whether a weapon that gets stronger the longer one holds the trigger is as strong as it can be.
    fn is_charged(&self, slot: Slot) -> bool;
    /// Whether nothing else keeps them from striking.
    fn can_strike(&self) -> bool;
    /// All blows that they know and that there is an animation for, if this slot is for them.
    fn blows(&self, slot: Slot) -> Vec<Blow>;
    /// Whether they have any action points.
    fn has_action_points(&self) -> bool;
    /// How many action points a blow costs.
    fn blow_cost(&self, blow: usize, slot: Slot) -> f32;
    /// How likely a blow is chosen against somebody, compared to others.
    fn choice_chance(&self, blow: usize, target: ReferenceKey) -> f32;
    /// Whether a blow would hit from here, with so much of its angle.
    fn would_hit(&self, blow: usize, target: ReferenceKey, angle_factor: f32) -> bool;
    /// Whether they block.
    fn is_blocking(&self) -> bool;
}

/// What somebody casts.
pub trait Magic: Mind {
    /// How a spell or a scroll is held. Nothing for magic that is not cast from a hand.
    fn grip(&self, magic: Link<Any>) -> Option<Grip>;
    /// Whether magic works for as long as they hold it.
    fn is_held(&self, magic: Link<Any>) -> bool;
    /// How many seconds they need before they can release magic.
    fn charge_seconds(&self, magic: Link<Any>) -> f32;
    /// Chooses a spell of a kind that they know and can cast now, with both hands if `both` is set. If they cannot, there
    /// is a reason, which can come with a spell.
    fn choose_spell(&mut self, kind: ObjectKind, both: bool) -> (Option<Link<Any>>, CastProblem);
    /// What they have in a hand.
    fn in_hand(&self, hand: Hand) -> Option<Link<Any>>;
    /// Takes magic into one hand, or into both.
    fn take_into(&mut self, magic: Link<Any>, hand: Hand, both: bool);
    /// How far a hand is with casting.
    fn progress(&self, hand: Hand) -> Progress;
    /// Whether a hand casts anything.
    fn is_casting(&self, hand: Hand) -> bool;
    /// Lets a hand cast together with the other one, or not.
    fn join_hands(&mut self, hand: Hand, joins: bool);
    /// Lets a hand cast this time even if something speaks against it, such as its cost.
    fn skip_checks(&mut self, hand: Hand);
    /// Begins to cast magic at a target. Returns whether they can.
    fn cast(&mut self, magic: Link<Any>, target: ReferenceKey, hand: Hand) -> bool;
    /// Begins to cast what is in both hands. Returns whether they can.
    fn cast_with_both(&mut self, target: ReferenceKey) -> bool;
    /// Plays the animation that releases what a hand casts. Returns whether there is one.
    fn release(&mut self, hand: Hand) -> bool;
    /// Breaks off what a hand casts.
    fn interrupt(&mut self, hand: Hand);
}

/// What somebody says. Who has the talks of everybody calls the functions of the steps with them.
pub trait Speech: Mind {
    /// Goes to somebody and talks with them: [`SeekTalk::go_on`].
    fn seek_talk(&mut self, step: &mut SeekTalk) -> Outcome;
    /// Ends that: [`SeekTalk::end`].
    fn end_talk(&mut self, step: &SeekTalk);
    /// Talks with somebody: [`TalkStep::go_on`].
    fn talk(&mut self, step: &mut TalkStep) -> Outcome;
    /// Says something: [`SayStep::go_on`].
    fn say(&mut self, step: &mut SayStep, orders: &SayOrders) -> Outcome;
}
