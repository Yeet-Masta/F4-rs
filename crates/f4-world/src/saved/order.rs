//! Extra data in the order of a save.

use f4_save::{
    Extra,
    extra::{ChangedName, NameSource},
};

/// In which order a save had the extra data of something, with all that the world does not know.
///
/// The original saves extra data in the order in which it came to a thing. That means nothing, but without it an
/// unchanged game would not give the same save again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    places: Vec<Place>,
    /// The name that the save had, and its bits. The world does not keep these.
    name: Option<(NameSource, u16)>,
}

/// A place in the list of a save.
#[derive(Clone, Debug, PartialEq)]
enum Place {
    /// For extra data of the kind with this number, which the world has.
    OfWorld(u8),
    /// For something that the world does not know.
    Kept(Extra),
}

impl Order {
    /// Notes the order of a list. `take_over` gives each thing to the world, and says whether that knows it.
    pub fn new(extra: &[Extra], mut take_over: impl FnMut(&Extra) -> bool) -> Self {
        let name = extra.iter().find_map(|extra| match extra {
            Extra::Name(ChangedName { source, flags, .. }) => Some((source.clone(), *flags)),
            _ => None,
        });
        let places = extra
            .iter()
            .map(|extra| if take_over(extra) { Place::OfWorld(extra.number()) } else { Place::Kept(extra.clone()) });
        Self { places: places.collect(), name }
    }

    /// Whether the save had something in the list that the world does not know.
    pub fn keeps_anything(&self) -> bool {
        self.places.iter().any(|place| matches!(place, Place::Kept(_)))
    }

    /// What the save had and the world does not know.
    pub fn kept(&self) -> impl Iterator<Item = &Extra> {
        self.places.iter().filter_map(|place| match place {
            Place::OfWorld(_) => None,
            Place::Kept(extra) => Some(extra),
        })
    }

    /// The kinds that the world took over, in the order of the save.
    pub fn kinds(&self) -> impl Iterator<Item = u8> {
        self.places.iter().filter_map(|place| match place {
            Place::OfWorld(number) => Some(*number),
            Place::Kept(_) => None,
        })
    }

    /// Puts what the world has now into that order, together with what it does not know. New things come last.
    pub fn arrange(&self, mut now: Vec<Extra>) -> Vec<Extra> {
        for extra in &mut now {
            if let Extra::Name(name) = extra {
                name.flags |= self.other_name_flags(&name.source);
            }
        }
        let mut arranged = Vec::with_capacity(now.len());
        for place in &self.places {
            match place {
                Place::Kept(extra) => arranged.push(extra.clone()),
                Place::OfWorld(number) => {
                    let found = now.iter().position(|extra| extra.number() == *number);
                    arranged.extend(found.map(|found| now.remove(found)));
                }
            }
        }
        arranged.extend(now);
        arranged
    }

    /// The bits of a name that the world does not know. They only count for the name that the save had.
    fn other_name_flags(&self, source: &NameSource) -> u16 {
        match (&self.name, source) {
            // Who gave a name of a quest is not asked there, so that bit means nothing.
            (Some((old, flags)), NameSource::Quest { .. }) if old == source => *flags,
            (Some((old, flags)), NameSource::Given(_)) if old == source => flags & !ChangedName::IS_WRITTEN,
            _ => 0,
        }
    }
}
