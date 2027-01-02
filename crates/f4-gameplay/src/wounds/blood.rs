//! Blood: on who is hit, on what is behind them, on the weapon, and on the player's picture.
//!
//! [`Shot::bleed`] says for one hit what has to appear. Nothing here draws or asks physics by itself: what is near comes
//! from [`Surroundings`], and decals are for `f4_scene::decals`.

use f4_core::{formulas::hits::ScreenBlood, maths, random::Random, settings::settings};
use f4_forms::{
    Forms, Link,
    impact::{Impact, ImpactSet},
    material::Decal,
    physics::MaterialType,
};
use glam::Vec3;

use super::Change;
use crate::impact::{Contact, blow::Blow, impact_on};

/// The bits in the [flags](f4_forms::race::RaceNumbers::flags) of a race that hold blood back.
mod race {
    /// No blood sprays.
    pub const NO_SPRAY: u32 = 1 << 13;
    /// No blood stays on them.
    pub const NO_DECAL: u32 = 1 << 14;
    /// No blood stays on weapons.
    pub const NO_WEAPON_BLOOD: u32 = 1 << 25;
}

settings! {
    /// Where there is blood.
    pub struct BloodRules {
        /// Whether there is none at all.
        is_off: bool = Ini("bDisableAllGore:General", false),
        /// From how far blood is seen in a scene with much in it, in game units.
        distance: f32 = Game("fGunParticleCameraDistance", 1024.0),
        /// With more fights than this at once, those of others bleed from any distance.
        fights: i32 = Ini("iMaxHiPerfCombatCount:Combat", 4),
        /// How likely blood lands behind who is hit, from 0 to 1.
        surface_chance: f32 = Game("fCombatEnvironmentBloodChance", 0.75),
        /// The damage above which blood stays on a weapon. It is never less than 1.
        weapon_damage: f32 = Ini("fMinBloodDamage:Combat", 1.0),
    }
}

/// Somebody, as far as it matters for whether they bleed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bleeder {
    /// The [flags](f4_forms::race::RaceNumbers::flags) of their race.
    pub race_flags: u32,
    /// Whether they are a child.
    pub is_child: bool,
    /// Whether their record says that they do not bleed.
    pub is_bloodless: bool,
    /// Whether the body turns to something else.
    pub change: Change,
}

impl Bleeder {
    /// Whether they bleed when they are hit.
    pub fn bleeds(&self, rules: &BloodRules) -> bool {
        const DRY: u32 = race::NO_SPRAY | race::NO_DECAL;
        !rules.is_off
            && !self.is_child
            && self.change == Change::None
            && self.race_flags & DRY != DRY
            && !self.is_bloodless
    }
}

/// What [`Shot::is_seen`] has to know about the picture.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Where the camera is.
    pub camera: Vec3,
    /// Whether there is so much to show that the game saves effort.
    pub is_busy: bool,
    /// How much the game holds back for who is hit, from 1 for nothing to 4.
    pub restraint: u8,
    /// Whether the body that is hit is visible.
    pub is_body_visible: bool,
    /// Whether the place of the hit is in the picture, with some room around it.
    pub is_in_picture: bool,
    /// How many fights there are.
    pub fights: u32,
}

/// A hit that can draw blood.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Where it hit.
    pub place: Vec3,
    /// Where the surface faces that it hit.
    pub normal: Vec3,
    /// Where it was going.
    pub path: Vec3,
    /// How much health it takes.
    pub damage: f32,
    /// Whether the player is hit.
    pub hits_player: bool,
    /// Whether the player did it. Nothing if nobody did.
    pub is_by_player: Option<bool>,
    /// Who hits whom with what. The [material](crate::impact::blow::Defender::limb) is what the blood counts as. A hit
    /// that was held off counts as any other here.
    pub blow: Blow,
    /// What was hit in the eyes of physics.
    pub material: Option<Link<MaterialType>>,
    /// What a projectile says about it, if it was one and has touched them.
    pub projectile: Option<Contact>,
    /// The set for blood that lands elsewhere, from the race and the limb:
    /// [`tearing`](f4_forms::body::BodyPartNumbers::tearing).
    pub spatter: Option<Link<ImpactSet>>,
}

