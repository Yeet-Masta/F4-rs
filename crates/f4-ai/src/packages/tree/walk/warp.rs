//! Companions who cannot keep up with the player are put behind them, where the player does not see it.
//!
//! Every 150 frames somebody looks whether their way is too long, or too much longer than the straight line. If so, they
//! look again in each frame. If it stays like that, they are moved ahead on their way, or to a place behind the player.

use f4_core::{
    maths::{self, rotation},
    settings::settings,
};
use f4_forms::navmesh::Place;
use f4_navigation::{Hazard, HazardKind, PathPoint, follow::Warp, walk::angles};
use glam::Vec3;

settings! {
    /// When companions are put beside the player.
    pub struct WarpSettings {
        /// Whether that happens at all.
        is_used: bool = Ini("bUseCompanionWarping:Pathfinding", true),
        /// Whether they are first moved along their way.
        follows_way: bool = Ini("bUsePathDerivedCompanionWarping:Pathfinding", true),
        /// Below this length, a way is never too long.
        least: f32 = Ini("fMinPathDistanceForCompanionWarping:Pathfinding", 2000.0),
        /// Above this length, a way is too long.
        most: f32 = Ini("fMaxPathDistanceForCompanionWarping:Pathfinding", 4000.0),
        /// Above this length, nobody waits any longer.
        critical: f32 = Ini("fCriticalPathDistanceForCompanionWarping:Pathfinding", 6000.0),
        /// By how much all of these are shorter in rooms.
        indoors: f32 = Ini("fDistanceModForInteriorCompanionWarping:Pathfinding", 0.7),
        /// What part of their way people are moved ahead.
        part_of_way: f32 = Ini("fPercentOfPathToJumpForCompanionWarping:Pathfinding", 0.7),
        /// How many failures it takes.
        failures: u32 = Ini("uFollowingCompanionFailsBeforeWarpAttempt", 20),
        /// Up to how many times the straight line a way can be.
        longest_detour: f32 = Ini("fFollowingCompanionFailsAtDistanceRatio", 2.0),
    }
}

/// How often somebody looks whether they have to be moved, in frames.
const FRAMES_BETWEEN: u16 = 150;
/// How far behind the leader they are put at least, in game units.
const BEHIND: f32 = 400.0;
/// How far above the water they are put, if they float.
const ABOVE_WATER: f32 = 10.0;

/// A position in a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The position.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
}

/// How long somebody still puts up with a leader who is too far away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    /// How often the way was too long, or there was none.
    pub failures: u16,
    /// In how many frames they look again.
    pub frames_left: u16,
}

impl Default for Patience {
    fn default() -> Self {
        Self { failures: 0, frames_left: FRAMES_BETWEEN }
    }
}

/// The two, and what is around them.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// The one who is moved.
    pub companion: Companion<'a>,
    /// The one whom they follow.
    pub leader: Leader,
}

/// Somebody who may be moved.
#[derive(Clone, Copy, Debug)]
pub struct Companion<'a> {
    /// Where they are.
    pub position: Vec3,
    /// The same, but at the surface for those who swim. Distances count from here.
    pub surface_position: Vec3,
    /// Which way they look.
    pub angles: Vec3,
    /// How large they are around their middle.
    pub radius: f32,
    /// How wide they are when they walk.
    pub width: f32,
    /// How far above the ground or water they float.
    pub float_height: f32,
    /// Whether they fall, jump or fly.
    pub is_in_air: bool,
    /// Whether they are in a cell or world whose record says that companions are not put there.
    pub is_out_of_bounds: bool,
    /// Whether they move.
    pub is_moving: bool,
    /// What is left of the way that they are on, in game units.
    pub way_left: f32,
    /// The points of that way, if they are on one, and at which one they are.
    pub way: Option<(&'a [PathPoint], usize)>,
}

/// Somebody who is followed.
#[derive(Clone, Copy, Debug)]
pub struct Leader {
    /// Where they are.
    pub position: Vec3,
    /// The same, but at the surface for those who swim.
    pub surface_position: Vec3,
    /// Which way they look.
    pub angles: Vec3,
    /// Where they are on the navigation meshes, if they are on one.
    pub ground: Option<Spot>,
    /// How wide they are when they walk, or what they ride.
    pub width: f32,
    /// Whether they are in a room.
    pub is_indoors: bool,
    /// How high the water around them is, if there is any.
    pub water: Option<f32>,
    /// Whether they fall, jump or fly.
    pub is_in_air: bool,
    /// Whether they are the player, in a cell or world whose record says that companions are not put there.
    pub is_out_of_bounds: bool,
}

impl Leader {
    fn is_in_water(&self) -> bool {
        self.water.is_some_and(|height| height > self.position.z)
    }

    /// The way from them to a place behind them.
    fn to_behind(self, distance: f32) -> Vec3 {
        let forward = rotation::from_angles(rotation::AngleOrder::Zxy, self.angles) * Vec3::Y;
        maths::direction(forward.with_z(0.0)) * -distance.max(BEHIND)
    }
}

