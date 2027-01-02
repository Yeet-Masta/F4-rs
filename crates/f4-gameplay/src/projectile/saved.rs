//! What flies goes into a save, and comes out of it again.
//!
//! [`Projectile::saved`] gives what only projectiles have: [`Flight`] and [`FlightKind`]. Where one is and how it is
//! turned is said with what it shares with other references, and not here.

use f4_core::maths::Transform;
use f4_forms::{FormId, projectile::Projectile as Record};
use f4_physics::BodyKey;
use f4_save::projectile::{self as save, Flight, FlightKind, Offset};
use f4_world::ReferenceKey;
use glam::{Mat3, Quat, Vec3};

use super::{
    Beam, Charge, Cone, Contact, Design, FiredWith, Flames, Impact, Kind, OnHit, Pinned, Projectile, State, Struck,
    Target, contact::Material,
};

/// What the world knows of things that a projectile only has the keys or numbers of.
pub trait Known {
    /// The number of a reference.
    fn id(&self, key: ReferenceKey) -> FormId;

    /// The reference with a number, if it is there.
    fn key(&self, id: FormId) -> Option<ReferenceKey>;

    /// What a reference is for something that hits it, if it is its limb with this number.
    fn struck(&self, key: ReferenceKey, limb: Option<u32>) -> Struck;

    /// A material, with what the weapon or spell makes of it.
    fn material(&self, id: FormId, fired_with: &FiredWith) -> Option<Material>;

    /// Which of the bodies in the model of a reference this is.
    fn place_of_body(&self, owner: ReferenceKey, body: BodyKey) -> Option<PlaceOfBody>;

    /// The body at a place in the model of a reference, if the model still has as many.
    fn body_at(&self, owner: ReferenceKey, place: PlaceOfBody) -> Option<BodyKey>;
}

/// Which of the bodies in a model one is. They are counted from 0, and parents come before their children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaceOfBody {
    /// How many the model has.
    pub count: i16,
    /// The number of this one.
    pub index: i16,
}

/// Where something is that was saved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stance {
    /// Where.
    pub position: Vec3,
    /// The heading of a compass, in radians.
    pub heading: f32,
    /// How far it points down, in radians.
    pub pitch: f32,
}

/// The number of no spell's source, where hands and voices have those below.
const NO_SOURCE: u32 = 4;
/// The number of no limb, of nobody to blame, and of no bodies.
const NONE: i32 = -1;
/// The number of no stack.
const NO_STACK: u32 = u32::MAX;

/// The bits that a save has for what is true of a projectile, each with its place.
const BITS: [(State, u32); 33] = [
    (State::IS_LINE, 0),
    (State::HAS_NO_MODEL, 1),
    (State::IS_MOVED_BY_PHYSICS, 2),
    (State::TRACER, 4),
    (State::FOLLOWS, 7),
    (State::IS_OFF, 9),
    (State::PLANTED, 10),
    (State::NOTICED, 11),
    (State::ALWAYS_HITS, 12),
    (State::EXPLODES_AT_HIT, 13),
    (State::SPARES_PLAYER, 14),
    (State::ENDS_WITH_EXPLOSION, 15),
    (State::HIDES_TRAIL, 18),
    (State::FIRED_IN_FIGHT, 19),
    (State::AUTO_AIMED, 21),
    (State::SETTLED, 22),
    (State::IS_SILENT, 23),
    (State::ENDED, 25),
    (State::HIT_SHIELD, 27),
    (State::DUAL_CAST, 28),
    (State::HAS_OWN_ORIGIN, 29),
    (State::EXPLODES_NOW, 30),
    (State::REACHED_TARGET, 31),
    (State::HAS_MOVED, 32),
    (State::SPARES_PEACEFUL, 33),
    (State::MISSES_ON_PURPOSE, 34),
    (State::ONLY_TARGET, 35),
    (State::RICOCHETED, 36),
    (State::WAS_HIT, 37),
    (State::PENETRATES, 38),
    (State::IS_FED, 39),
    (State::WAS_IN_WATER, 40),
    (State::IGNORES_NEAR, 41),
];

