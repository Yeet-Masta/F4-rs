//! The search for a place behind cover, which goes along with the search for a way there.

use std::{collections::HashSet, fmt::Debug};

use f4_core::maths::Sphere;
use f4_forms::navmesh::Place;
use f4_navigation::{Footing, Location, Meshes, PathBuilder, PathPoint, Reach, Stop, TriangleAt, place_around};
use glam::Vec3;

use super::{
    CoverPlace, CoverSettings, Edge, Kind, MeshEdge, Offset, PlaceKey, Reservations, Seeker, Side, Stance, Stretch,
    Wishes,
    edges::Pieces,
    place::{Lean, Spots, can_aim, distance_behind_ledge},
    reservations::Free,
    stretches::{TINY, stretches},
};
use crate::combat::{
    questions::ground::{Floor, Line, has_room, standing},
    shapes::{Group, Solid},
    ways::{Areas, Covered, Covers, CoversAlongPath, Danger, Range, Spot},
};

/// What the search for cover asks the world beside the meshes.
pub trait CoverWorld: Debug {
    /// Whether nobody else is at a place or goes there.
    fn is_free(&self, place: Vec3) -> bool;

    /// The ground at a place, if there is any at most so far above or below it.
    fn ground_near(&self, place: Vec3, most: f32) -> Option<Vec3>;

    /// Whether somebody who stands like this and faces a compass heading hits the point at which they aim. If they only
    /// want to [look](Wishes::LOOK), it is enough that they see it.
    fn can_hit(&self, stance: Stance, side: Side, heading: f32, from: Vec3) -> bool;

    /// How many seconds ago something has moved that one could hide behind, if it can move at all.
    fn seconds_since_move(&self, edge: &MeshEdge) -> Option<f32>;
}

/// A place behind an edge at which nobody has had a close look yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// The edge.
    pub edge: Edge,
    /// The stretch of it that could protect the fighter.
    pub stretch: Stretch,
    /// Where it is on the edge.
    pub offset: Offset,
}

impl Candidate {
    /// The place on the edge itself.
    fn place(&self) -> Vec3 {
        self.edge.at(self.offset.along())
    }

    /// Two places of one kind are the same if this is, which counts whole game units.
    fn key(&self) -> (u32, Kind, Side, u16) {
        (self.edge.key(), self.stretch.kind, self.offset.side(), self.offset.along() as u32 as u16)
    }

    /// How good it is, up to 6. Who shoots past an end likes it, if it is the one that is nearer to the enemy.
    fn rank(&self, seeker: &Seeker) -> u32 {
        let Self { edge, stretch, offset } = self;
        let is_end = stretch.kind.is_past_end() && offset.is_at_end();
        let uses_both = Side::BOTH.into_iter().all(|side| stretch.uses(side));
        let is_good_end = is_end && (!uses_both || edge.side_of(offset.along(), seeker.threat) == offset.side());
        stretch.kind.rank() + if is_good_end { 3 } else { 0 }
    }
}

/// A place to which one gets from another one without leaving cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connected {
    /// The place.
    pub place: Candidate,
    /// How far it is along the cover.
    pub distance: f32,
    /// On which side it is.
    pub side: Side,
}

/// What is around somebody who looks for cover.
#[derive(Clone, Copy, Debug)]
pub struct CoverGround<'a> {
    /// The meshes, and how the fighter moves on them.
    pub ground: PathBuilder<'a>,
    /// The space that this is in.
    pub space: Place,
    /// Where they may be.
    pub areas: &'a Areas,
    /// What is dangerous.
    pub danger: &'a dyn Danger,
    /// Everything else.
    pub world: &'a dyn CoverWorld,
    /// When something is good cover.
    pub settings: &'a CoverSettings,
}

impl Floor for CoverGround<'_> {
    fn meshes(&self) -> &Meshes {
        self.ground.meshes
    }

    fn triangle_at(&self, position: Vec3, reach: &Reach) -> Option<TriangleAt> {
        let mut stop = Stop::at(position, place_around(position, self.space));
        self.ground.find_mesh(&mut stop, reach);
        self.ground.triangle_of(&stop)
    }

    fn water_height(&self, place: Vec3) -> f32 {
        self.ground.surroundings.water_height(place, place_around(place, self.space))
    }
}

