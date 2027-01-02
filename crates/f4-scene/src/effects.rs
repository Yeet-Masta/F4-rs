//! What one sees of magic and other effects: models and glows that stick to somebody, and what ends by itself.
//!
//! - [`lead`]: what makes an effect says what it shows, on whom and for how long
//! - [`model`] and [`cover`]: a model or a glow on somebody, from its first moment to its last
//! - [`attach`]: on which bones the parts of a model sit
//! - [`weapon`]: magic and blood on weapons
//! - [`burst`]: sparks and smoke, [`pieces`] that fall off, meshes that bend with the [`ground`], and rain that is
//!   [`falling`] because a script says so
//! - [`saved`]: what a save has of all of them
//!
//! [`Effects`] has all that stick to somebody. Nothing here loads, moves or draws a mesh: effects say what has to be
//! done, and whoever has the meshes does it, with the help of [`draw`].

pub mod attach;
pub mod burst;
pub mod cover;
pub mod draw;
pub mod falling;
pub mod ground;
pub mod lead;
pub mod model;
pub mod pieces;
pub mod saved;
pub mod weapon;

mod saving;
mod state;

use f4_forms::{Link, effect::ArtObject, shader::EffectShader};

use self::{cover::Cover, model::Model};
pub use self::{
    saving::Names,
    state::{Clock, Target},
};

/// The number of an effect, by which others find it. Saves have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Number(pub u32);

/// Gives each effect a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// The next one.
    pub next: Number,
}

impl Default for Numbers {
    fn default() -> Self {
        Self { next: Number(1) }
    }
}

impl Numbers {
    /// A number that no effect has, unless there were four billion since.
    pub fn take(&mut self) -> Number {
        let number = self.next;
        // The last one stands for none.
        self.next = Number(number.0.checked_add(1).filter(|&next| next != u32::MAX).unwrap_or(1));
        number
    }
}

/// An effect on somebody. `K` names them, and `N` a node of their model.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect<K, N> {
    /// A model.
    Model(Model<K>),
    /// A glow.
    Cover(Cover<K, N>),
}

impl<K: Copy + PartialEq, N: Copy + PartialEq> Effect<K, N> {
    /// Whom it is on.
    pub fn target(&self) -> Option<K> {
        match self {
            Self::Model(model) => model.target,
            Self::Cover(cover) => cover.target,
        }
    }

    /// Its lead is over, so it ends as soon as it has faded.
    pub fn release(&mut self) {
        match self {
            Self::Model(model) => {
                model.lead = None;
                model.clock.is_over = true;
            }
            Self::Cover(cover) => cover.release(),
        }
    }

    /// Ends as if its time was over.
    fn finish(&mut self) {
        match self {
            Self::Model(model) => model.clock.is_over = true,
            Self::Cover(cover) => cover.finish(),
        }
    }

    /// Whether it goes with its cell.
    fn ends_with_cell(&self) -> bool {
        let lead = match self {
            Self::Model(model) => &model.lead,
            Self::Cover(cover) => &cover.lead,
        };
        lead.as_ref().is_none_or(|lead| lead.ends_with_cell)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry<K, N, C> {
    number: Number,
    /// The cell of its target at the last look.
    cell: Option<C>,
    effect: Effect<K, N>,
}

/// What the effects need to know about those that they are on.
pub trait People<K> {
    /// Whether one sees [several glows](cover::can_have_several) at once on them.
    fn can_have_several(&self, who: K) -> bool;

    /// The record of a glow.
    fn shader(&self, shader: Link<EffectShader>) -> &EffectShader;
}

/// All effects that stick to somebody. `C` names a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Effects<K, N, C> {
    /// In the order in which they began.
    sticking: Vec<Entry<K, N, C>>,
    /// The one on a model that a menu shows. It has no cell.
    in_menu: Option<Entry<K, N, C>>,
}

impl<K, N, C> Default for Effects<K, N, C> {
    fn default() -> Self {
        Self { sticking: Vec::new(), in_menu: None }
    }
}

impl<K: Copy + PartialEq, N: Copy + PartialEq, C: Copy + PartialEq> Effects<K, N, C> {
    /// Adds an effect on somebody in a cell. Of several glows on one person, only the last one is seen. As in the
    /// original, one that still waits for its textures is not covered, and takes the place of the last one once it begins.
    pub fn add(&mut self, number: Number, effect: Effect<K, N>, cell: Option<C>, people: &impl People<K>) {
        for cover in covered(&mut self.sticking, &effect, people) {
            cover.cover();
        }
        self.sticking.push(Entry { number, cell, effect });
    }

