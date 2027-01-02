//! The parts that one sees on a frame, and putting things on it or taking them from it.
//!
//! Some things, such as cores, have a part that stands for them: a recipe makes it out of them. Pieces have parts of
//! their own. A frame shows all of these as if they were its own parts.

use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    activator::Furniture,
    equipment::Armor,
    instance::{Assembly, Attached},
    keyword::Keyword,
    part::{Part, Recipe},
};

use super::{Frame, SuitForms, core_change::first_removal};
use crate::inventory::{
    Held, Inventory, Particulars, Stack,
    moving::{Exchange, Holder, Reason, Removal},
};

/// What a recipe needs first.
fn first_ingredient(recipe: &Form<Recipe>) -> Option<FormId> {
    recipe.data.ingredients.first().map(|(object, _)| object.id)
}

/// The recipes that there are, each with the part that it makes.
fn recipes_of_parts(forms: &Forms) -> impl Iterator<Item = (&Form<Recipe>, &Form<Part>)> {
    let recipes = forms.recipes.iter().filter(|recipe| !recipe.is_deleted());
    recipes.filter_map(|recipe| Some((recipe, forms.parts.get(recipe.data.product?.id)?)))
}

/// The part that stands for a thing: what the first recipe makes that needs the thing before all else.
pub fn part_made_from(object: FormId, forms: &Forms) -> Option<Link<Part>> {
    let mut recipes = recipes_of_parts(forms);
    recipes.find(|(recipe, _)| first_ingredient(recipe) == Some(object)).map(|(_, part)| Link::new(part.id))
}

/// The thing that a part stands for.
pub fn object_of_part(part: Link<Part>, forms: &Forms) -> Option<FormId> {
    let mut recipes = recipes_of_parts(forms).filter(|(_, made)| made.id == part.id);
    recipes.find_map(|(recipe, _)| first_ingredient(recipe))
}

/// The place where a part is attached.
fn place_of(part: Link<Part>, forms: &Forms) -> Option<Option<Link<Keyword>>> {
    Some(forms.get(part)?.data.attach_point)
}

/// Puts a part into the first place with its label, where another one goes. What was on that stays.
pub(super) fn attach(assembly: &mut Assembly, part: Link<Part>, forms: &Forms) {
    const IS_COLLECTION: u32 = 1 << 7;
    let place = place_of(part, forms);
    assembly.parts.retain(|old| {
        let is_collection = forms.get(old.part).is_none_or(|old| old.flags & IS_COLLECTION != 0);
        old.index != 0 || is_collection || place_of(old.part, forms) != place
    });
    assembly.parts.push(Attached { part, index: 0, rank: 1, is_disabled: false });
}

/// A piece that a menu shows on a frame before it is there.
#[derive(Clone, Debug)]
pub struct Preview {
    /// What it is.
    pub object: FormId,
    /// What makes it differ from others of its kind.
    pub stack: Stack,
}

/// The parts that one sees on a frame with these things in it. Without any things, it has none.
///
/// `fits` says whether the model of a part finds its place on the model of the frame. With a `preview`, pieces that
/// cover the same as that are left out.
pub fn looks_of(
    inventory: &Inventory,
    preview: Option<&Preview>,
    known: &SuitForms,
    fits: impl Fn(Link<Part>) -> bool,
    forms: &Forms,
) -> Option<Assembly> {
    let mut all = inventory.clone();
    if let Some(Preview { object, stack }) = preview {
        all.add(*object, stack.clone(), forms);
    }
    let covers = preview.and_then(|preview| forms.armor.get(preview.object)).map(|armor| armor.data.body_parts);
    let is_hidden = |armor: &Form<Armor>, stack: &Stack| {
        let Some((preview, covers)) = preview.zip(covers) else { return false };
        let is_it = preview.object == armor.id && preview.stack.can_join(stack, forms);
        !is_it && covers & armor.data.body_parts != 0
    };
    let mut looks = Assembly::default();
    for held in all.held() {
        if let Some(armor) = forms.armor.get(held.object()) {
            let shown = held.stacks().iter().filter(|stack| !is_hidden(armor, stack));
            let own = shown.filter_map(|stack| stack.particulars.assembly.as_ref()).flat_map(|own| &own.parts);
            for part in own.filter(|part| !part.is_disabled && fits(part.part)) {
                attach(&mut looks, part.part, forms);
            }
        } else if known.is_core(held.object(), forms)
            && let Some(part) = part_made_from(held.object(), forms)
        {
            attach(&mut looks, part, forms);
        }
    }
    (!all.is_empty()).then_some(looks)
}

