//! Packages of the older kinds, which have a place and a target in place of numbered inputs, and some things that only
//! their kind has.
//!
//! No plugin has them. The game makes them itself, for example to send somebody out of the way.

use f4_formats::Result;
use f4_forms::{
    Link,
    dialogue::Topic,
    equipment::Weapon,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};
use f4_save::{Reader, Writer};

use crate::packages::{
    places::saves::{load_link, load_place, save_link, save_place},
    rules::{flags::Flags, kind::Kind},
    targets::{load_target, save_target},
};

/// What somebody does for a package of an older kind, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Older {
    kind: Kind,
    /// How they do it.
    pub flags: Flags,
    /// Bits whose meaning depends on the kind.
    pub kind_flags: u16,
    /// Where they do it. The place of a whole cell has the radius 0.
    pub place: Option<PackagePlace>,
    /// Who or what it is about.
    pub target: Option<PackageTarget>,
    /// What only some kinds have.
    details: Option<Details>,
}

/// What a package has that only its kind has.
#[derive(Clone, Debug, PartialEq)]
pub enum Details {
    /// To follow somebody.
    Follow {
        /// Where to begin with it.
        start: Option<PackagePlace>,
        /// How near to that.
        start_radius: f32,
    },
    /// To escort somebody.
    Escort {
        /// Where to look for them.
        search: Option<PackagePlace>,
        /// How far away they may be.
        follow_radius: u32,
    },
    /// To eat something.
    Eat {
        /// Where to look for it.
        search: Option<PackagePlace>,
    },
    /// To use something at some place.
    UseItem {
        /// Where to look for it.
        search: Option<PackagePlace>,
    },
    /// To ambush somebody.
    Ambush {
        /// Where to wait for them.
        hideout: Option<PackagePlace>,
    },
    /// To walk from marker to marker.
    Patrol {
        /// Whether to begin again after the last one.
        repeats: bool,
        /// Whether to begin with the nearest one.
        starts_at_nearest: bool,
    },
    /// To talk to somebody.
    Talk(Talk),
    /// To shoot at something.
    Shoot(Shoot),
}

/// How somebody talks to somebody else.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    /// What they say.
    pub topic: Option<Link<Topic>>,
    /// The field of view of the camera, in degrees.
    pub field_of_view: f32,
    /// Whether they do not look at each other.
    pub no_head_tracking: bool,
    /// Whether the other one goes on with what they do.
    pub leaves_target_alone: bool,
    /// Whether the speaker walks while they talk.
    pub speaker_moves: bool,
    /// Whether they only say something, and do not begin a conversation.
    pub only_says: bool,
    /// When they begin.
    pub trigger: Trigger,
    /// How near they have to be, if that is what they wait for.
    pub start_distance: f32,
    /// Where the other one has to be.
    pub place: Option<PackagePlace>,
}

/// What somebody waits for who wants to talk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Trigger {
    /// Nothing.
    #[default]
    None = 0,
    /// That the other one is near enough.
    Distance = 1,
    /// That the other one is at the place.
    Place = 2,
}

/// How somebody shoots.
#[derive(Clone, Debug, PartialEq)]
pub struct Shoot {
    /// What they shoot with. Without it, it is what they have.
    pub weapon: Option<Link<Weapon>>,
    /// What they shoot at.
    pub at: Option<PackageTarget>,
    /// Where they shoot from.
    pub place: Option<PackagePlace>,
    /// Whether they never miss.
    pub always_hits: bool,
    /// Whether nobody gets hurt.
    pub does_no_damage: bool,
    /// Whether they crouch.
    pub crouches: bool,
    /// Whether they only aim.
    pub holds_fire: bool,
    /// Whether they shoot in volleys.
    pub fires_volleys: bool,
    /// Whether they begin again after the last one.
    pub repeats: bool,
    /// How many volleys.
    pub bursts: u16,
    /// How many shots a volley has at least.
    pub min_shots: u16,
    /// How many shots a volley has at most.
    pub max_shots: u16,
    /// How many seconds are between volleys at least.
    pub min_wait: f32,
    /// How many seconds are between volleys at most.
    pub max_wait: f32,
}

