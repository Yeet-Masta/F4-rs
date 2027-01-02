//! Which impact a blow or a shot has that hits somebody.

use f4_forms::{Link, impact::ImpactSet, physics::MaterialType};

/// What a weapon or a shield says about impacts, with what its parts change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arms {
    /// What happens where it hits. Shields have none.
    pub impacts: Option<Link<ImpactSet>>,
    /// What happens where somebody hits with its butt, or with a shield.
    pub bash_impacts: Option<Link<ImpactSet>>,
    /// What it is made of if somebody blocks with it.
    pub block_material: Option<Link<MaterialType>>,
    /// Whether it is a gun or a bow, which cannot hit without ammunition.
    pub needs_ammo: bool,
}

/// Somebody who hits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Attacker {
    /// What the blow was done with, if it is known.
    pub weapon: Option<Arms>,
    /// The weapon in the hand.
    pub held: Option<Arms>,
    /// The weapon of those without one.
    pub fists: Option<Arms>,
    /// The shield.
    pub shield: Option<Arms>,
}

/// Somebody who is hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Defender {
    /// The weapon in the hand.
    pub held: Option<Arms>,
    /// The weapon that is in the middle of a blow.
    pub striking: Option<Arms>,
    /// The shield.
    pub shield: Option<Arms>,
    /// What the limb that is hit is made of now: it can be crippled, or in power armor.
    pub limb: Option<Link<MaterialType>>,
    /// What that limb is made of for all of this race.
    pub limb_of_race: Option<Link<MaterialType>>,
}

/// How somebody holds off a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// With the weapon in the hand.
    Weapon,
    /// With a shield, or else with the bare arm.
    Shield,
}

/// How somebody hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    /// With the blade, the bullet or the fist.
    Ordinary,
    /// With the butt of the weapon, or with the shield.
    Bash,
    /// A bash at the right moment, which meets the weapon that the other one strikes with.
    TimedBash,
}

/// A blow or a shot that hits somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Who hits.
    pub attacker: Attacker,
    /// Who is hit.
    pub defender: Defender,
    /// How it is done.
    pub attack: Attack,
    /// How it is held off, if it is.
    pub block: Option<Block>,
    /// Whether it was done with ammunition.
    pub has_ammo: bool,
}

impl Blow {
    /// The impacts of what hits, and the material that it hits. Without one of them, nothing is heard.
    pub fn impact(&self) -> Option<(Link<ImpactSet>, Link<MaterialType>)> {
        Some((self.impacts()?, self.material()?))
    }

    fn impacts(&self) -> Option<Link<ImpactSet>> {
        let Attacker { weapon, held, fists, shield } = self.attacker;
        let weapon_or_fists = weapon.or(fists);
        match (self.attack, self.block) {
            (Attack::Ordinary, None) if weapon_or_fists?.needs_ammo && !self.has_ammo => weapon_or_fists?.bash_impacts,
            (Attack::Ordinary, _) => weapon_or_fists?.impacts,
            (Attack::Bash | Attack::TimedBash, Some(_)) => shield.or(weapon_or_fists)?.bash_impacts,
            (Attack::Bash | Attack::TimedBash, None) => shield.or(weapon).or(held)?.bash_impacts,
        }
    }

    fn material(&self) -> Option<Link<MaterialType>> {
        let Defender { held, striking, shield, limb, limb_of_race } = self.defender;
        match (self.block, self.attack) {
            (Some(Block::Weapon), _) => held?.block_material,
            (Some(Block::Shield), _) => shield.map_or(limb_of_race, |shield| shield.block_material),
            (None, Attack::TimedBash) => striking.map_or(limb, |weapon| weapon.block_material),
            (None, Attack::Ordinary | Attack::Bash) => limb,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    /// Arms whose impacts, impacts of bashes and material are this number and the next two.
    fn arms(first: u32) -> Arms {
        Arms {
            impacts: Some(Link::new(FormId(first))),
            bash_impacts: Some(Link::new(FormId(first + 1))),
            block_material: Some(Link::new(FormId(first + 2))),
            needs_ammo: false,
        }
    }

    #[test]
    fn guns_without_ammunition_are_clubs() {
        let gun = Arms { needs_ammo: true, ..arms(10) };
        let flesh = Some(Link::new(FormId(1)));
        let shot = Blow {
            attacker: Attacker { weapon: Some(gun), ..Attacker::default() },
            defender: Defender { limb: flesh, shield: Some(arms(20)), ..Defender::default() },
            attack: Attack::Ordinary,
            block: None,
            has_ammo: true,
        };
        let numbers = |blow: Blow| blow.impact().map(|(set, material)| (set.id.0, material.id.0));
        assert_eq!(numbers(shot), Some((10, 1)));
        let club = Blow { has_ammo: false, ..shot };
        assert_eq!(numbers(club), Some((11, 1)));
        // The original forgets it if the blow is held off.
        assert_eq!(numbers(Blow { block: Some(Block::Shield), ..club }), Some((10, 22)));
    }
}
