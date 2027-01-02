//! Things that fade with the distance, and that have fewer triangles far away.
//!
//! How far away something is seen depends on its size and on its [`Kind`]: [`Fading`] follows that from frame to frame.
//! Most meshes have their triangles in three groups, and [`Detail`] says how many of them are drawn.

mod detail;

use f4_core::{maths::Sphere, settings::settings};
use f4_forms::cell::Cell;
use glam::Vec3;

pub use self::detail::{Build, Detail, DetailSettings, Triangles};

settings! {
    /// How things fade.
    pub struct FadeSettings {
        /// The factor for the distance of most things.
        objects: f32 = Preferences("fLODFadeOutMultObjects:LOD", 4.5),
        /// The factor for things that one can take, and other small ones.
        items: f32 = Preferences("fLODFadeOutMultItems:LOD", 2.5),
        /// The factor for people and animals.
        actors: f32 = Preferences("fLODFadeOutMultActors:LOD", 6.0),
        /// The factor for what is in the cell of the sky.
        sky: f32 = Preferences("fLODFadeOutMultSkyCell:LOD", 1.0),
        /// The factor for all distances.
        distance: f32 = Ini("fDistanceMultiplier:LOD", 1.0),
        /// Something can be seen from as far as this many times its radius.
        radii: f32 = Ini("fLODBoundRadiusMult:LOD", 10.0),
        /// The part of the distance from which on it begins to fade.
        begin: f32 = Ini("fLODFadeOutPercent:LOD", 0.6),
        /// Nothing begins to fade nearer than this.
        nearest: i32 = Ini("iFadeNodeMinNearDistance:LOD", 500),
        /// From how far one sees what is in the cell of the sky.
        sky_distance: f32 = Preferences("fSkyCellRefFadeDistance", 150_000.0),
        /// How near something has to be to appear: 1 is before it begins to fade, and 0 is as far as it can be.
        appears_above: f32 = Ini("fFadeInThreshold:LOD", 0.7),
        /// How near it has to be to stay.
        stays_above: f32 = Ini("fFadeOutThreshold:LOD", 0.3),
        /// How long it takes to appear, in seconds.
        appear_seconds: f32 = Ini("fFadeInTime:LOD", 1.2),
        /// How long it takes to disappear, in seconds.
        vanish_seconds: f32 = Ini("fFadeOutTime:LOD", 2.0),
        /// How long it takes until somebody can be seen through, in seconds.
        opacity_seconds: f32 = Game("fActorAlphaFadeSeconds", 1.0),
    }
}

/// For how many frames nobody has to look at something until it no longer fades but is there or not.
const FORGOTTEN_AFTER: u32 = 20;

/// Which things fade alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// What the game gives no other kind.
    Other,
    /// Most things.
    #[default]
    Object,
    /// Things that one can take, and other small ones.
    Item,
    /// People and animals.
    Actor,
    /// Trees and plants whose leaves move.
    Tree,
    /// Land.
    Land,
    /// What is so large that it stays until its distant version takes its place.
    Distant,
    /// What people have on them. It fades with them.
    BodyPart,
    /// What menus show.
    Menu,
    /// What cannot be seen.
    Invisible,
    /// What is in the cell of the sky.
    Sky,
}

impl Kind {
    /// What the distances of things are divided by, or nothing for what does not fade with the distance.
    fn factor(self, settings: &FadeSettings) -> Option<f32> {
        let factor = match self {
            Self::Other | Self::Object | Self::Tree | Self::Land | Self::Menu => settings.objects,
            Self::Item => settings.items,
            Self::Actor => settings.actors,
            Self::Sky => settings.sky,
            Self::Distant | Self::BodyPart | Self::Invisible => return None,
        };
        (factor > 0.0).then_some(factor)
    }

    /// Whether it always appears slowly when it comes into the world.
    fn appears_slowly(self) -> bool {
        matches!(self, Self::Object | Self::Tree | Self::Land | Self::Distant)
    }
}

/// From where to where something fades, before the factor of its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// Where it begins to fade.
    pub near: f32,
    /// Where it is gone.
    pub far: f32,
}

impl Range {
    /// The range between two distances, which are not allowed to be too near.
    pub fn new(near: f32, far: f32, settings: &FadeSettings) -> Self {
        let nearest = settings.nearest as f32;
        if near < nearest { Self { near: nearest, far: far.max(nearest * 2.0) } } else { Self { near, far } }
    }

