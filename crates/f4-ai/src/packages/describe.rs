//! What packages are about, as text for the console and for logs.
//!
//! The texts are those of the original, which has them for its editor. Names of forms are those that the editor shows.
//! Where the game does not know them, they are empty.

use f4_core::name::Name;
use f4_forms::{
    Any, FormId, Link,
    package::{Input, InputName, Package, PackagePlace, PackageTarget, PlaceChoice, TargetChoice, TopicChoice},
    quest::Quest,
};
use f4_world::ReferenceKey;

use super::{inputs::Value, places::Area, rules::kind::Kind, targets::found::FoundObjects};

/// Who knows the names of things.
pub trait Names {
    /// The name of a form in the editor, which can be empty, or nothing if there is no such form.
    fn form(&self, form: FormId) -> Option<Name>;

    /// What a reference in a package is called, if it is there.
    fn reference(&self, reference: FormId) -> Option<Whereabouts>;

    /// The number of a reference and its name in the editor, if it is still there.
    fn found(&self, reference: ReferenceKey) -> Option<(FormId, Name)>;

    /// The name of an alias of a quest, if it has one with this number.
    fn alias(&self, quest: Link<Quest>, number: u32) -> Option<Name>;

    /// What the editor calls an occasion for which people have lines, by its four letters.
    fn occasion(&self, letters: [u8; 4]) -> Option<&str>;
}

/// A reference and where it is, by their names in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whereabouts {
    /// The name of the reference.
    pub name: Name,
    /// The name of the cell that it is in.
    pub cell: Option<Name>,
}

/// Describes parts of packages.
#[derive(Clone, Copy, Debug)]
pub struct Describer<'a, N> {
    names: &'a N,
    /// The package that the parts belong to. Without one, aliases and other inputs have no names.
    package: Option<&'a Package>,
    /// The names of its inputs, which the package has from its template.
    input_names: &'a [InputName],
}

const NOTHING: &str = "(none)";

/// What the original calls the kinds of objects that packages look for.
const OBJECT_KINDS: [&str; 36] = [
    " NONE",
    "Activators",
    "Armor",
    "Books",
    "Containers",
    "Doors",
    "Ingredients",
    "Lights",
    "Miscellaneous",
    "Flora",
    "Furniture",
    "Weapons: Any",
    "Ammo",
    "Keys",
    "Alchemy",
    "Food",
    "Clothing",
    "All: Wearable",
    "Weapons: NONE",
    "Weapons: Melee",
    "Weapons: Ranged",
    "Spells: Any",
    "Spells: Range Target",
    "Spells: Range Touch",
    "Spells: Range Self",
    "Actors: Any",
    "Furniture: Beds",
    "Furniture: Chairs",
    "Shouts",
    "Headtrack Markers",
    "Find",
    "Follow",
    "Escort",
    "Eat",
    "Sleep",
    "Wander",
];

/// What the original calls that which a package is about that interrupts others.
const SUBJECTS: [&str; 8] = [
    "Spectator: Threat Ref",
    "ObserveDead: Dead Ref",
    "GuardWarn: Guarded Ref",
    "GuardWarn: Trespasser Ref",
    "Combat: Target Ref",
    "Command Travel: Destination",
    "Command Activate: Target Ref",
    "Workstation Left",
];

/// What a table says about a number, if it is one of it.
fn entry<'t>(table: &[&'t str], number: u32) -> &'t str {
    usize::try_from(number).ok().and_then(|number| table.get(number)).copied().unwrap_or("<unknown>")
}

impl<'a, N: Names> Describer<'a, N> {
    /// Describes parts of a package, whose inputs have these names.
    pub fn new(names: &'a N, package: Option<&'a Package>, input_names: &'a [InputName]) -> Self {
        Self { names, package, input_names }
    }

    /// An input of the record.
    pub fn input(&self, input: &Input) -> String {
        self.value(&Value::from(&input.value))
    }

    /// The value that an input has for somebody now.
    pub fn value(&self, value: &Value) -> String {
        match value {
            Value::Bool(yes) => if *yes { "True" } else { "False" }.into(),
            Value::Int(number) => number.to_string(),
            Value::Float(number) => format!("{number:.6}"),
            Value::Place(place) => self.place(place),
            Value::Area(area) => format!("Wrapped location: {}", kind_of(area)),
            Value::Reference(target) | Value::Target(target) => self.target(target),
            Value::Topic(topic) => self.topic(*topic),
            Value::Objects(objects) => self.objects(objects),
        }
    }

