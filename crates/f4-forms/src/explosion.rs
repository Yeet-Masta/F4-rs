//! Explosions, and places that hurt.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    finish::{MAGIC, OBJECTS},
    image::ImageModifier,
    impact::ImpactSet,
    light::Light,
    magic::Enchantment,
    model::Model,
    projectile::Projectile,
    record::Field,
    sound::SoundLevel,
};

/// An explosion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Explosion {
    /// The name that players see.
    pub title: Option<String>,
    /// The effect that is shown.
    pub model: Model,
    /// The enchantment that it puts on those that it hits.
    pub enchantment: Option<Link<Any>>,
    /// How much charge the enchantment has.
    pub charge: u16,
    /// How it changes the whole picture.
    pub image_modifier: Option<Link<Any>>,
    /// Its light.
    pub light: Option<Link<Any>>,
    /// The sounds.
    pub sounds: [Option<Link<Any>>; 2],
    /// What it does to surfaces.
    pub impacts: Option<Link<ImpactSet>>,
    /// An object that it leaves behind.
    pub placed: Option<Link<Any>>,
    /// What flies out of it.
    pub projectile: Option<Link<Any>>,
    /// Where that flies to, how far it strays from there, and how many there are.
    pub throw: Throw,
    /// How hard it pushes.
    pub force: f32,
    /// How much it hurts.
    pub damage: f32,
    /// How far the damage does not get less.
    pub inner_radius: f32,
    /// How far there is damage.
    pub outer_radius: f32,
    /// How far away the whole picture changes.
    pub image_radius: f32,
    /// How much further up it starts.
    pub vertical_offset: f32,
    /// See the constants.
    pub flags: u32,
    /// How far others hear it.
    pub sound_level: SoundLevel,
    /// After how many seconds the object that it leaves behind fades.
    pub fade_delay: f32,
    /// How much those that it hits stagger, from 0 for not at all to 4.
    pub stagger: u32,
}

/// How an explosion throws projectiles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throw {
    /// Where to.
    pub direction: [f32; 3],
    /// How far they stray from there.
    pub spread: f32,
    /// How many there are.
    pub count: u32,
}

impl Explosion {
    /// The flag of one that is turned like the world, and not like what exploded.
    pub const LIKE_WORLD: u32 = 1 << 1;
    /// Two flags for whether it knocks people down.
    pub const KNOCKS_DOWN: u32 = 0b11 << 2;
    /// The flag of one that also hits what it cannot see.
    pub const THROUGH_WALLS: u32 = 1 << 4;
    /// The flag of one that pushes only what exploded.
    pub const PUSHES_ONLY_SOURCE: u32 = 1 << 5;
    /// A flag that the original calls `IGNORE_ISSWAP`.
    pub const IGNORES_IMAGE_SWAP: u32 = 1 << 6;
    /// The flag of one that goes on from one target to the next.
    pub const CHAIN: u32 = 1 << 7;
    /// The flag of one that does not shake the controller.
    pub const NO_VIBRATION: u32 = 1 << 8;
    /// The flag of one whose object stays for good.
    pub const PERMANENT: u32 = 1 << 9;
}

