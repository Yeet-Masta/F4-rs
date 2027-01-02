//! Paths, and what somebody asks of them.

use std::collections::BTreeSet;

use f4_forms::FormId;

use super::message::Message;
use crate::{
    Reader, Writer,
    actor::fight::way::{self, joined_class},
    fields::{Field, Kinds, LongList, Result, Seen, Shareable, class, fields, kinds},
};

/// The cell that a place is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Around {
    /// It is not known.
    #[default]
    Unknown,
    /// A square of a world. Each is 4,096 game units wide.
    Square {
        /// The world.
        world: FormId,
        /// How far east it is.
        x: i16,
        /// How far north it is.
        y: i16,
    },
    /// A cell indoors. It is 0 if its plugin is gone, or that of the world.
    Room(FormId),
}

impl Around {
    /// The only class of cells.
    const CLASS: u32 = class("PathingCell");
}

impl Field for Around {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.read::<u32>()? {
            0 => return Ok(Self::Unknown),
            Self::CLASS => {}
            number => return Err(reader.invalid(format!("a cell of the unknown kind {number:#x}")).into()),
        }
        let is_outdoors = reader.names_form()?;
        let world = reader.form()?;
        if !is_outdoors {
            return Ok(Self::Room(reader.form()?));
        }
        let [y, x]: [i16; 2] = Field::read(reader)?;
        // The square means nothing without its world.
        Ok(if world == FormId(0) { Self::Room(world) } else { Self::Square { world, x, y } })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match *self {
            Self::Unknown => 0u32.write(writer),
            Self::Square { world, x, y } => {
                Self::CLASS.write(writer);
                world.write(writer);
                [y, x].write(writer);
            }
            Self::Room(cell) => {
                Self::CLASS.write(writer);
                FormId(0).write(writer);
                cell.write(writer);
            }
        }
    }
}

