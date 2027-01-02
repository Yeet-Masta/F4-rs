//! How fast people of a race move.

use crate::{
    Forms, Link,
    movement::{MovementType, Speeds},
    race::{Race, existing},
};

/// The ways to move for which each race has a [movement type](Race::movements).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Way {
    Walk,
    Swim,
    Fly,
    Sneak,
}

impl Way {
    /// All ways, in the order of [`Race::movements`].
    pub const ALL: [Self; 4] = [Self::Walk, Self::Swim, Self::Fly, Self::Sneak];

    /// What everybody uses whose race does not say anything else: one of the default objects, by its four letters.
    fn usual(self, forms: &Forms) -> Option<Link<MovementType>> {
        let letters = match self {
            Self::Walk => *b"DMWL",
            Self::Swim => *b"DMSW",
            Self::Fly => *b"DMFL",
            Self::Sneak => *b"DMSN",
        };
        // All records of this type change the same list, so the last one has all of it.
        let objects = &forms.default_object_lists.iter().last()?.data.forms;
        Some(Link::new((*objects.get(&letters)?)?.id)).filter(|movement| forms.get(*movement).is_some())
    }
}

impl Race {
    /// The movement type for a way to move.
    pub fn movement(&self, way: Way, forms: &Forms) -> Option<Link<MovementType>> {
        let own = self.movements[way as usize].filter(|movement| forms.get(*movement).is_some());
        own.or_else(|| way.usual(forms))
    }

    /// The highest speeds of this race for a movement type: its [own ones](Race::speeds), or those of the type.
    pub fn top_speeds<'a>(&'a self, movement: Link<MovementType>, forms: &'a Forms) -> Option<&'a Speeds> {
        let usual = &forms.get(movement)?.data.speeds;
        let own =
            existing(&self.speeds, |(movement, _)| movement.is_some_and(|movement| forms.get(movement).is_some()));
        let own = own.into_iter().find(|(other, _)| *other == Some(movement));
        Some(own.map_or(usual, |(_, speeds)| speeds))
    }

    /// A movement type as it is for this race, with the race's [speeds](Self::top_speeds).
    pub fn movement_type(&self, movement: Link<MovementType>, forms: &Forms) -> Option<MovementType> {
        let speeds = *self.top_speeds(movement, forms)?;
        Some(MovementType { speeds, ..forms.get(movement)?.data.clone() })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Link,
        made_up::{forms, numbers, record},
        movement::MovementType,
        race::Race,
    };

    use super::Way;

    #[test]
    fn races_have_speeds_of_their_own() {
        const WALK: u32 = 0x800;
        const SWIM: u32 = 0x801;
        const GONE: u32 = 0x8ff;
        let speeds = |speed: f32| [speed; 28].iter().flat_map(|speed| speed.to_le_bytes()).collect::<Vec<u8>>();
        let forms = forms(&[
            record(MovementType::TAG, WALK, &[(b"MNAM", b"Walk\0".to_vec()), (b"SPED", speeds(100.0))]),
            record(MovementType::TAG, SWIM, &[(b"SPED", speeds(50.0))]),
            record(
                Race::TAG,
                0x900,
                &[
                    (b"MTYP", numbers(&[WALK])),
                    (b"SPED", speeds(70.0)),
                    (b"MTYP", numbers(&[GONE])),
                    (b"SPED", speeds(1.0)),
                    (b"WKMV", numbers(&[WALK])),
                    (b"SNMV", numbers(&[GONE])),
                ],
            ),
        ]);
        let race = &forms.races.get(FormId(0x900)).unwrap().data;
        let top = |id| race.top_speeds(Link::new(FormId(id)), &forms).map(|speeds| speeds[2][1]);
        assert_eq!([top(WALK), top(SWIM), top(GONE)], [Some(70.0), Some(50.0), None]);
        assert_eq!(race.movement_type(Link::new(FormId(WALK)), &forms).unwrap().name, "Walk");
        assert_eq!(race.movement(Way::Walk, &forms), Some(Link::new(FormId(WALK))));
        // There is no list of default objects.
        assert_eq!(race.movement(Way::Sneak, &forms), None);
    }
}