/// The bits that follow from the kind, or from being in the world at all.
mod bit {
    /// It finds its way without moving, and gets no push when it starts.
    pub const STAYS: u64 = 1 << 3;
    /// It fades at the end of its time.
    pub const FADES: u64 = 1 << 5;
    /// It points where it falls.
    pub const TURNS_WITH_FALL: u64 = 1 << 6;
    /// Its model is there.
    pub const HAS_APPEARED: u64 = 1 << 8;
    /// It is among those that the game moves.
    pub const IS_LISTED: u64 = 1 << 16;
    /// Its model is that of an arrow, without the quiver.
    pub const IS_ARROW: u64 = 1 << 26;
}

impl Projectile {
    /// What a save says about it.
    pub fn saved(&self, known: &dyn Known) -> (Flight, FlightKind) {
        let id = |key: Option<ReferenceKey>| key.map_or(FormId(0), |key| known.id(key));
        let FiredWith { weapon, stack, ammo, slot, spell, poison, cause } = self.fired_with;
        let flight = Flight {
            flags: self.saved_flags(),
            power: self.power,
            range: self.range,
            speed_factor: self.speed_factor,
            age: self.age,
            damage: self.damage,
            opacity: self.opacity,
            explosion_timer: self.timer.unwrap_or(f32::MAX),
            blink_timer: self.blink,
            weapon: save::Weapon { base: weapon.unwrap_or_default(), stack: stack.unwrap_or(NO_STACK) },
            ammo: ammo.unwrap_or_default(),
            equip_index: slot,
            shooter: id(self.shooter),
            target: id(self.target.map(|target| target.key)),
            direction: (self.direction * self.reach).to_array(),
            distance: self.distance,
            offset: Offset {
                rotation: quaternion(&self.hold.rotation),
                translation: self.hold.translation.to_array(),
                scale: self.hold.scale,
            },
            cause: cause.unwrap_or(NONE),
            impacts: self.impacts.iter().map(|impact| impact.saved(known)).collect(),
            velocity: self.velocity.to_array(),
            explosion: self.charge.map_or(FormId(0), |charge| charge.explosion.id),
            scale: self.scale,
            spell: spell.unwrap_or_default(),
            casting_source: self.casting_source.unwrap_or(NO_SOURCE),
            target_limb: saved_limb(self.target.and_then(|target| target.limb)),
            dropped: id(self.cargo),
        };
        (flight, self.saved_kind(poison))
    }

    fn saved_flags(&self) -> u64 {
        let design = &self.design;
        let of_kind = match self.kind {
            Kind::Missile(_) => bit::TURNS_WITH_FALL,
            Kind::Arrow(_) => bit::TURNS_WITH_FALL | bit::IS_ARROW,
            Kind::Beam(_) if !design.is(Record::IS_UPDATED_ALWAYS) => bit::STAYS | bit::FADES,
            Kind::Beam(_) | Kind::Flames(_) => bit::STAYS,
            Kind::Cone(_) if design.is(Record::HITS_AT_ONCE) => bit::STAYS | bit::FADES,
            Kind::Cone(_) if design.gravity > 0.0 => bit::TURNS_WITH_FALL,
            Kind::Grenade { .. } | Kind::Cone(_) | Kind::Barrier { .. } => 0,
        };
        let appeared = if self.state.contains(State::WAITS_FOR_MODEL) { 0 } else { bit::HAS_APPEARED };
        let now = BITS.iter().filter(|(state, _)| self.state.contains(*state)).map(|(_, place)| 1 << place);
        now.fold(of_kind | appeared | bit::IS_LISTED, |flags, bit: u64| flags | bit)
    }

