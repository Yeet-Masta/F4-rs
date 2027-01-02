//! What belongs to somebody of a race: the skeleton, the animations and the body.

use std::iter::successors;

use f4_core::name::Name;
use f4_forms::{
    Forms, Link,
    equipment::{Armor, ArmorModel},
    form::{Form, FormId},
    list::Outfit,
    model::SwappedModel,
    person::{Person, PersonStats},
    race::{AnimationSet, Race},
};

/// What somebody consists of, as files below the folder `Meshes`.
#[derive(Clone, Debug)]
pub struct Body<'a> {
    /// The mesh with the nodes of the skeleton.
    pub skeleton: &'a str,
    /// The file that says how somebody behaves, for [`Project`](super::Project).
    pub behavior: &'a str,
    /// The bone for what belongs to no other.
    pub root: Option<Name>,
    /// The skin, and what is worn over it. One does not see what something else covers.
    pub models: Vec<&'a SwappedModel>,
    /// Where the animations of the race are. Those that need the fewest keywords come first.
    pub animations: Vec<&'a str>,
}

/// Races that refer to each other in a circle must not stop the program.
const MOST_RACES: usize = 16;

impl<'a> Body<'a> {
    /// The body of a person, who should have everything from
    /// [templates](f4_forms::inheritance::People). Nothing if there is no skeleton.
    ///
    /// Of the outfit, only pieces that do not come from a list are there. Heads, weapons and the parts of robots are not
    /// there yet.
    pub fn of_person(person: &Person, forms: &'a Forms) -> Option<Self> {
        let race = forms.get(person.race?)?;
        let skin = person.skin.or(race.data.skin);
        let outfit = person.outfit.and_then(|outfit| forms.get(outfit.id.link::<Outfit>()?));
        let clothes = outfit.iter().flat_map(|outfit| &outfit.data.items).flatten().map(|item| item.id);
        let worn = skin.map(|skin| skin.id).into_iter().chain(clothes);
        Self::new(race, person.stats.flags & PersonStats::IS_FEMALE != 0, worn, forms)
    }

    /// The body of a man or male creature of a race, who wears nothing but the skin. Nothing if there is no skeleton.
    pub fn of_race(race: &'a Form<Race>, forms: &'a Forms) -> Option<Self> {
        Self::new(race, false, race.data.skin.map(|skin| skin.id), forms)
    }

    fn new(
        race: &'a Form<Race>,
        is_female: bool,
        worn: impl IntoIterator<Item = FormId>,
        forms: &'a Forms,
    ) -> Option<Self> {
        /// The kind of the part of a body that is its first bone.
        const ROOT: u8 = 18;
        let sex = usize::from(is_female);
        let parts = race.data.body_part_data.and_then(|parts| forms.get(parts));
        let root =
            parts.and_then(|parts| parts.data.parts.iter().find(|part| part.numbers.kind == ROOT)?.bone.as_ref());
        let worn = worn.into_iter().filter_map(|id| forms.armor.get(id));
        Some(Self {
            skeleton: path(&race.data.skeletons[sex]).or_else(|| path(&race.data.skeletons[0]))?,
            behavior: path(&race.data.behaviors[sex].path).or_else(|| path(&race.data.behaviors[0].path))?,
            root: root.map(|name| Name::new(name)),
            models: models_on(worn, race, is_female, forms),
            animations: animations(race, forms),
        })
    }
}

fn path(path: &Option<String>) -> Option<&str> {
    path.as_deref().filter(|path| !path.is_empty())
}

/// The folders with animations that a race uses, without those for the eyes of the player.
fn animations<'a>(race: &'a Form<Race>, forms: &'a Forms) -> Vec<&'a str> {
    let shares = successors(Some(race), |race| forms.get(race.data.animations.shared_with?)).take(MOST_RACES);
    let sets = shares.flat_map(|race| &race.data.animations.sets);
    let mut sets: Vec<&AnimationSet> = sets.filter(|set| !set.is_first_person).collect();
    sets.sort_by_key(|set| set.keywords.len() + set.target_keywords.len());
    sets.into_iter().flat_map(|set| &set.folders).map(String::as_str).collect()
}

/// What is on a place of the body.
#[derive(Clone, Copy)]
struct Layer<'a> {
    armor: FormId,
    model: &'a Form<ArmorModel>,
    /// Whether the model is shown because of this place. It is on all others of the same model only to cover them.
    shows: bool,
}

/// How many places a body has.
const PLACES: usize = 32;

