//! What the game does with forms when it has read all plugins: it looks for the forms that they link to.
//!
//! [`Link`]s stay numbers here, and one that leads nowhere gives nothing when it is followed. What is left are lists
//! that lose what does not exist, links whose type does not say all that the game wants, and values that depend on
//! other forms.

use std::collections::HashMap;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    answer::Answer,
    component::Component,
    furnishing::{MovableStatic, Static},
    head::HeadPart,
    item::MiscItem,
    keyword::{Keyword, KeywordKind},
    magic::{Enchantment, Ingestible, Ingredient, Spell},
    scene::{Scene, SceneActor},
    sound::Sound,
};

/// The types of what can be in the world or in an inventory, which the original calls bound objects.
pub const OBJECTS: [Tag; 42] = [
    Tag(*b"ACTI"),
    Tag(*b"ADDN"),
    Tag(*b"ALCH"),
    Tag(*b"AMMO"),
    Tag(*b"ARMO"),
    Tag(*b"ARTO"),
    Tag(*b"ASPC"),
    Tag(*b"BNDS"),
    Tag(*b"BOOK"),
    Tag(*b"CMPO"),
    Tag(*b"CONT"),
    Tag(*b"DOOR"),
    Tag(*b"DUAL"),
    Tag(*b"ENCH"),
    Tag(*b"EXPL"),
    Tag(*b"FLOR"),
    Tag(*b"FURN"),
    Tag(*b"GRAS"),
    Tag(*b"HAZD"),
    Tag(*b"IDLM"),
    Tag(*b"INGR"),
    Tag(*b"KEYM"),
    Tag(*b"LIGH"),
    Tag(*b"LVLI"),
    Tag(*b"LVLN"),
    Tag(*b"LVSP"),
    Tag(*b"MISC"),
    Tag(*b"MSTT"),
    Tag(*b"NOTE"),
    Tag(*b"NPC_"),
    Tag(*b"PROJ"),
    Tag(*b"SCOL"),
    Tag(*b"SCRL"),
    Tag(*b"SLGM"),
    Tag(*b"SOUN"),
    Tag(*b"SPEL"),
    Tag(*b"STAT"),
    Tag(*b"TACT"),
    Tag(*b"TERM"),
    Tag(*b"TREE"),
    Tag(*b"TXST"),
    Tag(*b"WEAP"),
];

/// The types of what stands around. The original takes what physics can move for a kind of the others.
pub(crate) const STATICS: [Tag; 2] = [Static::TAG, MovableStatic::TAG];

/// The types of what has effects of magic.
pub(crate) const MAGIC: [Tag; 5] = [Spell::TAG, Enchantment::TAG, Ingestible::TAG, Ingredient::TAG, Tag(*b"SCRL")];

/// Takes entries out of a list, and puts the last one in the place of each, as the original does with some lists.
pub(crate) fn keep_by_swapping<T>(list: &mut Vec<T>, keeps: impl Fn(&T) -> bool) {
    let mut place = 0;
    while let Some(entry) = list.get(place) {
        if keeps(entry) {
            place += 1;
        } else {
            list.swap_remove(place);
        }
    }
}

impl Forms {
    /// Whether there is a form with this number, whatever its type is.
    pub(crate) fn exists<T>(&self, link: Link<T>) -> bool {
        self.type_of(link.id).is_some()
    }

    /// Whether a link leads to a form of its type.
    pub(crate) fn has<T: FormType>(&self, link: Link<T>) -> bool {
        self.type_of(link.id) == Some(T::TAG)
    }

    /// Takes links out of a list that lead nowhere.
    pub(crate) fn keep<T: FormType>(&self, links: &mut Vec<Option<Link<T>>>) {
        links.retain(|link| link.is_some_and(|link| self.has(link)));
    }

    /// Takes links out of a list that lead to no form of these types.
    pub(crate) fn keep_types(&self, links: &mut Vec<Option<Link<Any>>>, types: &[Tag]) {
        links.retain(|link| link.is_some_and(|link| self.is_any(link.id, types)));
    }

