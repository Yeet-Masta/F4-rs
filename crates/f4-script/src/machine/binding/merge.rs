//! Which scripts a thing gets if both its own form and the one that it is made from have some.

use f4_core::name::Name;
use f4_forms::script::{Change, Property, Script};

/// The scripts that forms have for a thing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Given<'a> {
    /// Those of its own form.
    pub own: &'a [Script],
    /// Those of the form that it is made from, such as the door of a reference to one. Nothing if `own` belongs to no
    /// reference, and so changes nothing of another form.
    pub base: Option<&'a [Script]>,
}

/// What a script begins with.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Start {
    pub class: Name,
    /// What its properties begin with. Those that are [removed](Change::Removed) keep what the class says.
    pub properties: Vec<Property>,
}

impl Given<'_> {
    /// The scripts that the thing has in the end: its own, and then those of its base that it has not changed.
    ///
    /// The original takes them in the order of a hash table, which differs from one start of the game to the next.
    pub(super) fn merged(self) -> Vec<Start> {
        let Some(base) = self.base else {
            let scripts = self.own.iter().filter(|script| script.change != Change::Removed);
            return scripts.map(Start::new).collect();
        };
        let own: Vec<_> = self.own.iter().filter(|script| script.change != Change::Inherited).collect();
        let is_own = |script: &&Script| own.iter().any(|other| other.name == script.name);
        let unchanged = base.iter().filter(|script| !is_own(script) && script.change != Change::Removed);
        let mut starts = Vec::new();
        for &script in &own {
            match script.change {
                Change::New => starts.push(Start::changed(None, script)),
                Change::Edited => {
                    starts.push(Start::changed(base.iter().find(|other| other.name == script.name), script));
                }
                Change::Inherited | Change::Removed => {}
            }
        }
        starts.extend(unchanged.map(Start::new));
        starts
    }
}

impl Start {
    fn new(script: &Script) -> Self {
        Self { class: script.name, properties: script.properties.clone() }
    }

    /// The script of a reference, with what it does not change of the same script on its base.
    fn changed(base: Option<&Script>, own: &Script) -> Self {
        let mut properties = Vec::new();
        if let Some(base) = base {
            // Whatever they are there, they count as values here.
            properties.extend(base.properties.iter().map(|one| Property { change: Change::Inherited, ..one.clone() }));
        }
        for property in own.properties.iter().filter(|property| property.change != Change::Inherited) {
            match properties.iter_mut().find(|other| other.name == property.name) {
                Some(other) => *other = property.clone(),
                None => properties.push(property.clone()),
            }
        }
        Self { class: own.name, properties }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::script::{Change, Property, Script, Value};

    use super::{Given, Start};

    fn script(name: &str, change: Change, properties: &[(&str, Change, i32)]) -> Script {
        let property = |&(name, change, value): &(&str, Change, i32)| Property {
            name: Name::new(name),
            change,
            value: Value::Integer(value),
        };
        Script { name: Name::new(name), change, properties: properties.iter().map(property).collect() }
    }

    fn shown(starts: &[Start]) -> Vec<String> {
        let property = |one: &Property| match one.value {
            _ if one.change == Change::Removed => format!("-{}", one.name),
            Value::Integer(number) => format!("{}={number}", one.name),
            ref other => panic!("{other:?}"),
        };
        let start = |start: &Start| {
            format!("{}({})", start.class, start.properties.iter().map(property).collect::<Vec<_>>().join(" "))
        };
        starts.iter().map(start).collect()
    }

    #[test]
    fn a_reference_changes_what_its_base_says() {
        use Change::{Edited, Inherited, New, Removed};

        let base = [
            script("Lock", New, &[("Level", New, 1), ("Key", New, 2), ("Trap", New, 3)]),
            script("Light", New, &[("Color", New, 4)]),
            script("Alarm", New, &[]),
            script("Bell", New, &[("Tone", New, 5)]),
            script("Gone", Removed, &[]),
        ];
        let own = [
            script(
                "Lock",
                Edited,
                &[("Key", Edited, 7), ("Trap", Removed, 0), ("Level", Inherited, 9), ("New", New, 8)],
            ),
            script("Light", New, &[]),
            script("Alarm", Removed, &[]),
            script("Bell", Inherited, &[("Tone", Inherited, 6)]),
            script("Extra", Edited, &[("Size", Edited, 1)]),
        ];
        let merged = Given { own: &own, base: Some(&base) }.merged();
        assert_eq!(shown(&merged), ["Lock(Level=1 Key=7 -Trap New=8)", "Light()", "Extra(Size=1)", "Bell(Tone=5)"]);
        // The same scripts on a form that is no reference.
        let alone = Given { own: &own, base: None }.merged();
        assert_eq!(shown(&alone), ["Lock(Key=7 -Trap Level=9 New=8)", "Light()", "Bell(Tone=6)", "Extra(Size=1)"]);
    }
}
