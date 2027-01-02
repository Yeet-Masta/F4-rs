//! All projectiles that are in the world.

use f4_core::settings::settings;
use slotmap::{SlotMap, basic::Iter};

use super::{Contact, Design, Event, Kind, Moment, Projectile, Shot, State};

slotmap::new_key_type! {
    /// A projectile, for as long as it is there.
    pub struct ProjectileKey;
}

settings! {
    /// How many projectiles there can be, and how large they are.
    pub struct Limits {
        /// How many arrows stick in things. For each one more, the oldest is taken away.
        sticking_arrows: i32 = Game("iProjectileMaxRefCount", 15),
        /// How many units a foot has in spells.
        units_per_foot: f32 = Game("fMagicUnitsPerFoot", 22.0),
    }
}

/// All projectiles, in the order in which they move. That order is the same in each run.
#[derive(Clone, Debug, Default)]
pub struct Projectiles {
    all: SlotMap<ProjectileKey, Projectile>,
    /// Those that fly.
    flying: Vec<ProjectileKey>,
    /// Arrows that stick somewhere, the oldest first.
    sticking: Vec<ProjectileKey>,
}

impl Projectiles {
    /// Fires a shot. Flames and beams that the weapon still feeds go on instead of beginning anew.
    ///
    /// What happens at once is added to `moment.events`. Gives nothing if the record does not say how it moves.
    pub fn launch(&mut self, design: Design, shot: &Shot, moment: &mut Moment<'_>) -> Option<ProjectileKey> {
        let fed = self.flying.iter().chain(&self.sticking).copied().find(|&key| self.all[key].is_fed_by(&design, shot));
        if let Some(key) = fed {
            self.all[key].feed(shot, moment.random);
            return Some(key);
        }
        let key = self.all.insert(Projectile::launch(design, shot, moment)?);
        self.flying.push(key);
        Some(key)
    }

    /// Lets time pass for all of them. `each` gets what each one did, as soon as it did that.
    ///
    /// `moment.events` is empty before and after.
    pub fn update(&mut self, moment: &mut Moment<'_>, mut each: impl FnMut(ProjectileKey, Event)) {
        let mut sticking = std::mem::take(&mut self.sticking);
        sticking.retain(|&key| self.update_one(key, moment, &mut each));
        self.sticking = sticking;

        let mut place = 0;
        while let Some(&key) = self.flying.get(place) {
            let is_arrow_at_rest = self.all.get(key).is_some_and(|projectile| {
                matches!(projectile.kind, Kind::Arrow(_))
                    && projectile.state.contains(State::SETTLED)
                    && !projectile.is_finished()
            });
            if is_arrow_at_rest {
                self.flying.swap_remove(place);
                self.sticking.push(key);
                self.take_away_oldest(moment, &mut each);
            } else if self.update_one(key, moment, &mut each) {
                place += 1;
            } else {
                // The last one takes its place, and moves next.
                self.flying.swap_remove(place);
            }
        }
    }

    /// Takes the oldest arrow away if there are too many.
    fn take_away_oldest(&mut self, moment: &mut Moment<'_>, each: &mut impl FnMut(ProjectileKey, Event)) {
        let most = usize::try_from(moment.rules.limits.sticking_arrows).unwrap_or(0);
        if self.sticking.len() > most {
            let oldest = self.sticking.remove(0);
            if let Some(mut projectile) = self.all.remove(oldest) {
                projectile.end(moment.events);
                moment.events.drain(..).for_each(|event| each(oldest, event));
            }
        }
    }

    /// Lets time pass for one of them, or takes it away if it is finished. Gives whether it is still there.
    fn update_one(
        &mut self,
        key: ProjectileKey,
        moment: &mut Moment<'_>,
        each: &mut impl FnMut(ProjectileKey, Event),
    ) -> bool {
        let Some(projectile) = self.all.get_mut(key) else { return false };
        if projectile.is_finished() {
            self.all.remove(key);
            return false;
        }
        projectile.update(moment);
        moment.events.drain(..).for_each(|event| each(key, event));
        true
    }

    /// Tells a grenade or a mine that physics let it touch something.
    pub fn touch(
        &mut self,
        key: ProjectileKey,
        contact: &Contact,
        moment: &mut Moment<'_>,
        mut each: impl FnMut(ProjectileKey, Event),
    ) {
        if let Some(projectile) = self.all.get_mut(key) {
            projectile.touch(contact, moment);
            moment.events.drain(..).for_each(|event| each(key, event));
        }
    }

    /// Takes all away that are finished, without letting time pass.
    pub fn clean_up(&mut self) {
        self.all.retain(|_, projectile| !projectile.is_finished());
        let Self { all, flying, sticking } = self;
        flying.retain(|&key| all.contains_key(key));
        sticking.retain(|&key| all.contains_key(key));
    }

    /// A projectile, if it is still there.
    pub fn get(&self, key: ProjectileKey) -> Option<&Projectile> {
        self.all.get(key)
    }

    /// A projectile to change, if it is still there.
    pub fn get_mut(&mut self, key: ProjectileKey) -> Option<&mut Projectile> {
        self.all.get_mut(key)
    }

    /// All of them, in no order that means anything.
    pub fn iter(&self) -> Iter<'_, ProjectileKey, Projectile> {
        self.all.iter()
    }
}

impl<'a> IntoIterator for &'a Projectiles {
    type Item = (ProjectileKey, &'a Projectile);
    type IntoIter = Iter<'a, ProjectileKey, Projectile>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