    /// The name of an input, for people who make packages.
    pub fn input_name(&self, number: u8) -> &'a str {
        let input = self.input_names.iter().find(|input| input.input == number);
        input.map_or("<unknown>", |input| input.name.as_deref().unwrap_or_default())
    }

    /// A place. Some have no text.
    pub fn place(&self, place: &PackagePlace) -> String {
        let &PackagePlace { at, radius, place_in_collection } = place;
        match at {
            PlaceChoice::Reference(link) => {
                let (name, cell) = self.whereabouts(link);
                format!("'{name}' in '{cell}' radius {radius}")
            }
            PlaceChoice::Cell(link) => {
                format!("In cell '{}'", link.map_or_else(|| Name::new(NOTHING), |link| self.name(link.id)))
            }
            PlaceChoice::Here => format!("Near package start location, radius {radius}"),
            PlaceChoice::Start => format!("Near editor location, radius {radius}"),
            PlaceChoice::StartCell => "Entire editor-location cell.".into(),
            PlaceChoice::Object(_) | PlaceChoice::Kind(_) | PlaceChoice::Nowhere => String::new(),
            PlaceChoice::Linked(keyword) => {
                let keyword = keyword.map(|keyword| format!(", keyword {}", self.name(keyword.id)));
                format!("Near linked reference, radius {radius}{}", keyword.unwrap_or_default())
            }
            PlaceChoice::First => format!("At package location, radius {radius}"),
            PlaceChoice::Alias(alias) | PlaceChoice::PlaceAlias(alias) => {
                format!("Alias: {}, radius {radius}", self.alias(alias))
            }
            PlaceChoice::Aliases(alias) => {
                format!("Alias: {} [item #{place_in_collection}], radius {radius}", self.alias(alias))
            }
            // As in the original, which goes on here after it has written what the package is about.
            PlaceChoice::Interrupt(subject) => self.place_of_input(subject as u8, radius),
            PlaceChoice::Input(number) => self.place_of_input(number, radius),
            PlaceChoice::Myself => format!("Near Self, radius {radius}"),
        }
    }

    fn place_of_input(&self, number: u8, radius: u32) -> String {
        let has_inputs = self
            .package
            .is_some_and(|package| matches!(Kind::from_number(package.kind), Some(Kind::Custom | Kind::Template)));
        format!("Target: {}, radius {radius}", if has_inputs { self.input_name(number) } else { "<Target>" })
    }

    /// Somebody or something.
    pub fn target(&self, target: &PackageTarget) -> String {
        let &PackageTarget { who, value } = target;
        let keyword = |what: &str, keyword: Option<Link<Any>>| {
            let keyword = keyword.map(|keyword| format!(": {}", self.name(keyword.id)));
            format!("{what}{}", keyword.unwrap_or_default())
        };
        match who {
            TargetChoice::Reference(link) => {
                let distance = if value > 0 { format!("{value} units from ") } else { String::new() };
                let (name, cell) = self.whereabouts(link);
                format!("{distance}'{name}' in '{cell}'")
            }
            TargetChoice::Object(None) => "(no object)".into(),
            TargetChoice::Object(Some(link)) => {
                let count = if value > 0 { format!("{value} x ") } else { String::new() };
                format!("{count}{} ({:08X})", self.name(link.id), link.id.0)
            }
            TargetChoice::Kind(kind) => {
                let price = if value > 0 && kind != 0 { format!(" of value {value}") } else { String::new() };
                format!("{}{price}", entry(&OBJECT_KINDS, kind))
            }
            TargetChoice::Linked(label) => keyword("Linked Reference", label),
            TargetChoice::Keyword(label) => keyword("Keyword", label),
            TargetChoice::Alias(alias) => format!("Alias: {}", self.alias(alias)),
            TargetChoice::Aliases(alias) => format!("Alias: {} [item #{value}]", self.alias(alias)),
            TargetChoice::Interrupt(subject) => entry(&SUBJECTS, subject).into(),
            TargetChoice::Myself => "Self".into(),
            TargetChoice::Nobody => String::new(),
        }
    }

    /// What people say.
    pub fn topic(&self, topic: TopicChoice) -> String {
        match topic {
            TopicChoice::Topic(link) => {
                let name = link.and_then(|link| self.names.form(link.id));
                name.map_or_else(|| "NONE".into(), |name| name.to_string())
            }
            TopicChoice::Occasion(letters) => format!("({})", self.names.occasion(letters).unwrap_or_default()),
        }
    }

    /// The name of a form in the editor.
    fn name(&self, form: FormId) -> Name {
        self.names.form(form).unwrap_or_else(|| Name::new(""))
    }

    fn objects(&self, found: &FoundObjects) -> String {
        let mut text = format!("radius {:.3}", found.radius());
        if found.objects().is_empty() {
            text += "[Empty]";
        }
        let mut sign = ':';
        for (id, name) in found.objects().iter().filter_map(|object| self.names.found(object.reference)) {
            text += &format!("{sign} {name}({:08X})", id.0);
            sign = ',';
        }
        text
    }

    fn whereabouts(&self, link: Option<Link<Any>>) -> (Name, Name) {
        let found = link.and_then(|link| self.names.reference(link.id));
        let nothing = Name::new(NOTHING);
        found.map_or((nothing, nothing), |found| (found.name, found.cell.unwrap_or(nothing)))
    }

    fn alias(&self, number: u32) -> Name {
        let Some(quest) = self.package.and_then(|package| package.quest) else {
            return Name::new("<error! non-quest pkg>");
        };
        self.names.alias(quest, number).unwrap_or_else(|| Name::new("<NONE>"))
    }
}

/// The name of the class that the original has for a kind of area.
fn kind_of(area: &Area) -> &'static str {
    match area {
        Area::Around(_) => "LocRef",
        Area::Fixed(_) => "LocPt",
        Area::Cell { .. } => "LocCell",
        Area::Trigger(_) => "Prim",
    }
}
