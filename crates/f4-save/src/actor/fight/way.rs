//! What somebody who fights asks of a path.

use f4_forms::FormId;

use super::{
    aim::Aim,
    held::Held,
    search::{CoverSearch, SearchArea, SearchPattern, StandSearch},
};
use crate::{
    actor::movement::path::{Path, PathRequest, Spot},
    fields::{Shared, class, fields},
};

/// The number that saves have for a request made of a goal and a way to look for it.
///
/// The original makes it out of the checksums of both names and of that of what joins them.
pub(crate) const fn joined_class(goal: &str, search: &str) -> u32 {
    /// Goes on with a checksum for four more bytes.
    const fn add(checksum: u32, number: u32) -> u32 {
        const POLYNOMIAL: u32 = 0xedb8_8320;
        let (mut checksum, mut bit) = (checksum ^ number, 0);
        while bit < u32::BITS {
            checksum = if checksum & 1 != 0 { checksum >> 1 ^ POLYNOMIAL } else { checksum >> 1 };
            bit += 1;
        }
        checksum
    }
    class("CombatPathingRequestGeneric") ^ add(add(0, class(search)), class(goal))
}

fields! {
    /// What every path in a fight is asked for with.
    pub struct FightWishes {
        /// Who goes.
        pub actor: FormId,
        /// What is allowed. The bits are those of the original.
        pub flags: u32,
        /// How high the target is, in game units.
        pub target_height: f32,
        /// How far around the start the way may go.
        pub search_radius: f32,
        /// How long the way may be.
        pub search_distance: f32,
        /// Where it may go.
        pub area: Held<SearchArea>,
        /// The path that it replaces.
        pub updated_path: Shared<Path>,
        /// For looking for errors. The original always leaves it out.
        pub unused: u64,
    }

    /// How a way is looked for.
    pub struct Searching {
        /// The request that it belongs to.
        pub request: Shared<PathRequest>,
        /// Whether it is looked for from its end.
        pub is_backward: bool,
        /// Whether it is for somebody large.
        pub is_large: bool,
        /// Whether they can walk.
        pub can_walk: bool,
        /// Whether they can swim.
        pub can_swim: bool,
        /// Whether they can float.
        pub can_float: bool,
    }

    /// Another request, as one of a fight.
    pub struct AdaptedRequest {
        /// What every path in a fight is asked for with.
        pub wishes: FightWishes,
        /// The other request.
        pub request: Shared<PathRequest>,
    }

    /// To one of several goals.
    pub struct SeveralGoals {
        /// What every path in a fight is asked for with.
        pub wishes: FightWishes,
        /// The goals.
        pub goals: Vec<WeightedGoal>,
        /// Which of them was chosen, or [`u32::MAX`].
        pub chosen: u32,
    }

    /// One of several goals.
    pub struct WeightedGoal {
        /// Where it is.
        pub spot: Spot,
        /// How near one has to come, in game units.
        pub radius: f32,
        /// How much longer the way to it may be.
        pub cost: f32,
    }

    /// Along a path, from cover to cover.
    pub struct FromCoverToCover {
        /// What every path in a fight is asked for with.
        pub wishes: FightWishes,
        /// What looks for cover.
        pub search: Held<CoverSearch>,
        /// The point of the path from where on it counts.
        pub path_point: u32,
        /// How far they go on at least, in game units.
        pub advance_distance: f32,
        /// From which distance to the end on they need no cover.
        pub stop_distance: f32,
        /// Where they are turned to, in radians.
        pub heading: f32,
        /// The cover that they have now.
        pub cover_key: u32,
        /// The path.
        pub path: Shared<Path>,
        /// For looking for errors. The original always leaves it out.
        pub unused: u64,
    }

    /// Away from dangers.
    pub struct AvoidThreat {
        /// How bad the dangers are where they are now.
        pub threat_score: f32,
        /// How healthy they are.
        pub health: f32,
    }

    /// To a place from which one can attack.
    pub struct AttackPlace {
        /// How they aim.
        pub aim: Held<Aim>,
        /// The best distances from the target.
        pub optimal_range: [f32; 2],
        /// Those that are possible.
        pub max_range: [f32; 2],
    }

    /// To a place beside a target, in a way that is not the nearest.
    pub struct Approach {
        /// What looks for the place.
        pub place: Held<StandSearch>,
        /// How they come near.
        pub pattern: Held<SearchPattern>,
    }

    /// How a way to a place beside a target is looked for.
    pub struct ApproachSearching {
        /// What it has as others.
        pub basics: Searching,
        /// What looks for the place.
        pub place: Held<StandSearch>,
        /// How they come near.
        pub pattern: Held<SearchPattern>,
    }

    /// From one place to another, with a distance.
    pub struct BetweenPlaces {
        /// Where it begins.
        pub start: [f32; 3],
        /// Where it leads to.
        pub goal: [f32; 3],
        /// How far they go, in game units.
        pub distance: f32,
    }

    /// How a way back from a target is looked for.
    pub struct WithdrawSearching {
        /// What it has as others.
        pub basics: Searching,
        /// In which direction it should go, in radians.
        pub direction: f32,
    }

    /// Back to an area.
    pub struct BackToArea {
        /// The area.
        pub area: Held<super::area::Area>,
        /// Where the target is.
        pub target: [f32; 3],
    }

    /// To a place where one can be at all.
    pub struct ValidPlace {
        /// Where it should be.
        pub goal: [f32; 3],
        /// Whether one can walk, swim and fly there. The bits are those of the original.
        pub traversal: u8,
    }

    /// To where somebody could be who is looked for.
    pub struct SearchFor {
        /// Who looks.
        pub actor: FormId,
        /// Places that were looked at already.
        pub ignored: Vec<[f32; 3]>,
        /// Where to look.
        pub place: [f32; 3],
    }

    /// Somewhere, while somebody is looked for.
    pub struct SearchWander {
        /// Who looks.
        pub actor: FormId,
        /// Around where.
        pub place: [f32; 3],
    }

    /// Behind cover, with a distance.
    pub struct CoverWithDistance {
        /// What looks for cover.
        pub search: Held<CoverSearch>,
        /// The distance, in game units.
        pub distance: f32,
    }

    /// Away from a place.
    pub struct Away {
        /// From where.
        pub from: [f32; 3],
        /// How far, in game units.
        pub distance: f32,
    }

    /// Behind somebody.
    pub struct Behind {
        /// Whom.
        pub target: FormId,
        /// In which direction they aim, in radians.
        pub heading: f32,
        /// How far they reach around their middle, in game units.
        pub radius: f32,
        /// How far behind them.
        pub distance: f32,
        /// The path that they are on.
        pub path: Shared<Path>,
        /// How far along it they are.
        pub path_place: f32,
    }
}

