//! What plugins do to doors.

use crate::{ReferenceKey, References};

impl References {
    /// Lets a door and the one that it leads to lead nowhere. Without the other door in the world, nothing changes there.
    pub fn part_doors(&mut self, key: ReferenceKey) {
        let other = self.other_door(key);
        for door in other.into_iter().chain([key]) {
            if self.extra.doors.contains_key(door) {
                self.set_door(door, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, FormId, Forms, Link, placed::PlacedObject};

    use crate::{References, door::Door};

    #[test]
    fn both_doors_lead_nowhere() {
        let mut references = References::default();
        let [here, there, away] = [1, 2, 3].map(|id| {
            let record = Form::<PlacedObject> { id: FormId(id), ..Form::default() };
            references.place(&record, None, &Forms::default()).unwrap()
        });
        for (key, other) in [(here, 2), (there, 1), (away, 4)] {
            let other = Some(Link::new(FormId(other)));
            references.extra.doors.insert(key, Door { other, ..Door::default() });
        }
        references.part_doors(here);
        assert!(!references.extra.doors.contains_key(here) && !references.extra.doors.contains_key(there));

        // The other door of this one is not in the world.
        references.part_doors(away);
        assert!(!references.extra.doors.contains_key(away));
    }
}
