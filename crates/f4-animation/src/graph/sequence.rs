//! Animations of meshes, such as that of a door. Where they move what is not known here, only when they play.

use super::{
    Graph,
    node::Sequence,
    running::{NodeId, State},
};

impl Graph {
    /// A sequence begins with the first update after it became active.
    pub(super) fn restart_sequence(&mut self, node: NodeId) {
        if let Some(State::Sequence { time, .. }) = self.nodes.get_mut(node).map(|running| &mut running.state) {
            *time = None;
        }
    }

    pub(super) fn update_sequence(&mut self, node: NodeId, sequence: &Sequence, seconds: f32) {
        if let Some(State::Sequence { time, .. }) = self.nodes.get_mut(node).map(|running| &mut running.state) {
            *time = Some(time.map_or(0.0, |time| if sequence.is_by_part { time } else { time + seconds }));
        }
    }
}
