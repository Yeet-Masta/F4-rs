//! Packages: what people do, where and when.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    combat::CombatStyle,
    condition::{Conditions, CountedConditions},
    dialogue::Topic,
    furnishing::IdleAnimations,
    idle::Idle,
    quest::Quest,
    record::Field,
};

/// Something that people do, for example to stay in a house from eight to ten.
///
/// All that the files have are of the newest kind, with `inputs` and `procedures`. The game makes others itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    /// Bits that say how people do it.
    pub flags: u32,
    /// 18 for one that people do, and 19 for one that others are based on.
    pub kind: i8,
    /// A number for when it interrupts what people do.
    pub interrupt: i8,
    /// How fast people move at most.
    pub speed: u8,
    /// Bits for what people do besides, such as talking. The original calls it "FO behavior".
    pub behavior: u16,
    /// Bits whose meaning depends on the kind.
    pub kind_flags: u16,
    /// When people do it.
    pub schedule: Schedule,
    /// When people can do it.
    pub conditions: Conditions,
    /// IdleAnimations that people play now and then.
    pub animations: Option<IdleAnimations>,
    /// How people fight while they do it.
    pub combat_style: Option<Link<CombatStyle>>,
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
    /// What happens when it begins.
    pub begin: PackageEvent,
    /// What happens when it ends.
    pub end: PackageEvent,
    /// What happens when another one takes its place.
    pub change: PackageEvent,
    /// The one that it is based on, which has the procedures.
    pub based_on: Option<Link<Package>>,
    /// The version of the one that it is based on.
    pub version: u16,
    /// What the procedures work with.
    pub inputs: Vec<Input>,
    /// The number of the next input that an editor adds.
    pub next_input: u8,
    /// What people do.
    pub procedures: Option<Step>,
    /// What editors show for the inputs.
    pub input_names: Vec<InputName>,
    reading: Part,
}

/// When people do a [`Package`]. Numbers below zero stand for any, for `month` and `date` it is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    /// The month, or some of them.
    pub month: i8,
    /// The day of the week, or some of them.
    pub day_of_week: i8,
    /// The day of the month.
    pub date: i8,
    /// The hour.
    pub hour: i8,
    /// The minute.
    pub minute: i8,
    /// How long, in minutes.
    pub minutes: i32,
}

/// What happens at some moment of a [`Package`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PackageEvent {
    /// What people play then.
    pub animation: Option<Link<Idle>>,
    /// What people say then.
    pub topic: TopicChoice,
}

/// What people say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TopicChoice {
    /// This.
    Topic(Option<Link<Topic>>),
    /// Something for an occasion, by its four letters.
    Occasion([u8; 4]),
}

/// Something that the procedures of a [`Package`] work with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// Its number, by which procedures find it.
    pub number: u8,
    /// Its value.
    pub value: InputValue,
}

/// The value of an [`Input`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputValue {
    /// Whether something is so.
    Bool(bool),
    /// A number.
    Int(i32),
    /// Another number.
    Float(f32),
    /// Some place.
    Place(PackagePlace),
    /// Somebody or something.
    Reference(PackageTarget),
    /// A kind of things.
    Target(PackageTarget),
    /// What people say.
    Topic(TopicChoice),
    /// Things that are at most this far away.
    Objects(f32),
}

/// A place for a [`Package`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PackagePlace {
    /// What is there.
    pub at: PlaceChoice,
    /// How far around it.
    pub radius: u32,
    /// Which of several references, if `at` is an alias for them.
    pub place_in_collection: u32,
}

/// What a [`PackagePlace`] is next to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PlaceChoice {
    /// A reference.
    Reference(Option<Link<Any>>),
    /// Anywhere in a cell.
    Cell(Option<Link<Any>>),
    /// Where the person is.
    Here,
    /// Where the person was put in the editor.
    #[default]
    Start,
    /// The next one of an object.
    Object(Option<Link<Any>>),
    /// The next object of this kind.
    Kind(u32),
    /// What is linked to the person with this label.
    Linked(Option<Link<Any>>),
    /// The first place of the package.
    First,
    /// An alias of the quest.
    Alias(u32),
    /// An alias for a place.
    PlaceAlias(u32),
    /// Something that has to do with why the package interrupts others.
    Interrupt(u32),
    /// The target of another input.
    Input(u8),
    /// The person.
    Myself,
    /// The cell where the person was put in the editor.
    StartCell,
    /// An alias for several references.
    Aliases(u32),
    /// Nothing that the game knows.
    Nowhere,
}

