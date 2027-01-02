//! One picture while a thing is held: where it is, and whether it may stay there.

use f4_core::maths::{AngleOrder, Transform, rotation::to_angles};
use f4_physics::{BodyKey, Near, Pose, Shape};
use glam::{Quat, Vec3};

use super::{
    Footing, Hold, Item, Kind, Purpose, Rules, Surroundings, View, add_new, along,
    hold::standing,
    layer, magnet, snap, sought,
    wall::{self, Lean},
};
use crate::settlement::{
    placement::{Ground, Problem, Spot},
    snapping::{Steps, snap_to_grid},
};

/// Why a thing cannot be put down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Nobody has looked yet.
    Unknown,
    /// Nothing is below it.
    Floats,
    /// It is in something else.
    Blocked,
    /// One of its wires would be too long or go through something.
    Wires,
    /// Not enough of it stands on something.
    Unsupported,
    /// It can only be a part of something else.
    Alone,
    /// It is too near to something that keeps room around it.
    Crowded,
    /// The last thing was built too short a time ago.
    Waiting,
    /// The place itself does not fit.
    Place(Problem),
}

/// What goes along with a held thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    /// Whether all of its wires can go along.
    pub wires_fit: bool,
    /// Whether all things that go along are inside the settlement.
    pub is_inside: bool,
}

/// A thing that the player is about to put somewhere, from picture to picture.
#[derive(Clone, Debug)]
pub struct Placing<T> {
    /// How it is held.
    pub hold: Hold,
    /// Why it cannot be put down now, if anything is wrong.
    pub obstacle: Option<Obstacle>,
    /// What it snapped to last.
    pub snapped_to: Option<T>,
    /// What it would belong to if it were put down.
    pub rests_on: Option<T>,
    /// The ground below it.
    pub footing: Footing<T>,
    /// Whether it is snapped to something, to which a sound belongs when that begins.
    pub is_snapped: bool,
}

/// Where a thing is in a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Its place.
    pub place: Vec3,
    /// How it is turned about the vertical axis.
    pub heading: f32,
    /// Whether it may be put down there.
    pub fits: bool,
}

/// What is asked about one picture.
#[derive(Debug)]
struct Look<'a, S: Surroundings> {
    around: &'a S,
    item: &'a Item<'a>,
    view: &'a View,
    /// Where the thing was in the last picture.
    shown: &'a Transform,
    rules: &'a Rules,
    /// How a thing is that is moved with others.
    group: Option<Vec3>,
}

/// What is found out on the way to the next place.
#[derive(Debug)]
struct Draft<T> {
    /// Where the thing is held.
    held: Vec3,
    /// Where it comes down to.
    place: Vec3,
    heading: f32,
    footing: Footing<T>,
    /// What it may go through, as it stands on it or is put against it.
    things: Vec<T>,
    parts: Vec<BodyKey>,
    /// What it is put against.
    leans_on: Option<T>,
    /// Whether it has come to the ground or to a wall.
    is_down: bool,
    /// Whether a point was found to snap to, even if it does not fit there.
    has_point: bool,
    is_snapped: bool,
    is_blocked: bool,
}

impl<T> Default for Placing<T> {
    fn default() -> Self {
        Self {
            hold: Hold::default(),
            obstacle: Some(Obstacle::Unknown),
            snapped_to: None,
            rests_on: None,
            footing: Footing::default(),
            is_snapped: false,
        }
    }
}

impl<T: Copy + PartialEq> Draft<T> {
    /// Takes over where something is put against a wall or ceiling.
    fn lean(&mut self, lean: &Lean<T>) {
        self.is_down = lean.holds;
        lean.things.iter().for_each(|&thing| add_new(&mut self.things, thing));
        lean.parts.iter().for_each(|&part| add_new(&mut self.parts, part));
        if lean.holds {
            self.leans_on = self.things.first().copied();
        }
    }
}

