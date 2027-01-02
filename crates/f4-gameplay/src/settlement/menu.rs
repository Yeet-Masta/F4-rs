//! What the menu for building has: labels with more labels in them, and at the end the things that can be built.

use std::cmp::Ordering;

use f4_forms::{Form, FormId, Forms, Link, keyword::Keyword, list::FormList, part::Recipe};

use super::{
    building::Stored,
    recipes::{Recipes, is_for},
};
use crate::crafting::Judge;

/// What the menu depends on.
#[derive(Clone, Copy)]
pub struct Shelf<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// All recipes of things that can stand in a settlement.
    pub recipes: &'a Recipes<'a>,
    /// The labels of the workbench.
    pub workbench: &'a [Link<Keyword>],
    /// What is stored in the workbench.
    pub stored: &'a Stored,
    /// The label that stands for recipes without one. In the plugins, it is the default object with the key `WMIK`.
    pub unsorted: Option<Link<Keyword>>,
    /// Says whether a condition is true for the player.
    pub judge: Judge<'a>,
    /// The name that the player sees of a form, or nothing.
    pub title: &'a dyn Fn(FormId) -> &'a str,
}

/// A place in the menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    /// The label whose recipes it has, or the label in a list of a recipe.
    pub label: Option<Link<Keyword>>,
    /// The recipe, if something can be built here.
    pub recipe: Option<Link<Recipe>>,
    /// Whether the recipe is for a list, of which this is one thing.
    pub is_of_list: bool,
    /// What is built.
    pub form: Option<FormId>,
    /// What comes below it.
    pub children: Vec<Node>,
    /// The place of the child that the player has chosen last.
    chosen: usize,
}

/// The menu, and where the player is in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    root: Node,
    /// How far down the player is. 0 is the first row of labels.
    row: usize,
}

/// A place in the menu, by which the player gets back to it when the menu was made anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bookmark(u32);

/// One step to the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// To the one before.
    Left,
    /// To the next one.
    Right,
}