/// Somebody or something for a [`Package`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PackageTarget {
    /// Who or what it is.
    pub who: TargetChoice,
    /// How many, or how far away.
    pub value: i32,
}

/// Who or what a [`PackageTarget`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetChoice {
    /// A reference.
    Reference(Option<Link<Any>>),
    /// An object.
    Object(Option<Link<Any>>),
    /// Any object of this kind.
    Kind(u32),
    /// What is linked to the person with this label.
    Linked(Option<Link<Any>>),
    /// An alias of the quest.
    Alias(u32),
    /// Something that has to do with why the package interrupts others.
    Interrupt(u32),
    /// The person.
    Myself,
    /// What has this label.
    Keyword(Option<Link<Any>>),
    /// An alias for several references.
    Aliases(u32),
    /// Nothing that the game knows.
    Nobody,
}

/// One of the things that people do in a [`Package`].
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// When people can do it.
    pub conditions: CountedConditions,
    /// What it is.
    pub what: StepKind,
}

/// What a [`Step`] is.
#[derive(Clone, Debug, PartialEq)]
pub enum StepKind {
    /// Something that the game knows how to do.
    Procedure(Procedure),
    /// Several other steps.
    Steps(Steps),
}

/// Something that the game knows how to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Procedure {
    /// Its name.
    pub name: Option<ProcedureName>,
    /// Bits that say how it ends.
    pub flags: u32,
    /// The numbers of the inputs that it works with, in the order that it needs.
    pub inputs: Vec<Option<u8>>,
    /// Flags of the package that change while people do it.
    pub changes: Option<FlagChanges>,
    /// How many of `inputs` the record has had.
    read_inputs: usize,
}

/// Several steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Steps {
    /// How people go through them.
    pub order: StepOrder,
    /// Bits that say what happens at the end.
    pub flags: u32,
    /// The steps.
    pub steps: Vec<Step>,
    /// Flags of the package that change while people do them, if they do them at the same time.
    pub changes: Option<FlagChanges>,
}

/// How people go through [`Steps`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StepOrder {
    /// One after the other.
    Sequence,
    /// Any one.
    Random,
    /// The first one that they can do.
    Stacked,
    /// All at the same time.
    Simultaneous,
}

/// Flags of a [`Package`] that a step changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagChanges {
    /// Those of `flags` that are set.
    pub set: u32,
    /// Those of `flags` that are not.
    pub unset: u32,
    /// Those of `behavior` that are set.
    pub set_behavior: u16,
    /// Those of `behavior` that are not.
    pub unset_behavior: u16,
    /// How fast people move at most.
    pub speed: u8,
}

/// What editors show for an [`Input`].
#[derive(Clone, Debug, PartialEq)]
pub struct InputName {
    /// The number of the input.
    pub input: u8,
    /// Its name.
    pub name: Option<String>,
    /// Whether packages that are based on this one can change it.
    pub is_public: bool,
}

/// What the next fields of a record belong to.
#[derive(Clone, Debug, Default, PartialEq)]
enum Part {
    #[default]
    Package,
    /// The inputs, of which so many are missing, and their numbers, of which this is the next.
    Inputs { missing: u32, next: usize, has_value: bool },
    /// The steps. For each that holds the last one, how many more it has.
    Steps(Vec<u32>),
    /// The names of inputs.
    Names,
    /// What happens at some moment.
    Event(Moment),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    Begin,
    End,
    Change,
}