/// The models that one sees on somebody of a race who puts these on, one after the other.
///
/// What is put on later takes off what is in its place. Of several models for the same place, the one with the higher
/// priority is seen.
pub fn models_on<'a>(
    worn: impl IntoIterator<Item = &'a Form<Armor>>,
    race: &Form<Race>,
    is_female: bool,
    forms: &'a Forms,
) -> Vec<&'a SwappedModel> {
    let sex = usize::from(is_female);
    let mut places: [Option<Layer<'_>>; PLACES] = [None; PLACES];
    for armor in worn {
        for model in models_for(armor, race, forms) {
            put_on(&mut places, armor, model, sex, forms);
        }
    }
    let shown = places.into_iter().flatten().filter(|layer| layer.shows);
    let models = shown.map(|Layer { model, .. }| {
        let [male, female] = &model.data.models;
        if is_female && path(&female.model.path).is_some() { female } else { male }
    });
    models.filter(|look| path(&look.model.path).is_some()).collect()
}

/// The models of a piece that fit a race.
///
/// Those without a number are always there. Of the others, it is those with the number of the piece, or else with the
/// highest one below that.
fn models_for<'a>(armor: &Form<Armor>, race: &Form<Race>, forms: &'a Forms) -> Vec<&'a Form<ArmorModel>> {
    let index = armor.data.index;
    let fitting = armor.data.worn.iter().filter_map(|worn| Some((worn.index, forms.get(worn.model?)?)));
    let fitting: Vec<_> = fitting.filter(|(_, model)| fits(&model.data, race, forms)).collect();
    let numbers = fitting.iter().map(|&(number, _)| number);
    let best = numbers.filter(|&number| number <= index).max().unwrap_or(0);
    let always = fitting.iter().filter(|&&(number, _)| number == 0 || number == index);
    let instead = fitting.iter().filter(|&&(number, _)| best != 0 && best != index && number == best);
    always.chain(instead).map(|&(_, model)| model).collect()
}

/// Whether a model is made for a race, or for one whose armor fits that race.
fn fits(model: &ArmorModel, race: &Form<Race>, forms: &Forms) -> bool {
    let parents = successors(Some(Link::new(race.id)), |&race| forms.get::<Race>(race)?.data.armor_race);
    let mut parents = parents.take(MOST_RACES);
    parents.any(|race| model.race == Some(race) || model.other_races.contains(&Some(race)))
}