    fn saved_kind(&self, poison: Option<FormId>) -> FlightKind {
        let missile = |on_hit: OnHit| save::Missile {
            rotation: quaternion(&self.pinned.rotation),
            limb_offset: self.pinned.offset.to_array(),
            result: on_hit.number(),
        };
        match &self.kind {
            Kind::Missile(on_hit) => FlightKind::Missile(missile(*on_hit)),
            Kind::Arrow(on_hit) => {
                FlightKind::Arrow(save::Arrow { missile: missile(*on_hit), poison: poison.unwrap_or_default() })
            }
            Kind::Grenade { .. } => FlightKind::Grenade,
            Kind::Beam(_) => FlightKind::Beam,
            Kind::Flames(flames) => FlightKind::Flame(save::Flame { timer: flames.unfed, angle: flames.angle }),
            Kind::Cone(cone) => FlightKind::Cone(save::Cone {
                result: OnHit::Undecided.number(),
                tangent: cone.widening,
                start_radius: cone.first_radius,
                environment_timer: cone.since_dust,
                origin: cone.origin.to_array(),
            }),
            Kind::Barrier { width } => FlightKind::Barrier(*width),
        }
    }
}

impl Projectile {
    /// Makes one of what a save says. `charge` is the explosion that the save names, if there is one.
    ///
    /// Its model is not there yet: whoever loads that calls [`resume`](Self::resume) then. As in the original, what it
    /// had hit counts once more, but shows nothing again. Two things are not saved and have to be set by whoever knows
    /// them: the [`weapon_factor`](Self::weapon_factor) of a bow, which is 1 here, and whether it
    /// [was placed](Self::is_placed) by a plugin, as the number of its reference says.
    pub fn load(
        (flight, kind): &(Flight, FlightKind),
        stance: Stance,
        design: Design,
        charge: Option<Charge>,
        known: &dyn Known,
    ) -> Self {
        let key = |id: FormId| (id != FormId(0)).then(|| known.key(id)).flatten();
        let form = |id: FormId| (id != FormId(0)).then_some(id);
        let fired_with = FiredWith {
            weapon: form(flight.weapon.base),
            stack: (flight.weapon.stack != NO_STACK).then_some(flight.weapon.stack),
            ammo: form(flight.ammo),
            slot: flight.equip_index,
            spell: form(flight.spell),
            poison: match kind {
                FlightKind::Arrow(arrow) => form(arrow.poison),
                _ => None,
            },
            cause: (flight.cause != NONE).then_some(flight.cause),
        };
        let state: State =
            BITS.iter().filter(|(_, place)| flight.flags >> place & 1 == 1).map(|&(state, _)| state).collect();
        let (is_line, way) = (state.contains(State::IS_LINE), Vec3::from_array(flight.direction));
        let shooter = key(flight.shooter);
        Self {
            design,
            kind: Kind::load(kind, flight),
            shooter,
            is_from_person: shooter.is_some_and(|shooter| matches!(known.struck(shooter, None), Struck::Person(_))),
            fired_from: None,
            casting_source: (flight.casting_source != NO_SOURCE).then_some(flight.casting_source),
            is_placed: false,
            target: key(flight.target).map(|key| Target {
                key,
                is_person: matches!(known.struck(key, None), Struck::Person(_)),
                limb: loaded_limb(flight.target_limb),
            }),
            position: stance.position,
            reached: stance.position,
            heading: stance.heading,
            pitch: stance.pitch,
            velocity: Vec3::from_array(flight.velocity),
            direction: if is_line { way.normalize_or_zero() } else { way },
            reach: if is_line { way.length() } else { 1.0 },
            step: 0.0,
            distance: flight.distance,
            range: flight.range,
            age: flight.age,
            power: flight.power,
            speed_factor: flight.speed_factor,
            weapon_factor: 1.0,
            scale: flight.scale,
            damage: flight.damage,
            is_spell: fired_with.spell.is_some(),
            charge,
            timer: (flight.explosion_timer < f32::MAX).then_some(flight.explosion_timer),
            blink: flight.blink_timer,
            opacity: flight.opacity,
            impacts: flight.impacts.iter().map(|impact| Impact::load(impact, &fired_with, known)).collect(),
            hold: Transform {
                rotation: rotation(flight.offset.rotation),
                translation: Vec3::from_array(flight.offset.translation),
                scale: flight.offset.scale,
            },
            pinned: match kind {
                FlightKind::Missile(missile) | FlightKind::Arrow(save::Arrow { missile, .. }) => {
                    Pinned { rotation: rotation(missile.rotation), offset: Vec3::from_array(missile.limb_offset) }
                }
                _ => Pinned::default(),
            },
            cargo: key(flight.dropped),
            fired_with,
            state: state | State::WAITS_FOR_MODEL,
        }
    }
}

