//! What stands in the world and does something, such as doors and containers.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    activator::Terminal,
    class::Properties,
    destructible::Destructible,
    finish::OBJECTS,
    idle::Idle,
    item::Contents,
    keyword::{Keyword, Keywords, LocationRefType},
    list::FormList,
    material::CoverMaterial,
    model::{Model, SwappedModel},
    navmesh::NavMesh,
    record::Field,
    sound::Sound,
};

/// A door.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// The terminal that belongs to it.
    pub terminal: Option<Link<Any>>,
    /// The word for opening it, if it is not the usual one.
    pub open_text: Option<String>,
    /// The word for closing it, if it is not the usual one.
    pub close_text: Option<String>,
    /// What is heard when it opens.
    pub open_sound: Option<Link<Sound>>,
    /// What is heard when it closes.
    pub close_sound: Option<Link<Sound>>,
    /// What is heard while it moves.
    pub loop_sound: Option<Link<Sound>>,
    /// See [`Door::SLIDES`]. The other bits are not known yet.
    pub flags: u8,
    /// Places that it can lead to, of which one is chosen.
    pub destinations: Vec<Option<Link<Any>>>,
}

impl Door {
    /// The flag of one that slides.
    pub const SLIDES: u8 = 1 << 4;
}

impl FormType for Door {
    const TAG: Tag = Tag(*b"DOOR");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"NTRM" => self.terminal = field.link(),
            b"ONAM" => self.open_text = Some(field.translated()),
            b"CNAM" => self.close_text = Some(field.translated()),
            b"SNAM" => self.open_sound = field.link(),
            b"ANAM" => self.close_sound = field.link(),
            b"BNAM" => self.loop_sound = field.link(),
            b"FNAM" => field.set(&mut self.flags),
            b"TNAM" => self.destinations.push(field.link()),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        forms.link_sound(&mut self.open_sound);
        forms.link_sound(&mut self.close_sound);
        forms.link_sound(&mut self.loop_sound);
        forms.only(&mut self.terminal, &[Terminal::TAG]);
    }
}

/// Something with items in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Container {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// What is in it.
    pub contents: Contents,
    /// See the constants. The other bits are not known yet.
    pub flags: u8,
    /// The weight.
    pub weight: f32,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// What it is for the place where it stands.
    pub location_type: Option<Link<LocationRefType>>,
    /// Its actor values.
    pub properties: Properties,
    /// The terminal that belongs to it.
    pub terminal: Option<Link<Any>>,
    /// What is heard when it opens.
    pub open_sound: Option<Link<Sound>>,
    /// What is heard when it closes.
    pub close_sound: Option<Link<Sound>>,
    /// What is heard when all is taken out.
    pub take_all_sound: Option<Link<Sound>>,
    /// The only items that can be put into it.
    pub only: Option<Link<FormList>>,
}

impl Container {
    /// The flag of one that is filled again after some time.
    pub const RESPAWNS: u8 = 1 << 1;
    /// The flag of one whose owner is shown.
    pub const SHOWS_OWNER: u8 = 1 << 2;
}

impl FormType for Container {
    const TAG: Tag = Tag(*b"CONT");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"COCT" | b"CNTO" | b"COED" => self.contents.read(field),
            b"DATA" => {
                field.set(&mut self.flags);
                field.set(&mut self.weight);
            }
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"FTYP" => self.location_type = field.link(),
            b"PRPS" => self.properties = Properties::read(field),
            b"NTRM" => self.terminal = field.link(),
            b"SNAM" => self.open_sound = field.link(),
            b"QNAM" => self.close_sound = field.link(),
            b"TNAM" => self.take_all_sound = field.link(),
            b"ONAM" => self.only = field.link(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        self.contents.link(forms);
        forms.only(&mut self.terminal, &[Terminal::TAG]);
        forms.link_sound(&mut self.open_sound);
        forms.link_sound(&mut self.close_sound);
        forms.link_sound(&mut self.take_all_sound);
    }
}