/// Answers what has to be known of the ground before somebody is moved.
pub trait Ground {
    /// Where a ball would be on the screen, if nothing was cut off: its least and its highest place, each from -1 to 1 if it
    /// is there.
    fn on_screen(&self, center: Vec3, radius: f32) -> [Vec3; 2];

    /// How high the water is at a place.
    fn water_height(&self, spot: Spot) -> f32;

    /// The cell of a point, if its mesh is loaded.
    fn place_of(&self, point: &PathPoint) -> Option<Place>;

    /// The closest place on the meshes, at most 200 units away, where the companion has room.
    ///
    /// They keep away from the leader, which is what the hazard is for, and from everybody else who is at most 400 units
    /// away from the companion.
    fn room_near(&self, spot: Spot, leader: Hazard) -> Option<Spot>;

    /// The closest triangle of the mesh where the leader is. In the water it does not matter how high it is.
    fn closest_triangle(&self, position: Vec3, in_water: bool) -> Option<Triangle>;

    /// Whether a position belongs to a triangle of a mesh. `any_height` is for those who swim.
    fn has_triangle(&self, spot: Spot, any_height: bool) -> bool;

    /// Whether the leader could go straight from one position to another.
    fn is_straight(&self, from: Vec3, to: Vec3) -> bool;
}

/// A triangle near a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Its corners.
    pub corners: [Vec3; 3],
    /// Whether the position is on it.
    pub is_below: bool,
}

/// What happens to somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// They stay where they are.
    Stays,
    /// They are put somewhere else.
    Moves {
        /// To where.
        to: Warp,
        /// At which point of their way they go on. Otherwise they lose it.
        goes_on_at: Option<usize>,
    },
    /// There was a place for them, but no triangle below it. They stay, and look for a new way.
    FindsNoGround,
}

impl Patience {
    /// Looks whether somebody has to be moved, if it is time for that. Follow does this in each frame.
    pub fn look(&mut self, scene: &Scene<'_>, ground: &impl Ground, settings: &WarpSettings) -> Outcome {
        if let Some(left) = self.frames_left.checked_sub(1) {
            self.frames_left = left;
            return Outcome::Stays;
        }
        if !settings.is_used {
            return Outcome::Stays;
        }
        let Scene { companion, leader, .. } = scene;
        let straight = companion.surface_position.distance(leader.surface_position).max(10.0);
        let (is_critical, is_too_far) = settings.judge(companion.way_left, straight, leader.is_indoors);
        if !is_too_far {
            *self = Self::default();
            return Outcome::Stays;
        }
        // The first look counts for several failures, as it does not come in each frame.
        let share = (f32::from(settings.failures as u16) * 0.4 + 0.5) as u16;
        self.failures = self.failures.wrapping_add(share.max(1));
        if self.failures < settings.failures as u16 && !is_critical {
            return Outcome::Stays;
        }
        match companion.way {
            Some((points, at))
                if !is_critical
                    && settings.follows_way
                    && !leader.is_in_water()
                    && !leader.is_indoors
                    && points.len() > 1
                    && companion.is_moving =>
            {
                self.move_ahead(scene, (points, at), ground, settings)
            }
            _ => self.move_behind(scene, BEHIND, true, ground),
        }
    }

    /// Notes that there was no way to the leader. After many times, somebody is put `distance` behind them. If `hides`, only
    /// while the player does not see it.
    pub fn fail(
        &mut self,
        scene: &Scene<'_>,
        distance: f32,
        hides: bool,
        ground: &impl Ground,
        settings: &WarpSettings,
    ) -> Outcome {
        self.failures = self.failures.wrapping_add(1);
        if self.failures < settings.failures as u16 || !settings.is_used {
            return Outcome::Stays;
        }
        let distance = if scene.leader.is_indoors { settings.indoors * distance } else { distance };
        self.move_behind(scene, distance, hides, ground)
    }

    /// Moves somebody along their way, or behind the leader if that cannot be.
    fn move_ahead(
        &mut self,
        scene: &Scene<'_>,
        (points, at): (&[PathPoint], usize),
        ground: &impl Ground,
        settings: &WarpSettings,
    ) -> Outcome {
        let Scene { companion, leader, .. } = scene;
        if !scene.can_move() {
            return self.refuse(scene);
        }
        *self = Self::default();
        let distance = settings.part_of_way.abs().min(1.0) * companion.way_left;
        let way = leader.surface_position - companion.surface_position;
        let index = point_ahead(points, at, companion.surface_position, way, distance);
        let point = &points[index];
        let mut position = point.position;
        let Some(place) = ground.place_of(point).filter(|_| !is_seen(position, companion.radius, ground)) else {
            let outcome = self.move_behind(scene, BEHIND, false, ground);
            self.frames_left += u16::from(outcome == Outcome::Stays);
            return outcome;
        };
        if point.is_in_water {
            let water = ground.water_height(Spot { position, place });
            position.z = companion.float_height + position.z.max(water) + ABOVE_WATER;
        }
        let direction = points.last().map_or(Vec3::ZERO, |last| last.position - position);
        let to = Warp { position, place, angles: angles::angles_to(direction) };
        Outcome::Moves { to, goes_on_at: Some(index) }
    }

