//! How far somebody is with the steps of a package.

use f4_forms::FormId;

use super::{place::Area, talk::TopicChoice};
use crate::{
    Reader, Writer,
    actor::movement::path::{Path, PathRequest, Spot},
    fields::{Field, Result, Shared, fields, named, read_part, write_part},
};

fields! {
    /// Where somebody is in a group of steps of which one is done after the other.
    pub struct CurrentStep {
        /// How far they are with it.
        pub progress: Box<Progress>,
        /// Its place in the group.
        pub place: u32,
    }

    /// The same, in an order of chance.
    pub struct RandomSteps {
        /// The step that they are at. Its place is one in [`order`](Self::order).
        pub current: CurrentStep,
        /// The places of the steps in the order in which they are done.
        pub order: Vec<u32>,
    }

    /// One of several steps that are done at once.
    pub struct RunningStep {
        /// Its place in the group.
        pub place: u32,
        /// How far they are with it.
        pub progress: Progress,
    }

    /// Somebody who gets things.
    pub struct Acquiring {
        /// How many they still need, or [`u32::MAX`] before they know it.
        pub remaining: u32,
        /// What they go to.
        pub reference: FormId,
        /// How they get at it, by the numbers of the original.
        pub access: u32,
        /// What they want.
        pub object: FormId,
        /// How they use it.
        pub activation: Option<Activating>,
    }

    /// Somebody who uses an object.
    pub struct Activating {
        /// The number of the input that says what they use, or 255.
        pub input: u8,
        /// What they use.
        pub object: FormId,
        /// Where it is.
        pub area: Option<Area>,
        /// How often they still do it, or -1 before they know it.
        pub remaining: i32,
        /// Until they go on, in seconds.
        pub seconds_left: f32,
        /// Whether they are there.
        pub has_reached: bool,
        /// Whether they have to stand exactly there.
        pub is_exact: bool,
        /// Whether they have looked how they get near.
        pub has_checked_approach: bool,
        /// Whether they have to stop first.
        pub has_to_stop: bool,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// What they wait for.
        pub awaited: Option<Awaited>,
    }

    /// Something that has to happen before somebody goes on.
    pub struct Awaited {
        /// Who does it.
        pub person: FormId,
        /// To what.
        pub target: FormId,
        /// What it is, by the numbers of the original.
        pub event: u32,
    }

    /// Somebody who says something.
    pub struct Speaking {
        /// Until they go on, in seconds.
        pub seconds: f32,
        /// Who speaks.
        pub speaker: FormId,
        /// To whom.
        pub target: FormId,
        /// What about.
        pub topic: TopicChoice,
        /// Whether they began.
        pub has_begun: bool,
    }

    /// Somebody who goes to somebody to speak with them.
    pub struct Addressing {
        /// Where they wait.
        pub waiting_area: Option<Area>,
        /// Where the other one has to be.
        pub trigger_area: Option<Area>,
        /// The other one.
        pub partner: FormId,
        /// What about.
        pub topic: TopicChoice,
        /// How far they are with speaking.
        pub speaking: Option<Speaking>,
        /// Whether they look at the other one.
        pub looks_at_partner: bool,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
    }

    /// Somebody who eats.
    pub struct Meal {
        /// What they eat.
        pub food: FormId,
        /// What kind of meal it is, by the numbers of the original.
        pub kind: u32,
        /// Whether they have eaten.
        pub has_eaten: bool,
        /// Whether they only pretend to eat.
        pub pretends: bool,
    }

    /// Somebody who leads others.
    pub struct Escorting {
        /// Where to.
        pub goal: Option<Area>,
        /// Whom they lead.
        pub escorted: Vec<FormId>,
        /// Whether they began.
        pub has_begun: bool,
        /// Whether they stay on roads.
        pub prefers_roads: bool,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// How long they wait before they go on, in seconds.
        pub delay: f32,
        /// How long until they wave, in seconds.
        pub next_wave: f32,
        /// Whether they wait for the others.
        pub waits: bool,
        /// Whether they have arrived.
        pub has_arrived: bool,
        /// Whether they are done.
        pub is_done: bool,
        /// At which distance from the others they wait, and at which they go on.
        pub distances: [f32; 2],
    }

    /// Somebody who looks for something.
    pub struct Finding {
        /// Where.
        pub area: Option<Area>,
        /// How long they still look, in seconds.
        pub seconds_left: f32,
    }

    /// Somebody who flees.
    pub struct Fleeing {
        /// Where to.
        pub goal: Option<Area>,
        /// How far they are on their way.
        pub travel: Option<Traveling>,
        /// A place that nothing uses.
        pub unused_position: [f32; 3],
        /// How far away they want to be, in game units.
        pub distance: f32,
        /// How near to their goal they have to come.
        pub goal_radius: f32,
        /// How far they stay away from what they flee from.
        pub avoided_radius: f32,
        /// How long it has been quiet, in seconds.
        pub silence: f32,
        /// How far away they go at most.
        pub longest_distance: f32,
        /// What they flee from.
        pub avoided: Vec<FormId>,
        /// The door that they flee through.
        pub door: FormId,
        /// Whom or what they flee to.
        pub refuge: FormId,
        /// Whether they got away.
        pub has_escaped: bool,
        /// Whether they look for a goal themselves.
        pub finds_own_goal: bool,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
    }

    /// Somebody who grabs something while they fly.
    pub struct Grabbing {
        /// What.
        pub target: FormId,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// Whether they begin in the air.
        pub begins_in_air: bool,
        /// Whether they grab it now.
        pub is_grabbing: bool,
    }

    /// Somebody who follows somebody.
    pub struct Following {
        /// Whom.
        pub leader: FormId,
        /// It ends when they are here.
        pub until_here: Option<Area>,
        /// It ends when the leader is here.
        pub until_leader_here: Option<Area>,
        /// It ends when the leader leaves this.
        pub until_leader_leaves: Option<Area>,
        /// How long they have not seen the leader, in seconds.
        pub seconds_unseen: f32,
        /// How near they come and how far away they stay, in game units. Which is first is not certain.
        pub range: [f32; 2],
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// Whether they have to see the leader.
        pub needs_sight: bool,
        /// Whether they go beside the leader.
        pub accompanies: bool,
        /// Whether it ends when the leader sees them.
        pub until_seen: bool,
        /// Whether they warn the leader.
        pub warns: bool,
        /// Whether they protect the leader.
        pub protects: bool,
        /// The path that they will ask for next.
        pub next_way: Shared<PathRequest>,
        /// That path, if it was found.
        pub next_path: Shared<Path>,
        /// Where on their path they change to it. The lowest number stands for its end.
        pub joins_at: f32,
        /// Whether the leader goes where they want.
        pub is_leader_free: bool,
    }

    /// Somebody who looks at something.
    pub struct Looking {
        /// The moment at which they look again.
        pub next: f32,
        /// Whether they began.
        pub has_begun: bool,
    }

    /// Somebody who holds a position.
    pub struct Holding {
        /// What they hold.
        pub area: Option<Area>,
        /// Where they would rather be.
        pub preferred: Option<Area>,
        /// Where they are until they fight.
        pub until_engaged: Option<Area>,
    }

    /// Somebody who hovers.
    pub struct Hovering {
        /// Where.
        pub area: Option<Area>,
        /// Whether they have a path, which is saved with how they move.
        pub has_way: bool,
    }

    /// Somebody who circles around something.
    pub struct Orbiting {
        /// Whether they begin in the air.
        pub begins_in_air: bool,
        /// Around what.
        pub area: Option<Area>,
        /// Whether they have a path, which is saved with how they move.
        pub has_way: bool,
    }

    /// Somebody who keeps an eye on somebody.
    pub struct Observing {
        /// Where they observe them.
        pub area: Option<Area>,
        /// Where they go at the end.
        pub final_area: Option<Area>,
    }

    /// Somebody who locks or unlocks doors.
    pub struct Locking {
        /// Where.
        pub area: Option<Area>,
        /// Whether they lock them.
        pub locks: bool,
        /// Whether they are done.
        pub is_done: bool,
    }

    /// Somebody who walks from marker to marker.
    pub struct Patrolling {
        /// How near to a marker they have to come, in game units.
        pub radius: f32,
        /// Their markers.
        pub route: super::package::Patrol,
        /// What they do at an idle marker.
        pub at_marker: Option<AtMarker>,
        /// How far they are with sitting down.
        pub resting: Option<Resting>,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// Whether they pass the marker without stopping.
        pub passes: bool,
        /// Whether they are done.
        pub is_done: bool,
        /// Whether they take off.
        pub takes_off: bool,
        /// The path to the marker after the next one that they will ask for.
        pub next_way: Shared<PathRequest>,
        /// That path, if it was found.
        pub next_path: Shared<Path>,
        /// The path with which they arrive.
        pub arrival: Shared<PathRequest>,
        /// The path with which they leave.
        pub departure: Shared<PathRequest>,
    }

    /// Somebody who plays an idle.
    pub struct PlayingIdle {
        /// Who.
        pub person: FormId,
        /// The idle.
        pub idle: FormId,
        /// How many they have played. The original writes it as if it were a form.
        pub count: FormId,
    }

    /// Somebody who stays within reach of somebody.
    pub struct Ranging {
        /// Where they go.
        pub goal: Spot,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// The path from the leader to that place.
        pub way_of_leader: Shared<PathRequest>,
        /// What they do, by the numbers of the original.
        pub state: u32,
        /// Where they go to, by the numbers of the original.
        pub destination: u32,
        /// The moment from which on they go again.
        pub next_move: f32,
        /// The moment from which on they may go to the leader again.
        pub next_visit: f32,
        /// Around where they stand about.
        pub idle_place: [f32; 3],
        /// The moment from which on they may change the side.
        pub next_side: f32,
        /// Whether they would rather be on the right.
        pub prefers_right: bool,
        /// Who the leader is.
        pub leader: FormId,
        /// Whether the leader must have a straight way to that place.
        pub needs_direct_path: bool,
        /// Whether the leader sees them.
        pub is_visible: bool,
    }

    /// Somebody who spends their time in an area.
    pub struct Sandbox {
        /// How far they are: 0 arriving, 1 ending, 2 approaching, 3 busy, 4 looking for ways in.
        pub stage: u32,
        /// What they do, by the numbers of the original, or [`u32::MAX`].
        pub pastime: u32,
        /// How long they do it, in seconds.
        pub duration: f32,
        /// How long they have been doing it.
        pub since: f32,
        /// Whether they began.
        pub has_begun: bool,
        /// The moment at which they work out the area again.
        pub next_area: f32,
        /// The moment at which they look around.
        pub next_look: f32,
        /// The moment by which they have to be there.
        pub arrival: f32,
        /// Whether they choose anew.
        pub chooses_again: bool,
        /// Whether they know where to sit.
        pub knows_seat: bool,
        /// Whether they know where to sleep.
        pub knows_bed: bool,
        /// Whether they only do what they like most.
        pub only_preferred: bool,
        /// A number of idle markers that the original never counts.
        pub unused_count: u32,
        /// Which marker of the furniture they use, or 255.
        pub place: u8,
        /// When they have to eat or sleep.
        pub appointment: Appointment,
        /// How often they do something else, from 0 to 100.
        pub energy: f32,
        /// What they have to do then: 0 sleep, 1 breakfast, 2 lunch, 3 dinner, or [`u32::MAX`].
        pub routine: u32,
        /// How much they like each pastime.
        pub weights: [u8; 7],
        /// What they use.
        pub object: FormId,
        /// What they used before.
        pub previous: FormId,
        /// What they can do.
        pub chances: Vec<Chance>,
        /// Where they are.
        pub area: Option<Area>,
        /// How they do it.
        pub doing: Progress,
        /// What they may do. The bits are those of the original.
        pub pastimes: u32,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// How far they stroll at least, in game units.
        pub stroll: f32,
        /// Whether somebody else took what they wanted.
        pub was_taken: bool,
        /// Whether they only fill a scene.
        pub fills_scene: bool,
        /// Whether they only use what is theirs. All but 0 means that: old saves have what was in the memory.
        pub only_owned: u8,
        /// How far up they go, in game units.
        pub above: f32,
        /// How far down.
        pub below: f32,
        /// Which ways into furniture they have tried, or [`u32::MAX`] for none.
        pub tried_ways: Vec<u32>,
    }

    /// When somebody has to eat or sleep.
    pub struct Appointment {
        /// The day for which that was worked out.
        pub day: u32,
        /// When it begins, as an hour of the day.
        pub start: f32,
        /// How long it takes, in hours.
        pub duration: f32,
    }

    /// Something that somebody can do in a sandbox.
    pub struct Chance {
        /// What, by the numbers of the original, or [`u32::MAX`].
        pub pastime: u32,
        /// How much they like it.
        pub weight: i32,
        /// How good it is here.
        pub score: i32,
        /// Its furniture among those that have several ways in, or [`u32::MAX`].
        pub furniture: u32,
        /// What they use for it.
        pub object: FormId,
    }

    /// Somebody who sits or sleeps.
    pub struct Resting {
        /// The number of the input that says where, or 255 if they chose it themselves.
        pub input: u8,
        /// Whether they sleep.
        pub sleeps: bool,
        /// Whether they take what others have reserved.
        pub ignores_reservations: bool,
        /// How they use it.
        pub usage: Option<Activating>,
    }

    /// Somebody who stays away from something.
    pub struct Avoiding {
        /// How far away they want to be, in game units.
        pub distance: f32,
        /// How near to their goal they have to come.
        pub goal_radius: f32,
        /// How far they stay away from it.
        pub avoided_radius: f32,
        /// What they stay away from.
        pub avoided: Vec<FormId>,
        /// Whether they say nothing.
        pub is_quiet: bool,
        /// Whether they look at it.
        pub faces_danger: bool,
        /// A path, of which there never is one.
        pub way: Shared<PathRequest>,
    }

    /// Somebody who goes somewhere.
    pub struct Traveling {
        /// Whether they have not begun.
        pub is_new: bool,
        /// Whether they changed their clothes.
        pub changed_clothes: bool,
        /// Whether they are there.
        pub is_there: bool,
        /// Where to.
        pub goal: Option<Area>,
        /// The number of the input that says so, or 255.
        pub input: u8,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// Whether they land there.
        pub lands: bool,
    }

    /// Somebody at an idle marker.
    pub struct AtMarker {
        /// Whether they have not begun.
        pub is_new: bool,
        /// The marker.
        pub marker: FormId,
        /// The idle that they play.
        pub idle: FormId,
        /// Its number among those of the marker.
        pub number: u32,
        /// The moment at which the next one comes.
        pub next: f32,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
        /// Whether they are there.
        pub is_there: bool,
    }

    /// Somebody who casts something.
    pub struct Casting {
        /// From where.
        pub area: Option<Area>,
        /// Where the target has to be. Nothing ever sets it.
        pub target_area: Option<Area>,
        /// How far they are on their way.
        pub travel: Option<Traveling>,
        /// What they cast.
        pub magic: FormId,
        /// What kind of magic, by the numbers of the original.
        pub kind: u32,
        /// What keeps them from it. The bits are those of the original.
        pub problem: u32,
        /// Who casts it.
        pub caster: FormId,
        /// At whom or what.
        pub target: FormId,
        /// How often they still do it.
        pub casts_left: i16,
        /// Until they go on, in seconds.
        pub seconds_left: f32,
        /// Whether they are on their way or turn to the target, by the numbers of the original.
        pub stand: u32,
        /// How far they are, by the numbers of the original.
        pub phase: u32,
        /// With which hand, by the numbers of the original.
        pub hand: u32,
    }

    /// Somebody who uses a weapon.
    pub struct Shooting {
        /// From where.
        pub area: Option<Area>,
        /// Where the target has to be. Nothing ever sets it.
        pub target_area: Option<Area>,
        /// How far they are on their way.
        pub travel: Option<Traveling>,
        /// The weapon.
        pub weapon: FormId,
        /// What kind of weapon, by the numbers of the original.
        pub kind: u32,
        /// Who uses it.
        pub attacker: FormId,
        /// Against whom or what.
        pub target: FormId,
        /// How many shots this volley has.
        pub shots: i16,
        /// How many of them were fired.
        pub shots_fired: i16,
        /// How many volleys were fired.
        pub volleys_fired: i16,
        /// Until the next one, in seconds.
        pub seconds_left: f32,
        /// How many blows they have still to strike.
        pub plain_attacks: u8,
        /// How many strong ones.
        pub power_attacks: u8,
    }

    /// Somebody who goes around in an area.
    pub struct Wandering {
        /// Where.
        pub area: Option<Area>,
        /// How long they still stand around, in seconds.
        pub pause: f32,
        /// Whether they stay on roads.
        pub prefers_roads: bool,
        /// How far they go at least, in game units.
        pub least_distance: f32,
        /// The path that they asked for.
        pub way: Shared<PathRequest>,
    }
}