impl<T: Copy + PartialEq> Placing<T> {
    /// Moves the thing for the next picture, and finds out whether it may be put down there.
    ///
    /// `shown` is where it was in the last one. If it is moved together with others, `group` is how far it was from the
    /// one that stands on the ground. `carry` moves what goes along. `is_waiting` as long as nothing can be built yet.
    #[expect(clippy::too_many_arguments, reason = "each is something else that the place depends on")]
    pub fn frame<S: Surroundings<Thing = T>>(
        &mut self,
        around: &S,
        item: &Item<'_>,
        view: &View,
        shown: &Transform,
        group: Option<Vec3>,
        rules: &Rules,
        steps: &Steps,
        is_waiting: bool,
        carry: impl FnOnce(Vec3, f32) -> Carried,
    ) -> Frame {
        let look = Look { around, item, view, shown, rules, group };
        let mut draft = self.begin(&look);
        if !item.blocks.is_empty() {
            if group.is_none() && !item.points.is_empty() && item.points.len() < rules.most_points as usize {
                self.snap(&look, &mut draft);
            } else {
                self.lay_on_grid(&look, &mut draft, steps);
            }
            if draft.is_snapped && !draft.is_down {
                draft.is_down = item.sink_depth == 0.0 || draft.footing.fits_depth;
            }
        }
        self.is_snapped = draft.is_snapped;
        let origin = self.footing_origin(&look);
        look.put_down(&mut draft, self.hold.is_level);
        let place = look.choose(&draft, origin);
        let carried = carry(place, draft.heading);
        let fits = !item.blocks.is_empty() && self.judge(&look, &mut draft, place, carried, is_waiting);
        Frame { place, heading: draft.heading, fits }
    }

    /// How high the thing is held, before anything else is looked at.
    fn footing_origin<S: Surroundings<Thing = T>>(&self, look: &Look<'_, S>) -> f32 {
        (self.hold.pose(look.view).0 - look.group.unwrap_or_default()).z
    }

    /// Holds the thing in the view, and lets it drop if the ground is near.
    fn begin<S: Surroundings<Thing = T>>(&mut self, look: &Look<'_, S>) -> Draft<T> {
        let Look { around, item, view, rules, .. } = *look;
        let (held, mut heading) = self.hold.pose(view);
        let mut place = held - look.group.unwrap_or_default();
        let mut footing = Footing::default();
        if !item.blocks.is_empty() {
            footing = Footing::find(around, item, &standing(place, heading), Purpose::Hold, view.eyes, rules);
            heading += item.facing.unwrap_or(0.0);
        }
        if !self.hold.is_level {
            if item.traits.hangs {
                place.z = footing.height.map_or(place.z, |ground| place.z.max(ground + item.foot));
            } else if let Some(height) = footing.drop_to(around, item, place, rules) {
                place.z = height;
            }
        }
        self.footing = footing.clone();
        Draft {
            held,
            place,
            heading,
            footing,
            things: Vec::new(),
            parts: Vec::new(),
            leans_on: None,
            is_down: false,
            has_point: false,
            is_snapped: false,
            is_blocked: false,
        }
    }

