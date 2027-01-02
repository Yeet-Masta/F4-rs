//! What changed about projectiles and hazards, which are references with more than others. Nearly all of them were made
//! by the game.

use f4_formats::save::Kind;
use f4_forms::FormId;

use crate::{
    Reader, ReferenceChanges, Writer,
    fields::{Field, Result, fields, write_part},
    reference::{ChangedPlace, ChangedReference, OBJECT_EXTRA},
};

/// What a save says about something that was shot or thrown, or about a beam.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedProjectile {
    /// Where it is.
    pub place: ChangedPlace,
    /// What it shares with other references.
    pub reference: ChangedReference,
    /// What only projectiles have. It is missing if something in front of it is not
    /// [known](ChangedReference::unread).
    pub flight: Option<(Flight, FlightKind)>,
}

/// What a save says about something dangerous that stays at a place, such as fire.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedHazard {
    /// Where it is.
    pub place: ChangedPlace,
    /// What it shares with other references.
    pub reference: ChangedReference,
    /// What only hazards have. It is missing if something in front of it is not [known](ChangedReference::unread).
    pub danger: Option<Danger>,
}

fields! {
    /// What a hazard does. Times are in seconds.
    pub struct Danger {
        /// How long it has been there.
        pub age: f32,
        /// How long it stays.
        pub lifetime: f32,
        /// Until it harms those in it again.
        pub target_timer: f32,
        /// How far it reaches, in game units.
        pub radius: f32,
        /// How strong it is.
        pub magnitude: f32,
        /// What the running game notes about it. The bits are not known yet.
        pub flags: u32,
        /// Its record.
        pub hazard: FormId,
        /// Who made it.
        pub owner: FormId,
    }

    /// How a projectile flies, and what it does when it hits. Times are in seconds.
    pub struct Flight {
        /// What the running game notes about it. The bits are not known yet.
        pub flags: u64,
        /// How far the weapon was charged, where 1 is completely.
        pub power: f32,
        /// How far it flies, in game units.
        pub range: f32,
        /// How much faster or slower it is than its record says.
        pub speed_factor: f32,
        /// How long it has been flying.
        pub age: f32,
        /// How much it harms.
        pub damage: f32,
        /// How visible it is, from 0 to 1.
        pub opacity: f32,
        /// Until it explodes.
        pub explosion_timer: f32,
        /// Until it blinks again.
        pub blink_timer: f32,
        /// What shot it.
        pub weapon: Weapon,
        /// The ammunition that it was.
        pub ammo: FormId,
        /// In which place the one who shot had the weapon.
        pub equip_index: u32,
        /// Who shot it.
        pub shooter: FormId,
        /// At whom or what.
        pub target: FormId,
        /// Where it flies.
        pub direction: [f32; 3],
        /// How far it has flown, in game units.
        pub distance: f32,
        /// Where it is, compared with what it hit and follows.
        pub offset: Offset,
        /// The number of whom to blame for it, or -1. They are in [`Part::ActorCauses`](crate::Part::ActorCauses).
        pub cause: i32,
        /// What it hit.
        pub impacts: Vec<Impact>,
        /// How fast it is in each direction, in game units in a second.
        pub velocity: [f32; 3],
        /// Its explosion.
        pub explosion: FormId,
        /// Its size.
        pub scale: f32,
        /// The spell that it carries.
        pub spell: FormId,
        /// With what the spell was cast: 0 the left hand, 1 the right hand, 2 otherwise, 3 at once, or 4 if it
        /// was not.
        pub casting_source: u32,
        /// The limb that it flies at, or -1.
        pub target_limb: i32,
        /// What it leaves behind, such as an arrow.
        pub dropped: FormId,
    }

    /// The weapon that somebody shot with.
    pub struct Weapon {
        /// What it is.
        pub base: FormId,
        /// Which of the stacks of the one who carries it, or `FFFFFFFF`.
        pub stack: u32,
    }

    /// The place of something compared with something else.
    pub struct Offset {
        /// The rotation as a quaternion, whose real part comes first.
        pub rotation: [f32; 4],
        /// In game units.
        pub translation: [f32; 3],
        /// The size.
        pub scale: f32,
    }

    /// Something that a projectile hit.
    pub struct Impact {
        /// Where, in game units.
        pub position: [f32; 3],
        /// The direction of the surface there.
        pub normal: [f32; 3],
        /// What the surface is made of.
        pub material: FormId,
        /// The limb that was hit, or -1.
        pub limb: i32,
        /// Whether it did what it does.
        pub is_processed: bool,
        /// How many bodies for physics the thing has.
        pub body_count: i16,
        /// Which of them was hit.
        pub body: i16,
        /// What was hit.
        pub target: FormId,
        /// What kind of thing that is for physics.
        pub layer: u32,
        /// What becomes of the projectile: 0 the record says it, 1 it is gone, 2 it bounces off, 3 it impales, 4 it
        /// sticks.
        pub result: u32,
        /// Whether its spell was cast.
        pub is_spell_cast: bool,
        /// How large the mark on the surface is.
        pub decal_size: f32,
        /// Whether its effect was made.
        pub is_effect_made: bool,
        /// Whether the back of the surface was hit.
        pub is_backface: bool,
        /// Which part of the shape was hit.
        pub shape_part: u32,
    }

    /// What only something has that flies straight, such as a bullet or a missile (`PMIS`).
    pub struct Missile {
        /// How it is turned in what it hit, as in [`Offset::rotation`].
        pub rotation: [f32; 4],
        /// Where it is at a limb that came off, in game units.
        pub limb_offset: [f32; 3],
        /// What became of it, as for [`Impact::result`].
        pub result: u32,
    }

    /// What only an arrow has (`PARW`).
    pub struct Arrow {
        /// What it shares with others that fly straight.
        pub missile: Missile,
        /// The poison on it.
        pub poison: FormId,
    }

    /// What only something has that becomes wider (`PCON`).
    pub struct Cone {
        /// What became of it, as for [`Impact::result`].
        pub result: u32,
        /// How fast it becomes wider: the tangent of its angle.
        pub tangent: f32,
        /// How wide it is at the start, in game units.
        pub start_radius: f32,
        /// For what it does to the world, in seconds. How exactly is not known yet.
        pub environment_timer: f32,
        /// Where it began, in game units.
        pub origin: [f32; 3],
    }

    /// What only a flame has (`PFLA`).
    pub struct Flame {
        /// Until it is gone, in seconds.
        pub timer: f32,
        /// The angle by which it becomes wider.
        pub angle: f32,
    }
}

