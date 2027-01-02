//! Which limbs pieces of power armor protect, and which armor stands for a frame.

use f4_ai::values::Known;
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::{ActorValue, ActorValueKind},
    body::BodyParts,
    equipment::Armor,
    keyword::Keyword,
    list::Outfit,
    race::Race,
};

use super::{Change, Deed, SuitForms, ValueChange};
use crate::{
    equipment::Body,
    inventory::{Inventory, Stack, worth::Carried},
};

/// The conditions of the pieces: head, torso, left and right arm, left and right leg.
///
/// They are those of the limbs of the race for power armor. At 0, nothing protects a limb.
pub const CONDITIONS: [Known; 6] = [
    Known::PowerArmorHeadCondition,
    Known::PowerArmorTorsoCondition,
    Known::PowerArmorLeftArmCondition,
    Known::PowerArmorRightArmCondition,
    Known::PowerArmorLeftLegCondition,
    Known::PowerArmorRightLegCondition,
];

/// The kind of the head, as [`BodyPartNumbers::kind`](f4_forms::body::BodyPartNumbers::kind) has it.
const HEAD: u8 = 1;

/// Whether armor protects the limb with this condition: whether it covers a part of the body that has this condition for
/// the race that the armor is for.
pub fn protects(armor: &Armor, condition: Link<ActorValue>, forms: &Forms) -> bool {
    let is_condition = forms.get(condition).is_some_and(|value| value.data.kind == ActorValueKind::Condition);
    let race = armor.race.and_then(|race| forms.get(race));
    let Some(race) = race.filter(|_| is_condition) else { return false };
    let covered = (0..32).filter(|part| armor.body_parts & 1 << part != 0);
    covered.filter_map(|part: usize| race.data.part_values[part]).any(|value| value == condition)
}

/// The condition of the limb of a race of this kind.
fn condition_of(race: &Race, kind: u8, forms: &Forms) -> Option<Link<ActorValue>> {
    parts_of(race, forms)?.part(kind)?.numbers.actor_value
}

fn parts_of<'a>(race: &Race, forms: &'a Forms) -> Option<&'a BodyParts> {
    Some(&race.parts(forms)?.data)
}

/// Which of the [`CONDITIONS`] somebody has because of a piece, if it protects any limb.
///
/// `own` is the race of who is inside, and `outer` the one that they have in the armor.
pub fn condition_protected_by(armor: &Armor, own: &Race, outer: &Race, forms: &Forms) -> Option<Link<ActorValue>> {
    let limbs = parts_of(outer, forms)?;
    CONDITIONS.into_iter().map(Known::link).find(|condition| {
        let limb = limbs.part_with_condition(*condition).map(|limb| limb.numbers.kind);
        let inner = limb.and_then(|limb| condition_of(own, limb, forms));
        inner.is_some_and(|inner| protects(armor, inner, forms))
    })
}

/// What is worn. That is always the first stack.
pub(super) fn worn(inventory: &Inventory) -> impl Iterator<Item = (FormId, &Stack)> {
    let first = inventory.held().iter().filter_map(|held| Some((held.object(), held.stacks().first()?)));
    first.filter(|(_, stack)| stack.is_worn())
}

/// Whether a limb is covered by armor, for somebody in power armor. Who has no condition for it cannot be hurt there,
/// which counts as covered.
///
/// For the head it has to be a piece of power armor, as one can keep a hat on inside.
pub fn is_covered(kind: u8, own: &Race, inventory: &Inventory, known: &SuitForms, forms: &Forms) -> bool {
    let Some(condition) = condition_of(own, kind, forms) else { return true };
    let mut armor = worn(inventory).filter_map(|(object, stack)| Some((forms.armor.get(object)?, stack)));
    let Some((armor, stack)) = armor.find(|(armor, _)| protects(&armor.data, condition, forms)) else { return false };
    let labels = || Carried::Armor(armor).labels(stack.particulars.assembly.as_ref(), forms);
    kind != HEAD || known.piece_label.is_some_and(|label| labels().contains(&label))
}

