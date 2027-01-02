//! How the movie gets lines, cards and components out of the tree.

use std::sync::LazyLock;

use f4_core::name::Name;

use super::{NO_FAVORITE, TABS, card::AMMUNITION, line::Line, names};
use crate::{
    items::shown::Pages,
    movie::{Movie, Nobody, Object, Value},
    objects,
    pipboy::data::{Group, Tree},
};

/// How many keys there are for favorites.
const KEYS: usize = 12;

/// Hands all lines and components to the movie.
pub(super) fn show(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
    let mut favorites = vec![Value::Undefined; KEYS];
    let mut lines = Vec::new();
    for line in Line::all(tree) {
        lines.push(create(movie, line_members(&line)));
        let key = line.any(*names::FAVORITE_KEY).map_or(-1, |key| Value::from(key).integer());
        if let Some(favorite) = usize::try_from(key).ok().and_then(|key| favorites.get_mut(key)) {
            *favorite = create(movie, favorite_members(&line));
        }
    }
    refill(movie, info, "InvItems", &lines);
    refill(movie, info, "FavoritesList", &favorites);

    let group = Line::new(tree, tree.group(Group::Inventory));
    let components: Vec<_> = group.parts(*names::COMPONENTS_OF_ALL).collect();
    let components: Vec<_> = components.iter().map(|component| show_component(component, movie)).collect();
    refill(movie, info, "InvComponents", &components);
    for (name, value) in [
        ("UnderwearType", *names::UNDERWEAR),
        ("HolotapePlaying", *names::PLAYS_HOLOTAPE),
        ("SortMode", *names::SORT_BY),
    ] {
        movie.set_member(info, name, get(&group, value));
    }
}

/// Tells the movie how the list is sorted now.
pub(super) fn show_sorting(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
    let group = Line::new(tree, tree.group(Group::Inventory));
    movie.set_member(info, "SortMode", get(&group, *names::SORT_BY));
}

/// Tells the movie which things belong to a tab, and which line was chosen last on each.
pub(super) fn show_tab(tab: Pages, chosen: [i32; TABS.len()], info: &Object, movie: &mut dyn Movie) {
    movie.set_member(info, "InvFilter", tab.bits().cast_signed().into());
    refill(movie, info, "InvSelectedItems", &chosen.map(Value::from));
}

/// Writes the card of a line into a list of the movie. Without a line, it is empty.
pub(super) fn show_card(line: Option<Line<'_>>, list: &Object, movie: &mut dyn Movie) {
    const COMPONENT: &[(&str, &LazyLock<Name>)] =
        &[("text", &names::TEXT), ("count", &names::COUNT), ("taggedForSearch", &names::IS_TAGGED)];

    let mut rows = Vec::new();
    if let Some(line) = line.filter(|line| line.has(*names::COMPONENTS)) {
        let parts: Vec<_> = line.parts(*names::COMPONENTS).map(|part| create(movie, pick(&part, COMPONENT))).collect();
        // A movie can have a list of its own for them.
        if let Value::Object(own) = movie.member(list, "components") {
            replace(movie, &own, &parts);
        } else {
            let parts = movie.create_array(&parts);
            let members =
                vec![("difference", 0.0.into()), ("text", "".into()), ("value", "".into()), ("components", parts)];
            rows.push(create(movie, members));
        }
    }
    if let Some(line) = line {
        rows.extend(line.parts(*names::CARD).map(|row| create(movie, row_members(&row))));
    }
    replace(movie, list, &rows);
}

/// Writes into a list of the movie which parts of the little figure light up.
pub(super) fn show_figure(line: Option<Line<'_>>, is_in_power_armor: bool, list: &Object, movie: &mut dyn Movie) {
    // Nobody wears power armor and other armor at the same time.
    let figure = line.map_or_else(Vec::new, |line| {
        let fits = line.is(*names::IS_POWER_ARMOR) == is_in_power_armor;
        line.flags(*names::BODY_PARTS).map(|is_worn_there| (is_worn_there && fits).into()).collect()
    });
    replace(movie, list, &figure);
}

