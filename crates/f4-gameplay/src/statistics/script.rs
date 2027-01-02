//! What scripts can do with statistics: two functions of the class `Game`.
//!
//! `RegisterForTrackedStatsEvent` and its two relatives are methods of every script. They have to know which script
//! called them, which [`Object`](f4_script::Object) does not say, so there are only
//! [`Statistics::watch`] and its relatives for them.

use std::sync::Arc;

use f4_script::{Call, Class, Natives, Request, native::Severity};

use super::{Stat, Statistics};

/// The part of the game that has statistics.
pub trait Counting: 'static {
    /// The statistics, and the list for what scripts are told.
    fn statistics(&mut self) -> (&mut Statistics, &mut Vec<Request>);
}

/// `Scriptname Game Native Hidden`
enum Game {}

impl Class for Game {
    const NAME: &'static str = "Game";
}

/// Adds the functions.
pub fn add_to<E: Counting>(natives: &mut Natives<E>) {
    natives.class::<Game>().function("IncrementStat", increment_stat::<E>).function("QueryStat", query_stat::<E>);
}

/// `Function IncrementStat(string asStatName, int aiModAmount = 1) native global`
fn increment_stat<E: Counting>(call: &mut Call<'_>, engine: &mut E, name: Arc<str>, amount: i32) {
    let is_protected = |stat: Stat| stat.name().eq_ignore_ascii_case(&name);
    if [Stat::GameDifficulty, Stat::SurvivalDenied].into_iter().any(is_protected) {
        // The original says no, and then does it.
        call.complain(Severity::Error, "Nope.");
    }
    let (statistics, requests) = engine.statistics();
    if !statistics.change_named(&name, amount, requests) {
        complain_about(call, &name);
    }
}

/// `int Function QueryStat(string asStat) native global`
fn query_stat<E: Counting>(call: &mut Call<'_>, engine: &mut E, name: Arc<str>) -> i32 {
    let (statistics, _) = engine.statistics();
    statistics.named(&name).unwrap_or_else(|| {
        complain_about(call, &name);
        0
    })
}

fn complain_about(call: &mut Call<'_>, name: &str) {
    call.complain(Severity::Error, format!("Misc stat \"{name}\" is not a stat."));
}