/// The condition of somebody's own head.
pub fn head_condition(own: &Race, forms: &Forms) -> Option<Link<ActorValue>> {
    condition_of(own, HEAD, forms)
}

/// Who gets into power armor, as far as it decides which frame it is.
#[derive(Clone, Copy, Debug)]
pub struct Newcomer<'a> {
    /// What they have.
    pub inventory: &'a Inventory,
    /// Their outfit, as long as they have no model. What they wear is not known then.
    pub outfit: Option<&'a Outfit>,
}

/// The armor that stands for the frame that somebody gets.
///
/// It is the first one that has a label which something has that they wear, or else that is in their outfit.
pub fn new_frame(newcomer: Newcomer<'_>, known: &SuitForms, forms: &Forms) -> Option<FormId> {
    let label = known.frame_label?;
    let frames = || {
        let labels = forms.armor.iter().map(|armor| (armor.id, &armor.data.equipment.keywords.0));
        labels.filter(move |(_, labels)| labels.contains(&label))
    };
    let wears = |wanted: &Link<Keyword>| {
        worn(newcomer.inventory).any(|(object, stack)| {
            let labels =
                |object: Carried<'_>| object.labels(stack.particulars.assembly.as_ref(), forms).contains(wanted);
            Carried::find(forms, object).is_some_and(labels)
        })
    };
    let of_worn = frames().find(|(_, labels)| labels.iter().any(|other| *other != label && wears(other)));
    let of_outfit = || {
        let pieces = newcomer.outfit?.items.iter().flatten().filter_map(|piece| forms.armor.get(piece.id));
        let pieces: Vec<&Form<Armor>> = pieces.collect();
        let has = |label: &Link<Keyword>| pieces.iter().any(|piece| piece.data.equipment.keywords.0.contains(label));
        frames().find(|(_, labels)| labels.iter().any(has))
    };
    let found = of_worn.or_else(of_outfit).map(|(frame, _)| frame);
    found.or(known.frame.map(|frame| frame.id))
}

/// The armor that stands for the frame that somebody wears or had on, or else the usual one.
pub fn frame_in(inventory: &Inventory, known: &SuitForms, forms: &Forms) -> Option<FormId> {
    let has_label = |object: &FormId| {
        let armor = forms.armor.get(*object);
        armor.zip(known.frame_label).is_some_and(|(armor, label)| armor.data.equipment.keywords.0.contains(&label))
    };
    let own = inventory.held().iter().map(|held| held.object()).find(has_label);
    own.or(known.frame.map(|frame| frame.id))
}

impl<B: Body> Change<'_, '_, '_, B> {
    /// The armor that stands for their frame. `is_new` is for a frame that they are about to get.
    pub(super) fn frame_armor(&self, is_new: bool) -> Option<FormId> {
        let (inventory, forms) = (&*self.dressing.inventory, self.forms());
        if !is_new && super::is_inside(self.suit.as_ref()) {
            frame_in(inventory, self.known, forms)
        } else {
            new_frame(Newcomer { inventory, outfit: self.outfit }, self.known, forms)
        }
    }

    /// The condition that somebody has because of a piece.
    fn condition_of_piece(&self, object: FormId) -> Option<Link<ActorValue>> {
        let forms = self.forms();
        let armor = forms.armor.get(object)?;
        condition_protected_by(&armor.data, self.own_race, self.dressing.wearer.race, forms)
    }

    /// A piece was put on, and is so whole, or it was taken off.
    pub(super) fn piece_changed(&mut self, object: FormId, whole: Option<f32>) {
        let is_piece = self.forms().armor.get(object).is_some_and(|armor| self.known.is_piece(armor));
        let Some(condition) = self.condition_of_piece(object).filter(|_| whole.is_some() || is_piece) else { return };
        if whole.is_none() {
            self.deeds.push(Deed::Value(condition, ValueChange::Forget));
        }
        self.deeds.push(Deed::Value(condition, ValueChange::Set(whole.unwrap_or(0.0) * 100.0)));
    }
}
