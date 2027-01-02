//! What the movie can call, by the names that it has for it.

use super::Group;
use crate::movie::Value;

/// A function that the movie can call.
pub struct Function {
    pub name: &'static str,
    /// What it has to be called with, or else nothing happens. `None` is anything at all.
    arguments: Option<&'static [Kind]>,
    owner: Owner,
}

/// Who does what a function is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Menu,
    Part(Group),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Any,
    Bool,
    /// A number of any kind. Players need not tell whole ones from others, as ActionScript does.
    Number,
    Text,
    List,
}

impl Kind {
    fn fits(self, value: &Value) -> bool {
        match self {
            Self::Any => true,
            Self::Bool => matches!(value, Value::Bool(_)),
            Self::Number => matches!(value, Value::Integer(_) | Value::Unsigned(_) | Value::Number(_)),
            Self::Text => matches!(value, Value::Text(_)),
            Self::List => matches!(value, Value::Object(_)),
        }
    }
}

macro_rules! functions {
    ($($name:literal $(($($kind:ident),*))? => $owner:expr;)*) => {
        &[$(Function { name: $name, arguments: functions!(@arguments $(($($kind),*))?), owner: $owner },)*]
    };
    (@arguments) => { None };
    (@arguments ($($kind:ident),*)) => { Some(&[$(Kind::$kind),*]) };
}

const MENU: Owner = Owner::Menu;
const STATS: Owner = Owner::Part(Group::Stats);
const ITEMS: Owner = Owner::Part(Group::Inventory);
const QUESTS: Owner = Owner::Part(Group::Quests);
const MAP: Owner = Owner::Part(Group::Map);
const RADIO: Owner = Owner::Part(Group::Radio);

/// All functions, in the order in which the movie gets them.
pub const ALL: &[Function] = functions! {
    "PlaySound"(Text) => MENU;
    "PlaySmallTransition" => MENU;
    "PopulatePipboyInfoObj"(Any) => MENU;
    "onNewPage"(Number) => MENU;
    "onNewTab"(Number) => MENU;
    "toggleMovementToDirectional"(Bool) => MENU;
    "UseStimpak" => STATS;
    "UseRadaway" => STATS;
    "ShowPerksMenu" => MENU;
    "PlayPerkSound"(Number) => STATS;
    "StopPerkSound" => STATS;
    "onPerksTabOpen" => MENU;
    "onPerksTabClose" => MENU;
    "SelectItem"(Number) => ITEMS;
    "onInvItemSelection"(Number, List, List, Any) => ITEMS;
    "updateItem3D"(Number) => ITEMS;
    "SetQuickkey"(Number, Number) => ITEMS;
    "ItemDrop"(Number, Number) => ITEMS;
    "SortItemList"(Any) => ITEMS;
    "ExamineItem"(Number) => ITEMS;
    "onComponentViewToggle"(Bool) => ITEMS;
    "ToggleComponentFavorite"(Number) => ITEMS;
    "onShowHotKeys"(Bool) => MENU;
    "onQuestSelection"(List, Any, Any) => QUESTS;
    "SetQuestActive"(Any) => QUESTS;
    "ShowQuestOnMap"(Number) => MAP;
    "ShowWorkshopOnMap"(Number) => MAP;
    "RegisterMap"(Any) => MAP;
    "UnregisterMap" => MAP;
    "FastTravel"(Number) => MAP;
    "HasSetPlayerMarkerRequest" => MAP;
    "SetPlayerMarker"(Number, Number) => MAP;
    "ClearPlayerMarker" => MAP;
    "onSwitchBetweenWorldLocalMap" => MENU;
    "CenterMarkerRequest"(Bool) => MAP;
    "onModalOpen"(Bool) => MENU;
    "CheckHardcoreModeFastTravel" => MAP;
    "RefreshMapMarkers" => MAP;
    "ToggleRadioStationActiveStatus"(Any) => RADIO;
};

/// Who does what the movie wants, if there is such a function and it is called as it has to be.
pub fn find(name: &str, arguments: &[Value]) -> Option<Owner> {
    let function = ALL.iter().find(|function| function.name == name)?;
    let fits = function.arguments.is_none_or(|kinds| {
        kinds.len() == arguments.len() && kinds.iter().zip(arguments).all(|(kind, argument)| kind.fits(argument))
    });
    fits.then_some(function.owner)
}

#[cfg(test)]
mod tests {
    use super::{ALL, Group, Owner, find};
    use crate::movie::{Object, Value};

    #[test]
    fn a_function_needs_the_right_arguments() {
        let list = || Value::from(Object::new(1));
        assert_eq!(find("onNewPage", &[2_u32.into()]), Some(Owner::Menu));
        assert_eq!(find("onNewPage", &["2".into()]), None);
        assert_eq!(find("onNewPage", &[]), None);
        assert_eq!(find("ItemDrop", &[1.into(), 2_u32.into()]), Some(Owner::Part(Group::Inventory)));
        assert_eq!(
            find("onInvItemSelection", &[1.into(), list(), list(), Value::Null]),
            Some(Owner::Part(Group::Inventory))
        );
        assert_eq!(find("onInvItemSelection", &[1.into(), list(), Value::Null, list()]), None);
        assert_eq!(find("UseStimpak", &[Value::Null, list()]), Some(Owner::Part(Group::Stats)));
        assert_eq!(find("usestimpak", &[]), None);
    }

    #[test]
    fn each_name_is_there_once() {
        let mut names: Vec<_> = ALL.iter().map(|function| function.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }
}
