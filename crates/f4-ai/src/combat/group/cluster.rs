//! Members of a group who are near each other.

use f4_core::{maths, settings::settings};
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{Moment, Scene, Squad};
use crate::combat::{
    controller::{Class, ClusterKey, InCluster},
    shapes::{OrientedBox, Place, Segment, clusters as find_clusters},
};

settings! {
    /// Who is near whom.
    pub struct ClusterSettings {
        /// Two members who are not farther apart than this belong together.
        reach: f32 = Game("fCombatClusterDistanceMin", 384.0),
        /// Who belongs to nobody goes along with the nearest cluster, if it is not farther away than this.
        far_reach: f32 = Game("fCombatClusterDistanceMax", 768.0),
        /// Distances count so much if two belonged together already.
        together: f32 = Game("fCombatClusterDistanceMultSharedCluster", 0.5),
        /// If each belonged to another cluster.
        apart: f32 = Game("fCombatClusterDistanceMultDoubleCluster", 1.33),
        /// If only one belonged to any.
        joining: f32 = Game("fCombatClusterDistanceMultSingleCluster", 0.75),
        /// If neither did.
        alone: f32 = Game("fCombatClusterDistanceMultDefault", 1.0),
        /// Who looks at something counts so much for the direction of their cluster.
        gaze_weight: f32 = Game("fCombatClusterHeadingLookAtTargetWeight", 4.0),
        /// The box around a cluster is so much larger on each side.
        margin: f32 = Game("fCombatClusterBoundingBoxOffset", 96.0),
    }
}

impl ClusterSettings {
    /// How much a distance counts between two who belonged to these clusters so far.
    fn distance_factor(&self, clusters: [Option<ClusterKey>; 2]) -> f32 {
        match clusters {
            [None, None] => self.alone,
            [Some(one), Some(other)] if one == other => self.together,
            [Some(_), Some(_)] => self.apart,
            [Some(_), None] | [None, Some(_)] => self.joining,
        }
    }
}

/// The clusters of all groups. Who holds on to one of them may find that it is gone.
pub type Clusters = SlotMap<ClusterKey, Cluster>;

/// Members of a group who are near each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cluster {
    /// Who they are.
    pub members: Vec<ActorKey>,
    /// A box around them that looks where they do on average, if they were found already.
    pub bounds: Option<OrientedBox>,
    /// That direction, in radians, clockwise from north.
    pub heading: Option<f32>,
}

impl Cluster {
    /// The number of the box of a cluster in a [`Group`](crate::combat::shapes::Group) of shapes, such as those that a
    /// way has to stay in.
    pub fn shape_id() -> u16 {
        // The lower half of the same checksum that names of classes have.
        Class::named("Combat Cluster Shape").0 as u16
    }

    /// Where a position is as seen from the box: how far from its middle, as a part of the way to its edges.
    pub fn position_of(&self, position: Vec3) -> Option<InCluster> {
        let OrientedBox { axes, center, half_size } = self.bounds?;
        let offset = position - center;
        Some(InCluster { part: Vec3::from_array(axes.map(|axis| axis.dot(offset))) / half_size, offset })
    }

    /// Cuts a way off where it leaves the box. Says whether the way begins inside,
    /// also if it does not leave. One that begins outside stays as it is.
    pub fn cut_way(&self, start: Vec3, end: &mut Vec3) -> bool {
        let way = Segment::between(start, *end);
        let Some(part) = self.bounds.and_then(|bounds| way.through_box(&bounds)) else { return false };
        let begins_inside = part.from <= 0.0;
        if begins_inside {
            *end = way.vector() * part.to + start;
        }
        begins_inside
    }

    /// Finds out where the members are and look.
    fn update(&mut self, scene: &impl Scene, settings: &ClusterSettings) {
        let members: Vec<_> = self.members.iter().copied().filter(|&member| scene.is_there(member)).collect();
        let places: Vec<_> = members.iter().map(|&member| scene.place(member).position).collect();
        let (sum, weight) = members.iter().fold((Vec3::ZERO, 0.0), |(sum, total), &member| {
            let aim = scene.aim(member);
            let weight = if aim.has_target { settings.gaze_weight } else { 1.0 };
            (sum + Vec3::new(aim.heading.sin(), aim.heading.cos(), 0.0) * weight, total + weight)
        });
        // Nobody counts if the setting is 0.
        let middle = if weight == 0.0 { Vec3::ZERO } else { sum * (1.0 / weight) };
        let heading = maths::heading(middle).unwrap_or(0.0);
        self.heading = Some(heading);
        self.bounds = Some(OrientedBox::around(&places, heading, Vec3::splat(settings.margin)));
    }
}

