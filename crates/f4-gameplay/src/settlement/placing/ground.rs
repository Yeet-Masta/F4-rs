//! What is below a thing that is held, and above it.

use f4_core::maths::Transform;
use f4_physics::{BodyKey, Hit, Near, Pose, Shape, Sweep};
use glam::{Quat, Vec3};

use super::{
    InTheWay, Item, JOINED, Kind, Rules, Soil, Surroundings, add_new, along, filter_of, floors, in_the_way,
    is_of_people,
    item::{bounds_at, meters},
    layer, sought,
};

/// What a thing is above or below of.
#[derive(Clone, Debug, PartialEq)]
pub struct Footing<T> {
    /// What it would stand on.
    pub rests_on: Option<T>,
    /// The joined mesh that it would stand on.
    pub rests_on_part: Option<BodyKey>,
    /// Everything that it would stand on with a corner.
    pub supports: Vec<T>,
    /// How high the ground is, where the thing would touch it first.
    pub height: Option<f32>,
    /// How high it is below the origin of the thing.
    pub height_in_middle: Option<f32>,
    /// What is above, if the player looks up to it.
    pub ceiling: Option<Ceiling<T>>,
    /// How much of the thing is in the ground.
    pub sunk: Option<f32>,
    /// Where its highest point is.
    pub top: f32,
    /// How high it is.
    pub size: f32,
    /// Whether it may be that deep in the ground.
    pub fits_depth: bool,
    /// Whether that is ground, where plants can grow and things can sink in, and not only a floor.
    pub is_ground: bool,
    /// Whether less than three of its corners and its middle stand on something.
    pub is_unsupported: bool,
    /// Whether something is between its lower side and the ground.
    pub is_blocked: bool,
}

/// What is above a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ceiling<T> {
    /// How high it is.
    pub height: f32,
    /// What it belongs to.
    pub thing: Option<T>,
    /// The joined mesh that it is.
    pub part: Option<BodyKey>,
}

/// Why somebody looks for the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose<T> {
    /// To hold something there.
    Hold,
    /// To hold something that snaps to this.
    Snap(T),
    /// To let something fall that stands there.
    Fall(T),
}

/// Something that a thing can stand on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Floor<T> {
    /// Where it was met.
    pub hit: Hit,
    /// What it belongs to.
    pub thing: Option<T>,
    /// The joined mesh that it is.
    pub part: Option<BodyKey>,
}

/// What counts as a floor.
#[derive(Clone, Copy, Debug)]
pub(super) struct Floors<T> {
    /// This does not.
    pub ignored: Option<T>,
    /// Whether all that does not move counts, and not only what things may be put on.
    pub is_any: bool,
    /// Whether it may be where the player does not see it.
    pub is_unseen: bool,
    /// The layer of the thing that asks. Parts of people find nothing.
    pub layer: u8,
}

impl<T: Copy + PartialEq> Floors<T> {
    /// The first of some hits that is a floor, or a ceiling.
    fn first<S: Surroundings<Thing = T>>(&self, around: &S, hits: Vec<Hit>, rules: &Rules) -> Option<Floor<T>> {
        hits.into_iter().find_map(|hit| self.accept(around, hit, rules))
    }

    fn accept<S: Surroundings<Thing = T>>(&self, around: &S, hit: Hit, rules: &Rules) -> Option<Floor<T>> {
        let is_steep = hit.normal.z.abs() <= rules.flattest;
        if is_steep || is_of_people(self.layer) || !self.is_unseen && !around.is_in_view(hit.point) {
            return None;
        }
        match in_the_way(around, &hit) {
            InTheWay::Never => None,
            InTheWay::Part => {
                let is_joined = filter_of(around, &hit).group == JOINED;
                Some(Floor { hit, thing: None, part: is_joined.then_some(hit.body) })
            }
            InTheWay::Thing(thing, kind) => {
                let holds = match kind {
                    Kind::Land => true,
                    Kind::Solid { is_stackable } => self.is_any || is_stackable || around.soil(hit.surface).is_dirt,
                    Kind::Tree => around.soil(hit.surface).is_dirt,
                    Kind::Plant
                    | Kind::Wire
                    | Kind::Door { .. }
                    | Kind::Person
                    | Kind::Player
                    | Kind::Water
                    | Kind::Other => false,
                };
                (holds && self.ignored != Some(thing)).then_some(Floor { hit, thing: Some(thing), part: None })
            }
        }
    }

