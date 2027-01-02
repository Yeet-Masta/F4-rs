//! What people can use where it stands: activators, plants, furniture and terminals.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    class::Properties,
    condition::Conditions,
    destructible::Destructible,
    finish::OBJECTS,
    item::{Contents, Holotape},
    keyword::{Keyword, KeywordKind, Keywords, LocationRefType},
    model::SwappedModel,
    navmesh::NavMesh,
    record::Field,
    sound::{Sound, SoundOutput},
    voice::VoiceType,
    water::Water,
};

/// Something that does something when it is used, such as a switch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activator {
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
    /// What it is for the place where it stands.
    pub location_type: Option<Link<LocationRefType>>,
    /// The terminal that belongs to it.
    pub terminal: Option<Link<Any>>,
    /// Where one can walk on it.
    pub navmesh: Option<Box<NavMesh>>,
    /// What is heard all the time.
    pub loop_sound: Option<Link<Sound>>,
    /// What is heard when it is used.
    pub use_sound: Option<Link<Sound>>,
    /// The kind of water that it is.
    pub water: Option<Link<Water>>,
    /// See the constants. The other bits are not known yet.
    pub flags: u16,
    /// The word for using it, if it is not the usual one.
    pub use_text: Option<String>,
    /// When it can be used.
    pub conditions: Conditions,
    /// What it plays, if it is a radio.
    pub radio: Option<RadioReceiver>,
}

/// How a radio plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RadioReceiver {
    /// How its sound gets to the loudspeakers, if not as usual.
    pub output: Option<Link<SoundOutput>>,
    /// Its frequency.
    pub frequency: f32,
    /// How loud it is.
    pub volume: f32,
    /// Whether it is on at first.
    pub is_on: bool,
    /// Whether it has no noise.
    pub is_clear: bool,
}

impl RadioReceiver {
    /// The first version of the editor's format with `output`.
    const HAS_OUTPUT: u16 = 0x5c;
    /// The first version of the editor's format with `is_clear`.
    const HAS_NOISE: u16 = 0x79;

    fn read(field: &mut Field<'_>) -> Self {
        let mut radio = Self::default();
        if field.version >= Self::HAS_OUTPUT {
            radio.output = field.link();
        }
        field.set(&mut radio.frequency);
        field.set(&mut radio.volume);
        field.set_bool(&mut radio.is_on);
        if field.version >= Self::HAS_NOISE {
            field.set_bool(&mut radio.is_clear);
        }
        radio
    }
}

impl Activator {
    /// The flag of one that people do not use on their own.
    pub const IGNORED_BY_SANDBOX: u16 = 1 << 1;
    /// The flag of a radio.
    pub const IS_RADIO: u16 = 1 << 4;

    /// What stays if another record replaces it.
    fn again(&self) -> Self {
        Self { navmesh: self.navmesh.clone(), ..Self::default() }
    }

    /// Takes what a field says that all things like this have.
    fn read(&mut self, field: &mut Field<'_>) {
        if Destructible::read(&mut self.destructible, field) {
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"PRPS" => self.properties = Properties::read(field),
            b"FTYP" => self.location_type = field.link(),
            b"NTRM" => self.terminal = field.link(),
            b"SNAM" => self.loop_sound = field.link(),
            b"VNAM" => self.use_sound = field.link(),
            b"WNAM" => self.water = field.link(),
            b"FNAM" => field.set(&mut self.flags),
            b"ATTX" | b"RNAM" => self.use_text = Some(field.translated()),
            // How many there are, which the next fields show too.
            b"CITC" => field.skip(),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"RADR" => self.radio = Some(RadioReceiver::read(field)),
            // A color for the editor.
            b"PNAM" => field.skip(),
            _ => self.model.read(field),
        }
    }
}

impl FormType for Activator {
    const TAG: Tag = Tag(*b"ACTI");

    fn again(&self) -> Self {
        self.again()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NVNM" => self.navmesh = NavMesh::read(field),
            _ => self.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        self.properties.link(forms);
        self.destructible.iter_mut().for_each(|it| it.link(forms));
        forms.link_sound(&mut self.loop_sound);
        forms.link_sound(&mut self.use_sound);
        forms.only(&mut self.terminal, &[Terminal::TAG]);
    }
}

/// A plant or something else that something can be taken from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flora {
    /// What it has like other things that can be used.
    pub activator: Activator,
    /// What is heard when somebody takes something.
    pub harvest_sound: Option<Link<Sound>>,
    /// What one gets.
    pub product: Option<Link<Any>>,
    /// How likely one gets it in each season, in percent.
    pub chances: [u8; 4],
}

impl FormType for Flora {
    const TAG: Tag = Tag(*b"FLOR");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PFIG" => self.product = field.link(),
            b"SNAM" => self.harvest_sound = field.link(),
            b"PFPC" => field.set(&mut self.chances),
            _ => self.activator.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.activator.link(forms);
        forms.link_sound(&mut self.harvest_sound);
        forms.only(&mut self.product, &OBJECTS);
    }
}

