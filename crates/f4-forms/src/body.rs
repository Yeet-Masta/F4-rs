//! The parts of bodies: what can be hit, crippled and torn off.

mod extra;
pub mod find;
pub mod slots;

use f4_formats::plugin::Tag;

use crate::{
    FormType, Link,
    actor_value::ActorValue,
    effect::{ArtObject, Debris},
    explosion::Explosion,
    impact::ImpactSet,
    material::TextureSet,
    model::{Model, ModelFiles},
    physics::MaterialType,
    record::Field,
};

/// The parts of a kind of body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyParts {
    /// The skeleton.
    pub skeleton: Model,
    /// The parts. There is at most one of each kind.
    pub parts: Vec<BodyPart>,
    /// How the body moves when it is hit, if a part does not say so.
    pub reaction: HitReaction,
}

/// A part of a body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyPart {
    /// The name that players see.
    pub title: Option<String>,
    /// The bone.
    pub bone: Option<String>,
    /// The bone that others aim at.
    pub target: Option<String>,
    /// How the body moves when this part is hit.
    pub reaction: HitReaction,
    /// The bone where wounds are.
    pub gore: Option<String>,
    /// What is thrown around if the part explodes.
    pub debris: Model,
    /// The numbers and what they are for.
    pub numbers: BodyPartNumbers,
    /// Blood where it was torn off.
    pub torn_blood: Option<Link<ArtObject>>,
    /// What blood is like where it hits something.
    pub blood_material: Option<Link<MaterialType>>,
    /// The same if the part is crippled.
    pub crippled_blood_material: Option<Link<MaterialType>>,
    /// What the wound looks like.
    pub wound_textures: Option<Link<TextureSet>>,
    /// What the border of the wound looks like.
    pub wound_border_textures: Option<Link<TextureSet>>,
}

/// How a body moves when it is hit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HitReaction {
    /// The first bone that moves.
    pub first_bone: Option<String>,
    /// The last bone that moves.
    pub last_bone: Option<String>,
    /// How the names of the variables begin that say how far the bones turn. There is one for each axis, which ends in
    /// `XTwist`, `YTwist` or `ZTwist`.
    pub variables: Option<String>,
}

/// The numbers of a [`BodyPart`].
#[derive(Clone, Debug, PartialEq)]
pub struct BodyPartNumbers {
    /// The factor for the damage of hits.
    pub damage: f32,
    /// What happens if it explodes.
    pub exploding: Breaking,
    /// What happens if it is torn off.
    pub tearing: Breaking,
    /// What happens if it is crippled.
    pub crippling: Breaking,
    /// Where wounds are, relative to the bone.
    pub gore_position: [f32; 3],
    /// How wounds are turned, in radians.
    pub gore_angles: [f32; 3],
    /// How large the model with debris is.
    pub debris_scale: f32,
    /// Bits for what can happen to it, and whether its reaction to hits is that of the whole body.
    pub flags: u8,
    /// Which part it is, such as the head. At most 25.
    pub kind: u8,
    /// How much of the health it has, in percent.
    pub health: u8,
    /// Its condition.
    pub actor_value: Option<Link<ActorValue>>,
    /// How easy it is to hit, in percent.
    pub hit_chance: u8,
    /// How likely it explodes when somebody dies, in percent.
    pub explosion_chance: u8,
    /// How likely it is torn off while somebody lives on, in percent.
    pub nonlethal_tear_chance: u8,
    /// Which part of the model it is.
    pub segment: u8,
    /// What is attached to it when it is crippled.
    pub crippled_art: Option<Link<ArtObject>>,
}

/// What happens if a [`BodyPart`] breaks in some way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breaking {
    /// What is thrown around.
    pub debris: Option<Link<Debris>>,
    /// How many pieces.
    pub debris_count: u8,
    /// How large the pieces are.
    pub debris_scale: f32,
    /// The explosion.
    pub explosion: Option<Link<Explosion>>,
    /// What it does to what is around it.
    pub impacts: Option<Link<ImpactSet>>,
    /// How many spots it leaves on what is around it.
    pub decal_count: u8,
}

impl Default for Breaking {
    fn default() -> Self {
        Self { debris: None, debris_count: 0, debris_scale: 1.0, explosion: None, impacts: None, decal_count: 0 }
    }
}

