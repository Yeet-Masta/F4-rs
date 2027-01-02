//! The parts that weapons, armor and furniture are made of, how the whole is named, and what one needs to make it.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    condition::Conditions,
    effect::ArtObject,
    item::{ItemSounds, MiscItem},
    keyword::{Keyword, KeywordKind, Keywords},
    model::SwappedModel,
    record::Field,
    template::Modifications,
};

/// A part of an object, such as a barrel. The files call it an object modification.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// The name that players see.
    pub title: Option<String>,
    /// What the menu says about it.
    pub description: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// Other parts that come with it, and what it changes.
    pub modifications: Modifications,
    /// The label of the places where it can be attached.
    pub attach_point: Option<Link<Keyword>>,
    /// Labels of the places that it has for other parts.
    pub attach_points: Vec<Option<Link<Keyword>>>,
    /// The groups of some of those places. None is there twice.
    pub attach_point_groups: Vec<(Link<Keyword>, u32)>,
    /// Labels of the part itself. Where a leveled list names them, they say how likely the part is.
    pub labels: Vec<Option<Link<Keyword>>>,
    /// Labels that an object must have, all of them, or the part does not fit.
    pub needed_labels: Vec<Option<Link<Keyword>>>,
    /// The type of the objects that it is for.
    pub target: Option<Tag>,
    /// The item that it is while it is not attached.
    pub loose_item: Option<Link<MiscItem>>,
    /// How many better kinds of it there are.
    pub max_rank: u8,
    /// How many more levels than usual there are until parts are better again.
    pub more_levels_per_tier: u8,
    /// Of several parts that change the same, the one with the larger number counts.
    pub priority: i8,
    /// Whether an object can also be without it.
    pub is_optional: bool,
    /// Whether only one of the parts that belong to it is chosen.
    pub is_exclusive: bool,
}

impl Part {
    /// Before this version of the editor's format, the main field had another order, which the port does not read.
    const LEAST: u16 = 0x3f;

    /// Reads the main field. Gives nothing if it ends too early.
    fn read_data(&mut self, field: &mut Field<'_>) -> Option<()> {
        let [attachments, changes] = Modifications::read_counts(field)?;
        [self.is_optional, self.is_exclusive] = field.number::<[u8; 2]>()?.map(|flag| flag & 1 != 0);
        self.target = Some(Tag(field.number()?)).filter(|tag| *tag != Tag(*b"NONE"));
        if field.version >= 0x5a {
            self.max_rank = field.number()?;
        }
        if field.version >= 0x6b {
            self.more_levels_per_tier = field.number()?;
        }
        self.attach_point = field.link();
        for _ in 0..field.number::<u32>()? {
            if field.left() < 4 {
                return None;
            }
            self.attach_points.push(field.link());
        }
        for _ in 0..field.number::<u32>()? {
            let label = field.link();
            let group = field.number::<u32>()?;
            let Some(label) = label.filter(|_| group != 0) else { continue };
            match self.attach_point_groups.iter_mut().find(|(other, _)| *other == label) {
                Some((_, old)) => *old = group,
                None => self.attach_point_groups.push((label, group)),
            }
        }
        self.modifications = Modifications::read(field, attachments, changes)?;
        Some(())
    }
}

impl FormType for Part {
    const TAG: Tag = Tag(*b"OMOD");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"DATA" if field.version < Self::LEAST => {}
            b"DATA" => {
                if self.read_data(field).is_none() {
                    field.reject();
                }
            }
            b"NAM1" => field.set(&mut self.priority),
            b"MNAM" => self.needed_labels = field.links(),
            b"FNAM" => self.labels = field.links(),
            b"LNAM" => self.loose_item = field.link(),
            b"ANAM" => self.attach_point = field.link(),
            b"PNAM" => self.attach_points = field.links(),
            // A name for the editor's list.
            b"FLTR" => field.skip(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.link_label(&mut self.attach_point, KeywordKind::AttachPoint);
        forms.link_labels(&mut self.attach_points, KeywordKind::AttachPoint);
        forms.link_labels(&mut self.labels, KeywordKind::InstantiationFilter);
        forms.link_labels(&mut self.needed_labels, KeywordKind::ModAssociation);
    }
}