/// What came of putting something on a frame or taking it from there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exchanged {
    /// What the player got back for it, in order.
    pub returned: Vec<FormId>,
    /// Whether a new core begins hidden, as an animation puts it in. Then
    /// [`FrameChanged`](super::Deed::FrameChanged) says so.
    pub hides_core: bool,
}

/// Something that the player put into a frame.
#[derive(Clone, Copy, Debug)]
pub struct Gift<'a> {
    /// What it is.
    pub object: FormId,
    /// What makes it differ from others of its kind.
    pub own: &'a Particulars,
    /// Whether the frame has a model.
    pub is_seen: bool,
}

/// The player, who puts things on a frame.
#[derive(Debug)]
pub struct Giver<'a> {
    /// The player.
    pub holder: &'a Holder,
    /// What they have.
    pub inventory: &'a mut Inventory,
}

impl Frame<'_> {
    /// Gives one thing back to the player.
    fn give_back(&mut self, object: FormId, stack: usize, giver: &mut Giver<'_>, exchange: &mut Exchange<'_>) {
        let to = (giver.holder, &mut *giver.inventory);
        let removal = Removal { stacks: &[stack], ..first_removal(object) };
        self.inventory.hand_over(self.holder, removal, Reason::Ordinary, to, exchange);
    }

    /// Something was taken from the frame. Its part goes.
    pub fn taken(&mut self, object: FormId, forms: &Forms) {
        let Some(part) = part_made_from(object, forms) else { return };
        let Some(looks) = self.looks else { return };
        if looks.parts.iter().any(|old| old.part == part && !old.is_disabled) {
            looks.detach(part, Assembly::ANY_PLACE);
        }
    }

    /// Something was put into the frame, which is furniture of this kind. What it replaces goes back to the player, and
    /// so does the thing itself if it does not belong on a frame.
    pub fn given(
        &mut self,
        gift: Gift<'_>,
        furniture: &Furniture,
        giver: &mut Giver<'_>,
        known: &SuitForms,
        exchange: &mut Exchange<'_>,
    ) -> Exchanged {
        let Gift { object, own, is_seen } = gift;
        let forms = exchange.forms;
        let mut done = Exchanged::default();
        let place = |part: Link<Part>| place_of(part, forms).flatten();
        let part = part_made_from(object, forms).filter(|part| {
            let is_for_armor = forms.get(*part).is_some_and(|part| part.data.target == Some(Armor::TAG));
            is_for_armor && place(*part).is_some_and(|place| furniture.attach_points.contains(&Some(place)))
        });
        if let Some(part) = part {
            let is_core = known.is_core(object, forms);
            let old = self.looks.iter().flat_map(|looks| &looks.parts).filter(|old| !old.is_disabled);
            let old = old.map(|old| old.part).find(|old| place(*old) == place(part));
            match old.and_then(|old| object_of_part(old, forms)) {
                Some(_) if is_core => done.hides_core = true,
                Some(replaced) => {
                    self.give_back(replaced, 0, giver, exchange);
                    done.returned.push(replaced);
                }
                None => {}
            }
            let looks = self.looks.get_or_insert_default();
            if old != Some(part) {
                if let Some(old) = old {
                    looks.detach(old, Assembly::ANY_PLACE);
                }
                attach(looks, part, forms);
                done.hides_core |= is_core && is_seen;
            }
        } else if let Some(piece) =
            forms.armor.get(object).filter(|armor| known.is_piece(armor) && !own.item.is_broken())
        {
            if let Some((replaced, stack)) = self.piece_replaced_by(piece, own, forms) {
                self.give_back(replaced, stack, giver, exchange);
                done.returned.push(replaced);
            }
        } else {
            self.give_back(object, 0, giver, exchange);
            done.returned.push(object);
        }
        done
    }

    /// The piece on the frame that covers the same as a new one, which is there already, and its stack.
    fn piece_replaced_by(&self, new: &Form<Armor>, own: &Particulars, forms: &Forms) -> Option<(FormId, usize)> {
        let covers_same = |held: &&Held| {
            let armor = forms.armor.get(held.object());
            armor.is_some_and(|armor| armor.data.body_parts & new.data.body_parts != 0)
        };
        self.inventory.held().iter().filter(covers_same).find_map(|held| {
            if held.object() != new.id {
                return Some((held.object(), 0));
            }
            if held.stacks().first().is_some_and(|stack| stack.count > 1) {
                return Some((held.object(), 0));
            }
            let other = held.stacks().iter().position(|stack| !stack.particulars.can_join(own, forms));
            other.map(|stack| (held.object(), stack))
        })
    }
}