type Members = Vec<(&'static str, Value)>;

fn line_members(line: &Line<'_>) -> Members {
    let mut members = pick(
        line,
        &[
            ("formID", &names::FORM),
            ("count", &names::COUNT),
            ("equipState", &names::WEARING),
            ("filterFlag", &names::PAGES),
            ("canFavorite", &names::CAN_BE_FAVORITE),
            ("isLegendary", &names::IS_LEGENDARY),
            ("taggedForSearch", &names::IS_TAGGED),
            ("text", &names::TEXT),
        ],
    );
    members.push(("nodeID", line.entry.number().into()));
    members.push(("favorite", (get(line, *names::FAVORITE_KEY).integer() != NO_FAVORITE).into()));
    members
}

/// What the wheel of favorites shows, for weapons also how much ammunition there is.
fn favorite_members(line: &Line<'_>) -> Members {
    let mut members = pick(line, &[("text", &names::TEXT), ("count", &names::COUNT), ("FavIconType", &names::ICON)]);
    let is_weapon = Pages::from_bits_retain(line.unsigned(*names::PAGES)).contains(Pages::WEAPONS);
    if let Some(ammo) = line.damage_row(AMMUNITION).filter(|_| is_weapon) {
        members.extend(pick(&ammo, &[("ammoText", &names::TEXT), ("ammoCount", &names::VALUE)]));
    }
    members
}

fn row_members(row: &Line<'_>) -> Members {
    pick(
        row,
        &[
            ("damageType", &names::DAMAGE_KIND),
            ("precision", &names::PRECISION),
            ("duration", &names::DURATION),
            ("showAsPercent", &names::IS_IN_PERCENT),
            ("scaleWithDuration", &names::IS_EACH_SECOND),
            ("showAsDescription", &names::IS_SENTENCE),
            ("difference", &names::DIFFERENCE),
            ("diffRating", &names::RATING),
            ("value", &names::VALUE),
            ("text", &names::TEXT),
        ],
    )
}

fn show_component(component: &Line<'_>, movie: &mut dyn Movie) -> Value {
    let owners: Vec<_> =
        component.parts(*names::OWNERS).map(|owner| create(movie, pick(&owner, &[("text", &names::TEXT)]))).collect();
    let mut members = pick(
        component,
        &[
            ("text", &names::TEXT),
            ("taggedForSearch", &names::IS_TAGGED),
            ("formID", &names::COMPONENT),
            ("count", &names::COUNT),
        ],
    );
    members.push(("componentOwners", movie.create_array(&owners)));
    create(movie, members)
}

/// Those of some values that are there, by the names that the movie has for them.
fn pick(line: &Line<'_>, wanted: &[(&'static str, &LazyLock<Name>)]) -> Members {
    wanted.iter().filter_map(|(name, value)| Some((*name, line.any(***value)?.into()))).collect()
}

fn get(line: &Line<'_>, name: Name) -> Value {
    line.any(name).map_or(Value::Undefined, Value::from)
}

/// Makes an object with these members.
fn create(movie: &mut dyn Movie, members: Members) -> Value {
    let created = movie.create_object(None);
    if let Value::Object(object) = &created {
        for (name, value) in members {
            movie.set_member(object, name, value);
        }
    }
    created
}

/// Replaces the items of a list that is a member of an object. Movies can lack one.
fn refill(movie: &mut dyn Movie, object: &Object, name: &str, items: &[Value]) {
    if let Value::Object(list) = movie.member(object, name) {
        replace(movie, &list, items);
    }
}

/// Replaces the items of a list, which stays the same object, as the movie keeps it.
fn replace(movie: &mut dyn Movie, list: &Object, items: &[Value]) {
    objects::clear(movie, list);
    if !items.is_empty() {
        let place: [Value; 2] = [0.into(), 0.into()];
        movie.invoke(list, "splice", &[&place, items].concat(), &mut Nobody);
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, Object, Value, names, show_card};
    use crate::{
        movie::{Calls, Input, Movie},
        pipboy::data::{Group, New, Tree},
    };

    /// The number of the list for the card, and of the list for components that is in it.
    const CARD: u64 = 1;
    const COMPONENTS: u64 = 2;

    /// A movie whose card can have a list of its own for components. It notes how many items each list gets.
    struct Screen {
        has_list: bool,
        told: Vec<(u64, usize)>,
    }

    impl Movie for Screen {
        fn variable(&mut self, _: &str) -> Value {
            Value::Undefined
        }

        fn member(&mut self, object: &Object, name: &str) -> Value {
            let is_list = self.has_list && (object.number(), name) == (CARD, "components");
            if is_list { Value::Object(Object::new(COMPONENTS)) } else { Value::Undefined }
        }

        fn set_member(&mut self, _: &Object, _: &str, _: Value) {}

        fn create_object(&mut self, _: Option<&str>) -> Value {
            Value::Object(Object::new(3))
        }

        fn create_array(&mut self, _: &[Value]) -> Value {
            Value::Object(Object::new(3))
        }

        fn create_function(&mut self, _: &str) -> Value {
            Value::Undefined
        }

        fn elements(&mut self, _: &Object) -> Vec<Value> {
            Vec::new()
        }

        fn invoke(&mut self, list: &Object, _: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
            // The place and how many to remove come first.
            self.told.push((list.number(), arguments.len() - 2));
            Value::Undefined
        }

        fn input(&mut self, _: Input, _: &mut dyn Calls) {}

        fn advance(&mut self, _: f32, _: &mut dyn Calls) {}

        fn resize(&mut self, _: [u32; 2]) {}
    }

    #[test]
    fn components_go_into_the_list_that_the_movie_has_for_them() {
        let mut tree = Tree::default();
        let group = tree.group(Group::Inventory);
        let line = tree.insert(group, *names::CARD, New::Object);
        let parts = tree.insert(line, *names::COMPONENTS, New::List);
        for _ in 0..2 {
            tree.push(parts, New::Object);
        }
        let rows = tree.insert(line, *names::CARD, New::List);
        tree.push(rows, New::Object);

        // Without such a list, they are one more row of the card.
        for (has_list, told) in [(false, vec![(CARD, 2)]), (true, vec![(COMPONENTS, 2), (CARD, 1)])] {
            let mut movie = Screen { has_list, told: Vec::new() };
            show_card(Some(Line::new(&tree, line)), &Object::new(CARD), &mut movie);
            assert_eq!(movie.told, told);
        }
    }
}