macro_rules! procedure_names {
    ($($name:ident $inputs:literal)*) => {
        /// The name of a [`Procedure`].
        #[derive(Clone, Copy, Debug, PartialEq)]
        #[expect(missing_docs, reason = "the names say what people do")]
        pub enum ProcedureName {
            $($name,)*
        }

        impl ProcedureName {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// How many inputs it works with.
            #[must_use]
            pub fn inputs(self) -> usize {
                match self {
                    $(Self::$name => $inputs,)*
                }
            }
        }
    };
}

procedure_names! {
    Acquire 5 Activate 2 Dialogue 5 DialogueActivate 3 Done 0 Eat 2 Escort 17 Find 6 Flee 11 FlightGrab 2 Follow 6
    FollowTo 7 ForceGreet 3 Guard 5 GuardArea 5 Headtrack 5 HoldPosition 3 Hover 2 KeepAnEyeOn 3 LockDoors 2 Orbit 5
    Patrol 7 PlayIdle 1 Pursue 4 Range 15 Sandbox 16 Say 5 Sit 1 Sleep 1 StayAway 6 Travel 8 UnlockDoors 1
    UseIdleMarker 1 UseMagic 11 UseWeapon 20 Wait 2 Wander 4
}

impl ProcedureName {
    /// Finds one by its name in records.
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| format!("{kind:?}").eq_ignore_ascii_case(name))
    }
}

impl Package {
    /// Its kind if people can do it.
    const CUSTOM: i8 = 18;
    /// Two kinds that only the game itself makes.
    const FIND: i8 = 17;
    const EXPLORE: i8 = 0;

    /// Takes what a field says about inputs, and tells whether it does.
    fn read_input(&mut self, field: &mut Field<'_>) -> bool {
        let Part::Inputs { missing, next, has_value } = &mut self.reading else { return false };
        match &field.tag.0 {
            b"ANAM" if *missing > 0 => {
                *missing -= 1;
                let Some(value) = InputValue::by_name(&field.text()) else {
                    field.reject();
                    return true;
                };
                let number = self.inputs.len() as u8;
                self.inputs.push(Input { number, value });
                *has_value = false;
            }
            b"CNAM" | b"PLDT" | b"PTDA" | b"PDTO" if !*has_value => {
                if let Some(input) = self.inputs.last_mut() {
                    input.value.read(field);
                }
                *has_value = true;
            }
            b"UNAM" if *next < self.inputs.len() => {
                field.set(&mut self.inputs[*next].number);
                *next += 1;
                (*missing, *has_value) = (0, true);
            }
            tag => {
                let is_last = tag == b"XNAM";
                self.end_inputs();
                if is_last {
                    field.set(&mut self.next_input);
                }
                return is_last;
            }
        }
        true
    }

    fn end_inputs(&mut self) {
        let Part::Inputs { next, .. } = self.reading else { return };
        // The other inputs have their places as numbers.
        if next < self.inputs.len() {
            self.next_input = self.inputs.len() as u8;
        }
        self.reading = if self.based_on.is_none() { Part::Steps(Vec::new()) } else { Part::Package };
    }

