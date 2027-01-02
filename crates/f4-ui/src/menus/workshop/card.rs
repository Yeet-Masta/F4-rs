//! What the chosen thing takes and gives: its ingredients, its icons, the perks that it needs, and what it is.

use std::sync::Arc;

use f4_forms::{Form, FormId, Link, component::Component, part::Recipe, perk::Perk};

use super::{
    Situation, WorkshopMenu,
    host::{Host, Life, Moment, Place, Row, Thing, Traits},
    look::part,
};
use crate::{
    menu::Reach,
    movie::{Object, Value},
    names::Named,
    objects::{clear, push},
};

/// What the list beside the thing is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// What building takes.
    Build,
    /// What repairing takes.
    Repair,
    /// What a gate is connected with.
    Gate,
    /// Nothing, as scrapping has a question of its own.
    Scrap,
}

/// A line of the list beside the thing.
struct Line {
    name: Arc<str>,
    /// What is at the end of the line.
    amount: Option<String>,
    /// Whether the player looks for it. Only ingredients say so.
    is_tagged: Option<bool>,
}

impl WorkshopMenu {
    /// Shows everything about what the player holds or looks at, or else about what is chosen. `is_wire` is whether that is
    /// the next wire.
    pub(super) fn show_card<E: Host>(&mut self, is_wire: bool, reach: &mut Reach<'_, E>) {
        let moment = reach.engine.moment();
        let Some(place) = chosen(reach.engine, is_wire) else { return };
        let held = moment.held.as_ref();
        // While the player has something else before them, the recipe of the chosen thing says nothing.
        let is_chosen = held.is_none_or(|held| place.recipe.is_some() && place.recipe == held.recipe);
        let can_scrap = held.is_some_and(|held| held.is(Traits::CAN_SCRAP)) && !moment.is(Situation::IS_BUILDING);
        let (kind, can_scrap) = match held {
            Some(held) if held.is(Traits::IS_OF_SETTLEMENT | Traits::IS_GATE) => (Kind::Gate, false),
            Some(_) if !is_chosen && can_scrap => (Kind::Scrap, true),
            _ => (Kind::Build, false),
        };
        let is_broken = held.is_some_and(|held| !held.is_actor() && held.is(Traits::NEEDS_REPAIR));
        let kind = if is_broken { Kind::Repair } else { kind };
        let recipe = place.recipe.filter(|_| is_chosen);
        let recipe = if is_broken { recipe.or(held.and_then(|held| held.recipe)) } else { recipe };

        self.show_list(kind, can_scrap, recipe, held, &moment, reach);
        let preview = (held.is_none() && !place.has_row).then_some(place.form).flatten();
        let described = preview.map(|form| reach.engine.describe(form));
        self.show_icons(held.or(described.as_ref()), held.is_some(), &moment, reach);
        self.show_title(reach);
        self.show_perks(recipe, reach);
        self.tell(reach, "PositionItemCardInformation", &[]);
    }

    fn show_list<E: Host>(
        &mut self,
        kind: Kind,
        can_scrap: bool,
        recipe: Option<Link<Recipe>>,
        held: Option<&Thing>,
        moment: &Moment,
        reach: &mut Reach<'_, E>,
    ) {
        const LIST: &str = "requirements";

        let Some(root) = self.root.clone() else { return };
        let list = reach.movie.member(&root, LIST);
        if let Value::Object(list) = &list {
            clear(reach.movie, list);
        }
        let texts = reach.engine.texts();
        let (lines, heading) = match (kind, recipe) {
            (Kind::Gate, _) => (held.map_or_else(Vec::new, |held| gate_lines(reach.engine, held)), texts.gate),
            (Kind::Build, Some(recipe)) => (ingredients(reach.engine, recipe, kind, can_scrap, moment), texts.build),
            (Kind::Repair, Some(recipe)) => (ingredients(reach.engine, recipe, kind, can_scrap, moment), texts.repair),
            // A broken thing that nobody can build still has its heading.
            (Kind::Repair, None) => {
                self.tell(reach, "HideRequirements", &[]);
                (Vec::new(), texts.repair)
            }
            (Kind::Scrap, _) | (Kind::Build, None) => {
                self.tell(reach, "HideRequirements", &[]);
                return;
            }
        };
        if let Value::Object(list) = &list {
            for line in &lines {
                let Value::Object(entry) = reach.movie.create_object(None) else { return };
                reach.movie.set_member(&entry, "text", line.name.clone().into());
                if let Some(amount) = &line.amount {
                    reach.movie.set_member(&entry, "counts", amount.as_str().into());
                }
                if let Some(is_tagged) = line.is_tagged {
                    reach.movie.set_member(&entry, "taggedForSearch", is_tagged.into());
                }
                push(reach.movie, list, entry.into());
            }
        }
        reach.movie.set_member(&root, LIST, list);
        self.set(reach, "requirementsText", heading.into());
        self.show_title(reach);
    }

