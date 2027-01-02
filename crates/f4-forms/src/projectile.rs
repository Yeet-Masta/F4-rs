//! What flies from weapons.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    destructible::Destructible,
    equipment::Weapon,
    explosion::Explosion,
    light::Light,
    material::TextureSet,
    model::{Model, ModelFiles},
    physics::CollisionLayer,
    record::Field,
    sound::SoundLevel,
};

/// What flies from a weapon, or a beam or flames.
#[derive(Clone, Debug, PartialEq)]
pub struct Projectile {
    /// The name that players see.
    pub title: Option<String>,
    /// The model.
    pub model: Model,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// The model of the light where it leaves the weapon.
    pub muzzle_model: Model,
    /// See the constants.
    pub flags: u32,
    /// The factor for how fast it falls.
    pub gravity: f32,
    /// How fast it is.
    pub speed: f32,
    /// How far it goes.
    pub range: f32,
    /// Its light.
    pub light: Option<Link<Any>>,
    /// The light where it leaves the weapon.
    pub muzzle_light: Option<Link<Any>>,
    /// How long that light is there, in seconds.
    pub muzzle_time: f32,
    /// How near somebody must be for it to explode.
    pub explosion_distance: f32,
    /// After how many seconds it explodes.
    pub explosion_time: f32,
    /// How it explodes.
    pub explosion: Option<Link<Explosion>>,
    /// The sound while it flies.
    pub sound: Option<Link<Any>>,
    /// The sound before it explodes.
    pub countdown_sound: Option<Link<Any>>,
    /// The sound when it is switched off.
    pub deactivation_sound: Option<Link<Any>>,
    /// How far away actors hear it.
    pub sound_level: SoundLevel,
    /// How long it takes to disappear, in seconds.
    pub fade_time: f32,
    /// How hard it pushes.
    pub force: f32,
    /// The weapon that it counts as from if there is none.
    pub weapon: Option<Link<Any>>,
    /// How wide flames spread, in degrees.
    pub spread: f32,
    /// How thick it is.
    pub radius: f32,
    /// How long it is there, in seconds.
    pub lifetime: f32,
    /// The time between two of a beam, in seconds.
    pub relaunch_time: f32,
    /// The marks that it leaves.
    pub decal: Option<Link<Any>>,
    /// What it collides with. Without one, what all others collide with.
    pub layer: Option<Link<CollisionLayer>>,
    /// Which of them leaves a trace, such as 3 for each third one.
    pub tracer_interval: u8,
    /// The one that is used in V.A.T.S.
    pub vats: Option<Link<Projectile>>,
}

impl Projectile {
    /// The flag of one that hits at once.
    pub const HITS_AT_ONCE: u32 = 1;
    /// The flag of one that explodes.
    pub const EXPLODES: u32 = 1 << 1;
    /// The flag of one that explodes other than by a hit.
    pub const HAS_OTHER_TRIGGER: u32 = 1 << 2;
    /// The flag of one with a light where it leaves the weapon.
    pub const HAS_MUZZLE_LIGHT: u32 = 1 << 3;
    /// The flag of one that bounces off.
    pub const BOUNCES: u32 = 1 << 4;
    /// The flag of one that can be switched off.
    pub const CAN_BE_TURNED_OFF: u32 = 1 << 5;
    /// The flag of one that can be picked up.
    pub const CAN_BE_PICKED_UP: u32 = 1 << 6;
    /// The flag of one that is faster than sound.
    pub const IS_SUPERSONIC: u32 = 1 << 7;
    /// The flag of one that nails limbs to walls.
    pub const PINS_LIMBS: u32 = 1 << 8;
    /// The flag of one that goes through small things that light goes through.
    pub const PASSES_TRANSPARENT: u32 = 1 << 9;
    /// The flag of one that is not aimed better in fights.
    pub const IS_NOT_CORRECTED: u32 = 1 << 10;
    /// The flag of one that goes into walls.
    pub const PENETRATES: u32 = 1 << 11;
    /// The flag of one that is moved in each frame.
    pub const IS_UPDATED_ALWAYS: u32 = 1 << 12;
    /// The flag of one that goes after its target.
    pub const SEEKS_TARGET: u32 = 1 << 13;