/// Rules for the names of objects that are made of parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamingRules {
    /// The original's number for the type of the objects, such as 29 for armor and 43 for weapons. Rules with 0 never
    /// give a name.
    pub object_type: u32,
    /// Sets of rules. Of each, one rule adds to the name.
    pub sets: Vec<Vec<NamingRule>>,
}

/// A rule for a name.
#[derive(Clone, Debug, PartialEq)]
pub struct NamingRule {
    /// What it adds to the name.
    pub text: String,
    /// The labels that the object must have.
    pub keywords: Keywords,
    /// A property of the object that must be so, too.
    pub property: Option<PropertyRule>,
    /// Rules with smaller numbers go first.
    pub order: u16,
}

/// How a property of an object must be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropertyRule {
    /// What it is compared with.
    pub value: f32,
    /// The number of the property.
    pub property: u8,
    /// How it is compared.
    pub comparison: u8,
}

impl NamingRules {
    /// How many sets the original has room for. If there are more, it adds their rules to the last one.
    const MOST_SETS: usize = 10;
}

impl FormType for NamingRules {
    const TAG: Tag = Tag(*b"INNR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"UNAM" => self.object_type = field.number().unwrap_or(0),
            b"VNAM" => {
                // How many rules there are, which the next fields show too.
                field.skip();
                if self.sets.len() < Self::MOST_SETS {
                    self.sets.push(Vec::new());
                }
            }
            b"WNAM" => {
                let text = field.translated();
                if let Some(set) = self.sets.last_mut() {
                    set.push(NamingRule { text, keywords: Keywords::default(), property: None, order: 10_000 });
                }
            }
            b"KSIZ" | b"KWDA" | b"XNAM" | b"YNAM" => {
                let Some(rule) = self.sets.last_mut().and_then(|set| set.last_mut()) else { return field.skip() };
                match &field.tag.0 {
                    b"XNAM" if field.left() == 6 => {
                        let value = field.number().unwrap_or(0.0);
                        let [property, comparison] = field.number().unwrap_or([PropertyRule::NONE, 0]);
                        rule.property = Some(PropertyRule { value, property, comparison })
                            .filter(|rule| rule.property != PropertyRule::NONE);
                    }
                    b"XNAM" => field.skip(),
                    b"YNAM" => field.set(&mut rule.order),
                    _ => rule.keywords.read(field),
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.sets.iter_mut().flatten().for_each(|rule| rule.keywords.link(forms));
    }
}

impl PropertyRule {
    /// Stands for no property.
    const NONE: u8 = 0xff;
}

/// How something is made at a workbench.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipe {
    /// What the menu says about it.
    pub description: Option<String>,
    /// What one needs, and how many of it. None is there twice.
    pub ingredients: Vec<(Link<Any>, u32)>,
    /// What one gets: an item, a part, or a list of things to build.
    pub product: Option<Link<Any>>,
    /// How many one gets.
    pub count: u16,
    /// Its place in the menu for building.
    pub priority: u16,
    /// When one can make it.
    pub conditions: Conditions,
    /// The label of the workbench.
    pub workbench: Option<Link<Keyword>>,
    /// Labels of the menus that it is in.
    pub categories: Vec<Option<Link<Keyword>>>,
    /// A picture for the menu.
    pub art: Option<Link<ArtObject>>,
    /// What is heard when somebody takes the product or puts it down.
    pub sounds: ItemSounds,
}

impl FormType for Recipe {
    const TAG: Tag = Tag(*b"COBJ");

    fn again(&self) -> Self {
        Self { count: self.count, priority: self.priority, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DESC" => self.description = Some(field.description()),
            b"FVPA" => self.ingredients = field.links_with_numbers(),
            b"CNAM" => self.product = field.link(),
            b"INTV" => {
                field.set(&mut self.count);
                field.set(&mut self.priority);
            }
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"BNAM" => self.workbench = field.link(),
            b"FNAM" => self.categories = field.links(),
            b"ANAM" => self.art = field.link(),
            b"YNAM" | b"ZNAM" => self.sounds.read(field),
            // The game reads these, and forgets them at once.
            b"NAM1" | b"NAM2" | b"NAM3" => field.skip(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.ingredients.retain(|&(form, _)| forms.exists(form));
        forms.link_labels(&mut self.categories, KeywordKind::RecipeFilter);
        self.sounds.link(forms);
    }
}