impl Shelf<'_> {
    /// The recipes that are shown for a label.
    fn recipes_of(&self, label: Link<Keyword>) -> impl Iterator<Item = &Form<Recipe>> {
        let is_there = self.forms.get(label).is_some_and(|label| !label.is_deleted());
        let menu = (self.unsorted != Some(label)).then_some(label);
        self.forms.recipes.iter().filter(move |recipe| {
            let stored = recipe.data.product.map_or(0, |product| self.stored.count(product.id));
            is_there && self.recipes.is_shown(&recipe.data, menu, self.workbench, stored, self.judge)
        })
    }

    /// Whether a list leads to anything that can be built. The label of the place above, `above`, does
    /// not count.
    fn leads_on(&self, list: &FormList, above: Option<Link<Keyword>>, depth: usize) -> bool {
        list.forms.iter().flatten().any(|form| {
            let label = self.forms.keywords.get(form.id).map(|label| Link::new(label.id));
            match (label, self.forms.lists.get(form.id)) {
                (Some(label), _) => Some(label) != above && self.recipes_of(label).next().is_some(),
                (None, Some(list)) => depth > 0 && self.leads_on(&list.data, above, depth - 1),
                (None, None) => false,
            }
        })
    }

    /// Adds what a list has below a place. Lists begin with the label that they are for.
    fn fill(&self, node: &mut Node, list: &FormList, depth: usize) {
        for form in list.forms.iter().flatten() {
            if self.forms.keywords.get(form.id).is_some() {
                let label = Link::new(form.id);
                if Some(label) != node.label {
                    node.children.extend(self.products(label));
                }
            } else if let Some(inner) = self.forms.lists.get(form.id).filter(|_| depth > 0)
                && self.leads_on(&inner.data, node.label, depth - 1)
                && let Some(label) = inner.data.forms.first().copied().flatten()
                && self.forms.keywords.get(label.id).is_some()
            {
                let mut child = Node { label: Some(Link::new(label.id)), ..Node::default() };
                self.fill(&mut child, &inner.data, depth - 1);
                node.children.push(child);
            }
        }
    }

    /// A label with everything that it has, or nothing if that is nothing.
    fn products(&self, label: Link<Keyword>) -> Option<Node> {
        let mut node = Node { label: Some(label), ..Node::default() };
        let mut is_empty = true;
        for recipe in self.recipes_of(label) {
            is_empty = false;
            let product = recipe.data.product.map(|product| product.id);
            let of_recipe = Node { recipe: Some(Link::new(recipe.id)), ..Node::default() };
            let Some(list) = product.and_then(|product| self.forms.lists.get(product)) else {
                self.insert(&mut node.children, Node { form: product, ..of_recipe });
                continue;
            };
            for form in list.data.forms.iter().flatten() {
                let label = self.forms.keywords.get(form.id).map(|label| Link::new(label.id));
                let form = if label.is_some() { None } else { Some(form.id) };
                self.insert(&mut node.children, Node { label, form, is_of_list: true, ..of_recipe.clone() });
            }
        }
        (!is_empty).then_some(node)
    }

    /// Puts something where it belongs. If something there is its equal, it comes before that.
    fn insert(&self, nodes: &mut Vec<Node>, node: Node) {
        // The order is not a strict one, so that the way in which the place is looked for matters.
        let (mut low, mut high) = (0, nodes.len());
        while low < high {
            let middle = low + (high - 1 - low) / 2;
            match self.compare(&node, &nodes[middle]) {
                Ordering::Greater => low = middle + 1,
                Ordering::Less => high = middle,
                Ordering::Equal => {
                    low = middle;
                    break;
                }
            }
        }
        nodes.insert(low, node);
    }

    /// The order of two things in the menu: by the priority of their recipes, and then by name. What is from the same
    /// list stays together, in the order of the list.
    fn compare(&self, one: &Node, other: &Node) -> Ordering {
        let recipe = |node: &Node| node.recipe.and_then(|recipe| self.forms.get(recipe));
        let priority = |node: &Node| recipe(node).map_or(0, |recipe| recipe.data.priority);
        let product = |node: &Node| recipe(node).and_then(|recipe| recipe.data.product).map(|product| product.id);
        let list = |node: &Node| product(node).filter(|_| node.is_of_list);
        let title = |id: Option<FormId>| id.map_or("", |id| (self.title)(id));
        let by_priority = priority(one).cmp(&priority(other));
        let by_list = match (list(one), list(other)) {
            (Some(a), Some(b)) if a == b => {
                let place = |node: &Node| self.place_in(a, node.form);
                place(one).cmp(&place(other))
            }
            (Some(a), Some(b)) => by_priority.then_with(|| match [title(Some(a)), title(Some(b))] {
                ["", _] => Ordering::Less,
                [_, ""] => Ordering::Greater,
                [a, b] => a.cmp(b),
            }),
            (None, None) => Ordering::Equal,
            (Some(_), None) | (None, Some(_)) => by_priority,
        };
        by_list.then(by_priority).then_with(|| title(product(one)).cmp(title(product(other))))
    }

    /// Where a list has a form. Nothing comes before the first one.
    fn place_in(&self, list: FormId, form: Option<FormId>) -> Option<usize> {
        let list = self.forms.lists.get(list)?;
        list.data.forms.iter().position(|other| other.map(|other| other.id) == form)
    }
}

/// How many lists can be in each other. The original does not end if a list is in itself.
const MOST_LISTS: usize = 32;

impl Menu {
    /// Makes the menu of a workbench. `root` is the default object `WorkshopMenuRootFormList_DO`.
    pub fn new(root: &FormList, shelf: &Shelf<'_>) -> Self {
        let mut menu = Self::default();
        shelf.fill(&mut menu.root, root, MOST_LISTS);
        menu
    }

    /// The first row.
    pub fn nodes(&self) -> &[Node] {
        &self.root.children
    }

    /// The row in which the player is.
    pub fn row(&self) -> usize {
        self.row
    }

    /// Goes to another row, if there is one.
    pub fn go_to(&mut self, row: usize) {
        if self.chosen(row).is_some() {
            self.row = row;
        }
    }

