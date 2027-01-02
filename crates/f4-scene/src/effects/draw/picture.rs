//! Changes of the whole picture for a time, by records `IMAD`: magic, drugs, hits, explosions, doors and menus ask for them.
//!
//! [`Pictures`] has all that there are now, and [`Pictures::mix`] puts them over the look of a place.
//! [`f4_render::finish_pass`] draws the result.

use std::ops::{Add, Mul, Sub};

use f4_core::maths::Sphere;
use f4_forms::{
    Link,
    image::{ImageModifier, Keys},
};
use f4_render::{
    View,
    finish_pass::{
        Finish,
        focus::around,
        screens::look::{Change, Focus, Look, Mix, RadialBlur},
    },
};
use glam::{Vec3, Vec4};

/// Names a change that goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PictureId(u32);

/// A change of the picture that goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown<K> {
    /// How others find it.
    pub id: PictureId,
    /// Its record.
    pub modifier: Link<ImageModifier>,
    /// How strong it is, usually from 0 to 1. Without any, one sees nothing of it.
    pub strength: f32,
    /// How long it has been there, in seconds.
    pub age: f32,
    /// What it is about, if its record wants something, such as what is sharp.
    pub target: Option<K>,
    /// Whether it goes on while a menu stops the time.
    pub in_menu: bool,
}

/// How long the last picture took, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elapsed {
    /// For the world, which menus stop.
    pub game: f32,
    /// For whoever sits in front of it.
    pub real: f32,
}

/// One change that gives way to another.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CrossFade {
    /// The one that gets stronger.
    current: Option<PictureId>,
    /// The one that goes.
    previous: Option<PictureId>,
    duration: f32,
    age: f32,
}

/// All changes of the picture that go on. `K` names what they can be about.
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures<K> {
    /// In the order in which they began.
    shown: Vec<Shown<K>>,
    fade: CrossFade,
    next: u32,
}

impl<K> Default for Pictures<K> {
    fn default() -> Self {
        Self { shown: Vec::new(), fade: CrossFade::default(), next: 0 }
    }
}

impl<K> Pictures<K> {
    /// Begins a change, also if the same one goes on already.
    pub fn begin(&mut self, modifier: Link<ImageModifier>, strength: f32, target: Option<K>) -> PictureId {
        let id = PictureId(self.next);
        self.next = self.next.wrapping_add(1);
        self.shown.push(Shown { id, modifier, strength, age: 0.0, target, in_menu: false });
        id
    }

    /// Begins a change, unless the same one goes on already. Magic does that while somebody casts it.
    pub fn begin_once(&mut self, modifier: Link<ImageModifier>, strength: f32, target: Option<K>) -> Option<PictureId> {
        let goes_on = self.shown.iter().any(|shown| shown.modifier == modifier);
        (!goes_on).then(|| self.begin(modifier, strength, target))
    }

    /// Ends all changes by a record.
    pub fn end(&mut self, modifier: Link<ImageModifier>) {
        self.shown.retain(|shown| shown.modifier != modifier);
    }

    /// Ends one change.
    pub fn remove(&mut self, id: PictureId) {
        self.shown.retain(|shown| shown.id != id);
    }

    /// Lets a change get stronger for so many seconds, while the last one of this kind goes. Scripts have only one of
    /// these at a time.
    pub fn cross_to(&mut self, modifier: Link<ImageModifier>, seconds: f32) -> PictureId {
        self.let_go(seconds);
        let id = self.begin(modifier, 0.0, None);
        self.fade.current = Some(id);
        id
    }

    /// Lets the change of [`cross_to`](Self::cross_to) go in so many seconds, and the one before that at once.
    pub fn let_go(&mut self, seconds: f32) {
        if let Some(previous) = self.fade.previous {
            self.remove(previous);
        }
        self.fade = CrossFade { current: None, previous: self.fade.current, duration: seconds, age: 0.0 };
    }

    /// All changes, in the order in which they began.
    pub fn iter(&self) -> impl Iterator<Item = &Shown<K>> {
        self.shown.iter()
    }

    /// One change, to make it weaker or stronger, for example.
    pub fn get_mut(&mut self, id: PictureId) -> Option<&mut Shown<K>> {
        self.shown.iter_mut().find(|shown| shown.id == id)
    }

