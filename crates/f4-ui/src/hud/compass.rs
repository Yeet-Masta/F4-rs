//! The compass, and the markers that float in the world.
//!
//! [`Nearby`] finds in each frame what there is to show, as a list of [`Marker`]s. Two parts of the HUD show this list:
//! [`Compass`], and [`FloatingMarkers`] for those that also float in the world.

mod floating;
mod nearby;
mod pointer;

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::settings::settings;

use self::pointer::Pointer;
pub use self::{
    floating::FloatingMarkers,
    nearby::{Enemy, Landmark, Nearby, QuestPlace, QuestTarget, Showing, Surroundings},
};
use super::{
    Scene, Widget,
    markers::{self, Area, Icon, Marker, View},
    modes::{self, Mode, Part},
    panel::Panel,
    values::Knows,
};
use crate::{
    movie::{Calls, Movie},
    objects::{
        Clip,
        color::{Backdrop, Colored, GameColors, Tint},
    },
};

settings! {
    /// How the compass looks.
    pub struct Strip {
        /// Whether the player wants to see it.
        is_shown: bool = Preferences("bShowCompass:Interface", true),
        /// Where the lower edge of the picture of a place is, in pixels of the movie below the middle of the compass.
        picture_bottom: f32 = Ini("fCompMarkerY:Interface", -3.0),
        /// How much further than the compass reaches a marker is still drawn, so that it leaves bit by bit at the edge.
        beyond_edge: f32 = Ini("fAestheticMaskTuningFactor:Interface", 1.15),
    }

    /// Whether markers float in the world.
    pub struct Floating {
        /// Whether the player wants to see them.
        is_shown: bool = Preferences("bShowFloatingQuestMarkers:GamePlay", true),
    }
}

/// The settings of the compass and of what floats.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    /// How the compass looks.
    pub strip: Strip,
    /// How markers look.
    pub markers: markers::Settings,
    /// What floats in the world.
    pub floating: Floating,
}

/// Whether a subtitle is shown that is so long that it needs the place of the compass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongSubtitle(pub bool);

/// What the compass needs of the game.
pub trait Host: super::Host + Knows<LongSubtitle> {
    /// The settings.
    fn compass(&self) -> &Settings;

    /// What there is to show, as by [`Nearby::markers`].
    fn markers(&self) -> &[Marker];

    /// In which direction the camera looks, in radians, with the direction of north in the player's cell added.
    fn direction(&self) -> f32;

    /// Whether the menu for waiting is open and not hidden.
    fn shows_waiting(&self) -> bool;

    /// What the camera of the last frame saw, if there was one.
    fn view(&self) -> Option<&View>;

    /// The part of the HUD's movie that one sees: [`Stage::visible_frame`](crate::movie::screen::Stage::visible_frame).
    fn visible_area(&self) -> Area;
}

/// How far to each side of the middle the compass shows, in radians: 50 degrees.
const REACH: f32 = 50.0 * (PI / 180.0);

/// The compass of the HUD, or that of the cockpit of power armor.
#[derive(Debug)]
pub struct Compass {
    panel: Panel,
    /// The letters for north, east, south and west, with their directions.
    letters: Vec<(Clip, f32)>,
    quests: Pointers,
    others: Pointers,
    /// From the middle to where markers stop, in pixels of the movie.
    half_width: f32,
    is_in_cockpit: bool,
    /// The colors that its parts have.
    colors: GameColors,
}

