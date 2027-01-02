//! The bar that says how the settlement is doing.

use super::{
    Notice, WorkshopMenu,
    host::{Host, Ratings},
    look::part,
};
use crate::{menu::Reach, movie::Value};

impl WorkshopMenu {
    /// Shows what is different, and how full the settlement is.
    pub(super) fn show_ratings<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(now) = reach.engine.ratings() else { return };
        let before = self.ratings.replace(now);
        let members = |of: &Ratings| {
            [
                ("powerCount", of.power),
                ("foodCount", of.food),
                ("waterCount", of.water),
                ("bedsCount", of.beds),
                ("safetyCount", of.safety),
                ("peopleCount", of.people),
                ("happyCount", of.happiness),
            ]
        };
        let old = before.as_ref().map(members);
        for (place, (name, count)) in members(&now).into_iter().enumerate() {
            if old.is_none_or(|old| old[place].1 != count) {
                self.set(reach, name, count.into());
            }
        }
        if before.is_none_or(|before| before.trend != now.trend) {
            self.set(reach, "happyTarget", now.trend.into());
        }
        self.warn(part::TREND, now.trend <= 0, reach);
        self.warn(part::FOOD, now.lacks_food, reach);
        self.warn(part::WATER, now.lacks_water, reach);
        self.warn(part::SAFETY, now.safety < now.people, reach);
        self.warn(part::BEDS, now.lacks_beds, reach);
        self.warn(part::POWER, now.lacks_power, reach);
        self.show_size(reach);
        self.set(reach, "happinessBarVisible", (!now.is_hidden).into());
    }

    fn show_size<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// From here on, the bar warns.
        const NEARLY_FULL: f64 = 0.9;

        let size = f64::from(reach.engine.moment().size);
        // A settlement without a limit has no number.
        let size = if size >= 0.0 { size.min(1.0) } else { 0.0 };
        self.set(reach, "size", Value::Number(size));
        if size >= 1.0 && self.size < 1.0 {
            reach.engine.show_notice(Notice::IsFull);
        }
        self.warn(part::SIZE, size >= NEARLY_FULL, reach);
        self.size = size;
    }
}
