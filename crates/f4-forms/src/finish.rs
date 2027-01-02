//! What the game does with forms when it has read all plugins: it looks for the forms that they link to.
//!
//! [`Link`]s stay numbers here, and one that leads nowhere gives nothing when it is followed. What is left are lists
//! that lose what does not exist, links whose type does not say all that the game wants, and values that depend on
//! other forms.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    keyword::{Keyword, KeywordKind},
    sound::Sound,
};

/// The types of what can be in the world or in an inventory, which the original calls bound objects.
pub const OBJECTS: [Tag; 38] = [
    Tag(*b"TXST"),
    Tag(*b"CMPO"),
    Tag(*b"SOUN"),
    Tag(*b"ASPC"),
    Tag(*b"SPEL"),
    Tag(*b"ENCH"),
    Tag(*b"SCRL"),
    Tag(*b"ACTI"),
    Tag(*b"TACT"),
    Tag(*b"ARMO"),
    Tag(*b"BOOK"),
    Tag(*b"CONT"),
    Tag(*b"DOOR"),
    Tag(*b"INGR"),
    Tag(*b"LIGH"),
    Tag(*b"MISC"),
    Tag(*b"STAT"),
    Tag(*b"SCOL"),
    Tag(*b"MSTT"),
    Tag(*b"GRAS"),
    Tag(*b"TREE"),
    Tag(*b"FLOR"),
    Tag(*b"FURN"),
    Tag(*b"WEAP"),
    Tag(*b"AMMO"),
    Tag(*b"NPC_"),
    Tag(*b"LVLN"),
    Tag(*b"KEYM"),
    Tag(*b"ALCH"),
    Tag(*b"IDLM"),
    Tag(*b"NOTE"),
    Tag(*b"PROJ"),
    Tag(*b"HAZD"),
    Tag(*b"SLGM"),
    Tag(*b"TERM"),
    Tag(*b"LVLI"),
    Tag(*b"LVSP"),
    Tag(*b"EXPL"),
];

impl Forms {
    /// Whether a link leads to a form of its type.
    pub(crate) fn has<T: FormType>(&self, link: Link<T>) -> bool {
        self.type_of(link.id) == Some(T::TAG)
    }

    /// Takes links out of a list that lead nowhere.
    pub(crate) fn keep<T: FormType>(&self, links: &mut Vec<Option<Link<T>>>) {
        links.retain(|link| link.is_some_and(|link| self.has(link)));
    }

    /// Takes links out of a list that lead to no form of these types.
    pub(crate) fn keep_types(&self, links: &mut Vec<Option<Link<Any>>>, types: &[Tag]) {
        links.retain(|link| link.is_some_and(|link| self.is_any(link.id, types)));
    }

    /// Takes a link away that leads to no form of these types.
    pub(crate) fn only(&self, link: &mut Option<Link<Any>>, types: &[Tag]) {
        *link = link.filter(|link| self.is_any(link.id, types));
    }

    fn is_any(&self, id: FormId, types: &[Tag]) -> bool {
        self.type_of(id).is_some_and(|tag| types.contains(&tag))
    }

    /// Lets a link lead to what is heard. A sound in the world stands for the one that it has.
    pub(crate) fn link_sound<T>(&self, link: &mut Option<Link<T>>) {
        *link = link
            .and_then(|link| {
                let placed = self.placed_sounds.get(link.id).map(|placed| placed.data.sound);
                placed.unwrap_or_else(|| Some(Link::<Sound>::new(link.id))).filter(|&sound| self.has(sound))
            })
            .map(|sound| Link::new(sound.id));
    }

    /// Takes a label away that does not exist or labels something else.
    pub(crate) fn link_label(&self, label: &mut Option<Link<Keyword>>, kind: KeywordKind) {
        *label = label.filter(|&label| self.get(label).is_some_and(|label| label.data.kind == kind));
    }

    /// The same for each label of a list, which stays as long as it is.
    pub(crate) fn link_labels(&self, labels: &mut [Option<Link<Keyword>>], kind: KeywordKind) {
        labels.iter_mut().for_each(|label| self.link_label(label, kind));
    }
}