/// Declares requests that are made of a goal and a way to look for it.
macro_rules! joined {
    ($($(#[$about:meta])* $name:ident: $goal:ty, $search:ty;)*) => {
        fields! {$(
            $(#[$about])*
            pub struct $name {
                /// What every path in a fight is asked for with.
                pub wishes: FightWishes,
                /// Where it leads to.
                pub goal: $goal,
                /// How it is looked for.
                pub searching: $search,
            }
        )*}
    };
}

joined! {
    /// Away from dangers.
    AvoidThreatRequest: AvoidThreat, Searching;
    /// Towards a target, from side to side.
    ChargeRequest: Approach, ApproachSearching;
    /// Near a target, to draw its attention.
    DistractRequest: Held<StandSearch>, ApproachSearching;
    /// To a place from which one can attack.
    AttackPlaceRequest: AttackPlace, Searching;
    /// Behind cover.
    CoverRequest: Held<CoverSearch>, Searching;
    /// Behind cover, with a distance.
    CoverDistanceRequest: CoverWithDistance, Searching;
    /// To a place beside a target.
    StandRequest: Held<StandSearch>, Searching;
    /// To a place where one can be at all.
    ValidPlaceRequest: ValidPlace, Searching;
    /// Around a target.
    FlankRequest: Approach, ApproachSearching;
    /// Around a target that is far away.
    FlankDistantRequest: BetweenPlaces, Searching;
    /// Away from a place.
    AwayRequest: Away, Searching;
    /// Behind somebody.
    FollowRequest: Behind, Searching;
    /// Back to an area.
    BackToAreaRequest: BackToArea, Searching;
    /// To where somebody could be who is looked for.
    SearchRequest: SearchFor, Searching;
    /// Somewhere, while somebody is looked for.
    SearchWanderRequest: SearchWander, Searching;
    /// Back from a target.
    WithdrawRequest: BetweenPlaces, WithdrawSearching;
}
