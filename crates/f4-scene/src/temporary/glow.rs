//! What a magic effect lays over somebody, as an [`EffectShader`] says: how it appears, pulses and fades.

use f4_core::settings::settings;
use f4_forms::shader::{EffectShader, Glow as Course};
use glam::{Vec2, Vec3, Vec4};

settings! {
    /// How glows fade.
    pub struct GlowSettings {
        /// How much they lose in a second at least once their effect is over.
        least_fade: f32 = Game("fEffectShaderFillEdgeMinFadeRate", 0.05),
    }
}

/// Whether the effect behind a glow goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// It goes on.
    Lasts,
    /// It is over, and the glow fades.
    IsOver,
}

/// A glow on somebody.
#[derive(Clone, Debug, PartialEq)]
pub struct Glow {
    /// How long it has been there, in seconds.
    age: f32,
    /// How long it has been seen. It starts again after another one has covered it.
    seen_for: f32,
    /// How far it is in its course.
    progress: f32,
    /// How long it is there at most.
    lifetime: Option<f32>,
    is_over: bool,
    fill: f32,
    edge: f32,
    texture_offset: Vec2,
    /// How many others cover it.
    covered_by: u32,
}

/// How far a glow is. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    /// How long it has been there.
    pub age: f32,
    /// How long it has been seen since it was covered last.
    pub seen_for: f32,
    /// How far it is in its course.
    pub progress: f32,
    /// How long it is there at most.
    pub lifetime: Option<f32>,
    /// Whether its effect is over.
    pub is_over: bool,
    /// How many others cover it.
    pub covered_by: u32,
}

/// What a glow looks like at a moment, for a shader.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shine {
    /// The color all over it, and how strong it is.
    pub fill: Vec4,
    /// A factor for that color.
    pub fill_scale: f32,
    /// The color at its edges, and how strong it is. Dark edges have negative colors.
    pub edge: Vec4,
    /// How far the texture has moved.
    pub texture_offset: Vec2,
    /// Where the texture with the holes is darker than this, there is a hole.
    pub hole_size: u8,
}

/// A glow after a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// It is there, unless it is covered by another one.
    Shines(Option<Shine>),
    /// It is gone.
    Ends,
}

impl Glow {
    /// A glow whose effect has already been there for `age` seconds. It ends after `lifetime`, or else with its effect.
    ///
    /// Without its first flare, it starts at the end of its course.
    pub fn new(shader: &EffectShader, age: f32, lifetime: Option<f32>, has_flare: bool) -> Self {
        /// Later than any course ends.
        const AFTER_FLARE: f32 = 100.0;
        let progress = if has_flare { 0.0 } else { AFTER_FLARE };
        let [fill, edge] = [first_strength(&shader.fill), first_strength(&shader.edge)];
        let texture_offset = Vec2::ZERO;
        Self { age, seen_for: 0.0, progress, lifetime, is_over: false, fill, edge, texture_offset, covered_by: 0 }
    }

    /// A glow that has been there before, such as one from a save. It gets its strength again as at its start.
    pub fn with_times(shader: &EffectShader, times: Times) -> Self {
        let Times { age, seen_for, progress, lifetime, is_over, covered_by } = times;
        Self { seen_for, progress, is_over, covered_by, ..Self::new(shader, age, lifetime, true) }
    }

    /// How far it is.
    pub fn times(&self) -> Times {
        let &Self { age, seen_for, progress, lifetime, is_over, covered_by, .. } = self;
        Times { age, seen_for, progress, lifetime, is_over, covered_by }
    }

    /// Goes on with the time, without a look at it. Says whether its effect goes on.
    pub fn go_on(&mut self, seconds: f32, cause: Cause) -> Cause {
        self.age += seconds;
        self.seen_for += seconds;
        self.progress += seconds;
        self.is_over |= cause == Cause::IsOver || self.lifetime.is_some_and(|lifetime| lifetime < self.age);
        if self.is_over { Cause::IsOver } else { Cause::Lasts }
    }

    /// Goes on with the time. `visibility` is how much one can see of the person, and `cause` is about the effect.
    pub fn update(
        &mut self,
        shader: &EffectShader,
        seconds: f32,
        visibility: f32,
        cause: Cause,
        settings: &GlowSettings,
    ) -> Step {
        self.go_on(seconds, cause);
        self.show(shader, seconds, visibility, settings)
    }

    /// What it looks like, once it [went on](Self::go_on) for so many seconds.
    pub fn show(&mut self, shader: &EffectShader, seconds: f32, visibility: f32, settings: &GlowSettings) -> Step {
        let had_full_time = self.age >= full_time(shader);
        if self.covered_by > 0 {
            return if self.is_over && had_full_time { Step::Ends } else { Step::Shines(None) };
        }
        let fades = self.fades(shader);
        let shine = self.animate(shader, seconds, fades, settings);
        if self.is_over && had_full_time && self.fill <= 0.0 && self.edge <= 0.0 {
            return Step::Ends;
        }
        let dim = |color: Vec4| color.truncate().extend(color.w * visibility);
        Step::Shines(Some(Shine { fill: dim(shine.fill), edge: dim(shine.edge), ..shine }))
    }

    /// Whether it has begun to fade. Its particles stop then.
    pub fn fades(&self, shader: &EffectShader) -> bool {
        self.is_over && self.seen_for >= time_to_fade_out(shader)
    }

