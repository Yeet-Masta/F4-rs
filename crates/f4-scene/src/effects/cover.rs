//! Glows that stick to somebody: on which parts of them, when they begin, and which one is seen if there are several.
//!
//! How strong a glow is at a time is in [`glow`](crate::temporary::glow).

use bitflags::bitflags;
use f4_forms::{Link, race::RaceNumbers, shader::EffectShader};

use super::{
    lead::{Hold, Lead},
    state::Target,
};
use crate::temporary::glow::{Cause, Glow, GlowSettings, Shine, Step};

bitflags! {
    /// How far a glow is. Saves have these bits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags: u32 {
        /// Its target is the player, as others see them.
        const THIRD_PERSON = 1;
        /// It is on a model that a menu shows.
        const IN_MENU = 1 << 1;
        /// The shapes of its target have changed, or had another glow, so they all need it again.
        const RESTARTS = 1 << 2;
        /// Its textures are loaded. A save does not say so.
        const LOADED = 1 << 3;
        /// It was seen once. A save does not say so.
        const STARTED = 1 << 4;
        /// It is taken off as long as the model of its target is not there.
        const SUSPENDED = 1 << 5;
        /// It is on a weapon and never on a body.
        const ON_WEAPON = 1 << 6;
    }
}

/// A glow on somebody. `K` names who, and `N` the node with all shapes that glow.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover<K, N> {
    /// What leads it, until that is over.
    pub lead: Option<Lead<K>>,
    /// Whom it is on.
    pub target: Option<K>,
    /// Its record.
    pub shader: Link<EffectShader>,
    /// How strong it is, and how far in its course.
    pub glow: Glow,
    /// How far it is.
    pub flags: Flags,
    /// What it was on at the last look.
    root: Option<N>,
}

/// What there is at the moment for a glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look<N> {
    /// Its target.
    pub target: Target,
    /// The node that the glow is on: what its lead hangs on, or else the body, unless it is on a weapon.
    pub root: Option<N>,
    /// Whether the textures and the particles are loaded.
    pub is_loaded: bool,
    /// How much one sees of its target: see [`visibility`](crate::temporary::glow::visibility).
    pub visibility: f32,
    /// If its target is the player, whether others see them.
    pub is_third_person: bool,
}

/// What to do with the shapes below a node, and with the particles of the glow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change<N> {
    /// These shapes do not glow any more.
    TakeOff(N),
    /// These [shapes](Shape::glows) glow from now on.
    PutOn(N),
    /// The particles come from the shapes below this node from now on.
    MoveParticles(N),
    /// The particles are taken away at once, if they are still there.
    RemoveParticles,
    /// No new particles are born.
    StopParticles,
}

/// A glow after a step.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress<N> {
    /// It waits for its textures, or for the model of its target.
    Waits(Vec<Change<N>>),
    /// It is there. Without a look, another one covers it.
    Shines(Option<Shine>, Vec<Change<N>>),
    /// It is gone.
    Ends,
}

impl<K: Copy + PartialEq, N: Copy + PartialEq> Cover<K, N> {
    /// A glow that stays for `lifetime` seconds, or else as long as its lead.
    pub fn new(lead: Lead<K>, shader: (Link<EffectShader>, &EffectShader), lifetime: Option<f32>) -> Self {
        let (link, shader) = shader;
        let mut glow = Glow::new(shader, lead.age, lifetime, lead.has_flare);
        if !lead.lasts {
            glow.go_on(0.0, Cause::IsOver);
        }
        let flags = if lead.hold == Hold::Weapon { Flags::ON_WEAPON } else { Flags::empty() };
        Self { target: lead.target, lead: Some(lead), shader: link, glow, flags, root: None }
    }

    /// One that was there before, such as one from a save.
    pub(super) fn with_glow(
        (lead, target): (Option<Lead<K>>, Option<K>),
        shader: Link<EffectShader>,
        glow: Glow,
        flags: Flags,
    ) -> Self {
        Self { lead, target, shader, glow, flags, root: None }
    }

    /// What it is on.
    pub fn root(&self) -> Option<N> {
        self.root
    }

