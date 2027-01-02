//! Which plugins say something about a form.

/// The plugins that have a record of a form, in the order in which they were read.
///
/// `P` is what the caller knows plugins by, such as their place in the load order. This is how the game keeps them in
/// memory: as soon as a master says something, only masters are remembered of those before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sources<P>(Vec<P>);

impl<P> Default for Sources<P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<P: Copy + PartialEq> Sources<P> {
    /// Adds a plugin that was read after those that are here. `is_master` says which plugins others can build on.
    pub fn add(&mut self, plugin: P, is_master: impl Fn(P) -> bool) {
        if is_master(plugin) {
            self.0.retain(|&other| is_master(other));
        }
        if !self.0.contains(&plugin) {
            self.0.push(plugin);
        }
    }

    /// Forgets the last plugin, as if its record had not been read.
    pub fn remove_last(&mut self) {
        self.0.pop();
    }

    /// All of them.
    pub fn all(&self) -> &[P] {
        &self.0
    }

    /// The plugin whose record counts: the last one.
    pub fn last(&self) -> Option<P> {
        self.0.last().copied()
    }

    /// The last master among them.
    pub fn last_master(&self, is_master: impl Fn(P) -> bool) -> Option<P> {
        self.0.iter().rev().copied().find(|&plugin| is_master(plugin))
    }

    /// The first master among them.
    pub fn first_master(&self, is_master: impl Fn(P) -> bool) -> Option<P> {
        self.0.iter().copied().find(|&plugin| is_master(plugin))
    }
}

#[cfg(test)]
mod tests {
    use super::Sources;

    #[test]
    fn a_master_replaces_others() {
        let is_master = |plugin: u8| plugin < 10;
        let mut sources = Sources::default();
        for plugin in [1, 2, 20, 21, 20] {
            sources.add(plugin, is_master);
        }
        assert_eq!(sources.all(), [1, 2, 20, 21]);
        assert_eq!((sources.first_master(is_master), sources.last_master(is_master)), (Some(1), Some(2)));
        sources.add(3, is_master);
        assert_eq!(sources.all(), [1, 2, 3]);
        sources.remove_last();
        assert_eq!(sources.last(), Some(2));
    }
}