/// What is around somebody who bleeds.
pub trait Surroundings {
    /// The parts of their body within this distance, as bits of their
    /// [kinds](f4_forms::body::BodyPartNumbers::kind). Nothing if physics has no thing at all there.
    fn parts_near(&self, place: Vec3, radius: f32) -> Option<u32>;

    /// The first surface on this way that can have a decal: the ground, or a thing that takes them.
    fn surface(&self, from: Vec3, way: Vec3) -> Option<Surface>;
}

/// A surface on which blood lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// Where.
    pub place: Vec3,
    /// Where it faces.
    pub normal: Vec3,
}

/// A spot of blood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The impact that says what it looks like.
    pub impact: Link<Impact>,
    /// Where.
    pub place: Vec3,
    /// Where it faces.
    pub normal: Vec3,
    /// How wide and high it is, in game units.
    pub size: f32,
    /// Which quarter of its picture it shows, counted by rows, if not all of it.
    pub quarter: Option<u8>,
}

/// What appears for a hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blood {
    /// Drops on the player's picture.
    OnPicture {
        /// How many.
        count: u32,
    },
    /// A spot on the body.
    OnBody {
        /// How it looks.
        spot: Spot,
        /// The parts that have it, as bits of their [kinds](f4_forms::body::BodyPartNumbers::kind).
        parts: u32,
        /// Whether the player made it. Such spots stay longer.
        is_by_player: bool,
    },
    /// Blood that flies through the air: the model of this impact.
    InAir {
        /// The impact.
        impact: Link<Impact>,
        /// Where it begins.
        place: Vec3,
        /// Where it flies.
        direction: Vec3,
    },
    /// A spot on what is behind.
    OnSurface {
        /// How it looks.
        spot: Spot,
        /// How it is turned around its normal, in radians.
        turn: f32,
        /// How far it reaches through the surface, in game units.
        depth: f32,
    },
}

impl Shot {
    /// Whether the blood is worth showing. In a scene with much in it, that of a place far away in the picture is not,
    /// but for the fights of others if there are too many.
    pub fn is_seen(&self, view: &View, rules: &BloodRules) -> bool {
        /// With this much restraint, only visible bodies bleed from afar.
        const MOST_RESTRAINT: u8 = 4;

        let is_hidden = view.restraint >= MOST_RESTRAINT && !view.is_body_visible;
        let distance = if is_hidden { 0.0 } else { rules.distance / f32::from(view.restraint) };
        let is_of_others =
            view.fights > rules.fights.cast_unsigned() && !self.hits_player && self.is_by_player == Some(false);
        let is_far = (self.place - view.camera).length() > distance;
        !(view.is_busy && !is_of_others && is_far && view.is_in_picture)
    }

    /// What appears, in this order. `usual` is the set for weapons whose own says nothing. Ask
    /// [`bleeds`](Bleeder::bleeds) first. `view` is nothing if nobody saves effort.
    pub fn bleed(
        &self,
        forms: &Forms,
        usual: Option<Link<ImpactSet>>,
        rules: (&BloodRules, &ScreenBlood),
        view: &View,
        around: &impl Surroundings,
        random: &mut Random,
    ) -> Vec<Blood> {
        let (rules, on_picture) = rules;
        let mut blood = Vec::new();
        if self.hits_player {
            let count = on_picture.splatters(self.damage, random);
            blood.extend((count > 0).then_some(Blood::OnPicture { count }));
        }
        if !self.is_seen(view, rules) {
            return blood;
        }
        let quarter = random.between(0.0, 4.0) as u8;
        let flesh = self.blow.defender.limb;
        let normal = maths::direction(self.normal);

        let of_weapon = self.blow.impact().and_then(|(set, material)| impact_on(forms, set, material));
        let impact = of_weapon.or_else(|| impact_on(forms, usual?, self.material.or(flesh)?));
        let Some(look) = impact.and_then(|link| Some((link, &forms.get(link)?.data))) else { return blood };
        let (link, impact) = look;
        let decal = decal_of(forms, impact);
        if impact.textures.is_some() {
            let size = random.between(decal.width[0], decal.width[1]);
            if let Some(parts) = around.parts_near(self.place, size) {
                let quarter = quarter_of(&decal, quarter);
                blood.push(Blood::OnBody {
                    spot: Spot { impact: link, place: self.place, normal, size, quarter },
                    parts,
                    is_by_player: self.is_by_player == Some(true),
                });
            }
        }
        let has_model = impact.model.path.as_ref().is_some_and(|path| !path.is_empty());
        if has_model {
            let contact =
                self.projectile.unwrap_or(Contact { path: self.path, normal: self.normal, is_from_behind: false });
            let contact = Contact { path: self.path, ..contact };
            let direction = contact.effect_direction(impact.direction);
            blood.push(Blood::InAir { impact: link, place: self.place, direction });
        } else if impact.textures.is_none() {
            return blood;
        }
        blood.extend(self.spatter(forms, rules, normal, quarter, around, random));
        blood
    }