    /// The first floor below or above a shape that is moved from a place to another one.
    pub(super) fn sweep<S: Surroundings<Thing = T>>(
        &self,
        around: &S,
        sweep: &Sweep<'_>,
        rules: &Rules,
    ) -> Option<Floor<T>> {
        let mut hits = Vec::new();
        around.physics().sweep_all(sweep, &mut hits);
        self.first(around, hits, rules)
    }
}

impl<T> Default for Footing<T> {
    /// Nothing is known.
    fn default() -> Self {
        Self {
            rests_on: None,
            rests_on_part: None,
            supports: Vec::new(),
            height: None,
            height_in_middle: None,
            ceiling: None,
            sunk: None,
            top: 0.0,
            size: 0.0,
            fits_depth: true,
            is_ground: false,
            is_unsupported: false,
            is_blocked: false,
        }
    }
}

/// How far down from `top` to `bottom` the ground is looked for.
#[derive(Clone, Copy, Debug)]
struct Way {
    top: f32,
    bottom: f32,
}

impl<T: Copy + PartialEq> Footing<T> {
    /// Looks for the ground below a thing that stands `at` a place, and for a ceiling between it and `eyes`, which is how
    /// high the eyes of the player are.
    pub fn find<S: Surroundings<Thing = T>>(
        around: &S,
        item: &Item<'_>,
        at: &Transform,
        purpose: Purpose<T>,
        eyes: f32,
        rules: &Rules,
    ) -> Self {
        let mut found = Self::default();
        let Some(side) = item.side() else {
            // Nothing is asked about what has no solid parts at all.
            found.fits_depth = item.sides().is_empty();
            return found;
        };
        let (falls, ignored) = match purpose {
            Purpose::Hold => (false, None),
            Purpose::Snap(thing) => (false, Some(thing)),
            Purpose::Fall(thing) => (true, Some(thing)),
        };
        let is_any = item.traits.stands_on_all || falls;
        let seen = Floors { ignored, is_any, is_unseen: false, layer: 0 };

        found.ceiling = (!falls).then(|| ceiling(around, item, at, &seen, eyes, rules)).flatten();
        let way = found.way_down(item, at, falls, eyes);
        let from = at.translation.with_z(way.top);
        let from = from.with_z(from.z + found.evasion(side, &Transform { translation: from, ..*at }, eyes));
        let to = at.translation.with_z(way.bottom);
        let pose = Pose { position: from, rotation: Quat::from_mat3(&at.rotation) };
        let sweep = Sweep { shape: side, from: pose, to, sought: floors() };
        let Some(floor) = (Floors { is_unseen: falls, ..seen }).sweep(around, &sweep, rules) else {
            found.fits_depth = false;
            return found;
        };
        let ground = floor.hit.point.z;
        found.height = Some(ground);
        found.rests_on = floor.thing;
        found.rests_on_part = floor.part;

        let is_supported = found.find_support(around, item, at, ground, &seen, rules);
        found.is_unsupported = ignored.is_none() && !is_supported;
        found.is_blocked = !item.traits.ignores_ground && is_blocked(around, item, at, ground, rules);
        found.is_ground = item.traits.stands_on_all || is_ground(around, &floor);
        found.sink(item, at, ground, is_supported, rules);
        let below = along(around, [from, to], floors());
        found.height_in_middle = seen.first(around, below, rules).map_or(Some(ground), |floor| Some(floor.hit.point.z));
        found
    }

    /// From where to where the ground is looked for.
    fn way_down(&self, item: &Item<'_>, at: &Transform, falls: bool, eyes: f32) -> Way {
        let bottom = bottom(item, at);
        let top = if falls { bottom } else { (bottom + above(item)).max(eyes) };
        let depth = match falls {
            _ if item.can_sink() => 0.0,
            true => 256.0,
            false if item.traits.stands_on_all => 32.0,
            false => 128.0,
        };
        Way { top: self.ceiling.as_ref().map_or(top, |ceiling| top.min(ceiling.height)), bottom: bottom - depth }
    }