impl Kind {
    fn load(kind: &FlightKind, flight: &Flight) -> Self {
        match kind {
            FlightKind::Missile(missile) => Self::Missile(OnHit::of_number(missile.result)),
            FlightKind::Arrow(arrow) => Self::Arrow(OnHit::of_number(arrow.missile.result)),
            // The collision group that lets it hit its thrower is not saved, so it gets a new one.
            FlightKind::Grenade => Self::Grenade { hits_thrower: false },
            FlightKind::Beam => Self::Beam(Beam { first_power: flight.power, ..Beam::default() }),
            FlightKind::Flame(flame) => Self::Flames(Flames { angle: flame.angle, unfed: flame.timer }),
            FlightKind::Cone(cone) => Self::Cone(Cone {
                origin: Vec3::from_array(cone.origin),
                widening: cone.tangent,
                first_radius: cone.start_radius,
                radius: flight.distance * cone.tangent + cone.start_radius,
                met: Vec::new(),
                since_dust: cone.environment_timer,
            }),
            FlightKind::Barrier(width) => Self::Barrier { width: *width },
        }
    }
}

impl Impact {
    fn saved(&self, known: &dyn Known) -> save::Impact {
        let Contact { point, normal, layer, body, piece, is_inside, material, struck, .. } = self.contact;
        let owner = struck.key();
        let place = owner.zip(body).and_then(|(owner, body)| known.place_of_body(owner, body)).unwrap_or_default();
        let limb = match struck {
            Struck::Person(person) => person.limb,
            _ => None,
        };
        save::Impact {
            position: point.to_array(),
            normal: normal.to_array(),
            material: material.map_or(FormId(0), |material| material.kind.id),
            limb: saved_limb(limb),
            is_processed: self.is_handled,
            body_count: place.count,
            body: place.index,
            target: owner.map_or(FormId(0), |owner| known.id(owner)),
            layer,
            result: self.result.map_or(0, OnHit::number),
            is_spell_cast: self.was_cast,
            decal_size: self.mark_size,
            is_effect_made: self.was_shown,
            is_backface: is_inside,
            shape_part: piece,
        }
    }

    fn load(saved: &save::Impact, fired_with: &FiredWith, known: &dyn Known) -> Self {
        /// The place of a body that was not found.
        const NOWHERE: i16 = -1;

        let owner = (saved.target != FormId(0)).then(|| known.key(saved.target)).flatten();
        let place = PlaceOfBody { count: saved.body_count, index: saved.body };
        let has_body = place.count != 0 && place.index != NOWHERE;
        Self {
            contact: Contact {
                point: Vec3::from_array(saved.position),
                normal: Vec3::from_array(saved.normal),
                part_of_way: 1.0,
                layer: saved.layer,
                body: owner.filter(|_| has_body).and_then(|owner| known.body_at(owner, place)),
                piece: saved.shape_part,
                is_inside: saved.is_backface,
                is_trigger: false,
                is_movable: false,
                material: known.material(saved.material, fired_with),
                struck: owner.map_or(Struck::World, |owner| known.struck(owner, loaded_limb(saved.limb))),
            },
            is_handled: false,
            was_cast: saved.is_spell_cast,
            is_on_target: false,
            result: (saved.result != 0).then(|| OnHit::of_number(saved.result)),
            mark_size: saved.decal_size,
            was_shown: saved.is_effect_made,
        }
    }
}

