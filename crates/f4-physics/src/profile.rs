//! What finding contacts costs, by the kinds of shapes and the steps of the work.
//!
//! Whoever finds contacts adds to [`CollisionTimes`] on each thread, if somebody measures. [`CollisionTimes::report`] gives
//! the sums to a [`Meter`] in the same order and with the same names as the original does for Havok's own tools.

use f4_core::profile::{Meter, Time};

/// What one step costs on one thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollisionTimes {
    /// Two solids.
    pub solids: SolidTimes,
    /// Something with a field of distances.
    pub fields: FieldTimes,
    /// A solid and something that is made of several shapes.
    pub mixed: PartsTimes,
    /// Two things that are made of several shapes.
    pub parts: PartsTimes,
}

/// How long it takes to find out that what the last step found still holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckTimes {
    /// All of it.
    pub check: Time,
    /// How often it did not, as something had turned too far.
    pub turned_too_far: u32,
    /// How often it did not, as something had moved too far.
    pub moved_too_far: u32,
    /// Taking over what the last step found.
    pub reuse: Time,
    /// How often that was done.
    pub reused: u32,
}

/// The search for the nearest points of two solids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchTimes {
    /// All that is done for two solids.
    pub pair: Time,
    /// The search itself.
    pub search: Time,
    /// How often it was done again because the direction between them had changed.
    pub repeated: u32,
    /// How often it was left out because they will not touch in this step.
    pub skipped: u32,
}

/// What two solids cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SolidTimes {
    /// All of it.
    pub all: Time,
    /// Looking at what the last step found.
    pub cache: CheckTimes,
    /// The search.
    pub search: SearchTimes,
    /// Preparing contacts for the solver.
    pub prepare: Time,
}

/// What something with a field of distances costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldTimes {
    /// All of it.
    pub all: Time,
    /// Preparing contacts for the solver.
    pub prepare: Time,
}

/// What something costs that is made of several shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartsTimes {
    /// All of it. Nothing is reported if this was never done.
    pub all: Time,
    /// Looking whether new parts could touch, and for these. Only for [`CollisionTimes::parts`].
    pub look: Time,
    /// Finding the parts in a box.
    pub query: Time,
    /// Sorting them.
    pub sort: Time,
    /// How many were found.
    pub found: u32,
    /// Looking at what the last step found.
    pub cache: CheckTimes,
    /// What is done with each part.
    pub each: PartTimes,
}

/// What is done with the parts that were found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartTimes {
    /// Finding what belongs to each.
    pub data: Time,
    /// Getting their shapes.
    pub shapes: Time,
    /// Making room for what is found about new ones.
    pub new_cache: Time,
    /// The search.
    pub search: SearchTimes,
    /// Solids that touch a triangle only as a plane.
    pub planes: Time,
    /// Smoothing the edges between triangles.
    pub smooth: Time,
    /// Changing contacts as the game wants it.
    pub change: Time,
}

impl CollisionTimes {
    /// Gives all sums to a meter.
    pub fn report(&self, meter: &mut Meter) {
        self.solids.report(meter);
        self.fields.report(meter);
        self.mixed.report("CvxVsComposite", None, meter);
        self.parts.report("CompositeVsComposite", Some("CheckAndQueryAabb"), meter);
    }
}

impl CheckTimes {
    fn report_check(&self, meter: &mut Meter) {
        meter.add("checkContactCache", self.check, |meter| {
            meter.count("maxRotationExceeded", self.turned_too_far);
            meter.count("maxPositionExceeded", self.moved_too_far);
        });
    }

    fn report_reuse(&self, meter: &mut Meter) {
        if self.reuse.calls != 0 {
            meter.add("reuseContactCache", self.reuse, |meter| meter.count("compositeNumCachesReused", self.reused));
        }
    }
}

impl SearchTimes {
    fn report(&self, meter: &mut Meter) {
        meter.add("CvxCvx", self.pair, |meter| {
            meter.add("Gsk", self.search, |meter| {
                meter.count("rerunGskBecauseOfNormal", self.repeated);
                meter.count("skippedSinceNoPredictedHit", self.skipped);
            });
        });
    }
}

impl SolidTimes {
    /// Gives the sums to a meter.
    pub fn report(&self, meter: &mut Meter) {
        meter.add("CvxCvx", self.all, |meter| {
            self.cache.report_check(meter);
            self.cache.report_reuse(meter);
            self.search.report(meter);
            report_if_done("buildJac", self.prepare, meter);
        });
    }
}

impl FieldTimes {
    /// Gives the sums to a meter.
    pub fn report(&self, meter: &mut Meter) {
        meter.add("Sdf", self.all, |meter| report_if_done("buildJac", self.prepare, meter));
    }
}

impl PartsTimes {
    /// Gives the sums to a meter under this name, and the query under one of its own if that has any.
    fn report(&self, name: &'static str, look: Option<&'static str>, meter: &mut Meter) {
        if self.all.calls == 0 {
            return;
        }
        let query = |meter: &mut Meter| {
            meter.add("QueryAabb", self.query, |meter| {
                meter.count("numHits", self.found);
                report_if_done("sort", self.sort, meter);
            });
        };
        meter.add(name, self.all, |meter| {
            match look {
                Some(look) => meter.add(look, self.look, query),
                None => query(meter),
            }
            self.cache.report_reuse(meter);
            self.cache.report_check(meter);
            self.each.report(meter);
        });
    }
}

impl PartTimes {
    /// Gives the sums to a meter.
    pub fn report(&self, meter: &mut Meter) {
        meter.add("getData", self.data, |_| {});
        meter.add("getLeafShapes", self.shapes, |_| {});
        meter.add("createNewCache", self.new_cache, |_| {});
        self.search.report(meter);
        report_if_done("CvxVsPlane", self.planes, meter);
        report_if_done("weldingModifier", self.smooth, meter);
        report_if_done("processModifiers", self.change, meter);
    }
}

fn report_if_done(name: &'static str, time: Time, meter: &mut Meter) {
    if time.calls != 0 {
        meter.add(name, time, |_| {});
    }
}

/// How long the cloth of somebody takes in each frame: `steps` steps, each of which takes these times for its pieces.
/// Pieces that were never measured have less than nothing.
pub fn cloth_time(steps: u32, pieces: impl IntoIterator<Item = f32>) -> f32 {
    pieces.into_iter().map(|time| steps as f32 * time).filter(|&time| time > 0.0).sum()
}