    /// How much higher the search for the ground begins, for a side that would go through the ceiling.
    ///
    /// The original wants to begin lower by as much as is above the ceiling, but multiplies with the units of a meter
    /// where it should divide. So it begins thousands of times deeper, and finds no ground below the thing.
    fn evasion(&self, side: &Shape, at: &Transform, eyes: f32) -> f32 {
        let Some(ceiling) = self.ceiling.as_ref().map(|ceiling| ceiling.height) else { return 0.0 };
        let top = bounds_at(side, &Transform { scale: 1.0, ..*at }).max.z;
        if top > ceiling && top > eyes { meters(meters(ceiling - top)) } else { 0.0 }
    }

    /// Whether at least three of the corners and the middle stand on something. Adds what they stand on.
    fn find_support<S: Surroundings<Thing = T>>(
        &mut self,
        around: &S,
        item: &Item<'_>,
        at: &Transform,
        ground: f32,
        floors_of: &Floors<T>,
        rules: &Rules,
    ) -> bool {
        const ENOUGH: usize = 3;
        let needs_none =
            item.traits.hangs || item.facing.is_some() || item.sink_depth != 0.0 && item.traits.needs_no_support;
        if needs_none {
            return true;
        }
        let deeper = deeper(item, rules);
        let top = start(item, ground, rules);
        let mut count = 0;
        for corner in corners(item, rules).into_iter().chain([Vec3::ZERO]) {
            let from = at.point(corner).with_z(top);
            let to = from.with_z(top - (rules.support_length + deeper));
            let Some(floor) = floors_of.first(around, along(around, [from, to], floors()), rules) else { continue };
            count += 1;
            if let Some(thing) = floor.thing {
                add_new(&mut self.supports, thing);
            }
        }
        count >= ENOUGH
    }

    /// Works out how deep the thing is in the ground.
    fn sink(&mut self, item: &Item<'_>, at: &Transform, ground: f32, is_supported: bool, rules: &Rules) {
        let bottom = at.point(item.bounds.min).z;
        self.top = at.point(item.bounds.max).z;
        self.size = item.height();
        if item.can_sink() && self.is_ground && (bottom..=self.top).contains(&ground) {
            self.sunk = Some((self.size - (self.top - ground)).max(0.0));
        }
        let fits = !item.can_sink() || self.sunk.is_some_and(|sunk| sunk <= item.sink_depth);
        self.fits_depth = self.is_ground && fits;
        if !is_supported && item.can_sink() && self.sunk.is_some_and(|sunk| sunk > rules.support_length) {
            self.is_unsupported = false;
        }
    }

    /// Keeps a thing from being below the ground. What can sink, and is too deep, comes up as far as it has to.
    pub(super) fn lift(&mut self, item: &Item<'_>, height: f32) -> f32 {
        let Some(ground) = self.height.filter(|_| !item.traits.hangs) else { return height };
        if item.sink_depth != 0.0 && self.is_ground {
            if !self.fits_depth && self.top - self.size <= ground {
                self.fits_depth = true;
                return ground - item.sink_depth + item.foot;
            }
            height
        } else {
            height.max(ground + item.foot)
        }
    }

    /// Where a thing drops to by itself, if the ground is near enough and the player sees it.
    pub(super) fn drop_to<S: Surroundings<Thing = T>>(
        &self,
        around: &S,
        item: &Item<'_>,
        place: Vec3,
        rules: &Rules,
    ) -> Option<f32> {
        /// So close to the ground it does not matter whether the player sees it.
        const CLOSE: f32 = 10.0;
        if item.traits.hangs || item.sink_depth != 0.0 && self.fits_depth {
            return None;
        }
        let ground = self.height?;
        let target = ground + item.foot;
        let is_near = place.z - item.foot - ground <= meters(rules.drop);
        let is_visible = (place.z - target).abs() < CLOSE || around.is_in_view(place.with_z(target));
        let goes_there = item.facing.is_none() || place.z < target;
        (is_near && is_visible && goes_there).then_some(target)
    }
}