impl Default for Talk {
    fn default() -> Self {
        Self {
            topic: None,
            field_of_view: 100.0,
            no_head_tracking: false,
            leaves_target_alone: false,
            speaker_moves: false,
            only_says: false,
            trigger: Trigger::None,
            start_distance: 0.0,
            place: None,
        }
    }
}

impl Default for Shoot {
    fn default() -> Self {
        Self {
            weapon: None,
            at: None,
            place: None,
            always_hits: false,
            does_no_damage: false,
            crouches: true,
            holds_fire: true,
            fires_volleys: false,
            repeats: false,
            bursts: 1,
            min_shots: 1,
            max_shots: 6,
            min_wait: 1.0,
            max_wait: 2.0,
        }
    }
}

/// What a target means before whoever makes the package says it.
const UNSET: PackageTarget = PackageTarget { who: TargetChoice::Kind(0), value: 0 };

impl Older {
    /// A package of a kind. The game makes none to find something, and none to ambush somebody: that one can only
    /// become of another.
    pub fn new(kind: Kind) -> Option<Self> {
        if matches!(kind, Kind::Ambush | Kind::Find) {
            return None;
        }
        let mut package = Self { kind, flags: Flags::empty(), kind_flags: 0, place: None, target: None, details: None };
        package.prepare(kind);
        Some(package)
    }

    /// What kind it is.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// What only its kind has.
    pub fn details(&self) -> Option<&Details> {
        self.details.as_ref()
    }

    /// What only its kind has, to change it.
    pub fn details_mut(&mut self) -> Option<&mut Details> {
        self.details.as_mut()
    }

    /// Makes it one of another kind. What both kinds have stays.
    pub fn set_kind(&mut self, kind: Kind) {
        let kind = if kind == Kind::Find { Kind::Explore } else { kind };
        match (self.kind, kind) {
            (old, new) if old == new => {}
            // Both have steps, and keep all that they have.
            (Kind::Custom, Kind::Template) | (Kind::Template, Kind::Custom) => self.kind = kind,
            _ => self.prepare(kind),
        }
    }

    fn prepare(&mut self, kind: Kind) {
        match kind {
            Kind::Sleep | Kind::Wander | Kind::Travel | Kind::Patrol | Kind::Sandbox => self.target = None,
            Kind::Accompany => self.place = None,
            _ => {}
        }
        let (needs_place, needs_target) = match kind {
            Kind::Escort | Kind::UseItemAt | Kind::Eat => (true, true),
            Kind::Ambush | Kind::Patrol | Kind::Sleep | Kind::Wander | Kind::Travel | Kind::Sandbox => (true, false),
            Kind::Explore
            | Kind::Follow
            | Kind::Accompany
            | Kind::Guard
            | Kind::Dialogue
            | Kind::InGameDialogue
            | Kind::UseWeapon => (false, true),
            _ => (false, false),
        };
        if needs_place {
            self.place.get_or_insert_default();
        }
        if needs_target {
            let target = self.target.get_or_insert(UNSET);
            // Nobody eats a certain reference, so that is not kept.
            if kind == Kind::Eat && matches!(target.who, TargetChoice::Reference(_)) {
                target.who = TargetChoice::Kind(0);
            }
        }
        if kind == Kind::UseWeapon {
            self.flags |= Flags::WEAPON_DRAWN;
        }
        (self.kind, self.kind_flags, self.details) = (kind, 0, Details::new(kind));
    }

    /// The second place, such as where to look for food that is eaten at the first one.
    pub fn second_place(&self) -> Option<&PackagePlace> {
        self.details.as_ref()?.place()
    }

    /// Says what the second place is. Most kinds have none.
    pub fn set_second_place(&mut self, place: Option<PackagePlace>) {
        if let Some(own) = self.details.as_mut().and_then(Details::place_mut) {
            *own = place;
        }
    }