    /// Takes a link away that leads to no form of these types.
    pub(crate) fn only(&self, link: &mut Option<Link<Any>>, types: &[Tag]) {
        *link = link.filter(|link| self.is_any(link.id, types));
    }

    /// Whether a form has one of these types.
    pub(crate) fn is_any(&self, id: FormId, types: &[Tag]) -> bool {
        self.type_of(id).is_some_and(|tag| types.contains(&tag))
    }

    /// Lets a link lead to what is heard. A sound in the world stands for the one that it has.
    pub(crate) fn link_sound<T>(&self, link: &mut Option<Link<T>>) {
        *link = link
            .and_then(|link| {
                let placed = self.placed_sounds.get(link.id).map(|placed| placed.data.sound);
                placed.unwrap_or_else(|| Some(Link::<Sound>::new(link.id))).filter(|&sound| self.has(sound))
            })
            .map(|sound| Link::new(sound.id));
    }

    /// Links sounds for something, such as an event, and takes those out that do not exist. What had none from the start
    /// stays.
    pub(crate) fn link_sounds<K>(&self, sounds: &mut Vec<(K, Option<Link<Sound>>)>) {
        sounds.retain_mut(|(_, sound)| {
            let had_sound = sound.is_some();
            self.link_sound(sound);
            sound.is_some() || !had_sound
        });
    }

    /// Takes a label away that does not exist or labels something else.
    pub(crate) fn link_label(&self, label: &mut Option<Link<Keyword>>, kind: KeywordKind) {
        *label = label.filter(|&label| self.get(label).is_some_and(|label| label.data.kind == kind));
    }

    /// The same for each label of a list, which stays as long as it is.
    pub(crate) fn link_labels(&self, labels: &mut [Option<Link<Keyword>>], kind: KeywordKind) {
        labels.iter_mut().for_each(|label| self.link_label(label, kind));
    }
}

/// What depends on other forms of the same type.
impl Forms {
    pub(crate) fn link_own_types(&mut self) {
        self.link_extra_parts();
        self.copy_base_armor();
        self.price_scrap();
        self.take_from_groups();
        self.let_player_talk();
    }

    /// Lets scenes go on in which the player chooses what to say, whatever their actors say. Templates decide that.
    fn let_player_talk(&mut self) {
        let scenes: HashMap<FormId, _> =
            self.scenes.iter().map(|scene| (scene.id, (scene.data.template, scene.data.flags))).collect();
        self.scenes.change(|scene| {
            let of = |template: Option<Link<Scene>>| template.and_then(|template| scenes.get(&template.id));
            let templates = std::iter::successors(scenes.get(&scene.id), |(template, _)| of(*template));
            // Templates that lead back to each other would keep the original busy forever.
            let first = templates.take(scenes.len()).last();
            if first.is_some_and(|(_, flags)| flags & Scene::PLAYER_TALKS != 0) {
                scene.data.keep_going(SceneActor::DIALOGUE);
            }
        });
    }

    /// Leaves out parts that come with parts of heads, but are none of those or are for the other sex.
    fn link_extra_parts(&mut self) {
        let flags: HashMap<FormId, u8> = self.head_parts.iter().map(|part| (part.id, part.data.flags)).collect();
        self.head_parts.change(|part| {
            let other_sex = match part.data.flags {
                of if of & HeadPart::FOR_WOMEN != 0 => HeadPart::FOR_MEN,
                of if of & HeadPart::FOR_MEN != 0 => HeadPart::FOR_WOMEN,
                _ => 0,
            };
            part.data.extra_parts.retain(|extra| {
                let extra = extra.and_then(|extra| flags.get(&extra.id));
                extra.is_some_and(|flags| flags & HeadPart::IS_EXTRA != 0 && flags & other_sex == 0)
            });
        });
    }