    /// The range for something of a size. `cells` is how many cells are loaded from side to side.
    pub fn for_size(kind: Kind, radius: f32, cells: f32, settings: &FadeSettings) -> Self {
        let far = if kind == Kind::Sky {
            settings.sky_distance
        } else {
            let edge = Self::edge(radius, cells);
            let by_size = radius * settings.radii;
            if radius != 0.0 && by_size < edge { by_size } else { edge }
        };
        Self::new(far * settings.begin, far, settings)
    }

    /// The range for something that is seen from as far as cells are loaded, whatever its size.
    pub fn for_all_loaded(radius: f32, cells: f32, settings: &FadeSettings) -> Self {
        let far = Self::edge(radius, cells);
        Self::new(far * settings.begin, far, settings)
    }

    /// How far it is at least to where cells are not loaded, from anywhere in the middle one.
    fn edge(radius: f32, cells: f32) -> f32 {
        Cell::SIZE * cells * 0.5 - (Cell::SIZE * 0.5 + radius)
    }
}

/// Who looks, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Where the camera is.
    pub position: Vec3,
    /// The camera's own factor for distances. This is 1 for most.
    pub factor: f32,
    /// The number of the frame.
    pub frame: u32,
    /// How long the last frame took, in seconds.
    pub seconds: f32,
}

/// How solid something has to become by itself, such as somebody who is invisible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opacity {
    /// It gets there bit by bit. 1 is solid, and 0 cannot be seen.
    Slowly(f32),
    /// It is so at once.
    Now(f32),
}

/// How something fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fading {
    /// What it is.
    pub kind: Kind,
    /// From where to where it fades.
    pub range: Range,
    /// Whether it is always there.
    pub always: bool,
    /// Whether it disappears now, wherever the camera is.
    pub vanishes: bool,
    /// How many of its triangles are drawn.
    pub detail: Detail,
    /// Its radius when it came into the world.
    radius: f32,
    /// Whether it is fully there, or was and is not gone yet.
    is_there: bool,
    solidity: f32,
    decal_solidity: f32,
    /// How solid its own [`Opacity`] has made it.
    opacity: f32,
    /// The distance for its materials, where 1 is as far as one sees.
    distance: f32,
    last_frame: u32,
}

impl Fading {
    /// Something that is not seen yet.
    pub fn new(kind: Kind, range: Range) -> Self {
        Self {
            kind,
            range,
            always: false,
            vanishes: false,
            detail: Detail::default(),
            radius: 0.0,
            is_there: false,
            solidity: 0.0,
            decal_solidity: 0.0,
            opacity: 1.0,
            distance: 0.0,
            last_frame: 0,
        }
    }

    /// How solid it is, from 0 to 1.
    pub fn solidity(&self) -> f32 {
        self.solidity
    }

    /// How solid the decals on it are. They only appear once it is there.
    pub fn decal_solidity(&self) -> f32 {
        self.decal_solidity
    }

    /// Whether anything of it is seen.
    pub fn is_visible(&self) -> bool {
        self.always || self.solidity > 0.0
    }

    /// Whether all of it is there.
    pub fn is_solid(&self) -> bool {
        self.always || self.solidity >= 1.0
    }

    /// How far away it is for its materials, which lose their reflections and other parts on the way: 1 is for 7,200
    /// units, after the factor of its kind.
    pub fn material_distance(&self) -> f32 {
        self.distance
    }

    /// Puts it into the world, where it is there at once if it is near enough. Large things and plants appear slowly
    /// instead. This says whether it is there.
    pub fn enter(&mut self, place: Vec3, radius: f32, look: &Look, settings: &FadeSettings) -> bool {
        if !self.always {
            if self.kind == Kind::Distant {
                self.hide();
                self.opacity = 1.0;
            }
            self.radius = radius;
            if self.kind.appears_slowly() {
                self.last_frame = look.frame;
                return false;
            }
            let distance = place.distance(look.position);
            if self.factor_at_entry(settings).is_some_and(|factor| {
                let distance = distance * (look.factor / factor);
                let far = settings.distance * self.range.far;
                distance > far || self.nearness(distance, settings) < settings.stays_above
            }) {
                return false;
            }
        }
        self.show();
        true
    }

    /// Lets it be there at once if nobody has looked at it for a while, as something that is only seen in a mirror or by
    /// its shadow does not fade.
    pub fn show_if_forgotten(&mut self, frame: u32) {
        if !self.is_there && self.is_forgotten(frame) {
            self.show();
        }
    }