impl Compass {
    /// Makes the compass of the HUD from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let mut compass = Self::make(scene, clip, false);
        let colors = scene.colors;
        let movie = &mut *scene.reach.movie;
        let [bar, background] =
            ["CompassBar_mc", "CompassBGHolder_mc"].map(|name| compass.panel.clip().part(movie, name));
        if let Some(bar) = bar {
            let mut bar = Colored::new(movie, bar, &colors);
            bar.paint(movie, Tint::Hud, 1.0, &colors);
            compass.panel.colored.parts.push(bar);
        }
        if let Some(background) = background {
            let mut background = Colored::new(movie, background, &colors);
            background.shade(Backdrop::Hud, 1.0, &colors);
            background.has_gradient = true;
            compass.panel.colored.parts.push(background);
        }
        compass
    }

    /// Makes the compass of the cockpit from what it is in its movie. The model around it has the bar and the background.
    pub fn in_cockpit<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let compass = Self::make(scene, clip, true);
        for name in ["CompassBar_mc", "CompassBGHolder_mc"] {
            if let Some(part) = compass.panel.clip().part(scene.reach.movie, name) {
                part.place(scene.reach.movie, |placement| placement.is_visible = false);
            }
        }
        compass
    }

    fn make<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip, is_in_cockpit: bool) -> Self {
        /// What the edge of the bar takes on both sides together.
        const EDGES: f32 = 2.0;
        const LETTERS: [(&str, f32); 4] = [
            ("$Compass_North", 0.0),
            ("$Compass_East", FRAC_PI_2),
            ("$Compass_South", PI),
            ("$Compass_West", 270.0 * (PI / 180.0)),
        ];

        let part = if is_in_cockpit { Part::PowerArmorCockpit } else { Part::Compass };
        let mut panel = scene.panel(clip, part);
        let colors = scene.colors;
        let [bar, quests, others] = ["CompassBar_mc", "QuestMarkerHolder_mc", "OtherMarkerHolder_mc"]
            .map(|name| panel.clip().part(scene.reach.movie, name));
        let width = bar.map_or(0.0, |bar| scene.reach.movie.member(bar.object(), "width").number());

        let mut letters = Vec::new();
        for (text, direction) in LETTERS {
            let letter = others.as_ref().and_then(|holder| {
                scene.with_movie(|movie, game| {
                    add_part(&mut panel, holder, "DirectionMarkerWidget", movie, &colors, game)
                })
            });
            let Some((letter, _)) = letter else { continue };
            if let Some(field) = letter.part(scene.reach.movie, "Direction_tf") {
                scene.reach.movie.set_member(field.object(), "autoSize", "center".into());
                field.show_text(scene.reach.movie, text);
            }
            letters.push((letter, direction));
        }

        let half_width = (width - EDGES) * 0.5;
        let [quests, others] = [quests, others].map(Pointers::new);
        let mut compass = Self { panel, letters, quests, others, half_width, is_in_cockpit, colors };
        compass.panel.set_shown(compass.is_allowed(scene));
        compass
    }

    /// Whether nothing else takes its place, and the player wants to see it.
    fn is_allowed<E: Host>(&self, scene: &mut Scene<'_, '_, E>) -> bool {
        let engine = &mut *scene.reach.engine;
        let waits = engine.modes().get().is_some_and(|modes| modes.contains(&Mode::SitWait));
        self.is_in_cockpit
            || engine.compass().strip.is_shown
                && engine.fact().get() != Some(&LongSubtitle(true))
                && !(waits && engine.shows_waiting())
    }

    /// Shows what is there now, each marker where it was before as far as possible.
    fn show_markers<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        let settings = *scene.reach.engine.compass();
        let direction = scene.reach.engine.direction();
        let shows_cockpit = scene.reach.engine.modes().get().is_some_and(|modes| modes::shows_cockpit(modes));
        let all = scene.reach.engine.markers().to_vec();
        let colors = scene.colors;
        let scale = Scale { half_width: self.half_width, beyond: settings.strip.beyond_edge };

        let Self { panel, letters, quests, others, .. } = self;
        scene.with_movie(|movie, game| {
            for (letter, heading) in letters {
                let x = scale.place(direction - *heading, AtEdge::Goes);
                show_at(letter, x, movie);
            }
            let (of_quests, rest): (Vec<_>, Vec<_>) = all.iter().partition(|marker| is_for_quest(marker));
            for (pointers, markers) in [(quests, of_quests), (others, rest)] {
                pointers.make_enough(markers.len(), panel, movie, &colors, game);
                pointers.show(&markers, &settings, shows_cockpit, movie, game);
                pointers.recolor(panel, movie, &colors);
                pointers.place(direction, &scale, movie);
            }
        });
    }
}