    /// Where to look for what the package is about.
    pub fn search_place(&self) -> Option<&PackagePlace> {
        match self.kind {
            Kind::Explore | Kind::Sandbox | Kind::Find | Kind::InGameDialogue => self.place.as_ref(),
            Kind::Escort | Kind::Eat | Kind::UseItemAt | Kind::UseWeapon => match self.second_place() {
                Some(PackagePlace { at: PlaceChoice::First, .. }) => self.place.as_ref(),
                second => second,
            },
            _ => None,
        }
    }

    /// What people say for it.
    pub fn topic(&self) -> Option<Link<Topic>> {
        if let Some(Details::Talk(talk)) = &self.details { talk.topic } else { None }
    }
}

impl Details {
    fn new(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Follow => Self::Follow { start: None, start_radius: 0.0 },
            Kind::Escort => Self::Escort { search: None, follow_radius: 200 },
            Kind::Eat => Self::Eat { search: None },
            Kind::UseItemAt => Self::UseItem { search: None },
            Kind::Ambush => Self::Ambush { hideout: Some(PackagePlace::default()) },
            Kind::Patrol => Self::Patrol { repeats: true, starts_at_nearest: false },
            Kind::Dialogue | Kind::InGameDialogue => Self::Talk(Talk::default()),
            Kind::UseWeapon => Self::Shoot(Shoot::default()),
            _ => return None,
        })
    }

    fn place(&self) -> Option<&PackagePlace> {
        match self {
            Self::Follow { start: place, .. }
            | Self::Escort { search: place, .. }
            | Self::Eat { search: place }
            | Self::UseItem { search: place }
            | Self::Ambush { hideout: place }
            | Self::Talk(Talk { place, .. })
            | Self::Shoot(Shoot { place, .. }) => place.as_ref(),
            Self::Patrol { .. } => None,
        }
    }

    fn place_mut(&mut self) -> Option<&mut Option<PackagePlace>> {
        match self {
            Self::Follow { start: place, .. }
            | Self::Escort { search: place, .. }
            | Self::Eat { search: place }
            | Self::UseItem { search: place }
            | Self::Ambush { hideout: place }
            | Self::Talk(Talk { place, .. })
            | Self::Shoot(Shoot { place, .. }) => Some(place),
            Self::Patrol { .. } => None,
        }
    }

    /// Writes them into a save.
    pub fn save(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Follow { start_radius, .. } => writer.bytes(start_radius.to_le_bytes()),
            Self::Escort { follow_radius, .. } => writer.bytes(follow_radius.to_le_bytes()),
            Self::Eat { .. } | Self::UseItem { .. } | Self::Ambush { .. } => {}
            Self::Patrol { repeats, starts_at_nearest } => {
                // It has no place, and does not say so either.
                return writer.bytes([*repeats, *starts_at_nearest].map(u8::from));
            }
            Self::Talk(talk) => talk.save(writer),
            Self::Shoot(shoot) => shoot.save(writer),
        }
        let place = self.place();
        writer.bytes([u8::from(place.is_some())]);
        if let Some(place) = place {
            save_place(place, writer);
        }
    }

    /// Reads what is in a save for a package of the same kind. A second place that the save does not have stays.
    ///
    /// # Errors
    ///
    /// If the data ends too early or names a form that the save does not know.
    pub fn load(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        match self {
            Self::Follow { start_radius, .. } => *start_radius = reader.read()?,
            Self::Escort { follow_radius, .. } => *follow_radius = reader.read()?,
            Self::Eat { .. } | Self::UseItem { .. } | Self::Ambush { .. } => {}
            Self::Patrol { repeats, starts_at_nearest } => {
                [*repeats, *starts_at_nearest] = read_flags(reader)?;
            }
            Self::Talk(talk) => talk.load(reader)?,
            Self::Shoot(shoot) => shoot.load(reader)?,
        }
        if let Some(place) = self.place_mut()
            && read_flag(reader)?
        {
            *place = Some(load_place(&PackagePlace::default(), reader)?);
        }
        Ok(())
    }
}

