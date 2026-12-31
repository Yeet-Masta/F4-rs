//! Quests, their stages and objectives.

use std::cmp::Ordering;

use f4_formats::plugin::Tag;

use crate::{
    FormType, Link, alias::Alias, condition::Conditions, global::Global, keyword::Keyword, record::Field,
    world_location::WorldLocation,
};

/// A story, or something else that goes on in the background.
#[derive(Clone, Debug, PartialEq)]
pub struct Quest {
    /// Its name for the player.
    pub title: Option<String>,
    /// Bits that say how it goes.
    pub flags: u16,
    /// Dialogue of quests with a greater one is tried first.
    pub priority: u8,
    /// A number for its kind.
    pub kind: u8,
    /// A time between its steps. The original calls it a delay.
    pub delay: f32,
    /// The four letters of the event that begins it.
    pub event: Option<[u8; 4]>,
    /// The original calls this the location that is not dormant.
    pub location: Option<Link<WorldLocation>>,
    /// How much experience the player gets for it.
    pub experience: Option<Link<Global>>,
    /// The file of the animation that the menu shows for it.
    pub animation: Option<String>,
    /// When its dialogue can be used.
    pub conditions: Conditions,
    /// When an event can begin it.
    pub event_conditions: Conditions,
    /// Its stages, as they are in the record.
    pub stages: Vec<Stage>,
    /// Its objectives by their number.
    pub objectives: Vec<Objective>,
    /// Variables that its texts show.
    pub text_globals: Vec<Link<Global>>,
    /// Who and what it is about.
    pub aliases: Vec<Alias>,
    conditions_of: Owner,
    /// Whether the fields are those of the last alias.
    is_in_alias: bool,
    /// Whether the last of `objectives` can still get flags and a text.
    is_objective_open: bool,
}

/// A state of a [`Quest`].
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// Its number.
    pub number: u16,
    /// Bits that say what it does.
    pub flags: u8,
    /// What happens when the quest gets there.
    pub entries: Vec<StageEntry>,
}

/// Something that happens in a [`Stage`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageEntry {
    /// Bits that say what it does.
    pub flags: u8,
    /// When it happens.
    pub conditions: Conditions,
    /// The quest that begins.
    pub next_quest: Option<Link<Quest>>,
    /// What the player can read then.
    pub text: Option<String>,
}

/// Something that the player should do for a [`Quest`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Objective {
    /// Its number.
    pub number: u16,
    /// Bits that say how it is shown.
    pub flags: u32,
    /// What the player reads.
    pub text: Option<String>,
    /// Where markers show the way to.
    pub targets: Vec<Target>,
}

/// Somebody or something that a marker shows the way to.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// The number of the alias.
    pub alias: u32,
    /// Bits that say how it is shown.
    pub flags: u8,
    /// A label. The original does not say what for.
    pub keyword: Option<Link<Keyword>>,
    /// When it is shown.
    pub conditions: Conditions,
}

/// What the next conditions of a record belong to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Owner {
    #[default]
    Quest,
    Event,
    StageEntry,
    Target,
}

impl Quest {
    /// A flag that quests have if their record does not say what flags they have.
    const DEFAULT_FLAGS: u16 = 0x100;
    /// A flag that records cannot set.
    const RUNTIME_FLAG: u16 = 0x8000;

    fn read_conditions(&mut self, field: &mut Field<'_>) {
        let conditions = match self.conditions_of {
            Owner::Quest => Some(&mut self.conditions),
            Owner::Event => Some(&mut self.event_conditions),
            Owner::StageEntry => self.last_entry().map(|entry| &mut entry.conditions),
            Owner::Target => {
                let targets = self.objectives.iter_mut().rev().find_map(|objective| objective.targets.last_mut());
                targets.map(|target| &mut target.conditions)
            }
        };
        if let Some(conditions) = conditions {
            conditions.read(field);
        }
    }

    fn last_entry(&mut self) -> Option<&mut StageEntry> {
        self.stages.iter_mut().rev().find_map(|stage| stage.entries.last_mut())
    }