/// Whether a marker is among those for quests, which have a place of their own in the movie.
fn is_for_quest(marker: &Marker) -> bool {
    matches!(marker.icon, Icon::Quest | Icon::QuestDoor)
}

impl<E: Host> Widget<E> for Compass {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if self.colors != scene.colors {
            self.colors = scene.colors;
            self.panel.colored.recolor(scene.reach.movie, &scene.colors);
        }
        paint_only_parts(&mut self.panel, scene.reach.movie, &scene.colors);
        self.panel.set_shown(self.is_allowed(scene));
        if self.panel.can_be_seen(&scene.now) {
            self.show_markers(scene);
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Takes the color away that the HUD gives to each part of it as a whole. Here only what is inside has one, and both
/// together would be too dark.
fn paint_only_parts(panel: &mut Panel, movie: &mut dyn Movie, colors: &GameColors) {
    if panel.colored.tint().is_some() {
        panel.colored.paint(movie, Tint::White, 1.0, colors);
        let plain = Colored::new(movie, panel.clip().clone(), colors);
        let parts = std::mem::replace(&mut panel.colored, plain).parts;
        panel.colored.parts = parts;
    }
}

/// Puts something of a class of the movie into `holder`, in the color of the HUD. Gives also its number among the parts.
fn add_part(
    panel: &mut Panel,
    holder: &Clip,
    class: &str,
    movie: &mut dyn Movie,
    colors: &GameColors,
    game: &mut dyn Calls,
) -> Option<(Clip, usize)> {
    let clip = holder.attach(movie, class, "", game)?;
    let mut colored = Colored::new(movie, clip.clone(), colors);
    colored.paint(movie, Tint::Hud, 1.0, colors);
    panel.colored.parts.push(colored);
    Some((clip, panel.colored.parts.len() - 1))
}

/// Gives a part of a panel the color of warnings, or that of the HUD.
fn paint_part(panel: &mut Panel, part: usize, warns: bool, movie: &mut dyn Movie, colors: &GameColors) {
    if let Some(part) = panel.colored.parts.get_mut(part) {
        part.paint(movie, if warns { Tint::Warning } else { Tint::Hud }, 1.0, colors);
    }
}

/// Shows something at a place of the compass, or not at all.
fn show_at(clip: &Clip, x: Option<f32>, movie: &mut dyn Movie) {
    clip.place(movie, |placement| {
        placement.is_visible = x.is_some();
        placement.x = x.unwrap_or(placement.x);
    });
}

/// What happens to something that is further to the side than the compass shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtEdge {
    /// It stays at the edge.
    Stays,
    /// It moves on a little, behind a mask of the movie.
    Leaves,
    /// It is gone at once.
    Goes,
}

/// Which direction is where on the compass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// From the middle to where markers stop, in pixels of the movie.
    pub half_width: f32,
    /// See [`Strip::beyond_edge`].
    pub beyond: f32,
}

impl Scale {
    /// Where something is on the compass, in pixels to the right of the middle. `angle` is how far it is to the left of
    /// where the camera looks, in radians.
    pub fn place(&self, angle: f32, at_edge: AtEdge) -> Option<f32> {
        let Self { half_width, beyond } = *self;
        let angle = within_half_a_turn(angle);
        match at_edge {
            _ if angle.abs() < REACH => {}
            AtEdge::Stays => return Some(if angle > 0.0 { -half_width } else { half_width }),
            AtEdge::Leaves if angle.abs() < beyond * REACH => {}
            AtEdge::Leaves | AtEdge::Goes => return None,
        }
        Some((angle - -REACH) / (REACH - -REACH) * (-half_width - half_width) + half_width)
    }
}

/// The same direction, from half a turn to the left to half a turn to the right.
fn within_half_a_turn(angle: f32) -> f32 {
    if angle > PI {
        (angle - -PI) % (PI - -PI) + -PI
    } else if angle < -PI {
        (angle - -PI) % (PI - -PI) + PI
    } else {
        angle
    }
}