    /// Takes what a field says about steps and the names of inputs, and tells whether it does.
    fn read_step(&mut self, field: &mut Field<'_>) -> bool {
        match (&field.tag.0, &mut self.reading) {
            (b"UNAM", Part::Steps(_) | Part::Names) => {
                self.input_names.push(InputName { input: field.number().unwrap_or(0), name: None, is_public: true });
                self.reading = Part::Names;
            }
            (tag, Part::Names) => match (tag, self.input_names.last_mut()) {
                (b"BNAM", Some(name)) => name.name = Some(field.text()),
                (b"PNAM", Some(name)) => name.is_public = field.number() == Some(1_u32),
                _ => return false,
            },
            (b"ANAM", Part::Steps(open)) => {
                while open.pop_if(|missing| *missing == 0).is_some() {}
                if open.is_empty() && self.procedures.is_some() {
                    // There are no more steps.
                    self.reading = Part::Package;
                    return false;
                }
                let Some(step) = Step::by_name(&field.text()) else {
                    field.reject();
                    return true;
                };
                let depth = open.len();
                if let StepKind::Steps(_) = step.what {
                    open.push(0);
                }
                match depth.checked_sub(1) {
                    None => self.procedures = Some(step),
                    Some(above) => {
                        open[above] -= 1;
                        let steps = self.procedures.as_mut().and_then(|first| first.steps_at(above));
                        if let Some(steps) = steps {
                            steps.steps.push(step);
                        }
                    }
                }
            }
            (b"PRCB", Part::Steps(open)) => {
                let last = open.len().checked_sub(1);
                let steps = last.and_then(|last| self.procedures.as_mut()?.steps_at(last));
                if let (Some(steps), Some(missing)) = (steps, open.last_mut()) {
                    field.set(missing);
                    field.set(&mut steps.flags);
                }
            }
            (b"PFO2", Part::Steps(open)) => {
                let Some(first) = &mut self.procedures else { return true };
                // The last procedure takes them, or else the steps that end with it.
                if let StepKind::Procedure(last) = &mut first.last_mut().what
                    && last.changes.is_none()
                {
                    last.changes = Some(FlagChanges::read(field));
                    return true;
                }
                for depth in (0..open.len()).rev() {
                    // If some are missing here, no more will come.
                    open[depth] = 0;
                    if let Some(steps) = first.steps_at(depth)
                        && steps.order == StepOrder::Simultaneous
                        && steps.changes.is_none()
                    {
                        steps.changes = Some(FlagChanges::read(field));
                        break;
                    }
                }
            }
            (b"CITC" | b"CTDA" | b"CIS1" | b"CIS2" | b"PNAM" | b"FNAM" | b"PKC2", Part::Steps(_)) => {
                self.procedures.iter_mut().for_each(|first| first.last_mut().read(field));
            }
            _ => return false,
        }
        true
    }

    /// Takes what a field says about a moment.
    fn read_event(&mut self, moment: Moment, field: &mut Field<'_>) {
        let event = match moment {
            Moment::Begin => &mut self.begin,
            Moment::End => &mut self.end,
            Moment::Change => &mut self.change,
        };
        match &field.tag.0 {
            b"INAM" => event.animation = field.link(),
            b"PDTO" => {
                event.topic = TopicChoice::read(field);
                self.reading = Part::Package;
            }
            // Older records had topics in `TNAM`. The original would crash with them.
            _ => {}
        }
    }
}

impl InputValue {
    fn by_name(name: &str) -> Option<Self> {
        let target = PackageTarget { who: TargetChoice::Reference(None), value: 0 };
        Some(match name {
            "Bool" => Self::Bool(false),
            "Int" => Self::Int(0),
            "Float" => Self::Float(0.0),
            "Location" => Self::Place(PackagePlace::default()),
            "SingleRef" => Self::Reference(target),
            "TargetSelector" => Self::Target(target),
            "Topic" => Self::Topic(TopicChoice::default()),
            "ObjectList" => Self::Objects(0.0),
            _ => return None,
        })
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match (&field.tag.0, self) {
            (b"CNAM", Self::Bool(value)) => field.set_bool(value),
            (b"CNAM", Self::Int(value)) => field.set(value),
            (b"CNAM", Self::Float(value) | Self::Objects(value)) => field.set(value),
            (b"PLDT", Self::Place(place)) => *place = PackagePlace::read(field),
            (b"PTDA", Self::Reference(target) | Self::Target(target)) => *target = PackageTarget::read(field),
            (b"PDTO", Self::Topic(topic)) => *topic = TopicChoice::read(field),
            _ => {}
        }
    }
}