    /// Lets time go on. It stands still until all is loaded.
    pub fn update(
        &mut self,
        shader: &EffectShader,
        seconds: f32,
        look: &Look<N>,
        settings: &GlowSettings,
    ) -> Progress<N> {
        if !look.target.can_hold() {
            return Progress::Ends;
        }
        let mut changes = Vec::new();
        if !self.begin(shader, look, &mut changes) {
            return Progress::Waits(changes);
        }
        if !look.target.is_there() {
            return Progress::Ends;
        }
        let cause = if self.lead.is_some() { Cause::Lasts } else { Cause::IsOver };
        let cause = self.glow.go_on(seconds, cause);
        if self.flags.contains(Flags::SUSPENDED) && cause == Cause::Lasts {
            self.resume(look, &mut changes);
            return Progress::Waits(changes);
        }
        if self.lead.is_none() && self.flags.contains(Flags::ON_WEAPON) {
            return Progress::Ends;
        }
        self.follow(look, cause, &mut changes);
        let shine = match self.glow.show(shader, seconds, look.visibility, settings) {
            Step::Ends => return Progress::Ends,
            Step::Shines(shine) => shine,
        };
        if shine.is_some() && self.glow.fades(shader) {
            changes.push(Change::StopParticles);
        }
        Progress::Shines(shine, changes)
    }

    /// Whether it has begun, or can begin now.
    fn begin(&mut self, shader: &EffectShader, look: &Look<N>, changes: &mut Vec<Change<N>>) -> bool {
        if self.flags.contains(Flags::STARTED) {
            return true;
        }
        // As in the original, one without any texture never begins, not even if it has particles.
        let is_loaded = look.is_loaded && shows_glow(shader) && has_texture(shader);
        self.flags.set(Flags::LOADED, is_loaded);
        let Some(root) = look.root.filter(|_| is_loaded) else { return false };
        changes.extend([Change::MoveParticles(root), Change::PutOn(root)]);
        self.flags |= Flags::STARTED;
        true
    }

    /// Goes along if its target gets another model.
    fn follow(&mut self, look: &Look<N>, cause: Cause, changes: &mut Vec<Change<N>>) {
        let has_moved = self.root != look.root;
        if !has_moved && !self.flags.contains(Flags::RESTARTS) {
            return;
        }
        if let Some(before) = self.root
            && cause == Cause::Lasts
            && self.glow.times().covered_by == 0
        {
            changes.push(Change::TakeOff(before));
            changes.extend(look.root.map(Change::PutOn));
        }
        self.flags.remove(Flags::RESTARTS);
        if has_moved && self.root.is_some() {
            self.flags.set(Flags::THIRD_PERSON, look.is_third_person);
            changes.extend(look.root.map(Change::MoveParticles));
        }
        self.root = look.root;
    }

    /// Takes it off, as the model of its target goes. It comes back with the next [`update`](Self::update) that finds
    /// the target.
    pub fn suspend(&mut self, root: Option<N>) -> Vec<Change<N>> {
        if self.flags.contains(Flags::SUSPENDED) {
            return Vec::new();
        }
        self.flags |= Flags::SUSPENDED;
        if !self.flags.contains(Flags::STARTED) {
            return Vec::new();
        }
        root.map(Change::TakeOff).into_iter().chain([Change::RemoveParticles]).collect()
    }

    fn resume(&mut self, look: &Look<N>, changes: &mut Vec<Change<N>>) {
        self.flags.remove(Flags::SUSPENDED);
        let Some(root) = look.root else { return };
        changes.extend([Change::PutOn(root), Change::MoveParticles(root)]);
    }

    /// What to do once it is gone. `root` is what it would be on now.
    pub fn take_off(&self, root: Option<N>) -> Vec<Change<N>> {
        if !self.flags.contains(Flags::STARTED) {
            return Vec::new();
        }
        let before = self.root.filter(|&before| Some(before) != root);
        let off = root.into_iter().chain(before).map(Change::TakeOff);
        off.chain([Change::RemoveParticles]).collect()
    }

    /// Whether it cannot be seen together with another one, as both are on the same target.
    pub(super) fn is_covered_by(&self, other: &Self) -> bool {
        !other.flags.contains(Flags::ON_WEAPON) && self.target == other.target
    }

    /// Another one covers it, if it has begun. [`Effects`](super::Effects) does this by itself.
    pub fn cover(&mut self) {
        if self.flags.contains(Flags::STARTED) {
            self.glow.cover();
        }
    }

    /// One that has covered it is gone. If it was the last one, its shapes need this one again.
    pub fn uncover(&mut self, shader: &EffectShader) {
        let was_covered = self.glow.times().covered_by > 0;
        self.glow.uncover(shader);
        if was_covered && self.glow.times().covered_by == 0 && !self.flags.contains(Flags::SUSPENDED) {
            self.flags |= Flags::RESTARTS;
        }
    }

    /// Its lead is over, so it fades.
    pub(super) fn release(&mut self) {
        self.lead = None;
        self.finish();
    }

    /// It fades, as if its lead was over.
    pub(super) fn finish(&mut self) {
        self.glow.go_on(0.0, Cause::IsOver);
    }
}