/// What only projectiles of one kind have.
#[derive(Clone, Debug, PartialEq)]
pub enum FlightKind {
    /// It flies straight.
    Missile(Missile),
    /// It is thrown. Nothing else is saved.
    Grenade,
    /// It is an arrow.
    Arrow(Arrow),
    /// It is a beam. Nothing else is saved.
    Beam,
    /// It is a flame.
    Flame(Flame),
    /// It becomes wider.
    Cone(Cone),
    /// It is a wall with this width.
    Barrier(f32),
}

impl FlightKind {
    fn read(kind: Kind, reader: &mut Reader<'_>) -> Result<Self> {
        match &kind.tag().0 {
            b"PMIS" => Field::read(reader).map(Self::Missile),
            b"PGRE" => Ok(Self::Grenade),
            b"PARW" => Field::read(reader).map(Self::Arrow),
            b"PBEA" => Ok(Self::Beam),
            b"PFLA" => Field::read(reader).map(Self::Flame),
            b"PCON" => Field::read(reader).map(Self::Cone),
            b"PBAR" => Field::read(reader).map(Self::Barrier),
            _ => Err(reader.invalid(format!("{kind} is no kind of projectile")).into()),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Missile(missile) => missile.write(writer),
            Self::Arrow(arrow) => arrow.write(writer),
            Self::Flame(flame) => flame.write(writer),
            Self::Cone(cone) => cone.write(writer),
            Self::Barrier(width) => width.write(writer),
            Self::Grenade | Self::Beam => {}
        }
    }
}

impl ChangedProjectile {
    pub(crate) fn read(
        kind: Kind,
        form: FormId,
        changes: ReferenceChanges,
        reader: &mut Reader<'_>,
    ) -> f4_formats::Result<Self> {
        let place = ChangedPlace::read(form, changes, reader)?;
        let reference = ChangedReference::read(changes, OBJECT_EXTRA, reader)?;
        let flight = match &reference.unread {
            None => Some((Field::read(reader)?, FlightKind::read(kind, reader)?)),
            Some(_) => None,
        };
        Ok(Self { place, reference, flight })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        self.place.write(writer);
        self.reference.write(writer);
        if let Some((flight, kind)) = &self.flight {
            flight.write(writer);
            kind.write(writer);
        }
    }
}

impl ChangedHazard {
    pub(crate) fn read(form: FormId, changes: ReferenceChanges, reader: &mut Reader<'_>) -> f4_formats::Result<Self> {
        let place = ChangedPlace::read(form, changes, reader)?;
        let reference = ChangedReference::read(changes, OBJECT_EXTRA, reader)?;
        let danger = match &reference.unread {
            None => Some(Field::read(reader)?),
            Some(_) => None,
        };
        Ok(Self { place, reference, danger })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        self.place.write(writer);
        self.reference.write(writer);
        write_part(&self.danger, writer);
    }
}