impl PackagePlace {
    fn read(field: &mut Field<'_>) -> Self {
        // Three bytes are unused.
        let [kind, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
        let at = match kind {
            0 => PlaceChoice::Reference(field.link()),
            1 => PlaceChoice::Cell(field.link()),
            4 => PlaceChoice::Object(field.link()),
            6 => PlaceChoice::Linked(field.link()),
            kind => {
                let number = field.number().unwrap_or(0);
                match kind {
                    2 => PlaceChoice::Here,
                    3 => PlaceChoice::Start,
                    5 => PlaceChoice::Kind(number),
                    8 => PlaceChoice::Alias(number),
                    9 => PlaceChoice::PlaceAlias(number),
                    10 => PlaceChoice::Interrupt(number),
                    11 => PlaceChoice::Input(number as u8),
                    12 => PlaceChoice::Myself,
                    13 => PlaceChoice::StartCell,
                    14 => PlaceChoice::Aliases(number),
                    7 => PlaceChoice::First,
                    _ => PlaceChoice::Nowhere,
                }
            }
        };
        let radius = field.number().unwrap_or(0);
        let radius = if let PlaceChoice::Cell(_) = at { 0 } else { radius };
        // Older records do not have the last one.
        let place_in_collection = if field.left() > 0 { field.number().unwrap_or(0) } else { 0 };
        Self { at, radius, place_in_collection }
    }
}

impl PackageTarget {
    fn read(field: &mut Field<'_>) -> Self {
        // Three bytes are unused.
        let [kind, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
        let who = match kind {
            0 => TargetChoice::Reference(field.link()),
            1 => TargetChoice::Object(field.link()),
            3 => TargetChoice::Linked(field.link()),
            7 => TargetChoice::Keyword(field.link()),
            kind => {
                let number = field.number().unwrap_or(0);
                match kind {
                    2 => TargetChoice::Kind(number),
                    4 => TargetChoice::Alias(number),
                    5 => TargetChoice::Interrupt(number),
                    6 => TargetChoice::Myself,
                    8 => TargetChoice::Aliases(number),
                    _ => TargetChoice::Nobody,
                }
            }
        };
        Self { who, value: field.number().unwrap_or(0) }
    }
}

impl Default for TopicChoice {
    fn default() -> Self {
        Self::Topic(None)
    }
}

impl TopicChoice {
    pub(crate) fn read(field: &mut Field<'_>) -> Self {
        // Three bytes are unused.
        let [is_occasion, ..] = field.number::<u32>().unwrap_or(0).to_le_bytes();
        match is_occasion {
            0 => Self::Topic(field.link()),
            _ => Self::Occasion(field.number::<u32>().unwrap_or(0).to_le_bytes()),
        }
    }
}

impl Step {
    fn by_name(name: &str) -> Option<Self> {
        let order = match name {
            "Procedure" => None,
            "Sequence" => Some(StepOrder::Sequence),
            "Random" => Some(StepOrder::Random),
            "Stacked" => Some(StepOrder::Stacked),
            "Simultaneous" => Some(StepOrder::Simultaneous),
            _ => return None,
        };
        let what = match order {
            None => StepKind::Procedure(Procedure::default()),
            Some(order) => StepKind::Steps(Steps { order, flags: 0, steps: Vec::new(), changes: None }),
        };
        Some(Self { conditions: CountedConditions::default(), what })
    }

    /// The last step, however deep it is.
    fn last_mut(&mut self) -> &mut Self {
        match &self.what {
            StepKind::Steps(steps) if !steps.steps.is_empty() => {}
            _ => return self,
        }
        let StepKind::Steps(Steps { steps, .. }) = &mut self.what else { unreachable!("it was one before") };
        steps.last_mut().expect("there is one").last_mut()
    }