    fn read_stage(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"INDX" => {
                let number = if field.version > 23 { field.number() } else { field.number::<u8>().map(u16::from) };
                let flags = field.number().unwrap_or(0);
                // An unused byte.
                field.skip();
                self.stages.push(Stage { number: number.unwrap_or(0), flags, entries: Vec::new() });
            }
            b"QSDT" => {
                if let Some(stage) = self.stages.last_mut() {
                    stage.entries.push(StageEntry { flags: field.number().unwrap_or(0), ..StageEntry::default() });
                    self.conditions_of = Owner::StageEntry;
                }
            }
            tag => {
                // After a target, the original has no entry any more.
                if self.conditions_of != Owner::StageEntry {
                    return;
                }
                let Some(entry) = self.last_entry() else { return };
                match tag {
                    b"NAM0" => entry.next_quest = field.link(),
                    b"CNAM" => entry.text = Some(field.description()),
                    _ => {}
                }
            }
        }
    }

    fn read_objective(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"QOBJ" => {
                let number =
                    if field.left() == 4 { field.number::<u32>().map(|number| number as u16) } else { field.number() };
                self.objectives.push(Objective { number: number.unwrap_or(0), ..Objective::default() });
                self.is_objective_open = true;
            }
            b"QSTA" => {
                let target = Target::read(field);
                match self.objectives.last_mut() {
                    Some(objective) => objective.targets.push(target),
                    None => self.objectives.push(Objective { targets: vec![target], ..Objective::default() }),
                }
                self.conditions_of = Owner::Target;
            }
            tag => {
                let Some(objective) = self.objectives.last_mut().filter(|_| self.is_objective_open) else { return };
                match tag {
                    b"FNAM" => field.set(&mut objective.flags),
                    b"NNAM" => {
                        objective.text = Some(field.translated());
                        self.is_objective_open = false;
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Puts objectives in the order of their numbers. Of two with the same number, any can be first, as in the original.
fn sorted(objectives: Vec<Objective>) -> Vec<Objective> {
    let mut sorted: Vec<Objective> = Vec::with_capacity(objectives.len());
    for objective in objectives {
        let (mut low, mut high) = (0, sorted.len());
        while low < high {
            let middle = low + (high - 1 - low) / 2;
            match objective.number.cmp(&sorted[middle].number) {
                Ordering::Less => high = middle,
                Ordering::Greater => low = middle + 1,
                Ordering::Equal => (low, high) = (middle, middle),
            }
        }
        sorted.insert(low, objective);
    }
    sorted
}

impl Target {
    /// The first version whose records have a label.
    const HAS_KEYWORD: u16 = 0x52;

    fn read(field: &mut Field<'_>) -> Self {
        let alias = field.number().unwrap_or(0);
        // Three bytes are unused.
        let [flags, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
        let keyword = if field.version >= Self::HAS_KEYWORD { field.link() } else { None };
        Self { alias, flags, keyword, conditions: Conditions::default() }
    }
}

impl Default for Quest {
    fn default() -> Self {
        Self {
            title: None,
            flags: Self::DEFAULT_FLAGS,
            priority: 0,
            kind: 0,
            delay: 0.0,
            event: None,
            location: None,
            experience: None,
            animation: None,
            conditions: Conditions::default(),
            event_conditions: Conditions::default(),
            stages: Vec::new(),
            objectives: Vec::new(),
            text_globals: Vec::new(),
            aliases: Vec::new(),
            conditions_of: Owner::Quest,
            is_in_alias: false,
            is_objective_open: false,
        }
    }
}

impl FormType for Quest {
    const TAG: Tag = Tag(*b"QUST");

    fn again(&self) -> Self {
        Self {
            flags: self.flags | Self::DEFAULT_FLAGS,
            priority: self.priority,
            kind: self.kind,
            delay: self.delay,
            ..Self::default()
        }
    }

    /// Such records only have dialogue and scenes behind them.
    fn part(&self) -> Option<Self> {
        Some(self.clone())
    }

    fn read_part(&mut self, field: &mut Field<'_>) {
        field.skip();
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if let Some(alias) = self.aliases.last_mut().filter(|_| self.is_in_alias) {
            self.is_in_alias = alias.read(field);
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DNAM" => {
                field.set(&mut self.flags);
                field.set(&mut self.priority);
                let _: Option<u8> = field.number();
                field.set(&mut self.delay);
                field.set(&mut self.kind);
                // Three unused bytes.
                field.skip();
            }
            // Older records have this instead.
            b"DATA" => {
                self.flags = field.number::<u8>().unwrap_or(0).into();
                field.set(&mut self.priority);
                let _: Option<u16> = field.number();
                field.set(&mut self.delay);
                [self.kind, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
            }
            b"ENAM" => self.event = field.number::<u32>().map(u32::to_le_bytes).filter(|event| *event != [0xff; 4]),
            b"LNAM" => self.location = field.link(),
            b"XNAM" => self.experience = field.link(),
            b"SNAM" => self.animation = Some(field.text()),
            b"QTGL" => self.text_globals.extend(field.link::<Global>()),
            b"NEXT" => {
                field.skip();
                if self.conditions_of == Owner::Quest {
                    self.conditions_of = Owner::Event;
                }
            }
            b"CTDA" | b"CIS1" | b"CIS2" => self.read_conditions(field),
            b"INDX" | b"QSDT" | b"NAM0" | b"CNAM" => self.read_stage(field),
            b"QOBJ" | b"FNAM" | b"NNAM" | b"QSTA" => self.read_objective(field),
            // The original does not read these: the folder in the editor, notes, the number of the next alias, and another.
            b"FLTR" | b"NAM2" | b"ANAM" | b"GNAM" => field.skip(),
            b"ALST" | b"ALCS" | b"ALLS" => {
                self.aliases.push(Alias::begin(field));
                self.is_in_alias = true;
            }
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.flags &= !Self::RUNTIME_FLAG;
        self.objectives = sorted(std::mem::take(&mut self.objectives));
        (self.conditions_of, self.is_in_alias, self.is_objective_open) = (Owner::Quest, false, false);
    }
}