impl Talk {
    fn save(&self, writer: &mut Writer<'_>) {
        writer.bytes(self.field_of_view.to_le_bytes());
        writer.bytes([self.no_head_tracking, self.leaves_target_alone, self.speaker_moves].map(u8::from));
        writer.bytes(self.start_distance.to_le_bytes());
        writer.bytes([u8::from(self.only_says)]);
        writer.bytes((self.trigger as u32).to_le_bytes());
        save_link(self.topic.map(|topic| Link::new(topic.id)), writer);
    }

    fn load(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        self.field_of_view = reader.read()?;
        [self.no_head_tracking, self.leaves_target_alone, self.speaker_moves] = read_flags(reader)?;
        self.start_distance = reader.read()?;
        self.only_says = read_flag(reader)?;
        self.trigger = match reader.read()? {
            1_u32 => Trigger::Distance,
            2 => Trigger::Place,
            _ => Trigger::None,
        };
        self.topic = load_link(reader)?.map(|topic| Link::new(topic.id));
        Ok(())
    }
}

impl Shoot {
    /// Writes all but the place.
    fn save(&self, writer: &mut Writer<'_>) {
        let switches =
            [self.always_hits, self.does_no_damage, self.crouches, self.holds_fire, self.fires_volleys, self.repeats];
        writer.bytes(switches.map(u8::from));
        for count in [self.bursts, self.min_shots, self.max_shots] {
            writer.bytes(count.to_le_bytes());
        }
        for wait in [self.min_wait, self.max_wait] {
            writer.bytes(wait.to_le_bytes());
        }
        save_link(self.weapon.map(|weapon| Link::new(weapon.id)), writer);
        writer.bytes([u8::from(self.at.is_some())]);
        if let Some(at) = &self.at {
            save_target(at, writer);
        }
    }

    fn load(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        [self.always_hits, self.does_no_damage, self.crouches, self.holds_fire, self.fires_volleys, self.repeats] =
            read_flags(reader)?;
        [self.bursts, self.min_shots, self.max_shots] = reader.read()?;
        [self.min_wait, self.max_wait] = reader.read()?;
        self.weapon = load_link(reader)?.map(|weapon| Link::new(weapon.id));
        if read_flag(reader)? {
            self.at = Some(load_target(reader)?);
        }
        Ok(())
    }
}

fn read_flag(reader: &mut Reader<'_>) -> Result<bool> {
    Ok(reader.read::<u8>()? != 0)
}

fn read_flags<const COUNT: usize>(reader: &mut Reader<'_>) -> Result<[bool; COUNT]> {
    let bytes = reader.bytes(COUNT)?;
    Ok(std::array::from_fn(|place| bytes.get(place).is_some_and(|&byte| byte != 0)))
}

#[cfg(test)]
mod tests {
    use f4_forms::package::{PackagePlace, PlaceChoice};
    use f4_save::{FormNumbers, Reader, Writer};

    use super::{Details, Kind, Older};

    #[test]
    fn food_can_be_where_one_eats() {
        let mut package = Older::new(Kind::Eat).unwrap();
        let table = PackagePlace { at: PlaceChoice::Myself, radius: 300, place_in_collection: 0 };
        package.place = Some(table);
        package.set_second_place(Some(PackagePlace { at: PlaceChoice::First, ..table }));
        assert_eq!(package.search_place(), Some(&table));
        // To sleep needs no target and no second place.
        package.set_kind(Kind::Sleep);
        assert_eq!((package.place, package.target, package.second_place()), (Some(table), None, None));
    }

    #[test]
    fn details_have_their_bytes() {
        let place = PackagePlace { at: PlaceChoice::Alias(3), radius: 0x102, place_in_collection: 0 };
        let details = Details::Escort { search: Some(place), follow_radius: 200 };
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        details.save(&mut writer);
        let bytes = writer.finish();
        // The radius, that there is a place, its kind, its radius, and the alias.
        assert_eq!(bytes, [200, 0, 0, 0, 1, 8, 2, 1, 0, 0, 3, 0, 0, 0]);

        let mut again = Details::Escort { search: None, follow_radius: 0 };
        again.load(&mut Reader::new(&bytes, &numbers, 68)).unwrap();
        assert_eq!(again, details);
        assert!(again.load(&mut Reader::new(&bytes[..9], &numbers, 68)).is_err());
    }
}