impl Squad {
    /// Finds out who is near whom. Clusters stay as they are for a while, as those who belong together already may be
    /// farther apart than others.
    pub(super) fn update_clusters(&mut self, moment: &mut Moment<'_, impl Scene>) {
        let &mut Moment { ref scene, ref mut clusters, settings, .. } = moment;
        let settings = &settings.clusters;
        let mut near = Vec::new();
        for (index, member) in self.members.iter_mut().enumerate() {
            let cluster = member.cluster.take().filter(|_| member.is_in_cluster);
            member.is_in_cluster = false;
            if scene.is_there(member.actor) && scene.is_loaded(member.actor) {
                near.push((index, cluster, scene.place(member.actor).position));
            }
        }
        let squared = |distance: f32| distance * distance;
        let distance = |(_, one, here): &(usize, Option<_>, Vec3), (_, other, there): &(usize, Option<_>, Vec3)| {
            let factor = settings.distance_factor([*one, *other]);
            (*here - *there).length_squared() * factor * factor
        };
        let found = find_clusters(&near, distance, squared(settings.reach), squared(settings.far_reach));

        for cluster in self.clusters.drain(found.count.min(self.clusters.len())..) {
            clusters.remove(cluster);
        }
        for cluster in &mut self.clusters {
            match clusters.get_mut(*cluster) {
                Some(cluster) => *cluster = Cluster::default(),
                None => *cluster = clusters.insert(Cluster::default()),
            }
        }
        self.clusters.resize_with(found.count, || clusters.insert(Cluster::default()));

        for (place, &(index, ..)) in found.places.iter().zip(&near) {
            let member = &mut self.members[index];
            let (number, is_in_cluster) = match *place {
                Place::In(number) => (number, true),
                Place::Near(number) => (number, false),
                Place::Alone => continue,
            };
            let cluster = self.clusters[number];
            (member.cluster, member.is_in_cluster) = (Some(cluster), is_in_cluster);
            if is_in_cluster && let Some(cluster) = clusters.get_mut(cluster) {
                cluster.members.push(member.actor);
            }
        }
        for &cluster in &self.clusters {
            if let Some(cluster) = clusters.get_mut(cluster) {
                cluster.update(*scene, settings);
            }
        }
    }

    /// Gives a new group copies of the clusters that its members had in the old one.
    pub(super) fn copy_clusters(&mut self, of: &[ClusterKey], clusters: &mut Clusters) {
        for &old in of {
            let members = || self.members.iter().filter(|member| member.cluster == Some(old));
            if members().next().is_none() {
                continue;
            }
            let Some(copy) = clusters.get(old).cloned().map(|copy| clusters.insert(copy)) else { continue };
            for member in self.members.iter_mut().filter(|member| member.cluster == Some(old)) {
                member.cluster = Some(copy);
            }
            self.clusters.push(copy);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Cluster, ClusterSettings, OrientedBox};

    #[test]
    fn a_way_ends_at_the_edge() {
        let bounds = OrientedBox::around(&[Vec3::ZERO], 0.0, Vec3::splat(100.0));
        let cluster = Cluster { bounds: Some(bounds), ..Cluster::default() };
        let mut end = Vec3::new(0.0, 400.0, 0.0);
        assert!(cluster.cut_way(Vec3::ZERO, &mut end));
        assert!((end - Vec3::new(0.0, 100.0, 0.0)).length() < 1e-3);
        // From outside, one may go anywhere.
        let mut end = Vec3::ZERO;
        assert!(!cluster.cut_way(Vec3::new(0.0, 400.0, 0.0), &mut end));
        assert_eq!(end, Vec3::ZERO);
        let position = cluster.position_of(Vec3::new(50.0, -25.0, 0.0)).unwrap();
        assert!((position.part - Vec3::new(0.5, -0.25, 0.0)).length() < 1e-5);
    }

    #[test]
    fn who_was_together_stays_together_longer() {
        let mut keys = slotmap::SlotMap::<super::ClusterKey, ()>::with_key();
        let [one, other] = [keys.insert(()), keys.insert(())].map(Some);
        let settings = ClusterSettings::default();
        let factors = [[None, None], [one, one], [one, other], [None, one]];
        assert_eq!(factors.map(|clusters| settings.distance_factor(clusters)), [1.0, 0.5, 1.33, 0.75]);
    }
}