impl Default for BodyPartNumbers {
    fn default() -> Self {
        Self {
            damage: 1.0,
            exploding: Breaking::default(),
            tearing: Breaking::default(),
            crippling: Breaking::default(),
            gore_position: [0.0; 3],
            gore_angles: [0.0; 3],
            debris_scale: 1.0,
            flags: 0,
            kind: 0xff,
            health: 5,
            actor_value: None,
            hit_chance: 100,
            explosion_chance: 0,
            nonlethal_tear_chance: 0,
            segment: 0,
            crippled_art: None,
        }
    }
}

impl BodyPartNumbers {
    fn read(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.damage);
        for breaking in [&mut self.exploding, &mut self.tearing] {
            breaking.debris = field.link();
            breaking.explosion = field.link();
            field.set(&mut breaking.debris_scale);
        }
        field.set_all(&mut self.gore_position);
        field.set_all(&mut self.gore_angles);
        self.tearing.impacts = field.link();
        self.exploding.impacts = field.link();
        field.set(&mut self.debris_scale);
        field.set(&mut self.flags);
        field.set(&mut self.kind);
        field.set(&mut self.health);
        self.actor_value = field.link();
        field.set(&mut self.hit_chance);
        field.set(&mut self.explosion_chance);
        if field.version >= 100 {
            field.set(&mut self.nonlethal_tear_chance);
        }
        field.set(&mut self.tearing.debris_count);
        field.set(&mut self.exploding.debris_count);
        field.set(&mut self.tearing.decal_count);
        field.set(&mut self.exploding.decal_count);
        field.set(&mut self.segment);
        if field.version >= 95 {
            self.crippled_art = field.link();
            self.crippling.debris = field.link();
            self.crippling.explosion = field.link();
            self.crippling.impacts = field.link();
            field.set(&mut self.crippling.debris_scale);
            field.set(&mut self.crippling.debris_count);
            field.set(&mut self.crippling.decal_count);
        }
    }
}

impl BodyPart {
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"BPTN" => self.title = Some(field.translated()),
            b"BPNN" => self.bone = Some(field.text()),
            b"BPNT" => self.target = Some(field.text()),
            b"BPND" if field.version >= 0x4e => self.numbers.read(field),
            // An empty field says that there is none.
            b"NAM1" | b"NAM4" | b"NAM5" if field.left() == 0 => field.skip(),
            b"NAM1" => self.debris.path = Some(field.text()),
            b"NAM4" => self.gore = Some(field.text()),
            b"NAM5" => self.debris.files = ModelFiles::read(field),
            b"ENAM" => self.reaction.first_bone = Some(field.text()),
            b"FNAM" => self.reaction.last_bone = Some(field.text()),
            b"DNAM" => self.reaction.variables = Some(field.text()).filter(|text| !text.is_empty()),
            b"BNAM" => self.torn_blood = field.link(),
            b"INAM" => self.blood_material = field.link(),
            b"JNAM" => self.crippled_blood_material = field.link(),
            b"CNAM" => self.wound_textures = field.link(),
            b"NAM2" => self.wound_border_textures = field.link(),
            _ => {}
        }
    }
}

impl BodyParts {
    /// The highest [kind](BodyPartNumbers::kind) that there is.
    const LAST_KIND: u8 = 25;
}

impl FormType for BodyParts {
    const TAG: Tag = Tag(*b"BPTD");

    fn again(&self) -> Self {
        Self { reaction: self.reaction.clone(), ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if matches!(&field.tag.0, b"MODL" | b"MODT") {
            return self.skeleton.read(field);
        }
        // The name is the first field of a part, but not all have one.
        let is_first = match &field.tag.0 {
            b"BPTN" => true,
            b"BPNN" => self.parts.last().is_none_or(|part| part.bone.is_some()),
            _ => false,
        };
        if is_first {
            self.parts.push(BodyPart::default());
        }
        if let Some(part) = self.parts.last_mut() {
            part.read(field);
        }
    }

    fn finish(&mut self, _: u32) {
        const HAS_SHARED_REACTION: u8 = 6;

        for part in &self.parts {
            if part.numbers.flags & HAS_SHARED_REACTION == HAS_SHARED_REACTION {
                self.reaction = part.reaction.clone();
            }
        }
        // The last one of each kind counts.
        let mut seen = 0_u32;
        self.parts.reverse();
        self.parts.retain(|part| {
            let kind = part.numbers.kind;
            let is_new = kind <= Self::LAST_KIND && seen & 1 << kind == 0;
            seen |= if is_new { 1 << kind } else { 0 };
            is_new
        });
        self.parts.reverse();
    }
}