    /// Gives armor that is made from other armor most of what that has.
    fn copy_base_armor(&mut self) {
        let mut left: Vec<FormId> =
            self.armor.iter().filter(|armor| armor.data.base.is_some()).map(|it| it.id).collect();
        // Those whose base has one itself wait for it. Armor that is its own base would keep the original busy forever.
        while !left.is_empty() {
            let (waiting, ready): (Vec<_>, Vec<_>) = left.iter().partition(|&&id| {
                self.armor.get(id).and_then(|armor| armor.data.base).is_some_and(|base| left.contains(&base.id))
            });
            if ready.is_empty() {
                return;
            }
            for id in ready {
                let base =
                    self.armor.get(id).and_then(|armor| armor.data.base).and_then(|base| self.get(base)).cloned();
                let Some(mut base) = base else { continue };
                // Places for parts that do not exist are not copied.
                for template in &mut base.templates {
                    template.modifications.attachments.retain(|it| it.part.is_some_and(|part| self.has(part)));
                }
                if let Some(armor) = self.armor.get_mut(id) {
                    armor.data.copy(&base.data);
                    armor.templates = base.templates;
                }
            }
            left = waiting;
        }
    }

    /// Gives answers what the groups that they are in say, one after the other in the order of their topics.
    fn take_from_groups(&mut self) {
        for topic in self.topics.iter() {
            for &link in &topic.data.answers {
                let Some(answer) = self.answers.get(link.id) else { continue };
                let is_group = answer.flags & Answer::IS_GROUP != 0;
                let group = answer.data.group.and_then(|group| self.answers.get(group.id));
                // A group is in no other one.
                let group = group.filter(|_| !is_group).map(|group| group.data.clone());
                let Some(answer) = self.answers.get_mut(link.id) else { continue };
                match group {
                    Some(group) => answer.data.take_from(&group),
                    None => answer.data.group = None,
                }
            }
        }
    }