    /// Shows a glow on the model in a menu, and gives the one that was there, as there is only one at a time.
    pub fn show_in_menu(&mut self, number: Number, mut cover: Cover<K, N>) -> Option<Effect<K, N>> {
        cover.flags |= cover::Flags::IN_MENU;
        let entry = Entry { number, cell: None, effect: Effect::Cover(cover) };
        self.in_menu.replace(entry).map(|entry| entry.effect)
    }

    /// The menu is closed, and the effect in it is gone.
    pub fn close_menu(&mut self) -> Option<Effect<K, N>> {
        self.in_menu.take().map(|entry| entry.effect)
    }

    /// Lets time go on for the effects in the world. `update` does so for one, says in which cell it is now, and whether
    /// it is still there. Those that are gone come back, so that they can be taken off.
    ///
    /// If a glow is gone that covered others, these are seen again.
    pub fn update(
        &mut self,
        people: &impl People<K>,
        mut update: impl FnMut(Number, &mut Effect<K, N>, &mut Option<C>) -> bool,
    ) -> Vec<(Number, Effect<K, N>)> {
        let mut gone = Vec::new();
        let mut place = 0;
        while let Some(entry) = self.sticking.get_mut(place) {
            if update(entry.number, &mut entry.effect, &mut entry.cell) {
                place += 1;
            } else {
                // In this order, as those before it have had their step, and those behind it have not.
                let Entry { number, effect, .. } = self.sticking.remove(place);
                uncover(&mut self.sticking, &effect, people);
                gone.push((number, effect));
            }
        }
        gone
    }

    /// Lets time go on for the effect in a menu, as [`update`](Self::update) does for others.
    pub fn update_in_menu(
        &mut self,
        update: impl FnOnce(Number, &mut Effect<K, N>) -> bool,
    ) -> Option<(Number, Effect<K, N>)> {
        self.in_menu.take_if(|entry| !update(entry.number, &mut entry.effect)).map(|entry| (entry.number, entry.effect))
    }

    /// Takes an effect away at once.
    pub fn remove(&mut self, number: Number, people: &impl People<K>) -> Option<Effect<K, N>> {
        let place = self.sticking.iter().position(|entry| entry.number == number)?;
        let effect = self.sticking.remove(place).effect;
        uncover(&mut self.sticking, &effect, people);
        Some(effect)
    }

    /// A cell is unloaded. Gives the effects that go with it. Others forget the cell, and go on.
    ///
    /// As in the original, glows that they covered stay covered.
    pub fn leave_cell(&mut self, cell: C) -> Vec<(Number, Effect<K, N>)> {
        let gone = self.sticking.extract_if(.., |entry| {
            let is_there = entry.cell.take_if(|other| *other == cell).is_some();
            is_there && entry.effect.ends_with_cell()
        });
        gone.map(|entry| (entry.number, entry.effect)).collect()
    }

    /// Ends all glows of a kind on somebody, as scripts can ask for.
    pub fn finish_shader(&mut self, who: K, shader: Link<EffectShader>) {
        self.finish(who, |effect| matches!(effect, Effect::Cover(cover) if cover.shader == shader));
    }

    /// Ends all models of a kind on somebody, as scripts can ask for.
    pub fn finish_art(&mut self, who: K, art: Link<ArtObject>) {
        self.finish(who, |effect| matches!(effect, Effect::Model(model) if model.art == Some(art)));
    }

    fn finish(&mut self, who: K, is_meant: impl Fn(&Effect<K, N>) -> bool) {
        let meant = self.iter_mut().filter(|effect| effect.target() == Some(who) && is_meant(effect));
        meant.for_each(Effect::finish);
    }

    /// The shapes of somebody have changed, such as after they put something on. All glows on them start on all shapes.
    pub fn restart(&mut self, who: K) {
        for effect in self.iter_mut().filter(|effect| effect.target() == Some(who)) {
            if let Effect::Cover(cover) = effect {
                cover.flags |= cover::Flags::RESTARTS;
            }
        }
    }

    /// The first model of a kind on somebody, such as that of a piece of armor.
    pub fn find_art(&self, who: K, art: Link<ArtObject>) -> Option<Number> {
        let is_meant = |model: &Model<K>| model.target == Some(who) && model.art == Some(art);
        let found = self.sticking.iter().find(|entry| matches!(&entry.effect, Effect::Model(model) if is_meant(model)));
        found.map(|entry| entry.number)
    }