impl CoverGround<'_> {
    /// The triangle that somebody stands on behind an edge. It is in the cell of the edge, also if the place is a little
    /// outside of that.
    fn triangle_behind(&self, edge: &Edge, place: Vec3) -> Option<TriangleAt> {
        let space = self.ground.map.info(edge.mesh).and_then(|info| info.place).unwrap_or(self.space);
        let mut stop = Stop::at(place, space);
        self.ground.find_mesh(&mut stop, &standing(self.ground.walker.moves));
        self.ground.triangle_of(&stop)
    }

    /// The triangle that somebody stands on close to one that is known.
    fn triangle_near(&self, known: Option<TriangleAt>, place: Vec3) -> Option<TriangleAt> {
        let hint = PathPoint {
            footing: known.map_or(Footing::Unknown, Footing::Triangle),
            position: place,
            tangent: Vec3::ZERO,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        let beside = self.ground.triangle_beside(&hint, place);
        beside.or_else(|| self.triangle_at(place, &standing(self.ground.walker.moves)))
    }

    /// Whether somebody of a radius can stand at a place, and nobody else does.
    fn is_open(&self, place: Vec3, at: Option<TriangleAt>, radius: f32) -> bool {
        let moves = self.ground.walker.moves;
        at.is_some_and(|at| has_room(self.ground.meshes, Location { at, position: place }, radius, moves))
            && self.world.is_free(place)
    }

    /// Whether one of several enemies near a place has nothing between them and it, as far as the meshes say.
    fn is_open_to(&self, place: Vec3, at: Option<TriangleAt>, enemies: &[Vec3]) -> bool {
        /// Who is farther away does not matter.
        const FARTHEST: f32 = 2048.0;
        enemies.iter().any(|&enemy| {
            (enemy - place).length_squared() < FARTHEST * FARTHEST
                && at.is_some_and(|at| Line::Walk.go(self, Location { at, position: place }, enemy).is_ok())
        })
    }
}

/// Looks for a place behind cover, and takes the one that it finds.
#[derive(Debug)]
pub struct CoverSearch<'a> {
    seeker: Seeker,
    around: CoverGround<'a>,
    reservations: &'a mut Reservations,
    /// Edges and places that it has come to. Nothing is looked at twice, also if the way there is too narrow and another
    /// one is looked for.
    edges: HashSet<u32>,
    places: HashSet<(u32, Kind, Side, u16)>,
    candidates: Vec<Candidate>,
    found: Option<PlaceKey>,
    /// An edge at which it does not look.
    skipped: Option<u32>,
    /// Where else the cover has to be. Then the areas of the fighter do not count for it.
    only_in: Option<Group>,
}

impl<'a> CoverSearch<'a> {
    /// A search for somebody.
    pub fn new(seeker: Seeker, around: CoverGround<'a>, reservations: &'a mut Reservations) -> Self {
        Self {
            seeker,
            around,
            reservations,
            edges: HashSet::new(),
            places: HashSet::new(),
            candidates: Vec::new(),
            found: None,
            skipped: None,
            only_in: None,
        }
    }

    /// The place that it has found, and taken for the fighter. Whoever takes it has to
    /// [give it back](Reservations::remove).
    pub fn take_found(&mut self) -> Option<PlaceKey> {
        self.found.take()
    }

    /// Does not look at an edge, such as the one where the fighter is.
    pub fn skip(&mut self, edge: u32) {
        self.skipped = Some(edge);
    }

    fn is_allowed(&self, place: Vec3) -> bool {
        match &self.only_in {
            Some(group) => group.fits_all(&Solid::Point(place).into()),
            None => self.around.areas.allow(place, self.around.ground.walker.radius),
        }
    }