    /// Lets time go on. What has come to its end is gone, and so is what has no record any more.
    pub fn update<'a>(&mut self, elapsed: Elapsed, record: impl Fn(Link<ImageModifier>) -> Option<&'a ImageModifier>) {
        self.cross(elapsed);
        self.shown.retain_mut(|shown| {
            shown.age += if shown.in_menu { elapsed.real } else { elapsed.game };
            record(shown.modifier).is_some_and(|modifier| !is_over(modifier, shown.age))
        });
    }

    /// One of two gets weaker, and the other one stronger.
    fn cross(&mut self, elapsed: Elapsed) {
        let CrossFade { current, previous, duration, .. } = self.fade;
        if current.is_none() && previous.is_none() {
            return;
        }
        let in_menu = self.shown.iter().any(|shown| shown.in_menu && [current, previous].contains(&Some(shown.id)));
        let age = (self.fade.age + if in_menu { elapsed.real } else { elapsed.game }).min(duration);
        self.fade.age = age;
        let part = if duration > 0.0 { age / duration } else { 1.0 };
        if let Some(previous) = previous {
            if part == 1.0 {
                self.remove(previous);
                self.fade.previous = None;
            } else if let Some(shown) = self.get_mut(previous) {
                shown.strength = 1.0 - part;
            }
        }
        if let Some(shown) = current.and_then(|current| self.get_mut(current)) {
            shown.strength = part;
        }
    }

    /// Puts all changes over the look of a place, one after the other. `place` says where something is, and `view` is the
    /// camera.
    pub fn mix<'a>(
        &self,
        mix: &mut Mix,
        view: &View,
        record: impl Fn(Link<ImageModifier>) -> Option<&'a ImageModifier>,
        place: impl Fn(&K) -> Option<Target>,
    ) {
        for shown in self.shown.iter().filter(|shown| shown.strength > 0.0) {
            let Some(modifier) = record(shown.modifier) else { continue };
            let target = shown.target.as_ref().and_then(&place);
            let Moment { factors, additions, change } = at(modifier, shown.age, shown.strength, target, view);
            mix.scale(&factors, &additions, shown.strength);
            mix.add(&change);
        }
    }
}

/// Whether a change of this age has come to its end. One that is not animated has none.
pub fn is_over(modifier: &ImageModifier, age: f32) -> bool {
    modifier.is_animated && age > modifier.duration
}

/// Where the thing is that a change is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The sphere around it, if it is known.
    pub bound: Option<Sphere>,
    /// Where its root is.
    pub place: Vec3,
}

/// What a change does at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Factors for light and colors, and its tint.
    pub factors: Look,
    /// What is added to light and colors after that.
    pub additions: Look,
    /// What it does besides.
    pub change: Change,
}

/// What a change does that has been there for `age` seconds and is as strong as `strength` says.
pub fn at(modifier: &ImageModifier, age: f32, strength: f32, target: Option<Target>, view: &View) -> Moment {
    /// More blur than this is not drawn.
    const MOST_BLUR: f32 = 7.0;
    let time = if modifier.is_animated { (age / modifier.duration).clamp(0.0, 1.0) } else { 0.0 };
    let number = |keys: &Keys<f32>| value(keys, time, 0.0);
    let color = |keys: &Keys<[f32; 4]>| {
        let keys = keys.iter().map(|&(time, color)| (time, Vec4::from_array(color)));
        let [red, green, blue, amount] = between(keys, time).unwrap_or(Vec4::new(1.0, 1.0, 1.0, 0.0)).to_array();
        [(amount * strength).clamp(0.0, 1.0), red, green, blue]
    };
    let blur = &modifier.radial_blur;
    let center = match target.and_then(|target| target.bound) {
        _ if !blur.is_at_target => blur.center,
        Some(bound) => around(view, bound).0,
        None => [0.5; 2],
    };
    let radial_blur = RadialBlur {
        strength: number(&blur.strength) * strength,
        ramp_up: number(&blur.ramp_up),
        start: number(&blur.start),
        ramp_down: number(&blur.ramp_down),
        down_start: number(&blur.down_start),
        center,
    };
    let change = Change {
        fade: color(&modifier.fade),
        blur: (number(&modifier.blur) * strength).clamp(0.0, MOST_BLUR),
        double_vision: number(&modifier.double_vision) * strength,
        radial_blur,
        focus: focus(modifier, time, strength, target, view),
        motion_blur: number(&modifier.motion_blur),
    };
    let factors = light_and_colors(&modifier.factors, time, 1.0, color(&modifier.tint));
    Moment { factors, additions: light_and_colors(&modifier.additions, time, 0.0, [0.0; 4]), change }
}

