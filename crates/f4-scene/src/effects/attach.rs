//! On which bones the parts of a model sit.
//!
//! The root of a model for effects has texts named `AttachT` that say it, such as `NamedNode&Head`. Many models have
//! several parts, each with its own text.

use f4_core::name::Name;
use f4_formats::nif::{Block, Link, Nif};

/// How a part of a model is joined to somebody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Technique {
    /// It hangs on the bone with this name, or on the root if there is no such bone.
    Bone(Name),
    /// Each child of its root is joined as its own texts say, and sits exactly there.
    Parts,
    /// Its particles come from all over the hand.
    Hand,
    /// Its collision becomes a part of the world.
    Collision,
}

impl Technique {
    /// Reads a text. There is nothing if the game does not know it, or if it lacks the name of a bone.
    pub fn read(text: &str) -> Option<Self> {
        let (name, bone) = match text.split_once('&') {
            Some((name, bone)) if !bone.is_empty() => (name, Some(bone)),
            _ => (text, None),
        };
        match name.to_ascii_lowercase().as_str() {
            "namednode" => bone.map(|bone| Self::Bone(Name::new(bone))),
            "multitechnique" => Some(Self::Parts),
            "parrayonhand" => Some(Self::Hand),
            "havokgeometry" => Some(Self::Collision),
            _ => None,
        }
    }

    /// The text that a race has in place of this one, from the names of its keywords: `AtT_NamedNode&Head=NamedNode&Skull`
    /// puts on the skull what others have on the head. Spaces and brackets are spelled out in the first half.
    ///
    /// Nothing if the race has no such keyword.
    pub fn of_race<'a>(text: &str, mut keywords: impl Iterator<Item = &'a str>) -> Option<&'a str> {
        let mut start = String::from(PREFIX);
        for letter in text.chars() {
            match letter {
                ' ' => start.push_str("%SPC%"),
                '[' => start.push_str("%LBR%"),
                ']' => start.push_str("%RBR%"),
                letter => start.push(letter),
            }
        }
        keywords.find_map(|keyword| keyword.strip_prefix(&start)?.get(1..))
    }
}

/// How the keywords of races begin that are for this.
const PREFIX: &str = "AtT_";

/// Where a part of a model sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    /// The node of the model that goes there, with all that is below it.
    pub node: Link,
    /// The bone that it hangs on. Without one, it is the root of the body.
    pub bone: Option<Name>,
    /// Whether it gives up its own place for that of the bone. Otherwise, it keeps its distance.
    pub sits_exactly: bool,
}

/// What a body has with a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// A node, such as a bone.
    Node,
    /// Something that nothing can hang on.
    Shape,
    /// Nothing.
    Nothing,
}

/// Where all parts of a model sit on a body. Whatever belongs to no bone hangs on the root of the body.
///
/// `find` says what the body has with a name, and `race` gives the [text of a race](Technique::of_race) for one of the
/// model, if it has one.
pub fn seats(model: &Nif, find: impl Fn(&Name) -> Found, race: impl Fn(&str) -> Option<String>) -> Vec<Seat> {
    let Some(&root) = model.roots.first() else { return Vec::new() };
    let techniques = |node| {
        let texts = texts(model, node).unwrap_or_default().into_iter();
        texts.filter_map(|text| Technique::read(&race(&text).unwrap_or(text))).collect::<Vec<_>>()
    };
    let seat = |node, sits_exactly| {
        // The last one wins, as each takes the node from where the one before has put it.
        let bones = techniques(node).into_iter().filter_map(|technique| match technique {
            Technique::Bone(bone) => match find(&bone) {
                Found::Node => Some(Some(bone)),
                Found::Nothing => Some(None),
                Found::Shape => None,
            },
            Technique::Parts | Technique::Hand | Technique::Collision => None,
        });
        bones.last().map(|bone| Seat { node, bone, sits_exactly })
    };
    let mut seats = Vec::new();
    if techniques(root).contains(&Technique::Parts) && has_only_parts(model, root) {
        seats.extend(children(model, root).filter_map(|child| seat(child, true)));
    }
    // What is left of the model goes along, as its controllers still move the parts.
    seats.push(seat(root, false).unwrap_or(Seat { node: root, bone: None, sits_exactly: false }));
    seats
}