/// The markers in one part of the movie. What is not needed any more is kept and switched off.
#[derive(Debug)]
struct Pointers {
    holder: Option<Clip>,
    all: Vec<Pointer>,
}

impl Pointers {
    fn new(holder: Option<Clip>) -> Self {
        Self { holder, all: Vec::new() }
    }

    fn make_enough(
        &mut self,
        count: usize,
        panel: &mut Panel,
        movie: &mut dyn Movie,
        colors: &GameColors,
        game: &mut dyn Calls,
    ) {
        let Some(holder) = &self.holder else { return };
        while self.all.len() < count {
            let Some((clip, part)) = add_part(panel, holder, "CompassMarkerWidget", movie, colors, game) else {
                return;
            };
            self.all.push(Pointer::new(clip, part));
        }
    }

    /// Gives each marker the pointer that showed it in the last frame, and the others any that is left.
    fn show(
        &mut self,
        markers: &[&Marker],
        settings: &Settings,
        shows_cockpit: bool,
        movie: &mut dyn Movie,
        game: &mut dyn Calls,
    ) {
        let mut free: Vec<usize> = (0..self.all.len()).collect();
        let mut new = Vec::new();
        for marker in markers {
            match free.iter().position(|index| self.all[*index].shows(marker)) {
                Some(place) => {
                    let index = free.swap_remove(place);
                    self.all[index].show(marker, settings, shows_cockpit, movie, game);
                }
                None => new.push(marker),
            }
        }
        for marker in new {
            let Some(index) = free.pop() else { break };
            self.all[index].show(marker, settings, shows_cockpit, movie, game);
        }
        for index in free {
            self.all[index].clear();
        }
    }

    /// Gives those the color of warnings that are for enemies, and takes it from the others.
    fn recolor(&mut self, panel: &mut Panel, movie: &mut dyn Movie, colors: &GameColors) {
        for pointer in &mut self.all {
            if let Some(warns) = pointer.take_warning() {
                paint_part(panel, pointer.part(), warns, movie, colors);
            }
        }
    }

    fn place(&self, direction: f32, scale: &Scale, movie: &mut dyn Movie) {
        for pointer in &self.all {
            let x = pointer.marker().and_then(|marker| {
                let at_edge = if is_for_quest(marker) { AtEdge::Stays } else { AtEdge::Leaves };
                scale.place(direction - marker.heading, at_edge)
            });
            show_at(pointer.clip(), x, movie);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::{AtEdge, REACH, Scale, within_half_a_turn};

    const SCALE: Scale = Scale { half_width: 100.0, beyond: 1.15 };

    #[test]
    fn what_is_ahead_is_in_the_middle() {
        assert!(SCALE.place(0.0, AtEdge::Goes).unwrap().abs() < 1e-4);
        // To the left of the camera is to the left on the compass: 25 of 50 degrees.
        assert!((SCALE.place(25.0_f32.to_radians(), AtEdge::Goes).unwrap() + 50.0).abs() < 1e-3);
        // A whole turn changes nothing.
        assert!((SCALE.place(25.0_f32.to_radians() - 2.0 * PI, AtEdge::Goes).unwrap() + 50.0).abs() < 1e-3);
    }

    #[test]
    fn quests_stay_at_the_edge() {
        let all = |angle| [AtEdge::Stays, AtEdge::Leaves, AtEdge::Goes].map(|at_edge| SCALE.place(angle, at_edge));
        assert_eq!(all(FRAC_PI_2), [Some(-100.0), None, None]);
        assert_eq!(all(-FRAC_PI_2), [Some(100.0), None, None]);
        let [stays, leaves, goes] = all(REACH * 1.1);
        assert_eq!((stays, goes), (Some(-100.0), None));
        assert!((leaves.unwrap() + 110.0).abs() < 1e-3);
    }

    #[test]
    fn directions_are_within_half_a_turn() {
        for (angle, expected) in [(0.0, 0.0), (PI, PI), (-PI, -PI), (3.5 * PI, -0.5 * PI), (-3.5 * PI, 0.5 * PI)] {
            assert!((within_half_a_turn(angle) - expected).abs() < 1e-5, "{angle}");
        }
    }
}
