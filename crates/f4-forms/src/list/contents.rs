//! What a container or a person has by its record, before anybody takes or adds something.

use crate::{
    Any, FormId, FormType, Forms, Link, added, component::Component, item::Contents, leveled::LeveledItem,
    light::Light, projectile::Projectile,
};

impl FormId {
    /// A bottle cap, which is what the game calls gold.
    pub const CAP: Self = Self(0xF);
}

impl Contents {
    /// How many of something there are. It can be there several times.
    pub fn count_of(&self, item: Link<Any>) -> i32 {
        let counts = self.items.iter().filter(|held| held.item == Some(item)).map(|held| held.count);
        counts.fold(0, i32::wrapping_add)
    }

    /// Whether something is there, even if its count is 0.
    pub fn has(&self, item: Link<Any>) -> bool {
        self.items.iter().any(|held| held.item == Some(item))
    }

    /// What all of it weighs. `weight_of` says what one of something weighs. What plugins deleted counts nothing, and a
    /// negative count as much as a positive one.
    pub fn weight(&self, forms: &Forms, weight_of: impl Fn(FormId) -> f32) -> f32 {
        let is_there = |id: FormId| forms.type_of(id).is_some() && !forms.is_deleted(id);
        self.items.iter().fold(0.0, |sum, held| match held.item {
            Some(item) if is_there(item.id) => sum + weight_of(item.id) * held.count.wrapping_abs() as f32,
            _ => sum,
        })
    }
}

impl Forms {
    /// Whether a plugin took a form out of the game. Only what containers can have is asked for this.
    fn is_deleted(&self, id: FormId) -> bool {
        self.parts(id).is_some_and(|parts| parts.flags & crate::Form::<Any>::DELETED != 0)
    }

    /// Whether something can be in a container. A lamp or something that flies can if its record says so, and for other
    /// forms their type decides.
    pub fn can_be_carried(&self, id: FormId) -> bool {
        /// The flag of a lamp that one can carry.
        const IS_PORTABLE: u32 = 1 << 1;

        match self.type_of(id) {
            Some(Light::TAG) => self.lights.get(id).is_some_and(|light| light.data.flags & IS_PORTABLE != 0),
            Some(Projectile::TAG) => {
                self.projectiles.get(id).is_some_and(|form| form.data.flags & Projectile::CAN_BE_PICKED_UP != 0)
            }
            // Only leveled lists can have these.
            Some(Component::TAG) | None => false,
            Some(tag) => added::can_be_in(tag, LeveledItem::TAG),
        }
    }
}
