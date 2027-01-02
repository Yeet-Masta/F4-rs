use f4_core::settings::{Settings, Value as Setting};
use f4_forms::{FormId, Forms};
use f4_world::item::Item;

use super::{
    KnownForms, Object, Thing, Worn,
    card::{Amount, Card, Comparison, Detail, Numbers, Part, Ratings, Row, Writer},
    extra_worn::BodyPlace,
    list::{Edit, Entry, List, Rules},
    order::SortBy,
    shown::{Pages, Viewer, Wearing},
    testing::{Plain, armor, junk, thing},
};

fn fill(list: &mut List, things: &[Thing<'_>], sort: SortBy) -> Vec<Edit> {
    with_rules(sort, |rules| list.fill(things, rules))
}

/// The rules of a list that shows all, where stacks look the same that have the same count.
fn with_rules<'a, R>(sort: SortBy, action: impl FnOnce(&Rules<'a, '_>) -> R) -> R {
    let forms = Forms::default();
    action(&Rules {
        is_shown: &|_| true,
        looks_same: &|one, other| one.count == other.count,
        compare: &|one, other| sort.compare(one, other, &Plain, &forms),
    })
}

fn entry(object: u32, stacks: &[u16]) -> Entry {
    Entry { object: FormId(object), stacks: stacks.to_vec() }
}

#[test]
fn stacks_that_look_the_same_are_one_entry() {
    let (item, cup, pan) = (Item::default(), junk(2, "Cup", &[]), junk(3, "Pan", &[]));
    let [cup, pan] = [&cup, &pan].map(Object::Misc);
    let things = [thing(pan, 0, 1, &item), thing(cup, 0, 5, &item), thing(cup, 1, 2, &item), thing(cup, 2, 5, &item)];

    let mut list = List::default();
    let edits = fill(&mut list, &things, SortBy::Name);
    // Of things with the same name, more come first.
    assert_eq!(list.entries(), [entry(2, &[0, 2]), entry(2, &[1]), entry(3, &[0])]);
    assert_eq!(
        edits,
        [Edit::Added(0, entry(3, &[0])), Edit::Added(0, entry(2, &[0, 2])), Edit::Added(1, entry(2, &[1]))]
    );
    assert_eq!(list.entries()[0].count(&things), 10);
    assert_eq!(list.get(-1), None);
    assert_eq!(list.get(3), None);
}

#[test]
fn only_what_changed_is_made_anew() {
    let (item, cup, pan, toy) = (Item::default(), junk(2, "Cup", &[]), junk(3, "Pan", &[]), junk(4, "Toy", &[]));
    let [cup, pan, toy] = [&cup, &pan, &toy].map(Object::Misc);
    let mut list = List::default();
    fill(&mut list, &[thing(cup, 0, 1, &item), thing(pan, 0, 1, &item), thing(toy, 0, 1, &item)], SortBy::Name);
    list.expire();
    assert_eq!((list.entries(), list.last_count()), (&[][..], 3));

    // The cup is gone, and there is another stack of toys.
    let things = [thing(pan, 0, 1, &item), thing(toy, 0, 1, &item), thing(toy, 1, 3, &item)];
    let edits = with_rules(SortBy::Name, |rules| list.update(&[FormId(4)], &things, rules));
    assert_eq!(list.entries(), [entry(3, &[0]), entry(4, &[1]), entry(4, &[0])]);
    assert_eq!(
        edits,
        [Edit::Removed(0), Edit::Removed(1), Edit::Added(1, entry(4, &[0])), Edit::Added(1, entry(4, &[1])),]
    );
}

#[test]
fn the_button_leaves_out_what_says_nothing() {
    let order = |pages| {
        let all = std::iter::successors(Some(SortBy::Name.next(pages)), |sort| Some(sort.next(pages)));
        all.take_while(|sort| *sort != SortBy::Name).collect::<Vec<_>>()
    };
    assert_eq!(order(Pages::WEAPONS), [SortBy::Damage, SortBy::Rate, SortBy::Accuracy, SortBy::Price, SortBy::Weight]);
    assert_eq!(order(Pages::APPAREL), [SortBy::Damage, SortBy::Price, SortBy::Weight]);
    assert_eq!(order(Pages::AMMO), [SortBy::Price, SortBy::Weight]);
}

#[test]
fn things_are_sorted_by_what_they_cost_and_weigh() {
    let (item, cup, pan) = (Item::default(), junk(2, "Cup", &[]), junk(3, "Pan", &[]));
    let cup = Thing { price: 5, load: 9.0, ..thing(Object::Misc(&cup), 0, 1, &item) };
    let pan = Thing { price: 6, load: 8.0, ..thing(Object::Misc(&pan), 0, 1, &item) };
    for (sort, first) in [(SortBy::Name, 2), (SortBy::Price, 3), (SortBy::Weight, 2)] {
        let mut list = List::default();
        fill(&mut list, &[cup.clone(), pan.clone()], sort);
        assert_eq!(list.entries()[0].object, FormId(first), "{sort:?}");
    }
}