impl OnHit {
    /// The number that saves and the records of impacts have for it.
    fn number(self) -> u32 {
        match self {
            Self::Undecided => 0,
            Self::Vanishes => 1,
            Self::Bounces => 2,
            Self::Impales => 3,
            Self::Sticks => 4,
        }
    }

    /// What a number means. Others than those of the original mean nothing.
    pub fn of_number(number: u32) -> Self {
        match number {
            1 => Self::Vanishes,
            2 => Self::Bounces,
            3 => Self::Impales,
            4 => Self::Sticks,
            _ => Self::Undecided,
        }
    }
}

fn saved_limb(limb: Option<u32>) -> i32 {
    limb.and_then(|limb| i32::try_from(limb).ok()).unwrap_or(NONE)
}

fn loaded_limb(limb: i32) -> Option<u32> {
    u32::try_from(limb).ok()
}

/// A rotation as saves have it: a quaternion whose real part comes first. It is worked out as in the original, whose
/// signs and last bits `glam` does not have.
fn quaternion(rotation: &Mat3) -> [f32; 4] {
    let at = |row: usize, column: usize| rotation.col(row)[column];
    let trace = at(0, 0) + at(1, 1) + at(2, 2);
    if trace > 0.0 {
        let root = (trace + 1.0).sqrt();
        let part = 0.5 / root;
        let sides = [(1, 2), (2, 0), (0, 1)].map(|(row, column)| (at(row, column) - at(column, row)) * part);
        return [0.5 * root, sides[0], sides[1], sides[2]];
    }
    // Starts with the longest part, as the others are divided by it.
    let mut longest = usize::from(at(1, 1) > at(0, 0));
    if at(2, 2) > at(longest, longest) {
        longest = 2;
    }
    let next = (longest + 1) % 3;
    let last = (next + 1) % 3;
    let root = (at(longest, longest) - at(next, next) - at(last, last) + 1.0).sqrt();
    let part = 0.5 / root;
    let mut all = [(at(next, last) - at(last, next)) * part, 0.0, 0.0, 0.0];
    all[1 + longest] = 0.5 * root;
    all[1 + next] = (at(longest, next) + at(next, longest)) * part;
    all[1 + last] = (at(longest, last) + at(last, longest)) * part;
    all
}

fn rotation([w, x, y, z]: [f32; 4]) -> Mat3 {
    Mat3::from_quat(Quat::from_xyzw(x, y, z, w))
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::{BITS, quaternion, rotation};

    #[test]
    fn each_bit_is_there_once() {
        for (index, (state, place)) in BITS.iter().enumerate() {
            assert_eq!(state.bits().count_ones(), 1);
            let is_alone = |(other, other_place): &(super::State, u32)| other != state && other_place != place;
            assert!(BITS[index + 1..].iter().all(is_alone), "{state:?}");
        }
    }

    #[test]
    fn half_a_turn_has_no_real_part() {
        // Half a turn around the vertical axis turns x and y around.
        let turned = Mat3::from_diagonal(Vec3::new(-1.0, -1.0, 1.0));
        assert_eq!(quaternion(&turned), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(rotation([0.0, 0.0, 0.0, 1.0]), turned);
        // A quarter turn that takes x to y: the cosine and the sine of an eighth of a whole one.
        let quarter = Mat3::from_cols(Vec3::Y, Vec3::NEG_X, Vec3::Z);
        let half = 0.5_f32.sqrt();
        let [w, x, y, z] = quaternion(&quarter);
        assert_eq!([x, y], [0.0, 0.0]);
        assert!((w - half).abs() < 1e-6 && (z - half).abs() < 1e-6, "{w} {z}");
    }
}