    /// Looks for a point to snap to, and goes there if the thing fits.
    fn snap<S: Surroundings<Thing = T>>(&mut self, look: &Look<'_, S>, draft: &mut Draft<T>) {
        let Look { around, item, view, rules, .. } = *look;
        if item.facing.is_some() {
            let lean = look.lean(draft, draft.place);
            draft.place = lean.place;
            if lean.holds {
                draft.heading = lean.heading + item.facing.unwrap_or(0.0);
            }
            draft.lean(&lean);
        }
        let at = standing(draft.place, draft.heading);
        let (count, found) = snap::find(around, item, &at, &mut self.hold.candidate);
        self.hold.candidates = count;
        let Some(snap) = found else { return };
        let Some(target) = around.neighbor(snap.to.thing) else { return };
        let (place, heading) = snap.pose(&at, draft.heading);
        let new = standing(place, heading);
        let footing = Footing::find(around, item, &new, Purpose::Snap(snap.to.thing), view.eyes, rules);
        for &thing in footing.rests_on.iter().chain(&footing.supports) {
            if around.neighbor(thing).is_some_and(|thing| thing.place.translation.z != place.z) {
                add_new(&mut draft.things, thing);
            }
        }
        if !item.traits.must_snap && item.facing.is_none() {
            let part = footing.rests_on_part.filter(|_| footing.is_ground);
            let mut allowed = snap::Allowed { things: &mut draft.things, part };
            let shown = to_angles(AngleOrder::Zxy, &look.shown.rotation).z;
            draft.is_blocked = snap::is_blocked(around, item, &new, shown, &snap, &mut allowed, rules);
        }
        if draft.is_blocked {
            return;
        }
        self.snapped_to = Some(snap.to.thing);
        draft.is_blocked = !item.traits.must_snap && snap::is_buried(item, &new, &footing);
        draft.is_down &= !draft.is_blocked;
        draft.place = place;
        draft.heading = heading;
        draft.has_point = true;
        draft.is_snapped = !draft.is_blocked;
        if draft.is_snapped && item.traits.stacks_when_snapped {
            self.rests_on = Some(snap.to.thing);
        }
        debug_assert!(target.points.contains(&snap.to.point), "the point is one of the thing");
    }

    /// Turns a thing without points so that it fits to its neighbor, if the settings want that.
    ///
    /// The original works out a place on the grid too, and then does not use it.
    fn lay_on_grid<S: Surroundings<Thing = T>>(&mut self, look: &Look<'_, S>, draft: &mut Draft<T>, steps: &Steps) {
        let Look { around, item, view, .. } = *look;
        self.hold.candidate = 0;
        self.hold.candidates = 0;
        if !look.rules.uses_grid {
            return;
        }
        let tilt = look.tilt().with_z(draft.heading);
        let at = Transform {
            rotation: f4_core::maths::rotation::from_angles(AngleOrder::Zxy, tilt),
            translation: draft.held,
            scale: 1.0,
        };
        let neighbor = magnet::nearest(around, item, &at).and_then(|thing| around.neighbor(thing));
        if let Some(neighbor) = neighbor {
            let angles = look.tilt().with_z(view.heading + self.hold.heading);
            let (place, angles) = snap_to_grid(&neighbor.place, self.hold.place(view), angles, true, steps);
            let offset = standing(Vec3::ZERO, angles.z).rotation * self.hold.middle;
            let place = place - offset.with_z(0.0);
            (draft.held, draft.heading) = self.hold.turn_around_middle(view, place, angles.z, 0.0);
            draft.is_snapped = true;
        }
    }

    /// Whether the thing may stay where it is now. Remembers what is wrong, and what it would belong to.
    fn judge<S: Surroundings<Thing = T>>(
        &mut self,
        look: &Look<'_, S>,
        draft: &mut Draft<T>,
        place: Vec3,
        carried: Carried,
        is_waiting: bool,
    ) -> bool {
        let Look { item, .. } = *look;
        let is_inside = !draft.is_snapped && look.is_inside_something(draft, place);
        if !draft.is_snapped {
            draft.is_blocked |= is_inside && draft.is_down;
        }
        if draft.is_blocked {
            self.obstacle = Some(Obstacle::Blocked);
        }
        if !carried.wires_fit {
            self.obstacle = Some(Obstacle::Wires);
        }
        let is_sunk = item.can_sink() && draft.footing.fits_depth;
        let holds = draft.is_snapped || draft.is_down || is_sunk;
        let mut fits = !is_inside && carried.wires_fit && holds;
        if !fits && !draft.is_down && !draft.is_snapped && !is_inside && !draft.is_blocked {
            self.obstacle = Some(Obstacle::Floats);
        }
        if fits && !carried.is_inside {
            self.obstacle = Some(Obstacle::Place(Problem::Outside));
            fits = false;
        }
        if is_waiting {
            self.obstacle = Some(Obstacle::Waiting);
            return false;
        }
        if !fits {
            self.obstacle = self.obstacle.or(Some(Obstacle::Blocked));
            return false;
        }
        if let Some(problem) = look.problem_of_place(place, &self.footing) {
            self.obstacle = Some(Obstacle::Place(problem));
            return false;
        }
        if draft.is_blocked {
            return false;
        }
        self.obstacle = look.obstacle(draft, place);
        if self.obstacle.is_some() {
            return false;
        }
        if !(draft.is_snapped && item.traits.stacks_when_snapped) {
            self.rests_on = if item.facing.is_none() && !item.traits.hangs {
                draft.footing.rests_on.filter(|_| !draft.is_snapped)
            } else {
                draft.leans_on.filter(|_| draft.is_down)
            };
        }
        true
    }
}