    /// Gives scrap the price of what it is made of.
    fn price_scrap(&mut self) {
        let prices: HashMap<FormId, i32> = self.components.iter().map(|it| (it.id, it.data.value)).collect();
        self.misc_items.change(|item| {
            if item.flags & MiscItem::IS_WORTH_ITS_COMPONENTS != 0 {
                let price = |&(component, count): &(Link<Component>, u32)| {
                    prices.get(&component.id).map_or(0, |price| price.wrapping_mul(count.cast_signed()))
                };
                item.data.item.worth.price = item.data.components.iter().map(price).fold(0, i32::wrapping_add);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Forms,
        component::Component,
        equipment::{Armor, ArmorModel},
        head::HeadPart,
        item::MiscItem,
        list::FormList,
        made_up::{forms, numbers, record},
        quest::Quest,
        scene::Scene,
    };

    /// The number of a form that does not exist.
    const MISSING: u32 = 0x999;

    fn finished(records: &[Vec<u8>]) -> Forms {
        let mut forms = forms(records);
        forms.finish();
        forms
    }

    #[test]
    fn lists_lose_what_does_not_exist() {
        let forms = finished(&[record(
            FormList::TAG,
            1,
            &[(b"LNAM", numbers(&[1])), (b"LNAM", numbers(&[MISSING])), (b"LNAM", numbers(&[1]))],
        )]);
        let list = &forms.lists.get(FormId(1)).unwrap().data.forms;
        assert_eq!(list.iter().map(|form| form.unwrap().id.0).collect::<Vec<_>>(), [1, 1]);
    }

    #[test]
    fn armor_takes_what_its_base_has_from_its_base() {
        let armor = |id, base: u32, price| {
            let name = b"FULL".map(|_| b'0' + id as u8);
            let worn = [(b"INDX", vec![0, 0]), (b"MODL", numbers(&[9]))];
            let own = [(b"EDID", name.to_vec()), (b"TNAM", numbers(&[base])), (b"DATA", numbers(&[price, 0, 0]))];
            record(Armor::TAG, id, &[&own[..], &worn[..]].concat())
        };
        // The second is made from the third, the third from the first, and the last two from each other.
        let forms = finished(&[
            armor(1, 0, 10),
            armor(2, 3, 20),
            armor(3, 1, 30),
            armor(4, MISSING, 40),
            armor(5, 6, 50),
            armor(6, 5, 60),
            record(ArmorModel::TAG, 9, &[]),
        ]);
        let prices = [1, 2, 3, 4, 5, 6].map(|id| forms.armor.get(FormId(id)).unwrap().data.price);
        assert_eq!(prices, [10, 10, 10, 40, 50, 60]);
        assert!(forms.armor.iter().all(|armor| armor.data.worn.len() == 1));
    }

    #[test]
    fn scrap_costs_what_it_is_made_of() {
        let item = |id, flags: u32| {
            let made_of = [7, 2, MISSING, 5, 8, 1];
            let mut item = record(MiscItem::TAG, id, &[(b"DATA", numbers(&[100, 0])), (b"CVPA", numbers(&made_of))]);
            item[8..12].copy_from_slice(&flags.to_le_bytes());
            item
        };
        let component = |id, price| record(Component::TAG, id, &[(b"DATA", numbers(&[price]))]);
        let forms =
            finished(&[item(1, 0), item(2, MiscItem::IS_WORTH_ITS_COMPONENTS), component(7, 30), component(8, 4)]);
        let price = |id| forms.misc_items.get(FormId(id)).unwrap().data.item.worth.price;
        assert_eq!([price(1), price(2)], [100, 64]);
    }

    #[test]
    fn heads_only_get_parts_for_them() {
        /// The bits of parts for men, for women, and of those that only come with others.
        const MEN: u8 = 1 << 1;
        const WOMEN: u8 = 1 << 2;
        const EXTRA: u8 = 1 << 3;
        let part = |id, flags: u8, others: &[u32]| {
            let others = others.iter().map(|&other| (b"HNAM", numbers(&[other])));
            record(HeadPart::TAG, id, &[(b"DATA", vec![flags])].into_iter().chain(others).collect::<Vec<_>>())
        };
        let forms = finished(&[
            part(1, MEN, &[2, 3, 4, 5, MISSING]),
            part(2, EXTRA, &[]),
            part(3, EXTRA | WOMEN, &[]),
            part(4, MEN, &[]),
            part(5, EXTRA | MEN, &[]),
        ]);
        let others = &forms.head_parts.get(FormId(1)).unwrap().data.extra_parts;
        assert_eq!(others.iter().map(|part| part.unwrap().id.0).collect::<Vec<_>>(), [5, 2]);
    }

    #[test]
    fn scenes_need_a_quest_with_their_actors() {
        let scene = |id, quest: u32, flags: u32, template: u32| {
            let links = [(b"PNAM", numbers(&[quest])), (b"TNAM", numbers(&[template])), (b"FNAM", numbers(&[flags]))];
            let actors = [(MISSING, 1_u32), (4, 2)].map(|(alias, progression)| {
                [(b"ALID", numbers(&[alias])), (b"LNAM", numbers(&[0])), (b"DNAM", numbers(&[progression << 4]))]
            });
            record(Scene::TAG, id, &[actors.as_flattened(), &links].concat())
        };
        let quest = record(Quest::TAG, 1, &[(b"ALST", numbers(&[4])), (b"ALED", Vec::new())]);
        let forms = finished(&[
            quest,
            scene(2, MISSING, 0, 0),
            scene(3, 1, 0, 0),
            scene(4, 1, Scene::PLAYER_TALKS, 0),
            // Templates decide, also if they lead back to each other.
            scene(5, 1, 0, 4),
            scene(6, 1, Scene::PLAYER_TALKS, 3),
            scene(7, 1, 0, 8),
            scene(8, 1, 0, 7),
        ]);
        let actors = |id| {
            let actors = &forms.scenes.get(FormId(id)).unwrap().data.actors;
            actors.iter().map(|actor| (actor.alias, actor.progression >> 4)).collect::<Vec<_>>()
        };
        assert_eq!(actors(2), []);
        // The bits stay at their place.
        assert_eq!(actors(3), [(4, 1)]);
        assert_eq!([4, 5, 6, 7, 8].map(|id| actors(id)[0].1), [0, 0, 1, 1, 1]);
    }
}