    /// An effect in the world.
    pub fn get(&self, number: Number) -> Option<&Effect<K, N>> {
        self.sticking.iter().find(|entry| entry.number == number).map(|entry| &entry.effect)
    }

    /// An effect in the world, to change it.
    pub fn get_mut(&mut self, number: Number) -> Option<&mut Effect<K, N>> {
        self.sticking.iter_mut().find(|entry| entry.number == number).map(|entry| &mut entry.effect)
    }

    /// All effects in the world, in the order in which they began.
    pub fn iter(&self) -> impl Iterator<Item = (Number, &Effect<K, N>)> {
        self.sticking.iter().map(|entry| (entry.number, &entry.effect))
    }

    /// All effects in the world, to change them.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Effect<K, N>> {
        self.sticking.iter_mut().map(|entry| &mut entry.effect)
    }
}

/// All glows that cannot be seen because of an effect.
fn covered<'a, K: Copy + PartialEq, N: Copy + PartialEq, C>(
    entries: &'a mut [Entry<K, N, C>],
    by: &'a Effect<K, N>,
    people: &impl People<K>,
) -> impl Iterator<Item = &'a mut Cover<K, N>> {
    let by = match by {
        Effect::Cover(cover) => Some(cover),
        Effect::Model(_) => None,
    };
    let by = by.filter(|by| !by.target.is_some_and(|who| people.can_have_several(who)));
    let by = by.map(|by| (by, people.shader(by.shader)));
    let by = by.filter(|(_, shader)| cover::shows_glow(shader)).map(|(by, _)| by);
    entries.iter_mut().filter_map(move |entry| match &mut entry.effect {
        Effect::Cover(cover) => by.is_some_and(|by| cover.is_covered_by(by)).then_some(cover),
        Effect::Model(_) => None,
    })
}

fn uncover<K: Copy + PartialEq, N: Copy + PartialEq, C>(
    entries: &mut [Entry<K, N, C>],
    gone: &Effect<K, N>,
    people: &impl People<K>,
) {
    for cover in covered(entries, gone, people) {
        cover.uncover(people.shader(cover.shader));
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;
    use crate::effects::lead::Lead;

    /// People of a race on which one sees one glow at a time, but for `b`.
    struct Two(EffectShader);

    impl People<char> for Two {
        fn can_have_several(&self, who: char) -> bool {
            who == 'b'
        }

        fn shader(&self, _: Link<EffectShader>) -> &EffectShader {
            &self.0
        }
    }

    #[test]
    fn the_last_glow_wins() {
        let people = Two(EffectShader::default());
        let mut effects = Effects::<char, u8, u8>::default();
        let mut numbers = Numbers::default();
        let mut add = |effects: &mut Effects<_, _, _>, who| {
            let lead = Lead::own(Some(who), None, false);
            let mut cover = Cover::new(lead, (Link::new(FormId(1)), &people.0), None);
            cover.flags |= cover::Flags::STARTED;
            let number = numbers.take();
            effects.add(number, Effect::Cover(cover), Some(1), &people);
            number
        };
        let covered = |effects: &Effects<_, _, _>| {
            let count = |effect: &Effect<char, u8>| match effect {
                Effect::Cover(cover) => cover.glow.times().covered_by,
                Effect::Model(_) => 0,
            };
            effects.iter().map(|(_, effect)| count(effect)).collect::<Vec<_>>()
        };
        let [_, second, third, ..] = ['a', 'a', 'a', 'b', 'b'].map(|who| add(&mut effects, who));
        assert_eq!(covered(&effects), [2, 1, 0, 0, 0]);
        assert!(effects.remove(third, &people).is_some());
        assert_eq!(covered(&effects), [1, 0, 0, 0]);
        // The second one has to be put on the shapes again.
        let Some(Effect::Cover(cover)) = effects.get(second) else { panic!("it is gone") };
        assert!(cover.flags.contains(cover::Flags::RESTARTS));
        // None of them goes with its cell, as they lead themselves.
        assert!(effects.leave_cell(1).is_empty());
        let gone = effects.update(&people, |_, effect, _| effect.target() != Some('b'));
        assert_eq!((gone.len(), effects.iter().count()), (2, 2));
    }

    #[test]
    fn numbers_start_again() {
        let mut numbers = Numbers { next: Number(u32::MAX - 1) };
        assert_eq!([numbers.take(), numbers.take()], [Number(u32::MAX - 1), Number(1)]);
    }
}