    /// All places that it has come to, in this order.
    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    fn settings(&self) -> &'a CoverSettings {
        self.around.settings
    }

    /// Whether a whole edge is about where it should be.
    fn is_near(&self, edge: &MeshEdge) -> bool {
        let Self { seeker, .. } = self;
        seeker.is_in_range(edge.middle(), self.settings().edge_range) && edge.faces(seeker.threat, self.settings())
    }

    /// Adds the places behind an edge for somebody who comes from `from`.
    fn look_at_edge(&mut self, edge: &MeshEdge, pieces: Pieces<'_>, from: Vec3) {
        if self.skipped == Some(edge.key()) || !self.edges.insert(edge.key()) || !self.is_near(edge) {
            return;
        }
        let moved = self.around.world.seconds_since_move(edge);
        if moved.is_some_and(|seconds| seconds < self.settings().moved_time) {
            return;
        }
        let Some((edge, stretches)) = stretches(&self.seeker, pieces, edge, self.settings()) else { return };
        let near = edge.offset_of(from).min(edge.length).max(0.0);
        for stretch in stretches {
            for offset in self.reservations.free_places(&edge, &stretch, &self.seeker, near, self.settings()) {
                let candidate = Candidate { edge, stretch, offset };
                if self.places.insert(candidate.key()) {
                    self.candidates.push(candidate);
                }
            }
        }
    }

    /// Takes a place after `seconds` on the way there, if it is good.
    pub fn try_place(&mut self, candidate: &Candidate, seconds: f32) -> Option<PlaceKey> {
        let spots = self.good_spots(candidate, seconds)?;
        let Candidate { edge, stretch, offset } = candidate;
        let mesh_edge = MeshEdge { mesh: edge.mesh, triangle: edge.triangle, ends: edge.ends, piece: edge.pieces[0] };
        let can_move = self.around.world.seconds_since_move(&mesh_edge).is_some();
        let meshes = self.around.ground.meshes;
        let place = CoverPlace::found(&self.seeker, edge, stretch, *offset, &spots, can_move, meshes);
        self.reservations.add(place, self.seeker.width(), self.settings())
    }

    /// Where one would hide and attack at a place, if it is good.
    fn good_spots(&self, candidate: &Candidate, seconds: f32) -> Option<Spots> {
        let Self { seeker, around, .. } = self;
        let Candidate { edge, stretch, offset } = candidate;
        let settings = self.settings();
        let mut spots = self.spots(candidate)?;
        // Who leans past an end is at that place all the time.
        let leans = seeker.can_lean() && offset.is_at_end() && spots.attack_offset.is_some();
        let main = if leans { spots.attacks_from } else { spots.hides_at };
        let other = spots.attack_offset.filter(|_| !leans).map(|_| spots.attacks_from);
        let side = offset.side();
        // Behind something narrow, the weapon is beside it, and the body has to be hidden.
        let body = if stretch.is_narrow() && !stretch.goes_on(side.other()) {
            let reach = seeker.reach(stretch.kind).unwrap_or(f32::MAX);
            let inward = if side == Side::Left { -edge.along } else { edge.along };
            main + inward * reach * 0.5
        } else {
            main
        };
        let past = offset.is_at_end().then_some(side);
        let is_in_range = |place: Vec3| {
            let squared = (place - seeker.threat).length_squared();
            let crate::combat::formulas::Range { min, max } = seeker.possible;
            squared >= min * min && squared <= max * max
        };
        let threatens = |center: Vec3| around.danger.threatens(Sphere { center, radius: seeker.radius }, seconds);
        let at = around.triangle_behind(edge, main);
        let is_good = self.is_allowed(main)
            && stretch.protects(edge, body, side, seeker.threat, settings)
            && can_aim(edge, spots.attacks_from, seeker.threat, past, settings.angle_margin, settings)
            && seeker.is_in_range(main, 0.0)
            && other.is_none_or(is_in_range)
            && seeker.is_away_from_others(main, settings.other_threats)
            && around.is_open(main, at, seeker.radius)
            && other.is_none_or(|place| around.is_open(place, around.triangle_near(at, place), seeker.radius))
            && !threatens(spots.hides_at)
            && !other.is_some_and(threatens)
            && !around.is_open_to(body, around.triangle_near(at, body), &seeker.other_threats);
        if !is_good {
            return None;
        }
        if seeker.wishes.contains(Wishes::SHOOT) {
            if !stretch.kind.is_past_end()
                && let Some(ground) = around.world.ground_near(spots.attacks_from, settings.ground_height)
            {
                if spots.hides_at == spots.attacks_from {
                    spots.hides_at = ground;
                }
                spots.attacks_from = ground;
            }
            let stance = stretch.stance(seeker, *offset);
            if !around.world.can_hit(stance, side, edge.heading(), spots.attacks_from) {
                return None;
            }
        }
        Some(spots)
    }

    /// Where one would hide and attack at a place. Nothing if a ledge does not hide anybody there.
    fn spots(&self, candidate: &Candidate) -> Option<Spots> {
        let Self { seeker, .. } = self;
        let settings = self.settings();
        let Candidate { edge, stretch, offset } = candidate;
        let along = offset.along();
        let from_edge = if stretch.kind == Kind::Crouch { settings.from_edge_crouched } else { settings.from_edge };
        let margin = from_edge + seeker.radius;
        let back = edge.back * margin;
        let place = edge.at(along) + back;
        if stretch.kind == Kind::Ledge {
            let height = f32::from(seeker.heights.crouched);
            let needed = distance_behind_ledge(edge, edge.at(along), seeker.aims_at, height).unwrap_or(f32::MAX);
            let farthest = settings.from_ledge + margin;
            if needed < farthest {
                let hides_at = place + edge.back * settings.from_ledge;
                return Some(Spots { hides_at, attacks_from: place, attack_offset: Some(along) });
            }
            return (settings.ledge_part * needed < farthest).then(|| {
                let place = place + edge.back * needed * settings.ledge_part;
                Spots { hides_at: place, attacks_from: place, attack_offset: None }
            });
        }
        if !offset.is_at_end() {
            return Some(Spots { hides_at: place, attacks_from: place, attack_offset: None });
        }
        let lean = Lean {
            side: offset.side(),
            reach: seeker.reach(stretch.kind),
            radius: seeker.radius,
            enemy: seeker.threat,
        };
        let attack = lean.from(edge, stretch, place, along, settings);
        Some(Spots { hides_at: place, attacks_from: edge.at(attack) + back, attack_offset: Some(attack) })
    }

    /// The places to which one gets from one without leaving cover, up to about a distance. First come those to the left.
    pub fn connected(&mut self, from: PlaceKey, farthest: f32) -> Vec<Connected> {
        let Some(&CoverPlace { edge, offset, .. }) = self.reservations.place(from) else { return Vec::new() };
        let meshes = self.around.ground.meshes;
        let Some(pieces) = Pieces::of(meshes, edge.mesh) else { return Vec::new() };
        let Some(here) = edge.piece_at(pieces, offset.along()) else { return Vec::new() };
        // Nobody gets smaller than this on the way.
        let least = self.seeker.heights.low.min(self.seeker.heights.high);
        let ends = Side::BOTH.map(|side| pieces.last_joined(here, side));
        let Some(corners) = pieces.ends(ends[0], ends[1]) else { return Vec::new() };
        let mut found = Vec::new();
        let first = MeshEdge::with_piece(edge.mesh, pieces, edge.pieces[0], corners);
        let reached = self.along_edge(&first, ends, pieces, least, offset.along(), 0.0, &mut found);
        for side in Side::BOTH {
            let mut last = ends[side.index()];
            let mut distance = match side {
                _ if !reached[side.index()] => f32::MAX,
                Side::Left => offset.along(),
                Side::Right => edge.length - offset.along(),
            };
            // Cover can go around in a circle. People go around it until they have walked too far, which they never have
            // if it has no length.
            let mut steps_in_place = 0;
            while distance < farthest && steps_in_place < pieces.0.covers.len() {
                let Some(next) = pieces.next_joined(last, side) else { break };
                if pieces.height_between(last, next, side).is_none_or(|height| height < least) {
                    break;
                }
                last = pieces.last_joined(next, side);
                let (ends, near) = match side {
                    Side::Left => ([last, next], f32::MAX),
                    Side::Right => ([next, last], f32::MIN),
                };
                let Some(corners) = pieces.ends(ends[0], ends[1]) else { break };
                let piece = if side == Side::Left { pieces.last(last, side) } else { next };
                let next = MeshEdge::with_piece(edge.mesh, pieces, piece, corners);
                let reached = self.along_edge(&next, ends, pieces, least, near, distance, &mut found);
                let length = (corners[1] - corners[0]).length();
                let before = distance;
                distance += if reached[side.index()] { length } else { f32::MAX };
                steps_in_place = if distance > before { 0 } else { steps_in_place + 1 };
            }
        }
        found
    }

    /// Adds the places behind one edge to which one gets from a place behind it, or from one of its ends. Says for both
    /// ends whether one gets there.
    #[expect(clippy::too_many_arguments, reason = "the state of a walk along several edges")]
    fn along_edge(
        &self,
        place: &MeshEdge,
        part: [u16; 2],
        pieces: Pieces<'_>,
        least: u8,
        near: f32,
        distance: f32,
        found: &mut Vec<Connected>,
    ) -> [bool; 2] {
        let settings = self.settings();
        if !self.is_near(place) {
            return [false; 2];
        }
        let Some((edge, stretches)) = stretches(&self.seeker, pieces, place, settings) else { return [false; 2] };
        let mut free = self.reservations.free_around(&edge, near);
        if stretches.iter().any(|stretch| stretch.heights[0] < least) {
            free = up_to_gaps(&edge, pieces, near, least, free);
        }
        let end = |side: Side| Some(pieces.get(part[side.index()])?.part(side) * edge.length);
        if part[0] > edge.pieces[0] {
            free.0[0] = free.0[0].max(end(Side::Left).unwrap_or(0.0));
        }
        free.0[0] = free.0[0].max(0.0);
        if part[1] < edge.pieces[1] {
            free.0[1] = free.0[1].min(end(Side::Right).unwrap_or(f32::MAX));
        }
        let here = near.min(edge.length).max(0.0);
        for stretch in stretches.into_iter().filter(|stretch| free.overlaps(stretch.ends)) {
            for offset in self.reservations.free_places(&edge, &stretch, &self.seeker, near, settings) {
                let along = offset.along();
                if !free.contains(along) {
                    continue;
                }
                let side = if here > along { Side::Left } else { Side::Right };
                let offset = if offset.is_at_end() { offset } else { Offset::new(along, side, false) };
                let gone = match side {
                    Side::Left => here - offset.along(),
                    Side::Right => offset.along() - here,
                };
                found.push(Connected { place: Candidate { edge, stretch, offset }, distance: gone + distance, side });
            }
        }
        [free.0[0] <= TINY, free.0[1] >= edge.length - TINY]
    }
}