/// Whether a shader has more than particles.
pub(super) fn shows_glow(shader: &EffectShader) -> bool {
    shader.flags & EffectShader::NO_TEXTURE == 0
}

fn has_texture(shader: &EffectShader) -> bool {
    [&shader.texture, &shader.holes, &shader.palette].into_iter().flatten().any(|file| !file.is_empty())
}

/// Whether one sees several glows at once on people of a race.
pub fn can_have_several(race: &RaceNumbers) -> bool {
    /// The flag of such a race.
    const ALLOWS_SEVERAL: u32 = 1 << 29;
    race.flags & ALLOWS_SEVERAL != 0
}

/// A shape of somebody who glows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape<'a> {
    /// What it is called.
    pub name: &'a str,
    /// Whether its shader can have a glow over it. Some, such as that of water, cannot.
    pub can_glow: bool,
    /// Whether it is skin: that of a face, or one with a tint for skin.
    pub is_skin: bool,
}

impl Shape<'_> {
    /// Whether a glow is on it.
    pub fn glows(&self, shader: &EffectShader) -> bool {
        /// The screen of the Pip-Boy, and the dust on it.
        const SCREENS: [&str; 2] = ["Screen:0", "ScreenDust:0"];
        self.can_glow
            && !SCREENS.iter().any(|screen| screen.eq_ignore_ascii_case(self.name))
            && (self.is_skin || shader.flags & EffectShader::SKIN_ONLY == 0)
    }
}

/// Whether a glow on a person leaves out everything below a node: magic in their hands, and weapons if the shader
/// says so. Glows on things and weapons are everywhere.
pub fn leaves_out(node: &str, shader: &EffectShader) -> bool {
    /// Where magic is.
    const MAGIC: [&str; 3] = ["Head", "NPC L MagicNode [LMag]", "NPC R MagicNode [RMag]"];
    /// Where weapons and shields are.
    const WEAPONS: [&str; 9] = [
        "Shield",
        "Quiver",
        "Weapon",
        "WeaponSword",
        "WeaponDagger",
        "WeaponAxe",
        "WeaponMace",
        "WeaponBack",
        "WeaponBow",
    ];
    let is_one_of = |names: &[&str]| names.iter().any(|name| name.eq_ignore_ascii_case(node));
    is_one_of(&MAGIC) || (shader.flags & EffectShader::NO_WEAPONS != 0 && is_one_of(&WEAPONS))
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    fn shader(flags: u32) -> EffectShader {
        EffectShader { flags, texture: Some("Glow.dds".into()), ..EffectShader::default() }
    }

    fn look(root: Option<u8>) -> Look<u8> {
        let target = Target::There { has_model: true };
        Look { target, root, is_loaded: true, visibility: 1.0, is_third_person: true }
    }

    #[test]
    fn a_glow_goes_along_to_another_body() {
        let (record, settings) = (shader(0), GlowSettings::default());
        let link = Link::new(FormId(1));
        let mut cover = Cover::new(Lead::own(Some('a'), None, false), (link, &record), None);
        let changes = |cover: &mut Cover<_, _>, look: Look<u8>| match cover.update(&record, 0.1, &look, &settings) {
            Progress::Shines(_, changes) | Progress::Waits(changes) => changes,
            Progress::Ends => panic!("it is gone"),
        };
        assert_eq!(changes(&mut cover, Look { is_loaded: false, ..look(Some(1)) }), []);
        assert_eq!(changes(&mut cover, look(Some(1))), [Change::MoveParticles(1), Change::PutOn(1)]);
        assert_eq!(changes(&mut cover, look(Some(1))), []);
        let moved = [Change::TakeOff(1), Change::PutOn(2), Change::MoveParticles(2)];
        assert_eq!(changes(&mut cover, look(Some(2))), moved);
        assert_eq!(cover.suspend(Some(2)), [Change::TakeOff(2), Change::RemoveParticles]);
        assert_eq!(cover.suspend(Some(2)), []);
        assert_eq!(changes(&mut cover, look(Some(2))), [Change::PutOn(2), Change::MoveParticles(2)]);
    }

    #[test]
    fn screens_do_not_glow() {
        let skin = Shape { name: "Face", can_glow: true, is_skin: true };
        let shirt = Shape { name: "Shirt", is_skin: false, ..skin };
        let only_skin = shader(EffectShader::SKIN_ONLY);
        assert!(skin.glows(&only_skin) && !shirt.glows(&only_skin) && shirt.glows(&shader(0)));
        assert!(!Shape { name: "Screen:0", ..shirt }.glows(&shader(0)));
        assert!(!Shape { can_glow: false, ..shirt }.glows(&shader(0)));
    }
}
