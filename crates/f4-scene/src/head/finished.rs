//! The finished heads in the archives, which the editor made.

use f4_core::{name::Name, settings::settings};
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    inheritance::People,
    load_order::{ADD_ONS, Plugin, Slot},
    person::Person,
};

settings! {
    /// How the game gets heads.
    pub struct HeadSettings {
        /// Whether it takes finished heads, if there are any.
        takes_finished: bool = Ini("bUseFaceGenPreprocessedHeads:General", true),
    }
}

/// Where the record of somebody is from.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The plugin that made it.
    pub made_by: &'a Plugin,
    /// The last one that changed it, or else the same.
    pub changed_by: &'a Plugin,
    /// The names of plugins that are creations.
    pub creations: &'a [&'a str],
}

/// The files of a finished head, in the `Data` folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedHead {
    /// The mesh with all parts, each with the name of its [`HeadPart`](f4_forms::head::HeadPart).
    pub mesh: String,
    /// The textures of the face: its color, where it faces, and how it shines.
    pub face: [String; 3],
}

/// Whose head somebody has: that of a template, or the own one.
pub fn face_owner<'p>(person: &'p Form<Person>, people: &'p People<'_>) -> &'p Form<Person> {
    /// No template has so many others above it. The original would never end if they were a circle.
    const MOST: usize = 64;
    let next = |person: &&'p Form<Person>| people.get(person.data.looks.face_of?.id);
    std::iter::successors(Some(person), next).take(MOST).last().unwrap_or(person)
}

/// The finished head of somebody, who must be the [owner of the face](face_owner). Nothing if the game makes the head.
///
/// The game's own plugins, add-ons and creations have finished heads, and the game does not look for those of others. It
/// also makes the heads that depend on the player. If the file of a finished head is missing, there is no head at all.
///
/// Whose looks changed in the running game has no finished head any more. This does not know about it.
pub fn finished(
    person: &Form<Person>,
    source: Source<'_>,
    forms: &Forms,
    settings: &HeadSettings,
) -> Option<FinishedHead> {
    let last = source.changed_by;
    let is_known = ADD_ONS.iter().chain(source.creations).any(|name| name.eq_ignore_ascii_case(&last.name));
    let is_official = last.header.master && (last.slot == Slot::Normal(0) || is_known);
    if !settings.takes_finished || !is_official || depends_on_player(person, forms) {
        return None;
    }
    let number = match source.made_by.slot {
        Slot::Normal(_) => person.id.0 & 0xff_ffff,
        Slot::Small(_) => person.id.0 & 0xfff,
    };
    let name = &source.made_by.name;
    let texture = |part| format!(r"Textures\Actors\Character\FaceCustomization\{name}\{number:08X}_{part}.dds");
    Some(FinishedHead {
        mesh: format!(r"Meshes\Actors\Character\FaceGenData\FaceGeom\{name}\{number:08X}.nif"),
        face: ["d", "msn", "s"].map(texture),
    })
}

/// Whether the head is that of the player, of the spouse, or of a child who looks like both.
fn depends_on_player(person: &Form<Person>, forms: &Forms) -> bool {
    const PLAYER: FormId = FormId(7);
    let object = |name| -> Option<Link<Any>> { forms.default_objects.get(forms.named(Name::new(name))?)?.data.form };
    let is_spouse = ["PlayerSpouseFemale_DO", "PlayerSpouseMale_DO"]
        .into_iter()
        .any(|name| object(name).is_some_and(|spouse| spouse.id == person.id));
    let is_child =
        object("PlayerChildKeyword_DO").is_some_and(|child| person.data.keywords.0.contains(&Link::new(child.id)));
    person.id == PLAYER || is_spouse || is_child
}