/// Something that people sit, lie, lean or work at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Furniture {
    /// What it has like other things that can be used.
    pub activator: Activator,
    /// What is in it.
    pub contents: Contents,
    /// Labels of the places where other objects can be attached.
    pub attach_points: Vec<Option<Link<Keyword>>>,
    /// Which kind of workbench it is. 0 is none.
    pub workbench: u8,
    /// See the constants. The lowest 22 bits say which markers can be used. The others are not known yet.
    pub flags: u32,
    /// From where one can get to it. What the bits mean is not known yet.
    pub entries: u32,
    /// A form that belongs to it.
    pub associated: Option<Link<Any>>,
    /// Places for people.
    pub markers: Vec<Marker>,
}

/// A place for somebody at furniture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// Where it is, from the middle of the furniture.
    pub position: [f32; 3],
    /// Where one looks there.
    pub heading: f32,
    /// The label that people must have to use it.
    pub keyword: Option<Link<Keyword>>,
    /// From where one can get there. All bits are set if from everywhere.
    pub entries: u32,
}

impl Default for Marker {
    fn default() -> Self {
        Self { position: [0.0; 3], heading: 0.0, keyword: None, entries: u32::MAX }
    }
}

impl Furniture {
    /// The flag of furniture whose animation plays when all places are taken.
    pub const PLAYS_WHEN_FULL: u32 = 1 << 24;
    /// The flag of a perch.
    pub const IS_PERCH: u32 = 1 << 26;
    /// The flag of furniture that one must leave to talk.
    pub const MUST_EXIT_TO_TALK: u32 = 1 << 27;
    /// The flag of special furniture.
    pub const IS_SPECIAL: u32 = 1 << 29;

    /// The first version of the editor's format in which markers say from where one gets there.
    const HAS_ENTRIES: u16 = 0x7d;
    /// The last versions with a label in `KNAM` are before this one.
    const NO_OLD_LABEL: u16 = 0x25;
    /// The first version of the editor's format that has only the kind of a workbench.
    const ONLY_WORKBENCH: u16 = 0x4e;
    /// The most markers that `ENAM` can make. The original has no limit, and takes all memory instead.
    const MOST_MARKERS: u32 = 0xffff;

    /// Whether people can use a marker.
    #[must_use]
    pub fn is_marker_enabled(&self, marker: usize) -> bool {
        marker < 22 && self.flags & 1 << marker != 0
    }

    /// What stays if another record replaces it.
    fn again(&self) -> Self {
        Self { activator: self.activator.again(), ..Self::default() }
    }

    /// The first marker, which is made if there is none.
    fn first_marker(&mut self) -> &mut Marker {
        if self.markers.is_empty() {
            self.markers.push(Marker::default());
        }
        &mut self.markers[0]
    }

    /// Takes what a field says that all furniture has.
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"COCT" | b"CNTO" | b"COED" => self.contents.read(field),
            b"NAM1" => self.associated = field.link(),
            b"NAM0" => field.set(&mut self.entries),
            b"ENAM" => {
                // Meant for the place of the marker that the next fields are about, but the original forgets it at once.
                let place = field.number::<u32>().unwrap_or(0);
                let count = place.wrapping_add(1);
                if count > Self::MOST_MARKERS {
                    field.reject();
                } else if place as usize >= self.markers.len() {
                    self.markers.resize(count as usize, Marker::default());
                }
            }
            b"KNAM" if field.version < Self::NO_OLD_LABEL => self.first_marker().keyword = field.link(),
            b"FNMK" => self.first_marker().keyword = field.link(),
            b"MNAM" => field.set(&mut self.flags),
            b"RNAM" => {
                let marker = self.first_marker();
                field.set(&mut marker.position);
                field.set(&mut marker.heading);
            }
            b"SNAM" => {
                let has_entries = field.version >= Self::HAS_ENTRIES;
                let size = if has_entries { 24 } else { 20 };
                self.markers.clear();
                while field.left() >= size {
                    let mut marker = Marker::default();
                    field.set(&mut marker.position);
                    field.set(&mut marker.heading);
                    marker.keyword = field.link();
                    if has_entries {
                        field.set(&mut marker.entries);
                    }
                    self.markers.push(marker);
                }
            }
            b"WBDT" => {
                field.set(&mut self.workbench);
                // Old versions have another number, which nothing uses any more.
                if field.version < Self::ONLY_WORKBENCH {
                    field.skip();
                }
            }
            b"APPR" => self.attach_points = field.links(),
            // A model for the editor, and something else that the game does not read.
            b"XMRK" | b"FNPR" => field.skip(),
            _ => self.activator.read(field),
        }
    }
}

impl FormType for Furniture {
    const TAG: Tag = Tag(*b"FURN");

    fn again(&self) -> Self {
        self.again()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NVNM" => self.activator.navmesh = NavMesh::read(field),
            _ => self.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.activator.link(forms);
        self.contents.link(forms);
        forms.link_labels(&mut self.attach_points, KeywordKind::AttachPoint);
    }
}

