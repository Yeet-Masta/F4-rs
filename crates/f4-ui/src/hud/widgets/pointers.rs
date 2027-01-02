//! Arrows around the crosshair: where explosives are, and where hits come from.

use std::slice;

use f4_core::settings::settings;

use super::super::{
    Host, Scene, Widget,
    modes::Part,
    panel::Panel,
    values::{Knows, Watch},
};
use crate::{
    movie::{Calls, Movie},
    objects::{Clip, color::Colored},
};

settings! {
    /// How many arrows there can be.
    pub struct Pointing {
        /// For explosives.
        most_explosives: i32 = Ini("iMaxExplosiveIndicators:Interface", 8),
        /// For hits.
        most_hits: i32 = Ini("iMaxDirectionalHitIndicators:Interface", 16),
        /// How far from the middle the picture of an explosive is, in pixels of the movie.
        radius: f32 = Ini("fExplosiveIndicatorScreenRadius:Interface", 133.2),
    }
}

/// How many degrees are in a radian, as the original rounds it.
const DEGREES: f32 = 57.295_776;
/// A quarter turn.
const QUARTER: f32 = 90.0;

/// Something that explodes soon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Explosive {
    /// What it is.
    pub kind: ExplosiveKind,
    /// Where it is from the player, in radians.
    pub angle: f32,
}

/// What explodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExplosiveKind {
    /// A grenade.
    Grenade,
    /// A car, or something else that stands around.
    Car,
    /// A mine.
    Mine,
}

/// The explosives near the player, the most important one first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Explosives(pub Vec<Explosive>);

/// A hit that the player got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Where it came from, in radians.
    pub angle: f32,
    /// Whether the movie has not shown it yet.
    pub is_new: bool,
}

/// The hits that the player still sees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits(pub Vec<Hit>);

/// Puts so many things of a class of the movie into a panel. They have the color of warnings.
fn attach_all<E: Host>(scene: &mut Scene<'_, '_, E>, panel: &mut Panel, class: &str, count: i32) -> Vec<Clip> {
    panel.show();
    let colors = scene.colors;
    panel.set_warning(scene.reach.movie, true, &colors);
    let count = u32::try_from(count).unwrap_or(0);
    let clip = panel.clip().clone();
    let attached: Vec<_> =
        scene.with_movie(|movie, game| (0..count).filter_map(|_| clip.attach(movie, class, "", game)).collect());
    for clip in &attached {
        panel.colored.parts.push(Colored::new(scene.reach.movie, clip.clone(), &colors));
    }
    attached
}

fn switch_off(movie: &mut dyn Movie, clips: &[Clip]) {
    for clip in clips {
        clip.place(movie, |placement| placement.is_visible = false);
    }
}

/// Shows where [`Explosives`] are.
#[derive(Debug)]
pub struct ExplosivePointers {
    panel: Panel,
    watch: Watch<Explosives>,
    pointers: Vec<ExplosivePointer>,
}

/// An arrow with a picture of what explodes.
#[derive(Debug)]
struct ExplosivePointer {
    clip: Clip,
    grenade: Option<Clip>,
    car: Option<Clip>,
    mine: Option<Clip>,
    arrow: Option<Clip>,
}

/// Makes the arrows for explosives from what they are in the movie.
pub fn explosives<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> ExplosivePointers {
    let mut panel = scene.panel(clip, Part::Explosives);
    let count = scene.settings().pointing.most_explosives;
    let clips = attach_all(scene, &mut panel, "ExplosiveIndicator", count);
    let mut pointer = |clip: Clip| {
        let mut part = |name| clip.part(scene.reach.movie, name);
        let [grenade, car, mine] = ["GrenadeIcon_mc", "CarIcon_mc", "MineIcon_mc"].map(&mut part);
        ExplosivePointer { grenade, car, mine, arrow: part("Arrow_mc"), clip }
    };
    let pointers = clips.into_iter().map(&mut pointer).collect();
    ExplosivePointers { panel, watch: Watch::default(), pointers }
}

impl ExplosivePointer {
    fn point(&self, movie: &mut dyn Movie, explosive: Explosive, radius: f32) {
        let Explosive { kind, angle } = explosive;
        let angle = DEGREES * angle - QUARTER;
        self.clip.place(movie, |placement| {
            placement.is_visible = true;
            placement.set_alpha(100.0);
        });
        for (picture, of) in [
            (&self.grenade, ExplosiveKind::Grenade),
            (&self.car, ExplosiveKind::Car),
            (&self.mine, ExplosiveKind::Mine),
        ] {
            let Some(picture) = picture else { continue };
            picture.place(movie, |placement| {
                if kind != of {
                    placement.set_alpha(0.0);
                    return;
                }
                let (sine, cosine) = angle.to_radians().sin_cos();
                placement.set_alpha(100.0);
                placement.x = -(sine * radius);
                placement.y = cosine * radius;
            });
        }
        if let Some(arrow) = &self.arrow {
            arrow.place(movie, |placement| placement.rotation = angle + QUARTER);
        }
    }
}

impl<E: Host + Knows<Explosives>> Widget<E> for ExplosivePointers {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(Explosives(explosives))) => {
                self.panel.show();
                let radius = scene.settings().pointing.radius;
                for (pointer, explosive) in self.pointers.iter().zip(&explosives) {
                    pointer.point(scene.reach.movie, *explosive, radius);
                }
                for pointer in self.pointers.iter().skip(explosives.len()) {
                    switch_off(scene.reach.movie, slice::from_ref(&pointer.clip));
                }
            }
            Some(None) => self.panel.hide(),
            None => {}
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Shows where [`Hits`] came from.
#[derive(Debug)]
pub struct HitPointers {
    panel: Panel,
    watch: Watch<Hits>,
    /// Each with the part of it that lights up.
    pointers: Vec<(Clip, Option<Clip>)>,
}

impl HitPointers {
    /// Makes them from what they are in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let mut panel = scene.panel(clip, Part::DirectionalHits);
        let count = scene.settings().pointing.most_hits;
        let clips = attach_all(scene, &mut panel, "DirectionalHitIndicator", count);
        let with_arc = |clip: Clip| {
            let arc = clip.part(scene.reach.movie, "Arc_mc");
            (clip, arc)
        };
        Self { panel, watch: Watch::default(), pointers: clips.into_iter().map(with_arc).collect() }
    }

    fn point(&self, movie: &mut dyn Movie, hits: &[Hit], game: &mut dyn Calls) {
        for ((clip, arc), hit) in self.pointers.iter().zip(hits) {
            clip.place(movie, |placement| {
                placement.is_visible = true;
                placement.rotation = DEGREES * hit.angle + QUARTER;
            });
            if let Some(arc) = arc.as_ref().filter(|_| hit.is_new) {
                arc.play_from(movie, 0_u32, game);
            }
        }
        for (clip, _) in self.pointers.iter().skip(hits.len()) {
            switch_off(movie, slice::from_ref(clip));
        }
    }
}

impl<E: Host + Knows<Hits>> Widget<E> for HitPointers {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        match scene.news(&mut self.watch) {
            Some(Some(Hits(hits))) => {
                self.panel.show();
                scene.with_movie(|movie, game| self.point(movie, &hits, game));
            }
            Some(None) => self.panel.hide(),
            None => {}
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