/// What is not sharp. If a change wants to have its target sharp, nothing is blurred without one.
fn focus(modifier: &ImageModifier, time: f32, strength: f32, target: Option<Target>, view: &View) -> Focus {
    let focus = &modifier.focus;
    let number = |keys| value(keys, time, 0.0);
    let (is_there, distance) = match target {
        _ if !focus.is_at_target => (true, number(&focus.distance)),
        Some(target) => {
            let middle = target.bound.filter(|bound| bound.center != Vec3::ZERO && bound.radius != 0.0);
            (true, middle.map_or(target.place, |bound| bound.center).distance(view.position))
        }
        None => (false, 0.0),
    };
    Focus {
        strength: if is_there { number(&focus.strength) * strength } else { 0.0 },
        distance,
        range: if is_there { number(&focus.range) } else { 1.0 },
        mode: focus.mode.into(),
        vignette_radius: number(&focus.vignette_radius),
        vignette_strength: number(&focus.vignette_strength),
    }
}

/// The numbers for light and colors from their keys. Those without any are `unchanged`.
fn light_and_colors(keys: &[Keys<f32>; ImageModifier::VALUES], time: f32, unchanged: f32, tint: [f32; 4]) -> Look {
    /// The place of [`Finish::average`].
    const AVERAGE: usize = 8;
    let number = |place: usize| value(&keys[place], time, unchanged);
    Look {
        finish: Finish {
            exposure: [ImageModifier::GREATEST_EXPOSURE, ImageModifier::LEAST_EXPOSURE].map(number),
            average: number(AVERAGE),
            adapt_speed: number(ImageModifier::ADAPT_SPEED),
            toe: number(ImageModifier::TOE),
            bloom_threshold: number(ImageModifier::BLOOM_THRESHOLD),
            bloom_scale: number(ImageModifier::BLOOM_SCALE),
            saturation: number(ImageModifier::SATURATION),
            brightness: number(ImageModifier::BRIGHTNESS),
            contrast: number(ImageModifier::CONTRAST),
            tint,
        },
        sunlight_scale: number(ImageModifier::SUNLIGHT_SCALE),
        sky_scale: number(ImageModifier::SKY_SCALE),
        focus: Focus::default(),
    }
}

/// What keys say at a time.
fn value(keys: &Keys<f32>, time: f32, unchanged: f32) -> f32 {
    between(keys.iter().copied(), time).unwrap_or(unchanged)
}

/// The value at a time, on straight lines between keys. Before the first and after the last one it stays as it is there.
fn between<T>(keys: impl IntoIterator<Item = (f32, T)>, time: f32) -> Option<T>
where
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f32, Output = T>,
{
    let mut before: Option<(f32, T)> = None;
    for (end, last) in keys {
        if time <= end {
            let Some((start, first)) = before.filter(|(start, _)| *start < end) else { return Some(last) };
            return Some(first + (last - first) * ((time - start) / (end - start)));
        }
        before = Some((end, last));
    }
    before.map(|(_, last)| last)
}

#[cfg(test)]
mod tests {
    use f4_core::maths::{Frustum, Transform};
    use f4_forms::FormId;

    use super::*;

    /// Two records.
    fn links() -> [Link<ImageModifier>; 2] {
        [1, 2].map(|id| Link::new(FormId(id)))
    }

    fn flash() -> ImageModifier {
        ImageModifier {
            is_animated: true,
            duration: 2.0,
            blur: vec![(0.0, 4.0), (1.0, 0.0)],
            ..ImageModifier::default()
        }
    }