    /// Notes that it was seen in a frame, without letting it fade.
    pub fn note_seen(&mut self, frame: u32) {
        self.last_frame = frame;
    }

    fn is_forgotten(&self, frame: u32) -> bool {
        frame.saturating_sub(self.last_frame) > FORGOTTEN_AFTER
    }

    /// Whether somebody is so near that it matters how exactly they move. `weight` is a factor for the distance.
    pub fn is_in_range(&self, place: Vec3, weight: f32, look: &Look, settings: &FadeSettings) -> bool {
        let distance = (place.distance(look.position) * weight).max(0.0);
        let factor = if self.kind == Kind::Actor { look.factor / settings.actors } else { look.factor };
        self.always || settings.distance * self.range.far >= distance * factor
    }

    /// As [`Kind::factor`], but what has no kind counts as it is.
    fn factor_at_entry(&self, settings: &FadeSettings) -> Option<f32> {
        if self.kind == Kind::Other { Some(1.0) } else { self.kind.factor(settings) }
    }

    /// Lets it fade for a frame. `bound` is the sphere around it. It has a `build` if its triangles are in groups.
    pub fn update(
        &mut self,
        bound: &Sphere,
        opacity: Opacity,
        build: Option<Build>,
        look: &Look,
        settings: &FadeSettings,
        details: &DetailSettings,
    ) {
        let is_settled = opacity == Opacity::Slowly(1.0) && self.solidity == 1.0 && self.decal_solidity == 1.0;
        if self.always && is_settled {
            return;
        }
        if self.is_there && self.decal_solidity < 1.0 {
            let step = step(look, settings.appear_seconds);
            self.decal_solidity = if self.always { 1.0 } else { (self.decal_solidity + step).min(1.0) };
        }
        let distance = bound.center.distance(look.position);
        let factor = self.kind.factor(settings);
        let scaled = factor.map_or(distance * FAR_FACTOR, |factor| distance * (look.factor / factor));
        self.distance = scaled * (1.0 / MATERIAL_DISTANCE);
        if factor.is_none() && self.kind != Kind::Distant {
            self.show();
        }
        let is_forgotten = self.is_forgotten(look.frame);
        if let Some(build) = build {
            let levels = details.distances(build, bound.radius);
            self.detail.update(distance, levels, (!is_forgotten).then_some(self.solidity), look.seconds, details);
        }
        if self.kind == Kind::Distant {
            if !self.is_there {
                self.appear(look, settings);
            }
        } else {
            let nearness = self.nearness(scaled, settings);
            if is_forgotten {
                self.decide(nearness, settings);
            }
            self.follow(nearness, opacity, look, settings);
        }
        if self.solidity == 0.0 {
            self.decal_solidity = 0.0;
        }
        self.last_frame = look.frame;
    }

    /// 1 before it begins to fade, and 0 where it is gone. It goes on below that.
    fn nearness(&self, distance: f32, settings: &FadeSettings) -> f32 {
        let near = settings.distance * self.range.near;
        if distance > near { 1.0 - (distance - near) / (settings.distance * self.range.far - near) } else { 1.0 }
    }

    /// Lets it be there or not at once, as nobody has seen it for a while. Large things fade nevertheless.
    fn decide(&mut self, nearness: f32, settings: &FadeSettings) {
        const LARGE: f32 = 600.0;
        if self.kind == Kind::Menu || self.radius >= LARGE {
            return;
        }
        if nearness > settings.appears_above || (self.is_there && nearness > settings.stays_above) {
            self.show();
        } else {
            self.hide();
            self.opacity = 1.0;
        }
    }

    fn follow(&mut self, nearness: f32, opacity: Opacity, look: &Look, settings: &FadeSettings) {
        let has_own = opacity != Opacity::Slowly(1.0);
        if (self.is_there && !self.vanishes && has_own) || self.opacity != 1.0 {
            self.solidity = self.towards(opacity, step(look, settings.opacity_seconds));
            self.opacity = self.solidity;
            return;
        }
        let is_partly_there = self.solidity > 0.0 && self.solidity < 1.0;
        let appears = (!self.is_there && nearness > settings.appears_above)
            || (is_partly_there && nearness > settings.stays_above);
        let disappears = (self.is_there && nearness < settings.stays_above)
            || (is_partly_there && nearness < settings.appears_above);
        if appears && !self.vanishes {
            self.appear(look, settings);
        } else if disappears || (self.vanishes && (self.is_there || is_partly_there)) {
            self.solidity = (self.solidity - step(look, settings.vanish_seconds)).max(0.0);
            self.is_there &= self.solidity > 0.0;
        }
    }

