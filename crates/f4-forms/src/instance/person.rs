//! What people made of parts are with them, such as robots.

use f4_core::random::Random;

use super::{
    Assembly,
    change::{Addition, Additions, Change, NumberMut},
};
use crate::{
    Form, FormId, Link,
    draw::{Draw, Levels},
    keyword::Keyword,
    leveled::LeveledItem,
    person::Person,
    template::Operation,
};

/// A person with parts.
#[derive(Clone, Debug)]
pub struct MadePerson<'a> {
    /// The form, which has all that no part can change.
    pub form: &'a Form<Person>,
    /// Labels, magic and materials. The labels are also those of the race.
    pub additions: Additions<'a>,
    /// What is added to the experience for killing the person.
    pub experience: i16,
    /// What the person has because of the parts. Something can be there more than once.
    pub contents: Vec<FormId>,
}

impl<'a> MadePerson<'a> {
    /// Applies what the parts change. The dice choose what the person gets from leveled lists.
    ///
    /// Parts cannot multiply a number of a person: for this, unlike for weapons, the original takes 0 as what it was.
    pub fn new(form: &'a Form<Person>, assembly: &Assembly, draw: &Draw<'a>, random: &mut Random) -> Self {
        let mut made = Self::without_parts(form, draw);
        for change in assembly.changes(form.into(), draw.forms) {
            made.apply(&change, draw, random);
        }
        made
    }

    pub(super) fn apply(&mut self, change: &Change, draw: &Draw<'a>, random: &mut Random) {
        match change.property {
            0 => self.additions.apply(Addition::Keyword, change, draw.forms),
            1 => self.change_contents(change, draw, random),
            2 => change.apply_to(NumberMut::from(&mut self.experience), 0.0),
            3 => self.additions.apply(Addition::Enchantment, change, draw.forms),
            4 => self.additions.apply(Addition::Color { original: 0.0 }, change, draw.forms),
            5 => self.additions.apply(Addition::MaterialSwap, change, draw.forms),
            // The editor has no more.
            _ => {}
        }
    }

    /// The person as the form says.
    fn without_parts(form: &'a Form<Person>, draw: &Draw<'a>) -> Self {
        let mut keywords: Vec<Link<Keyword>> = form.data.keywords.0.clone();
        if let Some(race) = form.data.race.and_then(|race| draw.forms.get(race)) {
            for &keyword in &race.data.keywords.0 {
                if !keywords.contains(&keyword) {
                    keywords.push(keyword);
                }
            }
        }
        Self { form, additions: Additions::new(keywords), experience: form.data.stats.experience, contents: Vec::new() }
    }

    fn change_contents(&mut self, change: &Change, draw: &Draw<'_>, random: &mut Random) {
        let Some(id) = change.any_form(draw.forms) else { return };
        match change.operation {
            Operation::Multiply => {
                if let Some(place) = self.contents.iter().position(|other| *other == id) {
                    self.contents.remove(place);
                }
                return;
            }
            Operation::Set => self.contents.clear(),
            Operation::Add => {}
            Operation::Other => return,
        }
        if draw.forms.get(Link::<LeveledItem>::new(id)).is_none() {
            self.contents.push(id);
            return;
        }
        let draw = Draw { is_limited_to_player: true, levels: Levels::OfList, ..*draw };
        let taken = draw.take(id, draw.player_level, 1, random);
        self.contents.extend(taken.into_iter().map(|taken| taken.form));
    }
}
