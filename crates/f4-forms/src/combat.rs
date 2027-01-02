//! Forms about fighting: kinds of damage and what hands can hold.

pub mod extra;

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Forms, Link, actor_value::ActorValue, finish::MAGIC, record::Field};

/// A kind of damage, such as that of fire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageType {
    /// The value that protects against it.
    pub resistance: Option<Link<ActorValue>>,
    /// The spell that hits do as well.
    pub spell: Option<Link<Any>>,
}

impl FormType for DamageType {
    const TAG: Tag = Tag(*b"DMGT");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"DNAM" {
            self.resistance = field.actor_value();
            self.spell = field.link();
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.only(&mut self.spell, &MAGIC);
    }
}

/// A place where actors hold what they use, such as the right hand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EquipSlot {
    /// The slots that it is made of.
    pub parents: Vec<Option<Link<EquipSlot>>>,
    /// Whether things in it take all of its parents, and not one of them.
    pub uses_all_parents: bool,
    /// The value for the state of what is held there.
    pub condition: Option<Link<ActorValue>>,
}

impl FormType for EquipSlot {
    const TAG: Tag = Tag(*b"EQUP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PNAM" => self.parents = field.links(),
            b"DATA" => self.uses_all_parents = field.number::<u32>().unwrap_or(0) & 1 != 0,
            b"ANAM" => self.condition = field.actor_value(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.keep(&mut self.parents);
    }
}

/// How somebody fights.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatStyle {
    /// How it chooses what to do.
    pub general: CombatChoices,
    /// How it fights close to its enemy.
    pub melee: MeleeStyle,
    /// How precisely it shoots.
    pub accuracy: f32,
    /// How it moves close to its enemy.
    pub close: CloseMovement,
    /// How it moves far from its enemy.
    pub far: FarMovement,
    /// How far it goes to be behind something.
    pub cover_distance: f32,
    /// How it fights in the air.
    pub flight: FlightStyle,
    /// Bits for what it can do.
    pub flags: u32,
}

macro_rules! numbers {
    ($(#[$comment:meta])* $name:ident { $($(#[$field_comment:meta])* $field:ident: $default:literal,)* }) => {
        $(#[$comment])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        #[expect(missing_docs, reason = "the original has only these names")]
        pub struct $name {
            $($(#[$field_comment])* pub $field: f32,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }

        impl $name {
            /// The numbers in the order of the files.
            pub fn numbers(&self) -> Vec<f32> {
                vec![$(self.$field,)*]
            }

            fn read(&mut self, field: &mut Field<'_>) {
                $(field.set(&mut self.$field);)*
            }
        }
    };
}

numbers! {
    /// What somebody likes to do in a fight: factors, and chances from 0 to 1.
    CombatChoices {
        offensive: 0.5,
        defensive: 0.5,
        group_offensive: 1.0,
        melee: 1.0,
        magic: 1.0,
        ranged: 1.0,
        shout: 1.0,
        unarmed: 1.0,
        staff: 1.0,
        avoid_threat_chance: 0.2,
        dodge_threat_chance: 0.2,
        evade_threat_chance: 0.2,
    }
}

numbers! {
    /// How likely somebody does something close to an enemy.
    MeleeStyle {
        attack_incapacitated: 1.0,
        power_attack_incapacitated: 1.0,
        power_attack_blocking: 1.0,
        bash: 1.0,
        bash_recoiled: 1.0,
        bash_attack: 1.0,
        bash_power_attack: 1.0,
        special_attack: 0.1,
        block_when_incapacitated: 1.0,
        attack_when_incapacitated: 1.0,
    }
}

/// How somebody moves close to an enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the original has only these names")]
pub struct CloseMovement {
    pub circle: f32,
    pub fallback: f32,
    pub flank_distance: f32,
    pub stalk_time: f32,
    pub charge_distance: f32,
    pub flip_throw_chance: f32,
    pub sprint_charge_chance: f32,
    pub sideswipe_chance: f32,
    pub disengage_chance: f32,
    pub most_throw_targets: u32,
    pub flank_variance: f32,
}

impl Default for CloseMovement {
    fn default() -> Self {
        Self {
            circle: 0.2,
            fallback: 0.2,
            flank_distance: 0.2,
            stalk_time: 0.2,
            charge_distance: 0.2,
            flip_throw_chance: 0.0,
            sprint_charge_chance: 0.0,
            sideswipe_chance: 0.0,
            disengage_chance: 0.0,
            most_throw_targets: 1,
            flank_variance: 0.5,
        }
    }
}

impl CloseMovement {
    fn read(&mut self, field: &mut Field<'_>) {
        for number in [
            &mut self.circle,
            &mut self.fallback,
            &mut self.flank_distance,
            &mut self.stalk_time,
            &mut self.charge_distance,
            &mut self.flip_throw_chance,
            &mut self.sprint_charge_chance,
            &mut self.sideswipe_chance,
            &mut self.disengage_chance,
        ] {
            field.set(number);
        }
        field.set(&mut self.most_throw_targets);
        field.set(&mut self.flank_variance);
    }
}

numbers! {
    /// How somebody moves far from an enemy.
    FarMovement {
        strafe: 0.5,
        adjust_range: 0.5,
        crouch: 0.5,
        wait: 0.5,
        range: 0.5,
    }
}

numbers! {
    /// How somebody fights in the air.
    FlightStyle {
        hover_chance: 0.5,
        dive_bomb_chance: 1.0,
        ground_attack_chance: 0.5,
        hover_time: 0.5,
        ground_attack_time: 0.5,
        perch_attack_chance: 0.5,
        perch_attack_time: 0.5,
        flying_attack_chance: 0.75,
    }
}

impl Default for CombatStyle {
    fn default() -> Self {
        Self {
            general: CombatChoices::default(),
            melee: MeleeStyle::default(),
            accuracy: 0.75,
            close: CloseMovement::default(),
            far: FarMovement::default(),
            cover_distance: 0.5,
            flight: FlightStyle::default(),
            flags: 1,
        }
    }
}

impl FormType for CombatStyle {
    const TAG: Tag = Tag(*b"CSTY");

    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"CSGD" => self.general.read(field),
            b"CSME" => self.melee.read(field),
            b"CSRA" => field.set(&mut self.accuracy),
            b"CSCR" => self.close.read(field),
            b"CSLR" => self.far.read(field),
            b"CSCV" => field.set(&mut self.cover_distance),
            b"CSFL" => self.flight.read(field),
            b"DATA" => field.set(&mut self.flags),
            _ => {}
        }
    }
}