    /// Blood that lands on what is behind who is hit, and a bit below.
    fn spatter(
        &self,
        forms: &Forms,
        rules: &BloodRules,
        normal: Vec3,
        quarter: u8,
        around: &impl Surroundings,
        random: &mut Random,
    ) -> Option<Blood> {
        /// How far blood flies, in game units.
        const REACH: f32 = 512.0;
        /// How much it falls.
        const FALL: Vec3 = Vec3::new(0.0, 0.0, -0.5);
        /// How far a spot reaches through a surface, in game units.
        const DEPTH: f32 = 48.0;

        let link = impact_on(forms, self.spatter?, self.blow.defender.limb?)?;
        let look = decal_of(forms, &forms.get(link)?.data);
        if random.unit() >= rules.surface_chance {
            return None;
        }
        let way = maths::direction(normal + FALL) * REACH;
        let Surface { place, normal } = around.surface(self.place, way)?;
        let size = random.between(look.width[0], look.width[1]);
        let turn = random.angle();
        let spot = Spot { impact: link, place, normal, size, quarter: quarter_of(&look, quarter) };
        Some(Blood::OnSurface { spot, turn, depth: DEPTH })
    }
}

/// How the decal of an impact looks, which its textures can say.
fn decal_of(forms: &Forms, impact: &Impact) -> Decal {
    let of_textures = impact.textures.filter(|_| impact.uses_decal_of_textures).and_then(|link| forms.get(link));
    of_textures.map_or_else(|| impact.decal.clone(), |textures| textures.data.decal.clone().unwrap_or_default())
}

fn quarter_of(look: &Decal, quarter: u8) -> Option<u8> {
    (look.flags & Decal::IS_WHOLE == 0).then_some(quarter)
}

/// A strike that can leave blood on the weapon.
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    /// Its damage.
    pub damage: f32,
    /// Whether it is a strike, and not a shot.
    pub is_melee: bool,
    /// Whether it is done with the butt of a gun, or with a shield.
    pub is_bash: bool,
    /// The [flags](f4_forms::race::RaceNumbers::flags) of the race of who is hit.
    pub race_flags: u32,
}

impl Strike {
    /// How much blood it leaves on the weapon, from 0 to 1. That of the player gets it in both views.
    pub fn stain(&self, rules: &BloodRules, random: &mut Random) -> Option<f32> {
        /// Scratches leave nothing.
        const LEAST_DAMAGE: f32 = 1.0;

        let leaves_some = !rules.is_off
            && self.is_melee
            && !self.is_bash
            && self.race_flags & race::NO_WEAPON_BLOOD == 0
            && self.damage > rules.weapon_damage.max(LEAST_DAMAGE);
        leaves_some.then(|| random.between(0.1, 0.4))
    }
}

/// Of whom the race counts for what blood is like, and whether the limb is crippled for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limb {
    /// Its condition, if it has one.
    pub condition: Option<f32>,
    /// Whether power armor covers it. Then the blood is that of the armor's race.
    pub is_in_power_armor: bool,
    /// Whether armor of this race breaks in pieces, which is `f4_scene::limbs::has_breakable_armor`.
    pub has_breakable_armor: bool,
}

settings! {
    /// When limbs of robots count as broken.
    pub struct BreakRules {
        /// The condition up to which they do.
        partly_broken: i32 = Game("iPartialCrippleAV", 30),
    }
}

impl Limb {
    /// Whether the limb bleeds as a crippled one, for `f4_scene::limbs::wound::blood_material`.
    pub fn is_crippled(&self, rules: &BreakRules) -> bool {
        let limit = if self.has_breakable_armor { rules.partly_broken as f32 } else { 0.0 };
        self.condition.is_some_and(|condition| condition <= limit)
    }
}