/// Whether all children of a node have texts of their own. Otherwise, they stay together.
fn has_only_parts(model: &Nif, node: Link) -> bool {
    texts(model, node).is_some_and(|texts| texts.len() == 1)
        && children(model, node).all(|child| texts(model, child).is_some())
}

fn children(model: &Nif, node: Link) -> impl Iterator<Item = Link> {
    let children = model.get(node).and_then(Block::node).map(|node| node.children.as_slice()).unwrap_or_default();
    children.iter().copied().filter(|&child| model.get(child).is_some())
}

/// The texts of a node that are for this, if it has any.
fn texts(model: &Nif, node: Link) -> Option<Vec<String>> {
    let object = &model.get(node)?.placed()?.object;
    object.extra_data.iter().find_map(|&link| match model.get(link)? {
        Block::NiStringsExtraData(data) if data.name.eq_ignore_ascii_case("AttachT") => {
            Some(data.texts.iter().map(|text| text.0.to_string()).collect())
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;
    use f4_formats::nif::object::{Node, Object, Placed, Text, TextListData};

    use super::*;

    #[test]
    fn texts_say_where_parts_go() {
        let bone = |name| Some(Technique::Bone(Name::new(name)));
        assert_eq!(Technique::read("NamedNode&COM [COM ]"), bone("COM [COM ]"));
        assert_eq!(Technique::read("namednode&C-ArmsTypeA1|0"), bone("C-ArmsTypeA1|0"));
        assert_eq!(Technique::read("MultiTechnique"), Some(Technique::Parts));
        for unknown in ["NamedNode", "NamedNode&", "Head", ""] {
            assert_eq!(Technique::read(unknown), None, "{unknown}");
        }
    }

    /// A node with a text.
    fn node(text: Option<usize>, children: &[usize]) -> Block {
        let object = Object {
            name: Name::new("Node"),
            extra_data: text.into_iter().map(|text| Link(Some(text))).collect(),
            controller: Link(None),
        };
        let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
        let children = children.iter().map(|&child| Link(Some(child))).collect();
        Block::NiNode(Box::new(Node { placed, children }))
    }

    fn text(text: &str) -> Block {
        let data = TextListData { name: Name::new("AttachT"), texts: vec![Text(text.into())] };
        Block::NiStringsExtraData(Box::new(data))
    }

    #[test]
    fn parts_go_to_their_bones_only_if_all_have_one() {
        let [parts, head, lost] = ["MultiTechnique", "NamedNode&Head", "NamedNode&Tail"].map(text);
        let blocks = vec![node(Some(3), &[1, 2]), node(Some(4), &[]), node(Some(5), &[]), parts, head, lost];
        let mut model = Nif { blocks, roots: vec![Link(Some(0))] };
        let find = |name: &Name| if *name == Name::new("Head") { Found::Node } else { Found::Nothing };
        let seat = |node, bone: Option<&str>, sits_exactly| Seat {
            node: Link(Some(node)),
            bone: bone.map(Name::new),
            sits_exactly,
        };
        let root = seat(0, None, false);
        let parts = [seat(1, Some("Head"), true), seat(2, None, true), root.clone()];
        assert_eq!(seats(&model, find, |_| None), parts);
        // A race that has its tail on its head.
        let race = |text: &str| (text == "NamedNode&Tail").then(|| "NamedNode&Head".to_owned());
        assert_eq!(seats(&model, find, race)[1], seat(2, Some("Head"), true));
        model.blocks[2] = node(None, &[]);
        assert_eq!(seats(&model, find, |_| None), [root]);
    }

    #[test]
    fn races_put_parts_elsewhere() {
        let keywords = ["ActorTypeGhoul", "AtT_NamedNode&Head%SPC%%LBR%H%RBR%=NamedNode&Skull"];
        let of_race = |text| Technique::of_race(text, keywords.into_iter());
        assert_eq!(of_race("NamedNode&Head [H]"), Some("NamedNode&Skull"));
        assert_eq!(of_race("NamedNode&Chest"), None);
    }
}
