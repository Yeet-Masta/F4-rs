//! What somebody looks for while they fight: cover, and places beside a target.

use f4_forms::FormId;

use super::{aim::Aim, held::Held, shape::Shape};
use crate::fields::{class, fields, kinds};

kinds! {
    /// A place behind cover.
    pub enum CoverLocation: u32 {
        /// The only kind.
        Place(Box<CoverPlace>) = class("CombatCoverLocation"),
    }
}

kinds! {
    /// Looks for cover.
    pub enum CoverSearch: u32 {
        /// The only kind.
        Search(Box<CoverSearching>) = class("CombatCoverSearch"),
    }
}

kinds! {
    /// What somebody who looks for cover found.
    pub enum CoverSearchResult: u32 {
        /// The only kind.
        Found(FoundCover) = class("CombatCoverSearchResult"),
    }
}

kinds! {
    /// A place beside a target that somebody keeps for themselves.
    pub enum Stand: u32 {
        /// The only kind.
        Place(StandPlace) = class("CombatTargetLocation"),
    }
}

kinds! {
    /// Looks for a place beside a target.
    pub enum StandSearch: u32 {
        /// The only kind.
        Search(Box<StandSearching>) = class("CombatTargetLocationSearch"),
    }
}

kinds! {
    /// What somebody who looks for a place beside a target found.
    pub enum StandSearchResult: u32 {
        /// The only kind.
        Found(FoundStand) = class("CombatTargetLocationSearchResult"),
    }
}

kinds! {
    /// Where somebody may look for a way.
    pub enum SearchArea: u32 {
        /// In several shapes.
        Shapes(Vec<Shape>) = class("CombatPathingSearchArea"),
    }
}

kinds! {
    /// How somebody comes near a target.
    pub enum SearchPattern: u32 {
        /// From side to side.
        Charge(Box<ChargePattern>) = class("CombatChargingSearch"),
        /// Around it.
        Flank(Box<FlankPattern>) = class("CombatFlankingSearch"),
    }
}