    /// How solid its own opacity makes it after a step. That of actors is already the one for this frame.
    fn towards(&self, opacity: Opacity, step: f32) -> f32 {
        match opacity {
            Opacity::Now(opacity) => opacity,
            Opacity::Slowly(opacity) if self.kind == Kind::Actor => opacity,
            Opacity::Slowly(opacity) if opacity < self.opacity => (self.opacity - step).max(opacity),
            Opacity::Slowly(opacity) => (self.opacity + step).min(opacity),
        }
    }

    fn appear(&mut self, look: &Look, settings: &FadeSettings) {
        self.solidity = (self.solidity + step(look, settings.appear_seconds)).min(1.0);
        self.is_there |= self.solidity >= 1.0;
    }

    fn show(&mut self) {
        (self.solidity, self.decal_solidity, self.opacity, self.is_there) = (1.0, 1.0, 1.0, true);
    }

    fn hide(&mut self) {
        (self.solidity, self.decal_solidity, self.is_there) = (0.0, 0.0, false);
    }
}

/// The factor for the distance of what does not fade with it.
const FAR_FACTOR: f32 = 0.2;
/// The distance at which materials have lost all that they can.
const MATERIAL_DISTANCE: f32 = 7200.0;

/// How much something fades in a frame, if all of it takes this long. In long frames, it is less than that.
fn step(look: &Look, seconds: f32) -> f32 {
    const MOST: f32 = 0.1;
    (look.seconds / seconds).min(MOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look { position: Vec3::ZERO, factor: 1.0, frame: 100, seconds: 0.1 };

    /// Something at a distance, after this many frames.
    fn after(mut fading: Fading, frames: u32, distance: f32, opacity: Opacity) -> Fading {
        let (settings, details) = (FadeSettings::default(), DetailSettings::default());
        let bound = Sphere { center: Vec3::X * distance, radius: 100.0 };
        for frame in 0..frames {
            fading.update(&bound, opacity, None, &Look { frame: LOOK.frame + frame, ..LOOK }, &settings, &details);
        }
        fading
    }

    #[test]
    fn small_things_are_seen_less_far() {
        let settings = FadeSettings::default();
        let far = |kind, radius| Range::for_size(kind, radius, 5.0, &settings);
        assert_eq!(far(Kind::Item, 100.0), Range { near: 600.0, far: 1000.0 });
        // Never nearer than this, and never where cells are not loaded.
        assert_eq!(far(Kind::Item, 10.0), Range { near: 500.0, far: 1000.0 });
        assert_eq!(far(Kind::Object, 2000.0).far, 4096.0 * 2.5 - 4048.0);
        assert_eq!(far(Kind::Sky, 1.0).far, 150_000.0);
    }

    #[test]
    fn things_appear_slowly_and_disappear() {
        let settings = FadeSettings::default();
        let mut fading = Fading::new(Kind::Object, Range { near: 1000.0, far: 2000.0 });
        assert!(!fading.enter(Vec3::X * 100.0, 100.0, &LOOK, &settings));
        // A tenth of a second of 1.2 in each frame.
        let fading = after(fading, 6, 100.0, Opacity::Slowly(1.0));
        assert!((fading.solidity() - 0.5).abs() < 1e-6 && fading.is_visible() && !fading.is_solid());
        let fading = after(fading, 7, 100.0, Opacity::Slowly(1.0));
        assert!(fading.is_solid());
        // The factor for objects is 4.5: it is gone at 9,000, and begins to go at 30 of the last 100.
        assert!(after(fading, 5, 7600.0, Opacity::Slowly(1.0)).is_solid());
        assert!((after(fading, 5, 7700.0, Opacity::Slowly(1.0)).solidity() - 0.75).abs() < 1e-6);
    }

    #[test]
    fn people_fade_by_themselves() {
        let mut fading = Fading::new(Kind::Item, Range { near: 1000.0, far: 2000.0 });
        assert!(fading.enter(Vec3::ZERO, 10.0, &LOOK, &FadeSettings::default()));
        let fading = after(fading, 5, 0.0, Opacity::Slowly(0.2));
        assert!((fading.solidity() - 0.5).abs() < 1e-6);
        assert_eq!(after(fading, 9, 0.0, Opacity::Slowly(0.2)).solidity(), 0.2);
        assert_eq!(after(fading, 1, 0.0, Opacity::Now(0.9)).solidity(), 0.9);
    }
}