/// Cuts off what one only reaches past pieces that are too low.
fn up_to_gaps(edge: &Edge, pieces: Pieces<'_>, near: f32, least: u8, Free([mut from, mut to]): Free) -> Free {
    let [first, last] = edge.pieces;
    let here = edge.piece_at(pieces, near);
    let is_low = |number: &u16| pieces.get(*number).is_some_and(|piece| piece.height() < least);
    let end = |number: u16, side: Side| pieces.get(number).map(|piece| piece.part(side) * edge.length);
    let (left, right) = if near <= 0.0 {
        (None, Some(first))
    } else if near >= edge.length {
        (Some(last), None)
    } else {
        (here, here)
    };
    if let Some(gap) = left.and_then(|left| (first..=left).rev().find(is_low)) {
        from = from.max(end(gap, Side::Right).unwrap_or(from));
    }
    if let Some(gap) = right.and_then(|right| (right..=last).find(is_low)) {
        to = to.min(end(gap, Side::Left).unwrap_or(to));
    }
    Free([from, to])
}

impl Covers for CoverSearch<'_> {
    fn begin(&mut self) {
        if let Some(old) = self.found.take() {
            self.reservations.remove(old);
        }
    }

    fn has_cover(&self, spot: &Spot) -> bool {
        /// The flags of a triangle for each of its edges.
        const HAS_COVER: u32 = 7 << 16;
        let Location { at, position } = spot.place;
        let triangle =
            (self.around.ground.meshes.get(at.mesh())).and_then(|mesh| mesh.triangles.get(usize::from(at.triangle())));
        triangle.is_some_and(|triangle| triangle.flags & HAS_COVER != 0)
            && self.seeker.is_in_range(position, self.settings().triangle_range)
    }

    fn places(&mut self, spot: &Spot) -> Vec<Covered> {
        let Location { at, position } = spot.place;
        let meshes = self.around.ground.meshes;
        let Some(mesh) = meshes.get(at.mesh()) else { return Vec::new() };
        let form = f4_forms::Link::new(meshes.id(at.mesh()));
        let pieces = Pieces(mesh);
        let known = self.candidates.len();
        for edge in MeshEdge::on_triangle(form, pieces, at.triangle()) {
            self.look_at_edge(&edge, pieces, position);
        }
        self.candidates[known..]
            .iter()
            .map(|candidate| Covered { place: candidate.place(), rank: candidate.rank(&self.seeker) })
            .collect()
    }

    fn is_good(&mut self, number: usize, spot: &Spot) -> bool {
        let Some(&candidate) = self.candidates.get(number) else { return false };
        let found = self.try_place(&candidate, spot.walked / self.seeker.speed);
        if found.is_some() {
            self.begin();
            self.found = found;
        }
        found.is_some()
    }

    fn stands_at(&self) -> Option<Vec3> {
        Some(self.reservations.place(self.found?)?.stands_at())
    }
}

impl CoversAlongPath for CoverSearch<'_> {
    fn range(&self) -> Range {
        let Seeker { threat, liked, .. } = self.seeker;
        Range { target: threat, least: liked.min, most: liked.max }
    }

    fn is_enemy_lost(&self) -> bool {
        self.seeker.wishes.contains(Wishes::ENEMY_IS_LOST)
    }

    fn expect_enemy(&mut self, place: Vec3) {
        let seeker = &mut self.seeker;
        seeker.aims_at += place - seeker.threat;
        seeker.threat = place;
        seeker.wishes |= Wishes::KEEP_SIDE;
    }

    fn look_in(&mut self, area: Group) {
        self.edges.clear();
        self.places.clear();
        self.candidates.clear();
        self.only_in = Some(area);
    }
}