/// Something that physics can move, but that nobody carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MovableStatic {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// How it breaks.
    pub destructible: Option<Destructible>,
    /// Its labels.
    pub keywords: Keywords,
    /// Its actor values.
    pub properties: Properties,
    /// What is heard all the time.
    pub sound: Option<Link<Sound>>,
    /// What nothing is known to use yet.
    pub flags: u8,
}

impl FormType for MovableStatic {
    const TAG: Tag = Tag(*b"MSTT");

    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => field.set(&mut self.flags),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PRPS" => self.properties = Properties::read(field),
            b"SNAM" => self.sound = field.link(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        if let Some(destructible) = &mut self.destructible {
            destructible.link(forms);
        }
        forms.link_sound(&mut self.sound);
    }
}

/// Something that stays where it is, such as a wall or a tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Static {
    /// The name that players see.
    pub title: Option<String>,
    /// What it looks like.
    pub model: SwappedModel,
    /// Its actor values.
    pub properties: Properties,
    /// What it is for the place where it stands.
    pub location_type: Option<Link<LocationRefType>>,
    /// Where one can walk on it.
    pub navmesh: Option<Box<NavMesh>>,
    /// What covers those parts that look upwards, such as snow.
    pub cover_material: Option<Link<CoverMaterial>>,
    /// How steep a part can be to be covered, in degrees.
    pub cover_angle: f32,
    /// How far leaves move.
    pub leaf_amplitude: f32,
    /// How fast leaves move.
    pub leaf_frequency: f32,
}

impl Default for Static {
    fn default() -> Self {
        Self {
            title: None,
            model: SwappedModel::default(),
            properties: Properties::default(),
            location_type: None,
            navmesh: None,
            cover_material: None,
            cover_angle: 90.0,
            leaf_amplitude: 1.0,
            leaf_frequency: 1.0,
        }
    }
}

impl Static {
    /// The first version of the editor's format that says how leaves move.
    const HAS_LEAVES: u16 = 107;
}

impl FormType for Static {
    const TAG: Tag = Tag(*b"STAT");

    fn again(&self) -> Self {
        Self {
            navmesh: self.navmesh.clone(),
            cover_material: self.cover_material,
            cover_angle: self.cover_angle,
            leaf_amplitude: self.leaf_amplitude,
            leaf_frequency: self.leaf_frequency,
            ..Self::default()
        }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"PRPS" => self.properties = Properties::read(field),
            b"FTYP" => self.location_type = field.link(),
            b"NVNM" => self.navmesh = NavMesh::read(field),
            b"DNAM" => {
                field.set(&mut self.cover_angle);
                self.cover_material = field.link();
                if field.version >= Self::HAS_LEAVES {
                    field.set(&mut self.leaf_amplitude);
                    field.set(&mut self.leaf_frequency);
                }
            }
            // Models for far away, which the game does not read.
            b"MNAM" => field.skip(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.properties.link(forms);
    }
}

/// Something that people only hold during an animation, such as a cigarette.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationObject {
    /// What it looks like.
    pub model: SwappedModel,
    /// The event of the animations that takes it away.
    pub unload_event: Option<String>,
}

impl FormType for AnimationObject {
    const TAG: Tag = Tag(*b"ANIO");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"BNAM" => {
                self.unload_event = Some(field.text()).filter(|event| !event.is_empty()).or(self.unload_event.take());
            }
            _ => self.model.read(field),
        }
    }
}

/// What people do now and then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdleAnimations {
    /// Bits for the order of `list` and for who can use it.
    pub flags: u8,
    /// The animations.
    pub list: Vec<Option<Link<Idle>>>,
    /// How long people wait before they do the next thing, in seconds.
    pub wait: f32,
}