    /// Moves somebody to a place behind the leader.
    fn move_behind(&mut self, scene: &Scene<'_>, distance: f32, hides: bool, ground: &impl Ground) -> Outcome {
        let Scene { companion, leader, .. } = scene;
        let is_possible = scene.can_move() && !(hides && is_seen(companion.position, companion.radius, ground));
        let Some(start) = leader.ground.filter(|_| is_possible) else { return self.refuse(scene) };
        *self = Self::default();
        match scene.place_behind(start, distance, ground) {
            Behind::NoGround => Outcome::FindsNoGround,
            // The leader has to be able to go there.
            Behind::At(spot) if ground.is_straight(spot.position, start.position) => {
                let to = Warp { position: spot.position, place: spot.place, angles: companion.angles };
                Outcome::Moves { to, goes_on_at: None }
            }
            Behind::At(_) | Behind::Nowhere => {
                self.frames_left = self.frames_left.wrapping_add(1);
                Outcome::Stays
            }
        }
    }

    /// Nobody can be moved now. They look again in the frame after the next one.
    fn refuse(&mut self, scene: &Scene<'_>) -> Outcome {
        if scene.is_forbidden() && !scene.is_in_air() {
            *self = Self::default();
        }
        self.frames_left = self.frames_left.wrapping_add(1);
        Outcome::Stays
    }
}

impl WarpSettings {
    /// Whether a way, or the straight line, is so long that somebody is moved at once, and whether it is too long at all.
    fn judge(&self, way: f32, straight: f32, is_indoors: bool) -> (bool, bool) {
        let scale = if is_indoors { self.indoors } else { 1.0 };
        let [least, most, critical] = [self.least, self.most, self.critical].map(|limit| limit * scale);
        let detour = if way > 0.0 { way / straight } else { 0.0 };
        let is_longer = |limit| way > limit || straight > limit;
        let is_critical = is_longer(critical);
        (is_critical, is_critical || is_longer(most) || (way > least && detour > self.longest_detour))
    }
}

impl Scene<'_> {
    fn is_in_air(&self) -> bool {
        self.leader.is_in_air || self.companion.is_in_air
    }

    /// Nobody is put into such a place, but whoever is in one can be put anywhere.
    fn is_forbidden(&self) -> bool {
        self.leader.is_out_of_bounds && !self.companion.is_out_of_bounds
    }

    fn can_move(&self) -> bool {
        !self.is_in_air() && !self.is_forbidden()
    }

    /// The place on the meshes behind the leader.
    fn place_behind(&self, start: Spot, distance: f32, ground: &impl Ground) -> Behind {
        let Self { companion, leader, .. } = self;
        let in_water = leader.is_in_water();
        let float = |height: f32| companion.float_height + height + ABOVE_WATER;
        let mut spot = Spot { position: start.position + leader.to_behind(distance), ..start };
        if in_water {
            spot.position.z = float(start.position.z.max(ground.water_height(start)));
        } else {
            let hazard = Hazard {
                position: leader.position,
                radius: leader.width + companion.width,
                cost: leader.width,
                kind: HazardKind::Sphere,
            };
            if let Some(room) = ground.room_near(spot, hazard) {
                return Behind::At(room);
            }
        }
        let Some(triangle) = ground.closest_triangle(spot.position, in_water) else { return Behind::Nowhere };
        if !triangle.is_below {
            spot.position = triangle.corners.into_iter().sum::<Vec3>() / 3.0;
        }
        if in_water {
            spot.position.z = float(ground.water_height(spot));
        }
        let has_triangle = ground.has_triangle(spot, in_water);
        match (is_seen(spot.position, companion.radius, ground), has_triangle) {
            (true, _) => Behind::Nowhere,
            (false, true) => Behind::At(spot),
            (false, false) => Behind::NoGround,
        }
    }
}

/// What there is behind a leader.
enum Behind {
    At(Spot),
    /// A place without a triangle below it.
    NoGround,
    Nowhere,
}

/// The point of a way that is so far ahead of somebody, as long as the way leads toward the leader.
fn point_ahead(points: &[PathPoint], at: usize, from: Vec3, to_leader: Vec3, distance: f32) -> usize {
    let last = points.len() - 1;
    let at = at.min(last);
    let mut index = at;
    let mut passed = from.distance(points[at].position);
    for next in at + 1..=last {
        let point = points[next - 1].position;
        if passed >= distance || (point - from).dot(to_leader) <= 0.0 {
            break;
        }
        index = next - 1;
        passed += points[next].position.distance(point);
    }
    index
}

/// Whether the player can see a ball on the ground. What is in front of it does not count.
fn is_seen(position: Vec3, radius: f32, ground: &impl Ground) -> bool {
    let [least, most] = ground.on_screen(position + Vec3::Z * radius, radius);
    // The last limit is for the height again in the original, and not for the depth.
    least.cmplt(Vec3::ONE).all() && most.x > -1.0 && most.y > -1.0 && most.y > 0.0
}