impl<S: Surroundings> Look<'_, S> {
    /// How the thing leans, as the angles about the other axes. Building does not change them.
    fn tilt(&self) -> Vec3 {
        to_angles(AngleOrder::Zxy, &self.shown.rotation)
    }

    /// Puts the thing against the wall before it.
    fn lean(&self, draft: &mut Draft<S::Thing>, place: Vec3) -> Lean<S::Thing> {
        let angles = self.tilt().with_z(draft.heading);
        wall::lean(self.around, self.item, self.view, place, angles, &mut draft.footing, self.rules)
    }

    /// Brings what has not snapped to the ground, to a wall or to the ceiling.
    fn put_down(&self, draft: &mut Draft<S::Thing>, is_level: bool) {
        /// How near to the ground something that is moved by hand has to be to stand there.
        const TOUCHES: f32 = 0.1;
        let Self { around, item, rules, .. } = *self;
        if !item.blocks.is_empty() && !draft.is_snapped && !draft.has_point {
            draft.place.z = draft.footing.lift(item, draft.place.z);
            if item.sink_depth == 0.0 || !draft.footing.fits_depth {
                if item.facing.is_some() {
                    let lean = self.lean(draft, draft.held);
                    draft.held = lean.place;
                    draft.heading = lean.heading + item.facing.unwrap_or(0.0);
                    draft.lean(&lean);
                } else if item.traits.hangs {
                    let (held, heading) = (draft.held, draft.heading);
                    let lean = wall::hang(around, item, self.shown, held, heading, &draft.footing, rules);
                    draft.held = lean.place;
                    draft.lean(&lean);
                } else if is_level {
                    let gap = |ground: f32| (draft.place.z - item.foot - ground).abs();
                    draft.is_down = draft.footing.height.is_some_and(|ground| gap(ground) < TOUCHES);
                } else {
                    let height = draft.footing.drop_to(around, item, draft.place, rules);
                    draft.is_down = height.is_some();
                    draft.place.z = height.unwrap_or(draft.place.z);
                }
            }
        }
        if item.sink_depth != 0.0 && !draft.footing.fits_depth && !draft.is_snapped {
            draft.place.z = draft.footing.lift(item, draft.place.z);
        }
    }

    /// Where the thing goes at last. `origin` is how high the one on the ground was held.
    fn choose(&self, draft: &Draft<S::Thing>, origin: f32) -> Vec3 {
        let Self { item, .. } = *self;
        let is_leaning = item.facing.is_some() && !draft.is_snapped || item.traits.hangs;
        if self.group.is_some() && item.facing.is_none() {
            draft.held + Vec3::Z * (draft.place.z - origin)
        } else if is_leaning && draft.is_down {
            draft.held
        } else {
            draft.place
        }
    }

    /// Whether the thing is in something else, besides what it stands on.
    ///
    /// This asks about the last picture, as the original does: its bodies follow only after a picture is done.
    fn is_inside_something(&self, draft: &mut Draft<S::Thing>, place: Vec3) -> bool {
        let Self { around, item, .. } = *self;
        let is_standing = item.facing.is_none();
        if is_standing && draft.footing.is_blocked {
            return true;
        }
        if let Some(thing) = draft.footing.rests_on
            && around.neighbor(thing).is_some_and(|other| place.z >= other.place.point(other.bounds.max).z)
        {
            add_new(&mut draft.things, thing);
        }
        draft.footing.supports.iter().for_each(|&thing| add_new(&mut draft.things, thing));
        if item.traits.hangs {
            let ceiling = draft.footing.ceiling.as_ref().and_then(|ceiling| ceiling.part);
            ceiling.into_iter().for_each(|part| add_new(&mut draft.parts, part));
        }
        if is_standing {
            draft.footing.rests_on_part.into_iter().for_each(|part| add_new(&mut draft.parts, part));
        }
        wall::is_inside_something(around, item, self.shown, &draft.things, &draft.parts)
    }

    /// What is wrong with the place itself, whatever stands there.
    fn problem_of_place(&self, place: Vec3, footing: &Footing<S::Thing>) -> Option<Problem> {
        let Self { around, item, .. } = *self;
        if !around.is_inside(place) {
            return Some(Problem::Outside);
        }
        let touching = self.water_around(place);
        let spot = Spot {
            height: place.z,
            water: around.water(place),
            touching: &touching,
            is_dirt: item.traits.needs == Ground::Dirt && self.is_on_dirt(place),
            is_sunk: item.sink_depth != 0.0 && footing.fits_depth,
        };
        item.traits.needs.problem(&spot)
    }

    /// The bodies of water that touch a place, with the height of each.
    fn water_around(&self, place: Vec3) -> Vec<Option<f32>> {
        let bounds = f4_physics::Bounds { min: place - Vec3::ONE, max: place + Vec3::ONE };
        let mut bodies = Vec::new();
        self.around.physics().bodies_in(bounds, sought(&[layer::WATER]), &mut bodies);
        let height = |body| {
            let thing = self.around.owner(body).and_then(|thing| self.around.neighbor(thing));
            thing.filter(|thing| thing.kind == Kind::Water).map(|water| water.place.translation.z)
        };
        bodies.into_iter().map(height).collect()
    }

    /// Whether plants could grow at a place.
    fn is_on_dirt(&self, place: Vec3) -> bool {
        use layer::{ANIMATED, GROUND, STATIC, TERRAIN, TRANSPARENT, TREES};
        const ABOVE: f32 = 128.0;
        const BELOW: f32 = 256.0;
        let way = [place + Vec3::Z * ABOVE, place - Vec3::Z * BELOW];
        let layers = sought(&[STATIC, ANIMATED, TRANSPARENT, TREES, TERRAIN, GROUND]);
        let is_dirt = |hit: &f4_physics::Hit| self.around.soil(hit.surface).is_dirt;
        !self.around.is_under_water(place) && along(self.around, way, layers).first().is_some_and(is_dirt)
    }

    /// What is wrong with how the thing stands at a place that fits.
    fn obstacle(&self, draft: &Draft<S::Thing>, place: Vec3) -> Option<Obstacle> {
        let Self { item, .. } = *self;
        let is_sunk = item.sink_depth != 0.0 && draft.footing.fits_depth;
        if draft.is_snapped {
            None
        } else if draft.footing.is_unsupported && !is_sunk {
            Some(Obstacle::Unsupported)
        } else if item.traits.must_snap {
            Some(Obstacle::Alone)
        } else {
            self.is_crowded(place).then_some(Obstacle::Crowded)
        }
    }

    /// Whether something else that keeps room around it is in the room that this thing keeps.
    fn is_crowded(&self, place: Vec3) -> bool {
        use layer::{ANIMATED, BIPED, CLUTTER, LARGE_CLUTTER, NOT_COLLIDABLE, STATIC};
        let Self { around, item, .. } = *self;
        if item.traits.clear <= 0.0 {
            return false;
        }
        let shape = Shape::Sphere { center: Vec3::ZERO, radius: item.traits.clear };
        let sought = sought(&[STATIC, ANIMATED, CLUTTER, BIPED, NOT_COLLIDABLE, LARGE_CLUTTER]);
        let pose = Pose { position: place, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        around.physics().closest(&Near { shape: &shape, pose, distance: 0.0, sought }, &mut hits);
        let others = hits.iter().filter_map(|hit| around.neighbor(around.owner(hit.body)?));
        others.into_iter().any(|other| other.clear != 0.0)
    }
}