    /// Shows what a thing gives and needs. `is_there` is whether it stands in the settlement or is in the player's hands.
    fn show_icons<E: Host>(
        &mut self,
        thing: Option<&Thing>,
        is_there: bool,
        moment: &Moment,
        reach: &mut Reach<'_, E>,
    ) {
        let Some(thing) = thing else { return self.tell(reach, "HideIconCard", &[]) };
        let Value::Object(card) = reach.movie.create_object(None) else { return };
        let works =
            matches!(thing.life, Life::Alive | Life::Down) && !thing.is_any(Traits::IS_TURRET | Traits::IS_MANNEQUIN);
        if works {
            reach.movie.set_member(&card, "assignedTo", thing.job.text().into());
            self.warn(part::JOB, thing.job == super::host::Job::None, reach);
        }
        let gives = &thing.gives;
        let (is_workplace, uses_power) = (thing.is(Traits::IS_WORKPLACE), thing.is(Traits::USES_POWER));
        let is_dangerous = gives.safety < 0.0;
        let members = [
            ("requiresWorker", is_workplace.into()),
            ("powerRequired", whole(gives.needed_power).into()),
            ("bpowerRequired", uses_power.into()),
            ("powerGenerated", whole(gives.power).into()),
            ("foodCount", Value::Number(gives.food.into())),
            ("waterCount", whole(gives.water).into()),
            ("safetyCount", whole(if gives.safety >= 0.0 { gives.safety } else { 0.0 }).into()),
            ("showSafetyWarning", is_dangerous.into()),
            ("happyCount", whole(gives.happiness).into()),
        ];
        for (name, value) in members {
            reach.movie.set_member(&card, name, value);
        }
        let sum = gives.power + gives.needed_power + gives.food + gives.water + gives.safety + gives.happiness;
        if works || is_workplace || uses_power || sum > 0.0 {
            self.set(reach, "showIconCard", card.into());
            let stands = is_there && !moment.is(Situation::IS_BUILDING);
            let lacks_power = !moment.is(Situation::IS_BUILDING) && !thing.is(Traits::HAS_POWER);
            let needs =
                [uses_power.then_some(lacks_power), is_workplace.then_some(stands && !thing.is(Traits::HAS_WORKER))];
            // The movie has two icons, and fills them from the first one on.
            for (icon, lacks) in [part::FIRST_NEED, part::SECOND_NEED].into_iter().zip(needs.into_iter().flatten()) {
                self.warn(icon, lacks, reach);
            }
        } else {
            self.tell(reach, "HideIconCard", &[]);
        }
        self.warn(part::GIVES, is_dangerous, reach);
    }

    fn show_perks<E: Host>(&mut self, recipe: Option<Link<Recipe>>, reach: &mut Reach<'_, E>) {
        /// The function of conditions that asks for a perk.
        const HAS_PERK: u16 = 448;

        let recipe = recipe.and_then(|recipe| reach.engine.forms().get(recipe));
        let Some(recipe) = recipe.map(|recipe| &recipe.data) else {
            self.tell(reach, "HidePerkPanels", &[]);
            self.set(reach, "descriptionText", "".into());
            return;
        };
        let description = recipe.description.clone().unwrap_or_default();
        let conditions = recipe.conditions.0.iter().filter(|condition| condition.function == HAS_PERK);
        let perks: Vec<_> =
            conditions.map(|condition| condition.parameters[0].form).filter(|id| *id != FormId(0)).collect();
        let perks: Vec<_> =
            perks.into_iter().filter_map(|perk| show_perk(Link::new(perk), reach)).map(Value::from).collect();
        let perks = reach.movie.create_array(&perks);
        self.set(reach, "perkData", perks);
        self.set(reach, "descriptionText", description.as_str().into());
    }
}

/// What the card is about: the chosen place, or the recipe for wires.
fn chosen(host: &impl Host, is_wire: bool) -> Option<Place> {
    if is_wire {
        return Some(Place { recipe: host.wire_recipe(), ..Place::default() });
    }
    host.rows().get(host.row()).and_then(Row::chosen_place).copied()
}

/// Two hex digits for each color of a text in the list.
const WHITE: &str = "FFFFFF";
const GRAY: &str = "888888";

fn colored(text: &str, is_enough: bool) -> String {
    format!("<font color='#{}'>{text}</font>", if is_enough { WHITE } else { GRAY })
}