#[test]
fn marks_say_how_much_better_it_is() {
    let ratings = Ratings::default();
    for (new, old, marks) in
        [(5.0, 10.0, -3), (7.0, 10.0, -2), (9.0, 10.0, -1), (10.0, 10.0, 0), (11.0, 10.0, 1), (13.0, 10.0, 2)]
    {
        assert_eq!(ratings.rate(new, old), marks, "{new}");
    }
    assert_eq!(ratings.rate(15.0, 10.0), 3);
    // What is there is always much better than nothing.
    assert_eq!((ratings.rate(0.1, 0.0), ratings.rate(0.0, 0.0)), (3, 0));
}

fn card(thing: &Thing<'_>, worn: &[Thing<'_>]) -> Card {
    let (forms, known) = (Forms::default(), KnownForms::default());
    let (ratings, numbers) = (Ratings::default(), Numbers::default());
    let writer =
        Writer { judge: &Plain, forms: &forms, known: &known, ratings: &ratings, numbers: &numbers, at_most: "" };
    writer.card(thing, Comparison { worn, ..Comparison::default() })
}

/// The name, number, difference and marks of each row.
fn figures(card: &Card) -> Vec<(&str, &Amount, f32, i32)> {
    card.rows
        .iter()
        .map(|row| match row {
            Row::Figure { name, amount, change, .. } => (name.as_str(), amount, change.difference, change.rating),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_card_says_what_junk_is_made_of() {
    let (item, cup) = (Item::default(), junk(2, "Cup", &[(6, 2), (7, 1)]));
    let card = card(&thing(Object::Misc(&cup), 0, 1, &item), &[]);
    let Row::Figure { detail: Detail::Components(parts), .. } = &card.rows[0] else { panic!("{card:?}") };
    let part = |count, is_tagged| Part { name: String::new(), count, is_tagged };
    assert_eq!(*parts, [part(2, false), part(1, true)]);
}

#[test]
fn a_card_compares_armor_with_what_is_worn() {
    let (item, old, new) = (Item::default(), armor(2, "Old", 10), armor(3, "New", 15));
    let worn = Thing { worn: Worn::FIRST, ..thing(Object::Armor(&old), 0, 1, &item) };
    let new = thing(Object::Armor(&new), 0, 1, &item);
    let card = card(&new, std::slice::from_ref(&worn));
    assert_eq!(figures(&card)[0], ("$dr", &Amount::Number(15.0), 5.0, 3));

    let (forms, known) = (Forms::default(), KnownForms::default());
    let own = [worn];
    let viewer =
        Viewer { judge: &Plain, forms: &forms, known: &known, own: &own, one_cap: "Cap", is_tagged: &|_| false };
    assert!(viewer.is_better(&new));
    assert!(!viewer.is_better(&own[0]));
    let shown = viewer.show(&entry(2, &[0]), &own).expect("it is there");
    assert_eq!((shown.wearing, shown.pages, shown.is_better), (Wearing::Worn, Pages::APPAREL, false));
    assert_eq!(viewer.show(&entry(9, &[0]), &own), None);
}

#[test]
fn settings_have_the_names_of_the_game() {
    let mut names = Vec::new();
    Ratings::default().visit(&mut |_, name, value| {
        assert!(matches!(value, Setting::Float(_)));
        names.push(name);
    });
    assert_eq!(names[0], "fItemCompare_Worse3Ratio");
    assert_eq!(names.len(), 6);
}

#[test]
fn each_part_of_the_body_is_shown_at_its_place() {
    use BodyPlace::{Chest, Eyes, Face, Head, LeftArm, LeftLeg, RightArm, RightLeg, Under};

    let places = |slots: &[u32]| -> Vec<_> {
        let mut form = armor(1, "Armor", 0);
        // Slots begin at 30 in the Creation Kit.
        form.data.body_parts = slots.iter().map(|slot| 1 << (slot - 30)).sum();
        BodyPlace::ALL.into_iter().filter(|place| place.is_covered_by(&form.data, None)).collect()
    };
    // Torso, arms and legs below other armor.
    (36..=40).for_each(|slot| assert_eq!(places(&[slot]), [Under], "{slot}"));
    let above = [(41, Chest), (42, LeftArm), (43, RightArm), (44, LeftLeg), (45, RightLeg), (30, Head), (46, Head)];
    above.into_iter().for_each(|(slot, place)| assert_eq!(places(&[slot]), [place], "{slot}"));
    assert_eq!(places(&[47]), [Eyes]);
    // A mask has both, and a beard or a pipe one of them.
    assert_eq!(places(&[48, 49]), [Face]);
    (31..=35).chain(48..=61).for_each(|slot| assert_eq!(places(&[slot]), [], "{slot}"));
}