/// Something of one kind only, or nothing, where saves have the number of the class in front.
macro_rules! one_kind {
    ($($(#[$about:meta])* $name:ident($contents:ty) = $class:literal;)*) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name(pub Option<$contents>);

        impl Field for $name {
            fn read(reader: &mut Reader<'_>) -> Result<Self> {
                const CLASS: u32 = class($class);
                match reader.read::<u32>()? {
                    0 => Ok(Self(None)),
                    CLASS => Ok(Self(Some(Field::read(reader)?))),
                    number => Err(reader.invalid(format!("{} of the unknown kind {number:#x}", $class)).into()),
                }
            }

            fn write(&self, writer: &mut Writer<'_>) {
                match &self.0 {
                    None => 0u32.write(writer),
                    Some(contents) => {
                        const { class($class) }.write(writer);
                        contents.write(writer);
                    }
                }
            }
        }
    )*};
}

one_kind! {
    /// A door, if there is one.
    Door(FormId) = "PathingDoor";
}

fields! {
    /// A place in the world, and the part of a mesh for walking that it is on.
    pub struct Spot {
        /// Where it is.
        pub position: [f32; 3],
        /// The cell around it.
        pub around: Around,
        /// The mesh that it is on, if that is known.
        pub mesh: FormId,
        /// The triangle in the mesh, or [`u16::MAX`].
        pub triangle: u16,
        /// The lowest bit says that one can get from one mesh of the cell to all others. The rest is not known.
        pub unknown_flags: u8,
        /// Bits for whoever uses the place.
        pub unknown_notes: u8,
    }

    /// A place that somebody avoids, with how long and because of what.
    pub struct AvoidedPlace {
        /// The place.
        pub shape: AvoidedShape,
        /// Until which moment.
        pub until: f32,
        /// Because of what.
        pub reference: FormId,
    }

    /// The shape of a place that somebody avoids.
    pub struct AvoidedShape {
        /// Its middle, or where its line begins.
        pub from: [f32; 3],
        /// Where its line ends.
        pub to: [f32; 3],
        /// How far it goes around that, in game units.
        pub radius: f32,
        /// How much longer a way around it may be.
        pub cost: f32,
        /// What shape it is, by the numbers of the original: 0 a ball, 1 a line, 2 a place that is blocked.
        pub kind: u32,
    }

    /// What every path is asked for with.
    pub struct Wishes {
        /// Where it begins.
        pub start: PathStart,
        /// Where it leads to.
        pub goal: PathGoal,
        /// Places to avoid.
        pub avoided: LongList<AvoidedShape>,
        /// The middle of the area that it may not leave.
        pub limit_center: [f32; 3],
        /// How large that is, in game units.
        pub limit_radius: f32,
        /// How much it is worth to stay on roads.
        pub road_preference: f32,
        /// How smooth its corners are.
        pub smoothing: f32,
        /// How often it is tried again.
        pub retries: u16,
        /// What is allowed. The bits are those of the original.
        pub flags: u16,
        /// Who goes.
        pub walker: Walker,
        /// How fast they can be.
        pub speeds: Speeds,
        /// Others whom they take into account, or do not.
        pub others: LongList<FormId>,
        /// How they take others into account. The bits are those of the original.
        pub others_flags: u32,
        /// Other places where it may begin.
        pub other_starts: LongList<PathStart>,
        /// Whether the animation for the start may be bent to fit.
        pub corrects_start: bool,
        /// Whether it needs an animation for the start.
        pub needs_start_animation: bool,
        /// Whether there is no animation for the end.
        pub has_no_end_animation: bool,
    }

    /// Where a path begins.
    pub struct PathStart {
        /// The place.
        pub spot: Spot,
        /// In which direction, as an angle in radians, or a number that stands for none.
        pub direction: f32,
    }

    /// Where a path leads to.
    pub struct PathGoal {
        /// The place.
        pub spot: Spot,
        /// How near one has to come, in game units. Below 0 it may end elsewhere if that is better.
        pub radius: f32,
        /// How far up or down one may be.
        pub height: f32,
        /// What one looks at there.
        pub looked_at: [f32; 3],
        /// How far one may be turned away from it, in radians.
        pub angle_tolerance: f32,
        /// How fast one is there, as a part of the highest speed.
        pub speed: f32,
    }

    /// Who goes along a path.
    pub struct Walker {
        /// How far they reach around their middle, in game units.
        pub radius: f32,
        /// How high they are.
        pub height: f32,
        /// How high above the ground they float.
        pub float_height: f32,
        /// A number for whoever asks. What for is not known.
        pub unknown_data: u32,
        /// Whether they can walk, swim and fly. The bits are those of the original.
        pub traversal: u8,
        /// Which doors they can open.
        pub locks: Locks,
        /// A form that the original always leaves out.
        pub unused: FormId,
    }

    /// For whom doors open.
    pub struct Opener {
        /// Who.
        pub person: FormId,
        /// Whether doors stay closed that only open when somebody uses them for a while.
        pub respects_least_use: bool,
    }

    /// How fast somebody can be.
    pub struct SpeedLimits {
        /// The highest speed, in game units per second.
        pub speed: f32,
        /// How fast they become faster.
        pub acceleration: f32,
        /// How fast they become slower.
        pub deceleration: f32,
        /// How fast they turn around each axis, as a part of the highest speed. The original keeps it from 0 to 1.
        pub turning: [f32; 3],
        /// How fast they turn faster.
        pub turning_acceleration: f32,
    }

    /// A path that was found.
    pub struct FoundPath {
        /// The rough way through the world.
        pub rough: LongList<RoughPoint>,
        /// The first point of it whose cell is loaded, or -1.
        pub first_loaded: i32,
        /// The last one, or -1.
        pub last_loaded: i32,
        /// The way through what is loaded.
        pub points: LongList<PathPoint>,
        /// How near to its end one has to come, in game units.
        pub goal_radius: f32,
        /// Whether it does not lead all the way.
        pub is_incomplete: bool,
        /// Whether it leads elsewhere than somebody asked.
        pub leads_elsewhere: bool,
        /// More points, of which there never are any.
        pub unused_points: LongList<PathPoint>,
    }

    /// A point of the rough way.
    pub struct RoughPoint {
        /// The place.
        pub spot: Spot,
        /// What one has to do there.
        pub action: Message,
    }

    /// A point of a path.
    pub struct PathPoint {
        /// The place.
        pub spot: Spot,
        /// The direction of the path there.
        pub tangent: [f32; 3],
        /// What one has to do there.
        pub action: Message,
    }

    /// To a place of which others are not too near or too far from another one.
    pub struct ClosePoint {
        /// How far from that one at least, in game units.
        pub min_distance: f32,
        /// How far from it at most.
        pub max_distance: f32,
        /// Whether it has to be on a road.
        pub only_on_roads: bool,
        /// Whether it may not be on one.
        pub only_off_roads: bool,
        /// The other one.
        pub from: Spot,
        /// Whether chance decides.
        pub is_random: bool,
        /// Whether one was found.
        pub was_found: bool,
    }

    /// To the nearest of several places.
    pub struct ClosestGoal {
        /// The places.
        pub goals: LongList<Spot>,
        /// Which of them was the nearest.
        pub closest: u32,
    }

    /// To a place where one is hidden from another one.
    pub struct Hide {
        /// The other one.
        pub from: Spot,
        /// How far away it is at least, in game units.
        pub min_distance: f32,
    }

    /// To a place from which one sees another one.
    pub struct LineOfSight {
        /// Places that do not count.
        pub ignored: LongList<[f32; 3]>,
        /// How far around these, in game units.
        pub ignored_radius: f32,
        /// The middle of where to look for it.
        pub center: [f32; 3],
        /// How far around that.
        pub center_radius: f32,
    }

    /// To a place at a good distance, in game units.
    pub struct OptimalPlace {
        /// The smallest good distance.
        pub min_distance: f32,
        /// The largest one.
        pub max_distance: f32,
        /// The smallest that is allowed.
        pub least_distance: f32,
        /// The largest that is allowed.
        pub most_distance: f32,
    }

    /// Through the air.
    pub struct Fly {
        /// What one flies to.
        pub target: NamedForm,
        /// The idle to play there.
        pub idle: NamedForm,
        /// How fast one is for it.
        pub idle_speed: f32,
        /// Whether one flies higher than the target.
        pub uses_height: bool,
        /// How much higher at least, in game units.
        pub min_height: f32,
        /// How much higher at most.
        pub max_height: f32,
    }

    /// Through the air, to do something there.
    pub struct FlyAction {
        /// How one flies.
        pub flight: Fly,
        /// What one does, by the numbers of the original.
        pub kind: u32,
        /// To whom or what.
        pub target: NamedForm,
        /// Where that is.
        pub place: [f32; 3],
        /// The idle with which it begins.
        pub first_idle: NamedForm,
        /// The idle for it.
        pub idle: NamedForm,
        /// The idle if it fails.
        pub failed_idle: NamedForm,
        /// Whether one flies through things.
        pub ignores_collision: bool,
        /// The group of collision of the target.
        pub collision_group: u32,
    }

    /// To stay in one place of the air.
    pub struct FlyHover {
        /// How one flies.
        pub flight: Fly,
        /// Where one hovers.
        pub place: [f32; 3],
        /// Places to go to next.
        pub goals: LongList<PathGoal>,
    }

    /// To land.
    pub struct FlyLand {
        /// How one flies.
        pub flight: Fly,
        /// Where one lands.
        pub place: [f32; 3],
        /// On what, by the numbers of the original.
        pub kind: u32,
        /// How far around that to look for a place, in game units.
        pub search_radius: f32,
        /// How much room there has to be.
        pub room_radius: f32,
        /// How often it is tried.
        pub tries: u16,
        /// Whether one may land turned in another way.
        pub may_turn: bool,
        /// On what one lands.
        pub target: FormId,
    }

    /// To circle around something in the air.
    pub struct FlyOrbit {
        /// How one flies.
        pub flight: Fly,
        /// How far away from it, in game units.
        pub radius: f32,
        /// In which direction, by the numbers of the original.
        pub direction: u32,
    }
}

/// A form, or none. Another byte in front says which.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NamedForm(pub Option<FormId>);

impl Field for NamedForm {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Field::read(reader).map(Self)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.0.write(writer);
    }
}