/// The lowest point of a thing that can sink, and the origin of others.
fn bottom(item: &Item<'_>, at: &Transform) -> f32 {
    at.translation.z - if item.can_sink() { item.foot } else { 0.0 }
}

/// How far above a thing the search for the ground begins at least.
fn above(item: &Item<'_>) -> f32 {
    const MOST: f32 = 128.0;
    item.height().min(MOST)
}

/// The ceiling above a thing, if the player looks up to it.
fn ceiling<S: Surroundings>(
    around: &S,
    item: &Item<'_>,
    at: &Transform,
    seen: &Floors<S::Thing>,
    eyes: f32,
    rules: &Rules,
) -> Option<Ceiling<S::Thing>> {
    let bottom = bottom(item, at);
    let top = bottom + above(item);
    let lowest = if item.traits.hangs { bottom } else { top };
    if eyes >= lowest || item.can_sink() {
        return None;
    }
    let from = if item.traits.hangs || item.height() < rules.thin { eyes } else { bottom };
    let to = top + item.height().max(rules.thin);
    let hits = along(around, [from, to].map(|height| at.translation.with_z(height)), floors());
    let floor = seen.first(around, hits, rules).filter(|floor| floor.hit.point.z > eyes)?;
    Some(Ceiling { height: floor.hit.point.z, thing: floor.thing, part: floor.part })
}

/// The corners of the part of a thing that needs support, one after the other.
fn corners(item: &Item<'_>, rules: &Rules) -> [Vec3; 4] {
    let [min, max] = [item.extent().min, item.extent().max].map(|corner| corner * rules.support_part);
    [(min.x, min.y), (min.x, max.y), (max.x, max.y), (max.x, min.y)].map(|(x, y)| Vec3::new(x, y, 0.0))
}

/// How much farther support is looked for, for what can sink.
fn deeper(item: &Item<'_>, rules: &Rules) -> f32 {
    if item.can_sink() { rules.support_start * 2.0 } else { 0.0 }
}

/// Where the search for support begins.
fn start(item: &Item<'_>, ground: f32, rules: &Rules) -> f32 {
    rules.support_start + ground + deeper(item, rules)
}

/// Whether something goes through the area a little above the ground where the thing would stand.
fn is_blocked<S: Surroundings>(around: &S, item: &Item<'_>, at: &Transform, ground: f32, rules: &Rules) -> bool {
    use layer::{ANIMATED, BIPED, CLUTTER, GROUND, LARGE_CLUTTER, STATIC};
    /// How thick the area is, in meters.
    const THICKNESS: f32 = 0.01;
    let layers = sought(&[STATIC, ANIMATED, CLUTTER, BIPED, layer::TERRAIN, GROUND, LARGE_CLUTTER]);
    let [a, b, c, d] = corners(item, rules);
    let pose =
        Pose { position: at.translation.with_z(start(item, ground, rules)), rotation: Quat::from_mat3(&at.rotation) };
    [[a, b, c], [c, d, a]].into_iter().any(|corners| {
        let shape = Shape::Convex {
            points: corners.to_vec(),
            sides: Vec::new(),
            corners: Vec::new(),
            radius: meters(THICKNESS),
        };
        let mut hits = Vec::new();
        around.physics().closest(&Near { shape: &shape, pose, distance: 0.0, sought: layers }, &mut hits);
        hits.iter().any(|hit| match around.owner(hit.body) {
            None => true,
            Some(thing) => {
                around.neighbor(thing).is_some_and(|other| !other.is_carried && !matches!(other.kind, Kind::Player))
            }
        })
    })
}

/// Whether something is the ground, and not only a floor.
fn is_ground<S: Surroundings>(around: &S, floor: &Floor<S::Thing>) -> bool {
    let is_land = || {
        let kind = floor.thing.and_then(|thing| around.neighbor(thing)).map(|thing| thing.kind);
        kind == Some(Kind::Land)
    };
    let Soil { is_soft, .. } = around.soil(floor.hit.surface);
    is_soft || filter_of(around, &floor.hit).layer == layer::GROUND || is_land()
}