    /// The bits that say how it moves. One of the following is set.
    pub const MOTION: u32 = 0x7F << 16;
    /// It flies straight on.
    pub const MISSILE: u32 = 1 << 16;
    /// It is thrown.
    pub const GRENADE: u32 = 1 << 17;
    /// It is a beam.
    pub const BEAM: u32 = 1 << 18;
    /// It is flames.
    pub const FLAMES: u32 = 1 << 19;
    /// It is a cone.
    pub const CONE: u32 = 1 << 20;
    /// It is a wall.
    pub const BARRIER: u32 = 1 << 21;
    /// It is an arrow.
    pub const ARROW: u32 = 1 << 22;

    /// The first version of the editor's format in which `vats` is there.
    const HAS_VATS: u16 = 64;
}

impl Default for Projectile {
    fn default() -> Self {
        Self {
            title: None,
            model: Model::default(),
            destructible: None,
            muzzle_model: Model::default(),
            flags: Self::MISSILE,
            gravity: 0.0,
            speed: 1000.0,
            range: 4000.0,
            light: None,
            muzzle_light: None,
            muzzle_time: 0.0,
            explosion_distance: 0.0,
            explosion_time: 0.0,
            explosion: None,
            sound: None,
            countdown_sound: None,
            deactivation_sound: None,
            sound_level: SoundLevel::Normal,
            fade_time: 0.0,
            force: 0.0,
            weapon: None,
            spread: 0.0,
            radius: 10.0,
            lifetime: 0.0,
            // The setting `fDefaultRelaunchInterval`, but all records have a time.
            relaunch_time: 0.25,
            decal: None,
            layer: None,
            tracer_interval: 0,
            vats: None,
        }
    }
}

impl FormType for Projectile {
    const TAG: Tag = Tag(*b"PROJ");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            // All is in `DNAM` now.
            b"DATA" if field.version >= Field::NO_OLD_DATA => field.skip(),
            b"DNAM" => self.read_data(field),
            b"NAM1" if field.left() > 0 => self.muzzle_model.path = Some(field.text()),
            b"NAM2" if field.left() > 0 => self.muzzle_model.files = ModelFiles::read(field),
            b"NAM1" | b"NAM2" => field.skip(),
            b"VNAM" => {
                /// The first number after those of the levels, which the original lets through.
                const COUNT: u32 = 5;
                let level = field.number().unwrap_or(0);
                self.sound_level = if level > COUNT { SoundLevel::Normal } else { SoundLevel::from(level) };
            }
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        for light in [&mut self.light, &mut self.muzzle_light] {
            forms.only(light, &[Light::TAG]);
        }
        for sound in [&mut self.sound, &mut self.countdown_sound, &mut self.deactivation_sound] {
            forms.link_sound(sound);
        }
        forms.only(&mut self.weapon, &[Weapon::TAG]);
        forms.only(&mut self.decal, &[TextureSet::TAG]);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        if self.flags & Self::EXPLODES == 0 {
            self.explosion = None;
        }
        if !matches!(self.flags & Self::MOTION, Self::MISSILE | Self::GRENADE | Self::CONE | Self::ARROW) {
            self.radius = 0.0;
        }
    }
}

impl Projectile {
    fn read_data(&mut self, field: &mut Field<'_>) {
        field.set(&mut self.flags);
        field.set(&mut self.gravity);
        field.set(&mut self.speed);
        field.set(&mut self.range);
        self.light = field.link();
        self.muzzle_light = field.link();
        field.set(&mut self.explosion_distance);
        field.set(&mut self.explosion_time);
        self.explosion = field.link();
        self.sound = field.link();
        field.set(&mut self.muzzle_time);
        field.set(&mut self.fade_time);
        field.set(&mut self.force);
        self.countdown_sound = field.link();
        self.deactivation_sound = field.link();
        self.weapon = field.link();
        field.set(&mut self.spread);
        field.set(&mut self.radius);
        field.set(&mut self.lifetime);
        field.set(&mut self.relaunch_time);
        self.decal = field.link();
        self.layer = field.link();
        field.set(&mut self.tracer_interval);
        if field.version >= Self::HAS_VATS {
            self.vats = field.link();
        }
    }
}
