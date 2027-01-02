//! What the movie has to know to say what the keys do.

use super::{
    Situation, WorkshopMenu,
    host::{Host, Life, Moment, Row, Traits},
};
use crate::{menu::Reach, movie::Value};

impl WorkshopMenu {
    /// Tells the movie what the player can do now.
    pub(super) fn show_buttons<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let arguments = arguments(reach.engine);
        self.tell(reach, "SetButtonText", &arguments);
    }
}

/// The arguments of `SetButtonText` in the movie, in its order.
fn arguments(host: &impl Host) -> Vec<Value> {
    let moment = host.moment();
    let Moment { held, looked_at, connection, leader_ranks, .. } = &moment;
    let held = held.as_ref();
    let has = |traits: Traits| held.is_some_and(|held| held.is(traits));
    let is_known = has(Traits::IS_WIRE) || has(Traits::HAS_RECIPE);
    let is_item = has(Traits::IS_ITEM);
    let is_body = looked_at.as_ref().is_some_and(|thing| thing.is(Traits::IS_BODY));
    let looks_at = |traits: Traits| !is_body && looked_at.as_ref().is_some_and(|thing| thing.is(traits));

    let is_building = moment.is(Situation::IS_BUILDING);
    let can_be_built = || {
        let rows = host.rows();
        rows.get(host.row()).and_then(Row::chosen_place).is_some_and(|place| host.available(place) > 0)
    };
    let can_place = moment.is(Situation::CAN_PLACE) && (is_known || is_item) && (held.is_some() || can_be_built());
    let truths = [
        is_building && is_known && !moment.is_full(),
        moment.is(Situation::IS_MOVING),
        held.is_some() && (is_known || is_item || is_body),
        moment.is(Situation::CAN_STORE),
        moment.is(Situation::CAN_SCRAP),
        has(Traits::NEEDS_REPAIR),
        moment.is(Situation::CAN_SELECT),
        can_place,
        has(Traits::IS_WIRE) && !moment.is(Situation::HAS_WIRE_END),
        has(Traits::IS_WIRE),
        !is_building && has(Traits::TAKES_WIRES),
        host.has_copper() || moment.is(Situation::IS_MOVING) && has(Traits::IS_WIRE),
        looked_at.as_ref().is_some_and(|thing| thing.life == Life::Alive),
        moment.is(Situation::IS_COMMANDING) && !is_body,
        looks_at(Traits::IS_WORKPLACE),
        has(Traits::NEEDS_REPAIR) && held.is_some_and(|held| !held.can_be_repaired()),
        has(Traits::CANNOT_BE_SCRAPPED),
        looks_at(Traits::CAN_BE_TOLD),
        looks_at(Traits::CAN_MOVE),
        *leader_ranks > 0,
        looks_at(Traits::CAN_LEAD_CARAVAN),
        super::tags::change(host).is_some(),
    ];
    truths.into_iter().map(Value::from).chain([(*connection).into()]).collect()
}
