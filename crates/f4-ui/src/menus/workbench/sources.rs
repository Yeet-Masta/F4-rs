//! Whose things can be used at a workbench.
//!
//! The original copies everything that they have to a container that nobody sees. Here, the host counts what all of them
//! have whenever a menu asks it to [look again](super::Host::renew_stock).

use f4_forms::FormId;

/// Who can be used at a workbench.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surroundings {
    /// The workbench. It can have things itself.
    pub bench: Container,
    /// The container that it is linked to by the default object `LinkedWorkbenchContainer_DO`.
    pub linked: Option<Container>,
    /// The player.
    pub player: FormId,
}

/// Something that has things in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    /// What it is.
    pub reference: FormId,
    /// The settlement that it belongs to.
    pub settlement: Option<Settlement>,
}

/// A settlement, as far as its things go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settlement {
    /// Where its things are.
    pub container: Option<FormId>,
    /// The containers of the settlements to which caravans go from there.
    pub shared: Vec<FormId>,
}

impl Surroundings {
    /// Everybody whose things can be used, in the order in which things are taken from them.
    pub fn sources(&self) -> Vec<FormId> {
        let Self { bench, linked, player } = self;
        let settlement = bench.settlement.as_ref().or_else(|| linked.as_ref()?.settlement.as_ref());
        let (own, shared) = settlement.map_or((None, &[][..]), |place| (place.container, &place.shared));
        let here = [Some(bench.reference), own, linked.as_ref().map(|linked| linked.reference)];
        here.into_iter().flatten().chain(shared.iter().copied()).chain([*player]).collect()
    }

    /// Who gets what is left of something, such as a part that is taken off.
    pub fn keeper(&self) -> FormId {
        self.linked.as_ref().unwrap_or(&self.bench).reference
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BENCH: FormId = FormId(1);
    const LINKED: FormId = FormId(2);
    const PLAYER: FormId = FormId(0x14);

    #[test]
    fn a_lonely_workbench_has_only_its_own_things_and_those_of_the_player() {
        let bench = Container { reference: BENCH, settlement: None };
        let place = Surroundings { bench, linked: None, player: PLAYER };
        assert_eq!(place.sources(), [BENCH, PLAYER]);
        assert_eq!(place.keeper(), BENCH);
    }

    #[test]
    fn the_settlement_comes_before_the_linked_container_and_others_after_it() {
        let [container, other] = [FormId(3), FormId(4)];
        let settlement = Settlement { container: Some(container), shared: vec![other] };
        let bench = Container { reference: BENCH, settlement: None };
        let linked = Container { reference: LINKED, settlement: Some(settlement) };
        let place = Surroundings { bench, linked: Some(linked), player: PLAYER };
        assert_eq!(place.sources(), [BENCH, container, LINKED, other, PLAYER]);
        assert_eq!(place.keeper(), LINKED);
    }
}