    /// The steps that hold the last one, this many levels below.
    fn steps_at(&mut self, depth: usize) -> Option<&mut Steps> {
        let StepKind::Steps(steps) = &mut self.what else { return None };
        if depth == 0 { Some(steps) } else { steps.steps.last_mut()?.steps_at(depth - 1) }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match (&field.tag.0, &mut self.what) {
            (b"PNAM", StepKind::Procedure(procedure)) => {
                procedure.name = ProcedureName::by_name(&field.text());
                match procedure.name {
                    Some(name) => procedure.inputs = vec![None; name.inputs()],
                    None => field.reject(),
                }
            }
            (b"FNAM", StepKind::Procedure(procedure)) => field.set(&mut procedure.flags),
            (b"PKC2", StepKind::Procedure(procedure)) => {
                let input = field.number().filter(|&input| input != u8::MAX);
                // More of them are for nothing.
                if let Some(place) = procedure.inputs.get_mut(procedure.read_inputs) {
                    *place = input;
                    procedure.read_inputs += 1;
                }
            }
            _ => self.conditions.read(field),
        }
    }
}

impl FlagChanges {
    fn read(field: &mut Field<'_>) -> Self {
        let mut flags = || field.number().unwrap_or(0);
        let (set, unset) = (flags(), flags());
        let mut behavior = || field.number().unwrap_or(0);
        let (set_behavior, unset_behavior) = (behavior(), behavior());
        let speed = field.number().unwrap_or(0);
        // Three unused bytes.
        field.skip();
        Self { set, unset, set_behavior, unset_behavior, speed }
    }
}

impl Schedule {
    /// Any time.
    const ANY: Self = Self { month: 0, day_of_week: -1, date: 0, hour: -1, minute: -1, minutes: 0 };
    /// Before this version, any month was a number less.
    const NEW_MONTHS: u16 = 0x7a;

    fn read(field: &mut Field<'_>) -> Self {
        let mut byte = || field.number::<i8>().unwrap_or(0);
        let [mut month, day_of_week, date, hour, minute, ..] = std::array::from_fn::<_, 8, _>(|_| byte());
        if field.version < Self::NEW_MONTHS {
            month = month.wrapping_add(1);
        }
        Self { month, day_of_week, date, hour, minute, minutes: field.number().unwrap_or(0) }
    }
}

impl Default for Package {
    fn default() -> Self {
        Self {
            flags: 0,
            kind: Self::CUSTOM,
            interrupt: 0,
            speed: 2,
            behavior: u16::MAX,
            kind_flags: 0,
            schedule: Schedule::ANY,
            conditions: Conditions::default(),
            animations: None,
            combat_style: None,
            quest: None,
            begin: PackageEvent::default(),
            end: PackageEvent::default(),
            change: PackageEvent::default(),
            based_on: None,
            version: 0,
            inputs: Vec::new(),
            next_input: 0,
            procedures: None,
            input_names: Vec::new(),
            reading: Part::Package,
        }
    }
}

impl FormType for Package {
    const TAG: Tag = Tag(*b"PACK");

    fn again(&self) -> Self {
        Self { begin: self.begin, end: self.end, change: self.change, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        if let Part::Event(moment) = self.reading {
            return self.read_event(moment, field);
        }
        if self.read_input(field) || self.read_step(field) {
            return;
        }
        match &field.tag.0 {
            b"PKDT" => {
                field.set(&mut self.flags);
                field.set(&mut self.kind);
                field.set(&mut self.interrupt);
                field.set(&mut self.speed);
                let _: Option<u8> = field.number();
                field.set(&mut self.behavior);
                field.set(&mut self.kind_flags);
                // The original makes one of the other.
                if self.kind == Self::FIND {
                    (self.kind, self.kind_flags) = (Self::EXPLORE, 0);
                }
            }
            b"PSDT" => self.schedule = Schedule::read(field),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"IDLF" | b"IDLC" | b"IDLA" | b"IDLT" => self.animations.get_or_insert_default().read(field),
            b"CNAM" => self.combat_style = field.link(),
            b"QNAM" => self.quest = field.link(),
            b"PKCU" => {
                let missing = field.number().unwrap_or(0);
                self.based_on = field.link();
                self.version = field.number::<u32>().unwrap_or(0) as u16;
                (self.inputs, self.next_input) = (Vec::new(), 0);
                (self.procedures, self.input_names) = (None, Vec::new());
                self.reading = Part::Inputs { missing, next: 0, has_value: true };
            }
            b"POBA" | b"POEA" | b"POCA" => {
                self.reading = Part::Event(match &field.tag.0 {
                    b"POBA" => Moment::Begin,
                    b"POEA" => Moment::End,
                    _ => Moment::Change,
                });
                field.skip();
            }
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.end_inputs();
        self.reading = Part::Package;
    }
}