    /// Another one on the same person covers it: only the last one is seen.
    pub fn cover(&mut self) {
        self.covered_by += 1;
    }

    /// One that has covered it is gone. If it was the last one, this one appears again from its start.
    pub fn uncover(&mut self, shader: &EffectShader) {
        if self.covered_by == 0 {
            return;
        }
        self.covered_by -= 1;
        if self.covered_by == 0 {
            self.seen_for = 0.0;
            [self.fill, self.edge] = [first_strength(&shader.fill), first_strength(&shader.edge)];
            self.texture_offset = Vec2::ZERO;
        }
    }

    fn animate(&mut self, shader: &EffectShader, seconds: f32, fades: bool, settings: &GlowSettings) -> Shine {
        let time = self.seen_for;
        let strength = |now, course| strength(course, now, self.progress, seconds, fades, settings.least_fade);
        [self.fill, self.edge] = [strength(self.fill, &shader.fill), strength(self.edge, &shader.edge)];
        self.texture_offset += Vec2::from_array(shader.texture_speed) * seconds;
        let colors = shader.fill_colors.map(color);
        let darker = if shader.flags & EffectShader::DARK_EDGE != 0 { Vec3::ONE } else { Vec3::ZERO };
        Shine {
            fill: between(&shader.fill_times, &colors, time).extend(pulse(&shader.fill, self.fill, time)),
            fill_scale: between(&shader.fill_times, &shader.fill_scales, time),
            edge: (color(shader.edge_color) - darker).extend(pulse(&shader.edge, self.edge, time)),
            texture_offset: self.texture_offset,
            hole_size: hole_size(shader, time),
        }
    }
}

/// How much one can see of somebody, for [`Glow::update`]. `faded` is how far they have appeared, and `factor` what
/// else makes them harder to see, such as being invisible, which a glow makes up for. The game adds 2 to some factors.
pub fn visibility(faded: f32, factor: f32) -> f32 {
    let factor = if factor > 1.9 { factor - 2.0 } else { factor };
    (if factor > 0.0 { faded / factor } else { faded }).clamp(0.0, 1.0)
}

/// How long it takes until a glow stays as it is.
fn full_time(shader: &EffectShader) -> f32 {
    let time = |course: &Course| course.full_time + course.fade_in + course.fade_out;
    time(&shader.fill).max(time(&shader.edge))
}

/// How long it takes until a glow has been as strong as it can for long enough.
fn time_to_fade_out(shader: &EffectShader) -> f32 {
    let time = |course: &Course| course.full_time + course.fade_in;
    time(&shader.fill).max(time(&shader.edge))
}

/// How strong a glow is at first: it has to appear, unless it takes no time for that and does not stay.
fn first_strength(course: &Course) -> f32 {
    if course.fade_in == 0.0 && course.full_time == 0.0 { course.full } else { 0.0 }
}

/// How strong a glow is a step later. It goes from nothing to its full strength, stays there, and goes down to what
/// lasts. If its effect is over, it goes down to nothing from wherever it is.
fn strength(course: &Course, now: f32, progress: f32, seconds: f32, fades: bool, least_fade: f32) -> f32 {
    let &Course { fade_in, full_time, fade_out, lasting, full, .. } = course;
    if fades && progress > fade_in + full_time {
        if fade_out <= 0.0 {
            return 0.0;
        }
        let from = if lasting == 0.0 { full } else { lasting };
        (now - (from / fade_out).max(least_fade) * seconds).max(0.0)
    } else if progress < fade_in {
        (now + seconds / fade_in * full).min(full)
    } else if progress - fade_in < full_time {
        full
    } else if progress - fade_in - full_time < fade_out {
        (now - (full - lasting).abs() * (seconds / fade_out)).max(lasting)
    } else {
        lasting
    }
}

/// Lets a strength go up and down.
fn pulse(course: &Course, strength: f32, time: f32) -> f32 {
    let wave = (time * std::f32::consts::TAU * course.pulse_frequency).sin();
    (strength * (1.0 + wave * course.pulse)).clamp(0.0, 1.0)
}

fn color([red, green, blue, _]: [u8; 4]) -> Vec3 {
    Vec3::new(red.into(), green.into(), blue.into()) * (1.0 / 255.0)
}

/// The value at a time, on straight lines between three.
fn between<T>(times: &[f32; 3], values: &[T; 3], time: f32) -> T
where
    T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>,
{
    // Not `clamp`, as a record can have its times in any order.
    let [first, _, last] = *times;
    let time = if time > last { last } else { time.max(first) };
    let next = times.iter().position(|&end| time <= end).unwrap_or(2);
    let before = next.saturating_sub(1);
    if times[next] == times[before] {
        return values[before];
    }
    let part = (time - times[before]) / (times[next] - times[before]);
    (values[next] - values[before]) * part + values[before]
}

/// How large the holes are at a time.
fn hole_size(shader: &EffectShader, time: f32) -> u8 {
    let ([start, end], [first, last]) = (shader.hole_times, shader.hole_sizes);
    let size = if start == end {
        first
    } else {
        let time = if time > end { end } else { time.max(start) };
        (time - start) / (end - start) * (last - first) + first
    };
    // The original keeps the lowest byte of a whole number.
    let whole = if size.abs() < 9_223_372_036_854_775_808.0 { size as i64 } else { i64::MIN };
    whole as u8
}
