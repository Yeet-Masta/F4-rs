//! Effects that end by themselves.

/// What kind of effect it is, as far as the lists care.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectKind {
    /// It belongs to nobody: particles, or the traces of a hit.
    Loose,
    /// It is on somebody or something, such as a glow or a model that goes with a spell.
    Attached,
    /// It is on something that a menu shows.
    InMenu,
}

/// What the lists have to know of effects, and what they ask of them.
pub trait Effects {
    /// Which effect.
    type Key: Copy + PartialEq;
    /// Which cell.
    type Cell: Copy + PartialEq;

    /// What kind it is of.
    fn kind(&self, effect: Self::Key) -> EffectKind;
    /// Lets time pass for it. Says whether it goes on.
    fn update(&mut self, effect: Self::Key, seconds: f32) -> bool;
    /// Takes it out of the scene.
    fn detach(&mut self, effect: Self::Key);
    /// Whether it makes way while another one shows, such as a glow for a second one on the same body.
    fn gives_way(&self, effect: Self::Key, other: Self::Key) -> bool;
    /// Hides it under another one. It can lie under several.
    fn cover(&mut self, effect: Self::Key);
    /// Takes one away of those that it lies under.
    fn uncover(&mut self, effect: Self::Key);
    /// The cell that it is in.
    fn cell(&self, effect: Self::Key) -> Option<Self::Cell>;
    /// Makes it forget its cell, which goes away. Says whether the effect goes with it.
    fn leave_cell(&mut self, effect: Self::Key) -> bool;
}

/// All effects that are there, by their [kind](EffectKind).
#[derive(Clone, Debug, PartialEq)]
pub struct EffectLists<K> {
    loose: Vec<K>,
    attached: Vec<K>,
    in_menu: Vec<K>,
}

impl<K> Default for EffectLists<K> {
    fn default() -> Self {
        Self { loose: Vec::new(), attached: Vec::new(), in_menu: Vec::new() }
    }
}

impl<K: Copy + PartialEq> EffectLists<K> {
    /// Those of a kind, in the order in which time passes for them.
    pub fn of_kind(&self, kind: EffectKind) -> &[K] {
        match kind {
            EffectKind::Loose => &self.loose,
            EffectKind::Attached => &self.attached,
            EffectKind::InMenu => &self.in_menu,
        }
    }

    fn of_kind_mut(&mut self, kind: EffectKind) -> &mut Vec<K> {
        match kind {
            EffectKind::Loose => &mut self.loose,
            EffectKind::Attached => &mut self.attached,
            EffectKind::InMenu => &mut self.in_menu,
        }
    }

    /// Adds an effect. What has to give way to it on the same body is covered. A menu only ever shows one.
    pub fn add(&mut self, effect: K, effects: &mut impl Effects<Key = K>) {
        let kind = effects.kind(effect);
        match kind {
            EffectKind::Loose => {}
            EffectKind::Attached => {
                for &other in &self.attached {
                    if effects.gives_way(other, effect) {
                        effects.cover(other);
                    }
                }
            }
            EffectKind::InMenu => self.in_menu.clear(),
        }
        self.of_kind_mut(kind).push(effect);
    }

    /// Takes an effect out of its list. What lay under it shows again.
    pub fn remove(&mut self, effect: K, effects: &mut impl Effects<Key = K>) {
        let kind = effects.kind(effect);
        let list = self.of_kind_mut(kind);
        let Some(place) = list.iter().position(|other| *other == effect) else { return };
        list.remove(place);
        if kind == EffectKind::Attached {
            self.uncover_for(effect, effects);
        }
    }

    /// Lets time pass for the effects of one kind. Those that are over are taken out of the scene, and the last one of
    /// the list takes the place of each.
    pub fn update(&mut self, kind: EffectKind, seconds: f32, effects: &mut impl Effects<Key = K>) {
        let mut place = 0;
        while let Some(&effect) = self.of_kind(kind).get(place) {
            if effects.update(effect, seconds) {
                place += 1;
            } else {
                effects.detach(effect);
                self.uncover_for(effect, effects);
                self.of_kind_mut(kind).swap_remove(place);
            }
        }
    }

    /// Lets the effects of a cell forget it, as it goes away, and takes those out of the lists that go with it. They
    /// are given back, and what lay under one of them is not uncovered.
    pub fn leave_cell<E: Effects<Key = K>>(&mut self, cell: E::Cell, effects: &mut E) -> Vec<K> {
        let mut gone = Vec::new();
        for list in [&mut self.loose, &mut self.attached] {
            let mut place = 0;
            while let Some(&effect) = list.get(place) {
                if effects.cell(effect) == Some(cell) && effects.leave_cell(effect) {
                    gone.push(list.swap_remove(place));
                } else {
                    place += 1;
                }
            }
        }
        gone
    }

    /// Takes all effects out of the scene, but for those in menus.
    pub fn clear(&mut self, effects: &mut impl Effects<Key = K>) {
        for effect in self.loose.drain(..).chain(self.attached.drain(..)) {
            effects.detach(effect);
        }
    }

    fn uncover_for(&self, effect: K, effects: &mut impl Effects<Key = K>) {
        for &other in &self.attached {
            if effects.gives_way(other, effect) {
                effects.uncover(other);
            }
        }
    }
}
