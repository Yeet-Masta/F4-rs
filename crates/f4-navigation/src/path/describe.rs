//! What the builder does and why, for who looks for an error in meshes: why somebody gets nowhere, or takes a long way.
//!
//! The texts are those of the original, which has them for the tools of its developers.

use f4_forms::{Link, navigation::Navigation};
use glam::Vec3;

use super::{Job, Path, PathBuilder, Request, Stop};
use crate::Location;

/// How bad it is for the path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// This is how it goes on.
    Message,
    /// Something did not work, and the builder tries something else.
    Warning,
    /// Something did not work.
    Error,
}

/// What the builder says about a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    /// How bad it is.
    pub severity: Severity,
    /// Where, if the text ends with a place.
    pub at: Option<Vec3>,
    /// The text.
    pub text: String,
}

impl PathBuilder<'_> {
    /// As [`build`](Self::build), and also gives what the builder has to say about it, in order.
    pub fn build_with_remarks(&self, request: &Request) -> (Path, Vec<Remark>) {
        let mut job = Job { remarks: Some(Vec::new()), ..Job::new(*self, request) };
        job.run();
        (job.path, job.remarks.unwrap_or_default())
    }
}

impl Job<'_> {
    fn remark(&mut self, severity: Severity, at: Option<Vec3>, text: impl FnOnce() -> String) {
        if let Some(remarks) = &mut self.remarks {
            remarks.push(Remark { severity, at, text: text() });
        }
    }

    pub(super) fn say(&mut self, text: &str) {
        self.remark(Severity::Message, None, || text.into());
    }

    /// As [`say`](Self::say), for a text that takes some work.
    pub(super) fn say_with(&mut self, text: impl FnOnce() -> String) {
        self.remark(Severity::Message, None, text);
    }

    pub(super) fn say_where(&mut self, text: &str, position: Vec3) {
        self.remark(Severity::Message, Some(position), || text.into());
    }

    pub(super) fn warn(&mut self, text: &str) {
        self.remark(Severity::Warning, None, || text.into());
    }

    /// As [`warn`](Self::warn), for a text that takes some work.
    pub(super) fn warn_with(&mut self, text: impl FnOnce() -> String) {
        self.remark(Severity::Warning, None, text);
    }

    pub(super) fn complain(&mut self, text: &str) {
        self.remark(Severity::Error, None, || text.into());
    }

    /// As [`complain`](Self::complain), for a text that takes some work.
    pub(super) fn complain_with(&mut self, text: impl FnOnce() -> String) {
        self.remark(Severity::Error, None, text);
    }

    /// Says from where to where the path goes.
    pub(super) fn say_ends(&mut self, start: Vec3, goal: Vec3) {
        self.say_where("Request Origin: ", start);
        self.say_where("Request Destination: ", goal);
    }

    /// Says between which meshes a way is sought, or why none is.
    pub(super) fn say_meshes(&mut self, from: Option<Link<Navigation>>, to: Option<Link<Navigation>>) {
        match (from, to) {
            (Some(from), Some(to)) if from == to => {
                self.say_with(|| format!("Start and Goal are on the same Navmesh: 0x{:08x}", from.id.0));
            }
            (Some(_), Some(_)) => self.say("Start and Goal are on different Navmeshes"),
            (None, None) => self.warn("Neither Start or Goal Locations are on the navmesh"),
            (None, Some(_)) => self.warn("Start Location is not on the navmesh"),
            (Some(_), None) => self.warn("Goal Location is not on the navmesh"),
        }
    }

    /// Says that the builder looks for a way out of the mesh of a stop to that of another one.
    pub(super) fn say_portals(&mut self, stop: &Stop, other: &Stop) {
        if let (Some(from), Some(to)) = (stop.mesh, other.mesh) {
            self.say_with(|| {
                let (from, to) = (from.id.0, to.id.0);
                format!("Searching through the list of Portals from navmesh {from:08x} to navmesh {to:08x}")
            });
        }
    }

    /// Says between which triangles a way is sought.
    pub(super) fn say_search(&mut self, start: Location, goal: Location) {
        let meshes = self.builder.meshes;
        self.say("Running A* search");
        for (what, place) in [("Start", start), ("Goal", goal)] {
            self.say_with(|| {
                format!("{what} triangle: 0x{:08x}, {}", meshes.id(place.at.mesh()).0, place.at.triangle())
            });
        }
    }

    /// Says how many triangles a search found.
    pub(super) fn say_found(&mut self, count: usize, is_complete: bool) {
        if is_complete {
            self.say_with(|| format!("A* search succeeded and returned {count} triangles"));
            self.say_with(|| format!("Triangle search succeeded and returned {count} triangles"));
        } else {
            self.warn_with(|| format!("A* search failed and returned {count} triangles"));
            self.say_with(|| format!("Triangle search failed, but returned {count} triangles"));
        }
    }
}