/// A computer terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terminal {
    /// What it has like other furniture.
    pub furniture: Furniture,
    /// What stands at the top, if it is not the usual text.
    pub header: Option<String>,
    /// What is shown at first.
    pub welcome: Option<String>,
    /// Texts, of which those are shown whose conditions are true.
    pub texts: Vec<TerminalText>,
    /// What can be chosen.
    pub entries: Vec<MenuEntry>,
    /// Whether the next conditions are for an entry.
    is_in_entry: bool,
}

/// A text of a terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerminalText {
    /// The text.
    pub text: String,
    /// When it is shown.
    pub conditions: Conditions,
}

/// Something to choose at a terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuEntry {
    /// What it is called.
    pub text: String,
    /// What the terminal says while it does it.
    pub response: Option<String>,
    /// What comes then.
    pub result: MenuResult,
    /// When it can be chosen.
    pub conditions: Conditions,
    /// Whether what it opens is a holotape, and no other terminal.
    pub is_for_holotape: bool,
    /// The number by which scripts know it.
    pub id: Option<u16>,
    /// See the constants.
    pub flags: u8,
}

/// What comes when an entry is chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuResult {
    /// The menu of another terminal, or a holotape. Without one, only scripts do something.
    Open(Option<Link<Any>>),
    /// A text.
    Text(String),
    /// A picture, which is a file.
    Image(String),
}

impl Default for MenuResult {
    fn default() -> Self {
        Self::Open(None)
    }
}

impl MenuEntry {
    /// The flag of one that leads back to the first menu.
    pub const GOES_TO_TOP: u8 = 1;
    /// The flag of one after which the menu is drawn again.
    pub const REDRAWS: u8 = 1 << 1;

    /// Stands for no number.
    const NO_ID: u16 = 0xffff;

    fn read_flags(&mut self, field: &mut Field<'_>) {
        const SUBMENU: u8 = 1 << 2;
        const TEXT: u8 = 1 << 3;
        const IMAGE: u8 = 1 << 4;
        const HOLOTAPE: u8 = 1 << 5;

        let flags = field.number::<u8>().unwrap_or(0);
        self.flags = flags & (Self::GOES_TO_TOP | Self::REDRAWS);
        self.is_for_holotape = flags & SUBMENU == 0 && flags & HOLOTAPE != 0;
        self.result = if flags & SUBMENU == 0 && flags & TEXT != 0 {
            MenuResult::Text(String::new())
        } else if flags & SUBMENU == 0 && flags & IMAGE != 0 {
            MenuResult::Image(String::new())
        } else {
            MenuResult::Open(None)
        };
    }
}

impl FormType for Terminal {
    const TAG: Tag = Tag(*b"TERM");

    fn again(&self) -> Self {
        Self {
            furniture: self.furniture.again(),
            header: self.header.clone(),
            welcome: self.welcome.clone(),
            ..Self::default()
        }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAM0" => self.header = Some(field.translated()),
            b"WNAM" | b"DESC" => self.welcome = Some(field.translated()),
            // How many there are, which the next fields show too.
            b"BSIZ" | b"ISIZ" => field.skip(),
            b"BTXT" => {
                self.is_in_entry = false;
                self.texts.push(TerminalText { text: field.translated(), ..TerminalText::default() });
            }
            b"ITXT" => {
                self.is_in_entry = true;
                self.entries.push(MenuEntry { text: field.translated(), ..MenuEntry::default() });
            }
            b"CTDA" | b"CIS1" | b"CIS2" => {
                let conditions = if self.is_in_entry {
                    self.entries.last_mut().map(|entry| &mut entry.conditions)
                } else {
                    self.texts.last_mut().map(|text| &mut text.conditions)
                };
                match conditions {
                    Some(conditions) => conditions.read(field),
                    None => field.skip(),
                }
            }
            b"RNAM" | b"ANAM" | b"ITID" | b"UNAM" | b"TNAM" | b"VNAM" => {
                let Some(entry) = self.entries.last_mut() else { return field.skip() };
                match &field.tag.0 {
                    b"RNAM" => entry.response = Some(field.translated()),
                    b"ANAM" => entry.read_flags(field),
                    b"ITID" => entry.id = field.number().filter(|&id| id != MenuEntry::NO_ID),
                    b"UNAM" => entry.result = MenuResult::Text(field.translated()),
                    b"TNAM" => entry.result = MenuResult::Open(field.link()),
                    _ => entry.result = MenuResult::Image(field.text()),
                }
            }
            _ => self.furniture.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.furniture.link(forms);
        for entry in &mut self.entries {
            if let MenuResult::Open(target) = &mut entry.result {
                forms.only(target, &[if entry.is_for_holotape { Holotape::TAG } else { Self::TAG }]);
            }
        }
    }
}

/// Something that can be used and that speaks, such as a radio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalkingActivator {
    /// What it has like other things that can be used.
    pub activator: Activator,
    /// Its voice.
    pub voice: Option<Link<VoiceType>>,
}

impl FormType for TalkingActivator {
    const TAG: Tag = Tag(*b"TACT");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"VNAM" => self.voice = field.link(),
            _ => self.activator.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.activator.link(forms);
    }
}