    /// The row in which the chosen thing is, and its place in that.
    fn row_of_chosen(&self, row: usize) -> Option<(&Node, usize)> {
        let mut node = &self.root;
        for _ in 0..row {
            node = node.children.get(node.chosen)?;
        }
        (!node.children.is_empty()).then_some((node, node.chosen))
    }

    /// What is chosen in a row.
    pub fn chosen(&self, row: usize) -> Option<&Node> {
        let (parent, place) = self.row_of_chosen(row)?;
        parent.children.get(place)
    }

    /// Whether the player can go to the row before.
    pub fn can_go_back(&self) -> bool {
        self.row > 0
    }

    /// Whether there is a row below what is chosen.
    pub fn can_go_on(&self) -> bool {
        self.chosen(self.row + 1).is_some()
    }

    /// Whether there is something at that side of what is chosen.
    pub fn can_step(&self, side: Side) -> bool {
        self.row_of_chosen(self.row).is_some_and(|(parent, place)| match side {
            Side::Left => place > 0,
            Side::Right => place + 1 < parent.children.len(),
        })
    }

    /// Chooses what is beside it. Says whether there was something.
    pub fn step(&mut self, side: Side) -> bool {
        if !self.can_step(side) {
            return false;
        }
        let mut node = &mut self.root;
        for _ in 0..self.row {
            node = &mut node.children[node.chosen];
        }
        match side {
            Side::Left => node.chosen -= 1,
            Side::Right => node.chosen += 1,
        }
        true
    }

    /// The labels that lead to where the player is.
    pub fn path(&self) -> Vec<Link<Keyword>> {
        let chosen = (0..=self.row).filter_map(|row| self.chosen(row));
        chosen.filter(|node| !node.children.is_empty()).filter_map(|node| node.label).collect()
    }

    /// Remembers what is chosen.
    pub fn bookmark(&self) -> Option<Bookmark> {
        Some(Bookmark(self.chosen(self.row)?.mark(self.row)))
    }

    /// Goes back to what was chosen before, if it is still there.
    pub fn go_back_to(&mut self, bookmark: Bookmark) {
        if let Some(row) = self.root.choose(bookmark, 0) {
            self.row = row;
        }
    }
}

impl Node {
    /// A number for a place in a row. Two can have the same by chance, as in the original.
    fn mark(&self, row: usize) -> u32 {
        let (label, form) = (self.label.map_or(0, |label| label.id.0), self.form.map_or(0, |form| form.0));
        (row as u32).wrapping_add(label).wrapping_add(form)
    }

    /// Chooses the first place with this mark, and everything above it. Gives its row.
    fn choose(&mut self, bookmark: Bookmark, row: usize) -> Option<usize> {
        for place in 0..self.children.len() {
            let child = &mut self.children[place];
            // What is below comes first.
            let found = child.choose(bookmark, row + 1).or_else(|| (child.mark(row) == bookmark.0).then_some(row));
            if found.is_some() {
                self.chosen = place;
                return found;
            }
        }
        None
    }
}

/// How many are shown if there is no limit, as building costs nothing.
pub const NO_LIMIT: u32 = 999;

/// How many of something the menu says that can be built: those that are stored, and those for which there is enough.
/// `possible` is what [`possible_count`](super::building::possible_count) says.
pub fn available(stored: u32, possible: Option<u32>, conditions_hold: bool, is_free: bool) -> u32 {
    if is_free {
        NO_LIMIT
    } else if stored == 0 && !conditions_hold {
        0
    } else {
        // Something that takes nothing counts as if it could not be built.
        stored.wrapping_add(possible.filter(|&count| count < u32::MAX).unwrap_or(0))
    }
}

/// The recipe for wires of a workbench with these labels: the first one that makes `icon`, which is the default object
/// `WorkshopIconWire`.
pub fn wire_recipe<'a>(forms: &'a Forms, icon: FormId, workbench: &[Link<Keyword>]) -> Option<&'a Form<Recipe>> {
    let is_wire = |recipe: &&Form<Recipe>| recipe.data.product.is_some_and(|product| product.id == icon);
    forms.recipes.iter().filter(is_wire).find(|recipe| is_for(&recipe.data, workbench))
}