/// Puts a model of a piece on its places, and takes off what it replaces.
fn put_on<'a>(
    places: &mut [Option<Layer<'a>>; PLACES],
    armor: &Form<Armor>,
    model: &'a Form<ArmorModel>,
    sex: usize,
    forms: &Forms,
) {
    let covers = |parts: u32, place: usize| parts >> place & 1 != 0;
    let priority = |model: &ArmorModel| model.priorities[sex];
    let new = priority(&model.data);
    for place in (0..PLACES).filter(|&place| covers(armor.data.body_parts, place)) {
        let Some(old) = places[place] else { continue };
        let is_same = if old.shows { old.armor == armor.id } else { old.model.id == model.id };
        if is_same {
            continue;
        }
        if old.shows {
            for other in &mut *places {
                other.take_if(|other| other.model.id == old.model.id);
            }
        } else if new > priority(&old.model.data) {
            places[place] = None;
        }
    }
    let mut is_shown = false;
    for place in (0..PLACES).filter(|&place| covers(model.data.body_parts, place)) {
        if let Some(old) = places[place] {
            let is_higher = priority(&old.model.data) > new && (!old.shows || is_shown);
            // The original always looks at the textures for men here.
            let swaps = old.model.data.skin_swaps[0].and_then(|list| forms.get(list));
            let is_first = old.model.id != model.id
                && priority(&old.model.data) == new
                && swaps.is_none_or(|list| list.data.forms.is_empty());
            if is_higher || is_first {
                continue;
            }
        }
        let shows = !is_shown && covers(armor.data.body_parts, place);
        is_shown |= shows;
        places[place] = Some(Layer { armor: armor.id, model, shows });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forms, record};

    const HUMAN: u32 = 0x800;
    const GHOUL: u32 = 0x801;

    fn race(id: u32, fields: &[(&str, &[u8])]) -> Vec<u8> {
        record("RACE", id, 0, fields)
    }

    /// A model for a race on these places, with a priority and a file for men.
    fn model(id: u32, race: u32, places: u32, priority: u8, more: &[(&str, &[u8])]) -> Vec<u8> {
        let file = format!("{id:x}.nif\0");
        let priorities = [priority, priority, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let fields: [(&str, &[u8]); 4] = [
            ("BOD2", &places.to_le_bytes()),
            ("RNAM", &race.to_le_bytes()),
            ("DNAM", &priorities),
            ("MOD2", file.as_bytes()),
        ];
        record("ARMA", id, 0, &[&fields[..], more].concat())
    }

    /// A piece on these places, with its number and its models with theirs.
    fn piece(id: u32, places: u32, index: u16, models: &[(u16, u32)]) -> Vec<u8> {
        let models: Vec<_> = models.iter().map(|(number, model)| (number.to_le_bytes(), model.to_le_bytes())).collect();
        let (places, index) = (places.to_le_bytes(), [0, index, 0, 0].map(u16::to_le_bytes));
        let mut fields: Vec<(&str, &[u8])> = vec![("BOD2", &places), ("FNAM", index.as_flattened())];
        fields.extend(models.iter().flat_map(|(number, model)| [("INDX", &number[..]), ("MODL", &model[..])]));
        record("ARMO", id, 0, &fields)
    }

    fn seen(forms: &Forms, worn: &[u32], race: u32, is_female: bool) -> Vec<String> {
        let worn = worn.iter().map(|&id| forms.armor.get(FormId(id)).unwrap());
        let models = models_on(worn, forms.races.get(FormId(race)).unwrap(), is_female, forms);
        models.into_iter().map(|look| look.model.path.clone().unwrap()).collect()
    }

    #[test]
    fn clothes_cover_what_is_below() {
        let forms = forms(&[
            race(HUMAN, &[]),
            race(GHOUL, &[("RNAM", &HUMAN.to_le_bytes())]),
            model(0x900, HUMAN, 0b01, 0, &[]),
            model(0x901, HUMAN, 0b10, 0, &[]),
            model(0x902, HUMAN, 0b11, 5, &[("MOD3", b"coat of a woman.nif\0")]),
            model(0x903, GHOUL, 0b01, 9, &[]),
            piece(0xa00, 0b11, 0, &[(0, 0x900), (0, 0x901)]),
            piece(0xa01, 0b01, 0, &[(0, 0x902)]),
            piece(0xa02, 0b01, 0, &[(0, 0x903)]),
        ]);
        assert_eq!(seen(&forms, &[0xa00], HUMAN, false), ["900.nif", "901.nif"]);
        // The coat is only on the first place, but its model covers both.
        assert_eq!(seen(&forms, &[0xa00, 0xa01], HUMAN, false), ["902.nif"]);
        assert_eq!(seen(&forms, &[0xa00, 0xa01], HUMAN, true), ["coat of a woman.nif"]);
        // The armor of humans fits ghouls, but not the other way around.
        assert_eq!(seen(&forms, &[0xa00], GHOUL, true), ["900.nif", "901.nif"]);
        assert_eq!(seen(&forms, &[0xa00, 0xa02], HUMAN, false), ["900.nif", "901.nif"]);
        assert_eq!(seen(&forms, &[0xa00, 0xa02], GHOUL, false), ["903.nif", "901.nif"]);
    }

    #[test]
    fn the_number_of_a_piece_chooses_its_models() {
        let models = [(0, 0x900), (1, 0x901), (3, 0x902)];
        let forms = forms(&[
            race(HUMAN, &[]),
            model(0x900, HUMAN, 1 << 0, 0, &[]),
            model(0x901, HUMAN, 1 << 1, 0, &[]),
            model(0x902, HUMAN, 1 << 2, 0, &[]),
            piece(0xa00, 0b111, 0, &models),
            piece(0xa01, 0b111, 1, &models),
            piece(0xa02, 0b111, 2, &models),
            piece(0xa03, 0b111, 3, &models),
        ]);
        let seen = |piece| seen(&forms, &[piece], HUMAN, false);
        assert_eq!(seen(0xa00), ["900.nif"]);
        assert_eq!(seen(0xa01), ["900.nif", "901.nif"]);
        // There is none with the number 2, so the one below it is taken.
        assert_eq!(seen(0xa02), ["900.nif", "901.nif"]);
        assert_eq!(seen(0xa03), ["900.nif", "902.nif"]);
    }

    #[test]
    fn races_in_a_circle_end() {
        let forms = forms(&[
            race(HUMAN, &[("RNAM", &GHOUL.to_le_bytes())]),
            race(GHOUL, &[("RNAM", &HUMAN.to_le_bytes())]),
            model(0x900, 0x802, 1, 0, &[]),
            piece(0xa00, 1, 0, &[(0, 0x900)]),
        ]);
        assert_eq!(seen(&forms, &[0xa00], HUMAN, false), [""; 0]);
    }
}