impl IdleAnimations {
    /// Leaves out animations that do not exist or that no event begins.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.list.retain(|idle| {
            let idle = idle.and_then(|idle| forms.get(idle));
            idle.is_some_and(|idle| idle.data.event.as_ref().is_some_and(|event| !event.is_empty()))
        });
    }

    /// Takes what a field says if it is about these.
    pub(crate) fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"IDLF" => field.set(&mut self.flags),
            b"IDLC" => {
                // The original keeps only the lowest byte of a longer number.
                let count = field.rest().first().copied().unwrap_or(0);
                self.list = vec![None; count.into()];
            }
            b"IDLA" if field.left() == self.list.len() * 4 => {
                self.list.iter_mut().for_each(|animation| *animation = field.link());
            }
            b"IDLT" => field.set(&mut self.wait),
            _ => {}
        }
    }
}

/// A place where people do something now and then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdleMarker {
    /// Its labels.
    pub keywords: Keywords,
    /// What editors show there.
    pub model: Model,
    /// What people do there.
    pub animations: IdleAnimations,
    /// How people there move.
    pub archetype: Option<Link<Keyword>>,
    /// How people there do things.
    pub flavor: Option<Link<Keyword>>,
}

impl FormType for IdleMarker {
    const TAG: Tag = Tag(*b"IDLM");

    fn again(&self) -> Self {
        Self { archetype: self.archetype, flavor: self.flavor, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"IDLF" | b"IDLC" | b"IDLA" | b"IDLT" => self.animations.read(field),
            b"PNAM" => self.archetype = field.link(),
            b"QNAM" => self.flavor = field.link(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.animations.link(forms);
    }
}

/// Several objects that stand together and are drawn as one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaticCollection {
    /// The name that players see.
    pub title: Option<String>,
    /// All of them together.
    pub model: SwappedModel,
    /// The objects, and where each one stands. No object is there twice.
    pub objects: Vec<(Link<Any>, Vec<Placement>)>,
    /// The object that the next field is about.
    object: Option<Link<Any>>,
}

/// Where an object of a [`StaticCollection`] stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    /// Its place.
    pub position: [f32; 3],
    /// How it is turned, in radians.
    pub angles: [f32; 3],
    /// How large it is. 1 is normal.
    pub scale: f32,
}

impl StaticCollection {
    /// The file with all objects together, in the folder for meshes. The editor makes it.
    ///
    /// `plugin` is the one that the collection was first in. The original does not use the path in the record.
    pub fn file(plugin: &str, id: FormId) -> String {
        /// The highest byte of forms in small plugins.
        const SMALL: u32 = 0xfe;
        let number = if id.0 >> 24 == SMALL { id.0 & 0xfff } else { id.0 & 0xff_ffff };
        format!("SCOL\\{plugin}\\CM{number:08X}.NIF")
    }
}

impl FormType for StaticCollection {
    const TAG: Tag = Tag(*b"SCOL");

    fn read(&mut self, field: &mut Field<'_>) {
        const SIZE: usize = 28;

        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"ONAM" => self.object = field.link(),
            b"DATA" => {
                let mut placements = Vec::new();
                while field.left() >= SIZE {
                    let mut placement = Placement::default();
                    field.set_all(&mut placement.position);
                    field.set_all(&mut placement.angles);
                    field.set(&mut placement.scale);
                    placements.push(placement);
                }
                let Some(object) = self.object.take().filter(|_| !placements.is_empty()) else { return };
                match self.objects.iter_mut().find(|(other, _)| *other == object) {
                    Some((_, old)) => *old = placements,
                    None => self.objects.push((object, placements)),
                }
            }
            // Categories for the editor.
            b"FLTR" => field.skip(),
            _ => self.model.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.objects.retain(|(object, _)| forms.is_any(object.id, &OBJECTS));
    }
}

/// Objects that editors put into cells together. The game only knows its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackIn;

impl FormType for PackIn {
    const TAG: Tag = Tag(*b"PKIN");

    fn read(&mut self, field: &mut Field<'_>) {
        if matches!(&field.tag.0, b"CNAM" | b"VNAM" | b"FLTR") {
            field.skip();
        }
    }
}