    fn view() -> View {
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false };
        View::new(&Transform::IDENTITY, &frustum)
    }

    const fn seconds(seconds: f32) -> Elapsed {
        Elapsed { game: seconds, real: 0.0 }
    }

    #[test]
    fn changes_come_to_their_end() {
        let (flash, lasting, [short, long]) = (flash(), ImageModifier::default(), links());
        let record = |link| Some(if link == short { &flash } else { &lasting });
        let mut pictures = Pictures::<char>::default();
        pictures.begin(short, 1.0, None);
        assert_eq!(pictures.begin_once(short, 1.0, None), None);
        let menu = pictures.begin_once(long, 1.0, None).unwrap();
        pictures.get_mut(menu).unwrap().in_menu = true;
        pictures.update(seconds(2.0), record);
        assert_eq!(pictures.iter().map(|shown| shown.age).collect::<Vec<_>>(), [2.0, 0.0]);
        pictures.update(seconds(0.1), record);
        assert_eq!(pictures.iter().map(|shown| shown.modifier).collect::<Vec<_>>(), [long]);
        pictures.end(long);
        assert_eq!(pictures.iter().count(), 0);
    }

    #[test]
    fn one_change_gives_way_to_another() {
        let (lasting, [first, second]) = (ImageModifier::default(), links());
        let mut pictures = Pictures::<char>::default();
        let step = |pictures: &mut Pictures<_>, time| {
            pictures.update(seconds(time), |_| Some(&lasting));
            pictures.iter().map(|shown| (shown.modifier, shown.strength)).collect::<Vec<_>>()
        };
        pictures.cross_to(first, 0.0);
        assert_eq!(step(&mut pictures, 0.0), [(first, 1.0)]);
        pictures.cross_to(second, 4.0);
        assert_eq!(step(&mut pictures, 1.0), [(first, 0.75), (second, 0.25)]);
        assert_eq!(step(&mut pictures, 9.0), [(second, 1.0)]);
        pictures.let_go(2.0);
        assert_eq!(step(&mut pictures, 1.0), [(second, 0.5)]);
        assert_eq!(step(&mut pictures, 1.0), []);
    }

    #[test]
    fn one_sees_nothing_of_a_change_without_strength() {
        let still = ImageModifier { motion_blur: vec![(0.0, 0.5)], ..ImageModifier::default() };
        let blur = |strength| {
            let mut pictures = Pictures::<char>::default();
            pictures.begin(links()[0], strength, None);
            let mut mix = Mix::new(&Look::default(), 4.0);
            pictures.mix(&mut mix, &view(), |_| Some(&still), |_| None);
            mix.finish().1.motion_blur
        };
        // Blur by movement does not go by the strength.
        assert_eq!([0.0, 0.1, 1.0].map(blur), [4.0, 2.0, 2.0]);
    }

    #[test]
    fn keys_are_joined_by_straight_lines() {
        let keys = vec![(0.25, 1.0), (0.5, 3.0), (0.5, 7.0), (1.0, 9.0)];
        let values = [0.0, 0.25, 0.375, 0.5, 0.75, 1.0].map(|time| value(&keys, time, 0.0));
        assert_eq!(values, [1.0, 1.0, 2.0, 3.0, 8.0, 9.0]);
        assert_eq!(value(&Vec::new(), 0.5, 1.0), 1.0);
    }

    #[test]
    fn a_target_is_what_is_sharp() {
        let mut modifier = flash();
        modifier.focus.is_at_target = true;
        modifier.focus.strength = vec![(0.0, 1.0)];
        let focus = |target| at(&modifier, 0.5, 0.5, target, &view()).change.focus;
        let bound = Sphere { center: Vec3::X * 300.0, radius: 10.0 };
        let place = Vec3::Y * 40.0;
        let sharp = |bound| {
            let Focus { strength, distance, .. } = focus(Some(Target { bound, place }));
            (strength, distance)
        };
        assert_eq!([Some(bound), None].map(sharp), [(0.5, 300.0), (0.5, 40.0)]);
        // A sphere that nobody has computed yet says nothing.
        let unknown = [Sphere { center: Vec3::ZERO, ..bound }, Sphere { radius: 0.0, ..bound }];
        assert_eq!(unknown.map(|bound| sharp(Some(bound))), [(0.5, 40.0); 2]);
        assert_eq!(focus(None).strength, 0.0);
        // A quarter of its time is over, and it has half of its strength.
        assert_eq!(at(&modifier, 0.5, 0.5, None, &view()).change.blur, 1.5);
    }
}