fn ingredients(host: &impl Host, recipe: Link<Recipe>, kind: Kind, can_scrap: bool, moment: &Moment) -> Vec<Line> {
    /// How many of each there are if building is free.
    const PLENTY: u32 = 999;
    /// The highest numbers for which there is room.
    const MOST_NEEDED: u32 = 99_999;
    const MOST_OWNED: u32 = 999_999;
    /// From here on, only the thousands are shown.
    const MANY: u32 = 10_000;

    let forms = host.forms();
    let Some(recipe) = forms.get(recipe) else { return Vec::new() };
    let gives_nothing = |id: FormId| {
        let component: Option<&Form<Component>> = forms.components.get(id);
        can_scrap && component.is_some_and(|component| component.data.scrap.is_none())
    };
    let wanted = recipe.data.ingredients.iter().filter(|(form, count)| *count != 0 && !gives_nothing(form.id));
    wanted
        .map(|&(form, count)| {
            let owned = if moment.is(Situation::IS_FREE) { PLENTY } else { host.owned(form.id) };
            let needed = match (kind, can_scrap) {
                (Kind::Repair, _) => host.needed_for_repair(count),
                (_, true) => host.gained_by_scrapping(form.id, count),
                _ => count,
            };
            let name = colored(&host.title(form.id), can_scrap || owned >= needed);
            let (needed, owned) = (needed.min(MOST_NEEDED), owned.min(MOST_OWNED));
            let amount = match owned {
                _ if can_scrap => colored(&needed.to_string(), true),
                MANY.. => {
                    let thousands = host.texts().thousands;
                    colored(&format!("{}{thousands}/{needed}", owned / 1000), owned >= needed)
                }
                _ => colored(&format!("{owned}/{needed}"), owned >= needed),
            };
            Line { name: name.into(), amount: Some(amount), is_tagged: Some(host.is_tagged(form.id)) }
        })
        .collect()
}

/// What power comes from, and where it goes. Only the first thing that gets power says whether it does.
fn gate_lines(host: &impl Host, gate: &Thing) -> Vec<Line> {
    let texts = host.texts();
    let number = |has_power: bool| u8::from(has_power);
    let inputs = gate
        .connections
        .iter()
        .filter(|connection| connection.is_input)
        .map(|connection| (connection, Some(format!("{}: {}", texts.input, number(connection.gives_power)))));
    let outputs = gate.connections.iter().filter(|connection| !connection.is_input).enumerate();
    let outputs = outputs.map(|(place, connection)| {
        (connection, (place == 0).then(|| format!("{}: {}", texts.output, number(gate.passes_power))))
    });
    let lines = inputs.chain(outputs);
    lines.map(|(connection, amount)| Line { name: connection.name.clone(), amount, is_tagged: None }).collect()
}

/// Makes the panel for a perk that a recipe needs.
fn show_perk<E: Host>(perk: Link<Perk>, reach: &mut Reach<'_, E>) -> Option<Object> {
    let (first, rank) = first_rank(reach.engine, perk);
    let movie = reach.engine.forms().get(perk).and_then(|perk| perk.data.movie.clone()).unwrap_or_default();
    let is_locked = reach.engine.perk_ranks(perk.id) == 0;
    let name = reach.engine.title(first.id);
    let panel = reach.movie.create_object(None).object().cloned()?;
    let members = [
        ("perkName", name.into()),
        ("perkLocked", is_locked.into()),
        ("perkID", Value::Integer(first.id.0.cast_signed())),
        ("swfName", movie.as_str().into()),
        ("perkRank", rank.into()),
    ];
    for (name, value) in members {
        reach.movie.set_member(&panel, name, value);
    }
    Some(panel)
}

/// The first rank of a perk, and the number of this one.
///
/// Ranks lead to the next one. Only if the last one leads back to the first, one can find that from any of them.
fn first_rank(host: &impl Host, perk: Link<Perk>) -> (Link<Perk>, i32) {
    let forms = host.forms();
    let next = |link: Link<Perk>| forms.get(link).and_then(|perk| perk.data.next);
    let level = |link: Link<Perk>| forms.get(link).map_or(0, |perk| perk.data.level);
    // A chain that leads into itself somewhere else has no beginning.
    let most = forms.perks.len();
    let ranks = || std::iter::successors(Some(perk), |link| next(*link)).take(most);
    let first = ranks().zip(ranks().skip(1)).find(|(one, other)| level(*one) > level(*other));
    let first = first.map_or(perk, |(_, first)| first);
    let before = std::iter::successors(Some(first), |link| next(*link)).take(most).position(|link| link == perk);
    (first, before.map_or(1, |before| before as i32 + 1))
}

/// A number without its fraction. What does not fit into 64 bits is nothing, as in the original, which then only takes the
/// lower half.
fn whole(number: f32) -> u32 {
    const LIMIT: f32 = i64::MAX as f32;
    if number.abs() < LIMIT { number as i64 as u32 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::whole;

    #[test]
    fn numbers_lose_their_fractions() {
        assert_eq!([2.9, -1.5, 4_294_967_296.0, 1e30, f32::NAN].map(whole), [2, u32::MAX, 0, 0, 0]);
    }
}