named! {
    /// How far somebody is with a step: a procedure, or a group of steps.
    pub enum Progress {
        /// They have not begun, or the step remembers nothing.
        NotBegun = "",
        /// Steps that are done one after the other.
        Sequence(CurrentStep) = "Sequence",
        /// Steps of which the first is done that is possible.
        Stacked(CurrentStep) = "Stacked",
        /// Steps that are done in an order of chance.
        Random(RandomSteps) = "Random",
        /// Steps that are done at once.
        Simultaneous(Vec<RunningStep>) = "Simultaneous",
        /// To get things.
        Acquire(Acquiring) = "Acquire",
        /// To use an object.
        Activate(Activating) = "Activate",
        /// To say something.
        Dialogue(Speaking) = "Dialogue",
        /// To go to somebody and speak with them.
        DialogueActivate(Addressing) = "DialogueActivate",
        /// Nothing more to do.
        Done = "Done",
        /// To eat.
        Eat(Meal) = "Eat",
        /// To lead others.
        Escort(Escorting) = "Escort",
        /// To look for something.
        Find(Finding) = "Find",
        /// To flee.
        Flee(Fleeing) = "Flee",
        /// To grab something in flight.
        FlightGrab(Grabbing) = "FlightGrab",
        /// To follow somebody.
        Follow(Following) = "Follow",
        /// To guard something.
        Guard(Guarding) = "Guard",
        /// To look at something.
        Headtrack(Looking) = "Headtrack",
        /// To hold a position.
        HoldPosition(Holding) = "HoldPosition",
        /// To hover.
        Hover(Hovering) = "Hover",
        /// To keep an eye on somebody.
        KeepAnEyeOn(Observing) = "KeepAnEyeOn",
        /// To lock or unlock doors.
        LockUnlock(Locking) = "LockUnlock",
        /// To circle around something.
        Orbit(Orbiting) = "Orbit",
        /// To walk from marker to marker.
        Patrol(Patrolling) = "Patrol",
        /// To play an idle.
        PlayIdle(PlayingIdle) = "PlayIdle",
        /// To stay within reach of somebody.
        Range(Ranging) = "Range",
        /// To spend time in an area.
        Sandbox(Box<Sandbox>) = "Sandbox",
        /// To say a line. This is whether they began.
        Say(bool) = "Say",
        /// To sit or sleep.
        SitSleep(Resting) = "SitSleep",
        /// To stay away from something.
        StayAway(Avoiding) = "StayAway",
        /// To go somewhere.
        Travel(Traveling) = "Travel",
        /// To use an idle marker.
        UseIdleMarker(AtMarker) = "UseIdleMarker",
        /// To cast something.
        UseMagic(Casting) = "UseMagic",
        /// To use a weapon.
        UseWeapon(Shooting) = "UseWeapon",
        /// To wait. This is how long, in seconds.
        Wait(f32) = "Wait",
        /// To go around in an area.
        Wander(Wandering) = "Wander",
    }
}

/// Somebody who guards something.
#[derive(Clone, Debug, PartialEq)]
pub struct Guarding {
    /// What they guard.
    pub guarded_area: Option<Area>,
    /// Where they stand to warn somebody.
    pub warning_place: Option<Area>,
    /// Where they warn others.
    pub warned_area: Option<Area>,
    /// Where they attack others.
    pub attacked_area: Option<Area>,
}

// The first two say together whether they are there.
impl Field for Guarding {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let [has_guarded, has_place]: [bool; 2] = Field::read(reader)?;
        Ok(Self {
            guarded_area: read_part(reader, has_guarded)?,
            warning_place: read_part(reader, has_place)?,
            warned_area: Field::read(reader)?,
            attacked_area: Field::read(reader)?,
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        [self.guarded_area.is_some(), self.warning_place.is_some()].write(writer);
        write_part(&self.guarded_area, writer);
        write_part(&self.warning_place, writer);
        self.warned_area.write(writer);
        self.attacked_area.write(writer);
    }
}