kinds! {
    /// Which doors somebody can open.
    pub enum Locks: u32 {
        /// All.
        All = 0,
        /// Those that open for somebody.
        For(Option<Opener>) = class("PathingLockData"),
        /// The same, but locked ones are only further away, for somebody who searches in a fight.
        ForSearch(Option<Opener>) = class("CombatSearchLockData"),
    }
}

kinds! {
    /// How fast somebody can be who asks for a path.
    pub enum Speeds: u32 {
        /// It is not known.
        Unknown = 0,
        /// This fast.
        Limits(SpeedLimits) = class("MovementParameters"),
        /// This fast, whatever they do.
        Fixed(SpeedLimits) = class("MovementParametersFixed"),
    }
}

kinds! {
    /// What only some kinds of requests have.
    pub enum RequestKind: u32 {
        /// To a place, as others than people ask.
        Plain = class("BSPathingRequest"),
        /// To a place.
        Usual = class("PathingRequest"),
        /// To show the way of a quest.
        Quest = class("QuestPathingRequest"),
        /// To a place near another one.
        ClosePoint(ClosePoint) = class("PathingRequestClosePoint"),
        /// To the nearest of several places.
        ClosestGoal(ClosestGoal) = class("PathingRequestClosestGoal"),
        /// Behind cover. What is special about it is not in saves.
        Cover = class("PathingRequestCover"),
        /// Away from a place, and this far at least, in game units.
        Flee(f32) = class("PathingRequestFlee"),
        /// Through the air.
        Fly(Fly) = class("PathingRequestFly"),
        /// Through the air, to do something.
        FlyAction(FlyAction) = class("PathingRequestFlyAction"),
        /// To stay in one place of the air.
        FlyHover(FlyHover) = class("PathingRequestFlyHover"),
        /// To land.
        FlyLand(FlyLand) = class("PathingRequestFlyLand"),
        /// To circle around something in the air.
        FlyOrbit(FlyOrbit) = class("PathingRequestFlyOrbit"),
        /// To take off.
        FlyTakeOff(Fly) = class("PathingRequestFlyTakeOff"),
        /// To a place where one is hidden.
        Hide(Hide) = class("PathingRequestHide"),
        /// To a place from which one sees another one.
        LineOfSight(LineOfSight) = class("PathingRequestLOS"),
        /// To a place at a good distance.
        OptimalPlace(OptimalPlace) = class("PathingRequestOptimalLocation"),
        /// Only to turn.
        Turn = class("PathingRequestRotate"),
        /// To a place, straight and without danger.
        StraightLine = class("PathingRequestSafeStraightLine"),
        /// To stop.
        Stop = class("PathingRequestStopMoving"),
        /// In a fight, to a place.
        Fight(way::FightWishes) = class("CombatPathingRequestStandard"),
        /// In a fight, as another request says.
        FightAdapted(way::AdaptedRequest) = class("CombatPathingRequestAdapter"),
        /// In a fight, to one of several goals.
        FightSeveralGoals(way::SeveralGoals) = class("CombatPathingRequestMultiGoal"),
        /// In a fight, from cover to cover.
        FightCovered(way::FromCoverToCover) = class("CombatPathingRequestCovered"),
        /// In a fight, away from dangers.
        FightAvoidThreat(way::AvoidThreatRequest) =
            joined_class("CombatPathingGoalPolicyAvoidThreat", "CombatPathingSearchPolicyStandard"),
        /// In a fight, towards a target, from side to side.
        FightCharge(way::ChargeRequest) =
            joined_class("CombatPathingGoalPolicyCharge", "CombatPathingSearchPolicyCharge"),
        /// In a fight, near a target, to draw its attention.
        FightDistract(way::DistractRequest) =
            joined_class("CombatPathingGoalPolicyDistract", "CombatPathingSearchPolicyDistract"),
        /// In a fight, to a place from which one can attack.
        FightAttackPlace(way::AttackPlaceRequest) =
            joined_class("CombatPathingGoalPolicyFindAttackLocation", "CombatPathingSearchPolicyStandard"),
        /// In a fight, behind cover.
        FightCover(way::CoverRequest) =
            joined_class("CombatPathingGoalPolicyFindCover", "CombatPathingSearchPolicyStandard"),
        /// In a fight, behind cover at the side of a target.
        FightFlankCover(way::CoverDistanceRequest) =
            joined_class("CombatPathingGoalPolicyFindFlankCover", "CombatPathingSearchPolicyStandard"),
        /// In a fight, to a place beside a target.
        FightStand(way::StandRequest) =
            joined_class("CombatPathingGoalPolicyFindTargetLocation", "CombatPathingSearchPolicyStandard"),
        /// In a fight, to a place where one can be at all.
        FightValidPlace(way::ValidPlaceRequest) =
            joined_class("CombatPathingGoalPolicyFindValidLocation", "CombatPathingSearchPolicyStandard"),
        /// In a fight, around a target.
        FightFlank(way::FlankRequest) =
            joined_class("CombatPathingGoalPolicyFlank", "CombatPathingSearchPolicyFlank"),
        /// In a fight, around a target that is far away.
        FightFlankDistant(way::FlankDistantRequest) =
            joined_class("CombatPathingGoalPolicyFlankDistant", "CombatPathingSearchPolicyStandard"),
        /// Out of a fight.
        FightFlee(way::AwayRequest) =
            joined_class("CombatPathingGoalPolicyFlee", "CombatPathingSearchPolicyStandard"),
        /// In a fight, behind somebody.
        FightFollow(way::FollowRequest) =
            joined_class("CombatPathingGoalPolicyFollow", "CombatPathingSearchPolicyStandard"),
        /// In a fight, to a place from which one sees what has to be looked at.
        FightInvestigate(way::CoverDistanceRequest) =
            joined_class("CombatPathingGoalPolicyInvestigateLocation", "CombatPathingSearchPolicyStandard"),
        /// In a fight, a little away from a place.
        FightRetreat(way::AwayRequest) =
            joined_class("CombatPathingGoalPolicyRetreat", "CombatPathingSearchPolicyStandard"),
        /// In a fight, back to an area.
        FightBackToArea(way::BackToAreaRequest) =
            joined_class("CombatPathingGoalPolicyReturnToCombatArea", "CombatPathingSearchPolicyStandard"),
        /// In a fight, to where somebody could be who is looked for.
        FightSearch(way::SearchRequest) =
            joined_class("CombatPathingGoalPolicySearch", "CombatPathingSearchPolicyStandard"),
        /// In a fight, somewhere, while somebody is looked for.
        FightSearchWander(way::SearchWanderRequest) =
            joined_class("CombatPathingGoalPolicySearchWander", "CombatPathingSearchPolicyStandard"),
        /// In a fight, back from a target.
        FightWithdraw(way::WithdrawRequest) =
            joined_class("CombatPathingGoalPolicyWithdraw", "CombatPathingSearchPolicyWithdraw"),
    }
}

/// What somebody asks of a path.
#[derive(Clone, Debug, PartialEq)]
pub struct PathRequest {
    /// What every path is asked for with.
    pub wishes: Box<Wishes>,
    /// What only some kinds have.
    pub kind: RequestKind,
}

impl Field for PathRequest {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let number = Field::read(reader)?;
        RequestKind::check(number, reader)?;
        Ok(Self { wishes: Field::read(reader)?, kind: RequestKind::read_contents(number, reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.kind.number().write(writer);
        self.wishes.write(writer);
        self.kind.write_contents(writer);
    }
}

kinds! {
    /// A path.
    pub enum Path: u32 {
        /// The only kind of path.
        Found(FoundPath) = class("BSPathingSolution"),
    }
}

impl Shareable for PathRequest {
    fn seen(seen: &mut Seen) -> &mut BTreeSet<u32> {
        &mut seen.requests
    }
}

impl Shareable for Path {
    fn seen(seen: &mut Seen) -> &mut BTreeSet<u32> {
        &mut seen.paths
    }
}
