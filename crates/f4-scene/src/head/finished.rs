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

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Header;
    use f4_forms::vitals::VitalSettings;

    use super::*;
    use crate::testing::{forms, record};

    const SPOUSE: u32 = 0x900;
    const CHILD: u32 = 0x901;
    const CHILDREN: u32 = 0x902;

    /// The one for the spouse, and the one for the keyword of children.
    fn plugin() -> Forms {
        let (spouse, children) = (SPOUSE.to_le_bytes(), CHILDREN.to_le_bytes());
        forms(&[
            record("DFOB", 0x910, 0, &[("EDID", b"PlayerSpouseFemale_DO\0"), ("DATA", &spouse)]),
            record("DFOB", 0x911, 0, &[("EDID", b"PlayerChildKeyword_DO\0"), ("DATA", &children)]),
            record("KYWD", CHILDREN, 0, &[]),
        ])
    }

    fn plugin_at(name: &str, slot: Slot, master: bool) -> Plugin {
        Plugin { name: name.into(), header: Header { master, ..Header::default() }, slot, masters: Vec::new() }
    }

    fn person(id: u32) -> Form<Person> {
        Form { id: FormId(id), ..Form::default() }
    }

    fn mesh_of(person: &Form<Person>, made_by: &Plugin, changed_by: &Plugin, takes_finished: bool) -> Option<String> {
        let source = Source { made_by, changed_by, creations: &["ccTest.esl"] };
        finished(person, source, &plugin(), &HeadSettings { takes_finished }).map(|head| head.mesh)
    }

    #[test]
    fn files_are_named_by_the_plugin_that_made_somebody() {
        let (game, add_on) =
            (plugin_at("Game.esm", Slot::Normal(0), true), plugin_at("DLCCOAST.esm", Slot::Normal(3), true));
        let creation = plugin_at("ccTest.esl", Slot::Small(1), true);
        let folder = r"Meshes\Actors\Character\FaceGenData\FaceGeom";
        let somebody = person(0x0012_abcd);
        assert_eq!(mesh_of(&somebody, &game, &game, true).unwrap(), format!(r"{folder}\Game.esm\0012ABCD.nif"));
        assert_eq!(mesh_of(&somebody, &game, &add_on, true).unwrap(), format!(r"{folder}\Game.esm\0012ABCD.nif"));
        let small = person(0xfe00_1801);
        assert_eq!(mesh_of(&small, &creation, &creation, true).unwrap(), format!(r"{folder}\ccTest.esl\00000801.nif"));
        let source = Source { made_by: &game, changed_by: &game, creations: &[] };
        let head = finished(&somebody, source, &plugin(), &HeadSettings::default()).unwrap();
        assert_eq!(head.face[1], r"Textures\Actors\Character\FaceCustomization\Game.esm\0012ABCD_msn.dds");
    }

    #[test]
    fn others_have_no_finished_head() {
        let game = plugin_at("Game.esm", Slot::Normal(0), true);
        let somebody = person(0x1234);
        assert!(mesh_of(&somebody, &game, &game, false).is_none());
        for plugin in [plugin_at("mod.esm", Slot::Normal(1), true), plugin_at("DLCCoast.esm", Slot::Normal(1), false)] {
            assert!(mesh_of(&somebody, &game, &plugin, true).is_none());
        }
        // The player, the spouse and the child.
        let mut child = person(CHILD);
        assert!(mesh_of(&child, &game, &game, true).is_some());
        child.data.keywords.0.push(Link::new(FormId(CHILDREN)));
        for person in [person(7), person(SPOUSE), child] {
            assert!(mesh_of(&person, &game, &game, true).is_none());
        }
    }

    #[test]
    fn circles_of_faces_end() {
        // Looks are the first bit of what comes from a template.
        let numbers: [u8; 20] = std::array::from_fn(|place| u8::from(place == 14));
        let face_of = |id: u32, of: u32| record("NPC_", id, 0, &[("ACBS", &numbers), ("TPLT", &of.to_le_bytes())]);
        let forms = forms(&[
            face_of(1, 2),
            face_of(2, 3),
            face_of(3, 4),
            record("NPC_", 4, 0, &[]),
            face_of(5, 6),
            face_of(6, 5),
        ]);
        let people = People::new(&forms, 1, VitalSettings::default());
        let owner = |id| face_owner(people.get(FormId(id)).unwrap(), &people).id.0;
        assert_eq!([1, 3, 4].map(owner), [4; 3]);
        // Which of these it is does not matter.
        assert!([5, 6].contains(&owner(5)));
    }
}