fields! {
    /// A place behind cover.
    pub struct CoverPlace {
        /// The edge of a mesh that the cover is at.
        pub edge: CoverEdge,
        /// The part of it.
        pub segment: CoverSegment,
        /// Who has it.
        pub actor: FormId,
        /// Where they are behind it.
        pub place: [f32; 3],
        /// Where they attack from.
        pub attack_place: [f32; 3],
        /// What they have cover from.
        pub threat_place: [f32; 3],
        /// How they stand there, by the numbers of the original.
        pub stance: u32,
        /// What is so about it. The bits are those of the original.
        pub flags: u32,
        /// Where it is along the edge, in game units.
        pub offset: f32,
        /// Where they attack from along the edge.
        pub attack_offset: f32,
        /// The least height of the cover, by the numbers of the original.
        pub min_height: u8,
        /// The greatest one.
        pub max_height: u8,
    }

    /// An edge of a mesh that cover is at.
    pub struct CoverEdge {
        /// The mesh.
        pub mesh: FormId,
        /// The triangle.
        pub triangle: u16,
        /// Which of its edges.
        pub edge: i32,
        /// The number that the cover has in the mesh.
        pub key: u32,
        /// Both ends.
        pub ends: [[f32; 3]; 2],
        /// The direction away from it.
        pub normal: [f32; 3],
        /// The direction along it.
        pub direction: [f32; 3],
        /// How long it is.
        pub length: f32,
        /// The triangles of the cover at both ends.
        pub cover_edges: [u16; 2],
    }

    /// A part of an edge with the same cover.
    pub struct CoverSegment {
        /// What cover it is, by the numbers of the original.
        pub kind: u32,
        /// Its least height.
        pub min_height: u8,
        /// Its greatest height.
        pub max_height: u8,
        /// What is so about it. The bits are those of the original.
        pub flags: u16,
        /// Where it begins and ends along the edge.
        pub extent: [f32; 2],
        /// Where one can attack from.
        pub attack_extent: [f32; 2],
    }

    /// Looks for cover.
    pub struct CoverSearching {
        /// Who looks.
        pub actor: FormId,
        /// What is looked for. The bits are those of the original.
        pub flags: u32,
        /// How far they reach around their middle, in game units.
        pub radius: f32,
        /// How fast they are.
        pub speed: f32,
        /// How high they attack from while they stand.
        pub high_attack_offset: f32,
        /// How high they attack from while they crouch.
        pub low_attack_offset: f32,
        /// Which heights of cover do what for them.
        pub heights: CoverHeights,
        /// The best distances from the target.
        pub optimal_range: [f32; 2],
        /// Those that are possible.
        pub max_range: [f32; 2],
        /// Where they are.
        pub place: [f32; 3],
        /// Where the threat is.
        pub threat_place: [f32; 3],
        /// Where the threat aims from.
        pub threat_aim: [f32; 3],
        /// Where others are that matter less.
        pub other_threats: Vec<[f32; 3]>,
        /// How they aim.
        pub aim: Held<Aim>,
        /// What was found.
        pub result: Held<CoverSearchResult>,
        /// Where to look.
        pub area: Held<SearchArea>,
        /// How far it is, by the numbers of the original.
        pub state: u32,
        /// The place that was found.
        pub found_place: [f32; 3],
        /// For looking for errors. The original always leaves it out.
        pub unused: u64,
    }

    /// Which heights of cover do what for somebody, by the numbers of the original.
    pub struct CoverHeights {
        /// It is of use at all.
        pub min: u8,
        /// It is very low.
        pub very_low: u8,
        /// They can stand.
        pub stand: u8,
        /// They have to crouch.
        pub crouch: u8,
        /// It is low.
        pub low: u8,
        /// It is low and narrow.
        pub low_narrow: u8,
        /// It is of middle height.
        pub middle: u8,
        /// It is high.
        pub high: u8,
    }

    /// What somebody who looks for cover found.
    pub struct FoundCover {
        /// The search.
        pub search: Held<CoverSearch>,
        /// The place.
        pub place: Held<CoverLocation>,
    }

    /// A place beside a target that somebody keeps for themselves.
    pub struct StandPlace {
        /// Who.
        pub owner: FormId,
        /// Beside whom.
        pub target: FormId,
        /// In which direction from there.
        pub angle: Angle,
        /// How far it is from there.
        pub offset: [f32; 3],
    }

    /// A part of a circle around a target, in radians.
    pub struct Angle {
        /// Its middle.
        pub middle: f32,
        /// How wide it is.
        pub width: f32,
        /// Where it begins.
        pub start: f32,
        /// Where it ends.
        pub end: f32,
    }

    /// Looks for a place beside a target.
    pub struct StandSearching {
        /// What was found, as long as somebody waits for it.
        pub result: Held<StandSearchResult>,
        /// The numbers of triangles that the goals are in.
        pub triangles: Vec<u32>,
        /// Places that would do.
        pub goals: Vec<StandGoal>,
        /// Who looks.
        pub actor: FormId,
        /// Beside whom.
        pub target: FormId,
        /// The same once more.
        pub target_id: FormId,
        /// Where the target is.
        pub target_place: [f32; 3],
        /// How far away the place should be, in game units.
        pub distance: f32,
        /// How large the one is who looks.
        pub size: f32,
        /// How far it is, by the numbers of the original: 0 looks, 1 failed, 2 everything is taken, 3 found.
        pub state: u32,
        /// Which of the goals was taken, or [`u32::MAX`].
        pub chosen: u32,
    }

    /// A place beside a target that would do.
    pub struct StandGoal {
        /// The number of its triangle.
        pub triangle: u32,
        /// In which direction from the target.
        pub angle: Angle,
        /// Where it is.
        pub place: [f32; 3],
    }

    /// What somebody who looks for a place beside a target found.
    pub struct FoundStand {
        /// The search.
        pub search: Held<StandSearch>,
        /// The place.
        pub place: Held<Stand>,
    }

    /// How somebody runs to a target from side to side. What most numbers mean is not known.
    pub struct ChargePattern {
        /// Places and directions.
        pub unknown_points: [[f32; 3]; 4],
        /// Distances and angles.
        pub unknown_values: [f32; 6],
        /// How often they change sides.
        pub unknown_state: u32,
        /// What they have tried.
        pub unknown_flags: [u8; 3],
    }

    /// How somebody goes around a target. What most numbers mean is not known.
    pub struct FlankPattern {
        /// Places and directions.
        pub unknown_points: [[f32; 3]; 4],
        /// Distances and angles.
        pub unknown_values: [f32; 6],
        /// How far they are.
        pub unknown_state: u32,
    }
}