impl FormType for Explosion {
    const TAG: Tag = Tag(*b"EXPL");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"EITM" => self.enchantment = field.link(),
            b"EAMT" => self.charge = field.number().unwrap_or(0),
            b"MNAM" => self.image_modifier = field.link(),
            b"MODL" | b"MODT" => self.model.read(field),
            b"DATA" => {
                self.light = field.link();
                self.sounds = [field.link(), field.link()];
                self.impacts = field.link();
                self.placed = field.link();
                self.projectile = field.link();
                field.set(&mut self.force);
                field.set(&mut self.damage);
                if field.version >= 97 {
                    field.set(&mut self.inner_radius);
                }
                field.set(&mut self.outer_radius);
                field.set(&mut self.image_radius);
                field.set(&mut self.vertical_offset);
                field.set(&mut self.flags);
                self.sound_level = SoundLevel::from(field.number::<u32>().unwrap_or(0));
                if field.version >= 70 {
                    field.set(&mut self.fade_delay);
                }
                if field.version >= 91 {
                    field.set(&mut self.stagger);
                }
                if field.version >= 112 {
                    field.set(&mut self.throw.direction);
                    field.set(&mut self.throw.spread);
                    field.set(&mut self.throw.count);
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.outer_radius = self.outer_radius.max(self.inner_radius);
        self.sounds.iter_mut().for_each(|sound| forms.link_sound(sound));
        forms.only(&mut self.light, &[Light::TAG]);
        forms.only(&mut self.enchantment, &[Enchantment::TAG]);
        forms.only(&mut self.image_modifier, &[ImageModifier::TAG]);
        forms.only(&mut self.placed, &OBJECTS);
        forms.only(&mut self.projectile, &[Projectile::TAG]);
    }
}

/// A place that hurts, or does something else to those in it, such as fire.
#[derive(Clone, Debug, PartialEq)]
pub struct Hazard {
    /// The name that players see.
    pub title: Option<String>,
    /// The effect that is shown.
    pub model: Model,
    /// How it changes the whole picture.
    pub image_modifier: Option<Link<Any>>,
    /// How many of them there can be at once. 0 means any number.
    pub limit: u32,
    /// How far from its middle it reaches.
    pub radius: f32,
    /// How many seconds it stays. 0 means for good.
    pub lifetime: f32,
    /// How far away the whole picture changes.
    pub image_radius: f32,
    /// How many seconds are between two times that it does something to somebody.
    pub interval: f32,
    /// See the constants.
    pub flags: u32,
    /// What it does.
    pub spell: Option<Link<Any>>,
    /// Its light.
    pub light: Option<Link<Any>>,
    /// What it does to surfaces.
    pub impacts: Option<Link<ImpactSet>>,
    /// Its sound.
    pub sound: Option<Link<Any>>,
    /// How far from its middle it has its full effect.
    pub full_radius: f32,
    /// How much of its effect gets less with the distance.
    pub taper_weight: f32,
    /// How fast its effect gets less with the distance.
    pub taper_curve: f32,
}

impl Hazard {
    /// The flag of one that only does something to the player.
    pub const PLAYER_ONLY: u32 = 1;
    /// The flag of one that stays as long as the spell that made it.
    pub const DURATION_OF_SPELL: u32 = 1 << 1;
    /// The flag of one that is turned like the surface.
    pub const LIKE_SURFACE: u32 = 1 << 2;
    /// The flag of one that reaches as far as the spell that made it.
    pub const RADIUS_OF_SPELL: u32 = 1 << 3;
    /// The flag of one that falls to the ground.
    pub const FALLS: u32 = 1 << 4;
    /// The flag of one whose effect gets less with the distance.
    pub const TAPERS: u32 = 1 << 5;
}

impl Default for Hazard {
    fn default() -> Self {
        Self {
            title: None,
            model: Model::default(),
            image_modifier: None,
            limit: 0,
            radius: 0.0,
            lifetime: 0.0,
            image_radius: 0.0,
            // The game's setting `fHazardDefaultTargetInterval`. It does not count for records with a DNAM field.
            interval: 0.25,
            flags: 0,
            spell: None,
            light: None,
            impacts: None,
            sound: None,
            full_radius: 0.0,
            taper_weight: 0.0,
            taper_curve: 0.0,
        }
    }
}

impl FormType for Hazard {
    const TAG: Tag = Tag(*b"HAZD");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"MNAM" => self.image_modifier = field.link(),
            b"MODL" | b"MODT" => self.model.read(field),
            b"DNAM" => {
                field.set(&mut self.limit);
                field.set(&mut self.radius);
                field.set(&mut self.lifetime);
                field.set(&mut self.image_radius);
                field.set(&mut self.interval);
                field.set(&mut self.flags);
                self.spell = field.link();
                self.light = field.link();
                self.impacts = field.link();
                self.sound = field.link();
                field.set(&mut self.full_radius);
                field.set(&mut self.taper_weight);
                field.set(&mut self.taper_curve);
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_sound(&mut self.sound);
        forms.only(&mut self.light, &[Light::TAG]);
        forms.only(&mut self.spell, &MAGIC);
        forms.only(&mut self.image_modifier, &[ImageModifier::TAG]);
    }
}
