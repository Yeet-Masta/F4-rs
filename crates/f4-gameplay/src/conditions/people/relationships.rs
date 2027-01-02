//! Questions about friends and family.

use f4_ai::conditions::{ParameterKind::Reference, Question};
use f4_forms::{Any, Link};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, one, reference, subject};

/// What these questions have to know. What people are to each other belongs to their bases.
pub trait Relationships: Player {
    /// What two are to each other, if anything says so.
    fn relationship(&self, one: ActorKey, other: ReferenceKey) -> Option<Bond>;

    /// The relationship of somebody with whoever they like best.
    fn best_relationship(&self, actor: ActorKey) -> Option<Bond>;

    /// The relationship of somebody with whoever they like least.
    fn worst_relationship(&self, actor: ActorKey) -> Option<Bond>;

    /// Whether somebody has any family.
    fn has_family(&self, actor: ActorKey) -> bool;

    /// Who somebody is, as relationships have it.
    fn identity(&self, actor: ActorKey) -> Option<Link<Any>>;
}

/// What two people are to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bond {
    /// How well they like each other, as in
    /// [`Relationship::level`](f4_forms::relationship::Relationship::level).
    pub level: u32,
    /// Whether they are a family.
    pub is_family: bool,
    /// The first of the two, who is the parent if they are parent and child.
    pub parent: Option<Link<Any>>,
}

impl Bond {
    /// How well they like each other, from -4 for archenemies to 4 for lovers.
    fn rank(self) -> f32 {
        /// The level of those who only know each other.
        const ACQUAINTED: f32 = 4.0;

        ACQUAINTED - self.level as f32
    }
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Relationships>(id: u16) -> Option<Function<W>> {
    Some(match id {
        259 => Function::<W>::whether_asked("HasFamilyRelationship", |world, question| {
            bond(world, question).is_some_and(|bond| bond.is_family)
        })
        .with(one(Reference)),
        261 => Function::<W>::whether_asked("HasParentRelationship", is_parent).with(one(Reference)),
        403 => {
            Function::<W>::asked("GetRelationshipRank", |world, question| bond(world, question).map_or(0.0, Bond::rank))
                .with(one(Reference))
        }
        615 => Function::<W>::how_much("GetHighestRelationshipRank", |world, actor| {
            world.best_relationship(actor).map_or(0.0, Bond::rank)
        }),
        616 => Function::<W>::how_much("GetLowestRelationshipRank", |world, actor| {
            world.worst_relationship(actor).map_or(0.0, Bond::rank)
        }),
        618 => Function::<W>::whether("HasFamilyRelationshipAny", W::has_family),
        _ => return None,
    })
}

fn bond(world: &impl Relationships, question: &Question<'_>) -> Option<Bond> {
    world.relationship(subject(world, question)?, reference(question, 0)?)
}

fn is_parent(world: &impl Relationships, question: &Question<'_>) -> bool {
    bond(world, question)
        .and_then(|bond| bond.parent)
        .is_some_and(|parent| subject(world, question).and_then(|actor| world.identity(actor)) == Some(parent))
}

#[cfg(test)]
mod tests {
    use super::Bond;

    #[test]
    fn lovers_have_the_highest_rank() {
        let rank = |level| Bond { level, ..Bond::default() }.rank();
        assert_eq!([0, 4, 8].map(rank), [4.0, 0.0, -4.0]);
    }
}
