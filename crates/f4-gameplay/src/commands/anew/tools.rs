//! What is switched on for somebody who looks for an error.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use f4_forms::FormId;
use f4_world::cells::Place;
use glam::Vec3;

/// Everything that commands have switched on, and what was noted since.
///
/// Nothing of it is in saves.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    /// Pictures that show all that is near.
    pub pictures: BTreeSet<PictureKind>,
    /// Things of which the three axes are shown.
    pub axes: BTreeSet<FormId>,
    /// Things whose own place is marked.
    pub pivots: BTreeSet<FormId>,
    /// Things with a box around them.
    pub bounds: BTreeSet<FormId>,
    /// Things from which the way to the player is shown.
    pub ways_to_player: BTreeSet<FormId>,
    /// Things to which the way from the player is shown.
    pub ways_from_player: BTreeSet<FormId>,
    /// Things whose nodes are shown, and how.
    pub nodes: BTreeMap<FormId, ShownNodes>,
    /// Whether navigation meshes show the triangles at doors, where a closed door can block the way.
    pub marks_doors: bool,
    /// Whose path is shown, if it is not everybody's.
    pub path_of: Option<FormId>,
    /// The panels that are open, and where they are.
    pub panels: BTreeMap<PanelKind, PanelPlace>,
    /// Whether none of them is shown, although they stay open.
    pub hides_panels: bool,
    /// Panels about one form each.
    pub custom: Vec<Custom>,
    /// What the panel with a tree of nodes is about. With nothing, it lists what is near.
    pub tree_of: Option<FormId>,
    /// Kinds of warnings that nobody wants to see.
    pub hidden_warnings: BTreeSet<WarningKind>,
    /// How long the last frames took.
    pub times: Times,
    /// Whether doors are noted that the player goes through.
    pub notes_doors: bool,
    /// Whether the console should be empty. Whoever shows it takes this back.
    pub wants_empty_console: bool,
    warnings: Vec<String>,
    steps: Vec<(Place, Vec3)>,
    last_number: i32,
}

/// Pictures that show all that is near.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PictureKind {
    /// The part of the screen that every television shows.
    SafeZone,
    /// What things collide with, in the colors of its layers.
    Collision,
    /// The same in the colors of its materials.
    Materials,
    /// The smooth ramps over stairs.
    Stairs,
    /// The ground outside.
    Ground,
    /// The shapes of what cannot be seen, such as triggers.
    Primitives,
    /// What only editors show.
    Markers,
    /// Boxes around everything.
    Bounds,
    /// Meshes that people walk on.
    NavigationMeshes,
    /// What is known of these meshes without loading them: their rough shape, and their neighbors.
    MeshInfo,
    /// The paths that people follow.
    Paths,
}

/// Panels with text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PanelKind {
    /// Where the player is.
    Cell,
    /// Who is in the world.
    Actors,
    /// How long frames take.
    Timing,
    /// What is wrong.
    Warnings,
    /// What bodies there are.
    Collision,
    /// What the last steps of physics did.
    PhysicsSteps,
    /// Who follows which path.
    Paths,
    /// The nodes of something.
    Tree,
}

/// Where a panel is, in points from the left and the top of the screen. Without it, whoever draws decides.
pub type PanelPlace = Option<[i32; 2]>;

impl PanelKind {
    /// All of them, with the words that commands know them by.
    pub const ALL: [(Self, &'static str); 8] = [
        (Self::Cell, "cell"),
        (Self::Actors, "actors"),
        (Self::Timing, "timing"),
        (Self::Warnings, "warnings"),
        (Self::Collision, "collision"),
        (Self::PhysicsSteps, "physics"),
        (Self::Paths, "paths"),
        (Self::Tree, "tree"),
    ];

    /// The panel with this name, in any case.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|(_, word)| word.eq_ignore_ascii_case(name)).map(|(kind, _)| kind)
    }
}

/// A panel about one form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custom {
    /// The number by which commands know it, from 1.
    pub number: i32,
    /// Its title.
    pub title: String,
    /// What it is about.
    pub form: Option<FormId>,
}

/// How the nodes of something are shown.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownNodes {
    /// Whether only bones count.
    pub only_bones: bool,
    /// The name of the only one that is shown.
    pub named: Option<String>,
    /// How long its axes are, in game units.
    pub length: f32,
}

impl ShownNodes {
    /// How long axes are if nobody says so.
    pub const USUAL_LENGTH: f32 = 5.0;
}

/// Where a warning comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningKind {
    /// Cells that could not be read.
    Cells,
    /// Records that could not be read.
    Forms,
    /// What `ShowWarning` said.
    Typed,
}

impl WarningKind {
    /// All of them, with the words that commands know them by.
    pub const ALL: [(Self, &'static str); 3] = [(Self::Cells, "cells"), (Self::Forms, "forms"), (Self::Typed, "typed")];

    /// The kind with this name, in any case.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|(_, word)| word.eq_ignore_ascii_case(name)).map(|(kind, _)| kind)
    }
}

/// How long frames took since somebody began to count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// How many there were.
    pub frames: u32,
    /// How long all of them took together.
    pub all: Duration,
    /// How long the slowest one took.
    pub slowest: Duration,
}

impl Times {
    fn note(&mut self, frame: Duration) {
        self.frames = self.frames.saturating_add(1);
        self.all = self.all.saturating_add(frame);
        self.slowest = self.slowest.max(frame);
    }

    /// How long a frame took on average, if there was one.
    pub fn average(&self) -> Option<Duration> {
        self.all.checked_div(self.frames)
    }
}

impl Tools {
    /// Notes a frame: how long it took, and where the player is.
    pub fn watch(&mut self, frame: Duration, player: Option<(Place, Vec3)>) {
        self.times.note(frame);
        let Some((place, position)) = player.filter(|_| self.notes_doors) else { return };
        let is_new = match (self.steps.last(), place) {
            // Going from one square of land to the next needs no door.
            (Some(&(Place::Square(last, _), _)), Place::Square(world, _)) => last != world,
            (Some(&(last, _)), _) => last != place,
            (None, _) => true,
        };
        if is_new {
            self.steps.push((place, position));
        }
    }

    /// Where the player was when it began to be noted, and where they came out of each door since.
    pub fn steps(&self) -> &[(Place, Vec3)] {
        &self.steps
    }

    /// What `ShowWarning` said, the last of it last.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub(super) fn begin_steps(&mut self) {
        self.steps.clear();
        self.notes_doors = true;
    }

    pub(super) fn warn(&mut self, text: String) {
        /// How many are kept.
        const MOST: usize = 20;
        if self.warnings.len() == MOST {
            self.warnings.remove(0);
        }
        self.warnings.push(text);
    }

    /// Switches a picture, and gives whether it is on now.
    pub(super) fn toggle_picture(&mut self, kind: PictureKind) -> bool {
        let is_on = self.pictures.insert(kind);
        if !is_on {
            self.pictures.remove(&kind);
        }
        is_on
    }

    /// Opens or closes a panel, and gives whether it is open now.
    pub(super) fn toggle_panel(&mut self, kind: PanelKind) -> bool {
        let was_open = self.panels.remove(&kind).is_some();
        if !was_open {
            self.panels.insert(kind, None);
        }
        !was_open
    }

    /// Adds a panel about a form, and gives its number. Numbers are not used again.
    pub(super) fn add_custom(&mut self, title: String, form: Option<FormId>) -> i32 {
        self.last_number = self.last_number.saturating_add(1);
        self.custom.push(Custom { number: self.last_number, title, form });
        self.last_number
    }
}
