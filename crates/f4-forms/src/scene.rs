//! What actors do and say together.

pub mod extra;

use f4_formats::plugin::Tag;

use crate::{
    FormType, Forms, Link,
    condition::{Conditions, CountedConditions},
    dialogue::Topic,
    keyword::{Keyword, Keywords},
    package::Package,
    quest::Quest,
    record::Field,
    sound::{Sound, SoundOutput},
};

/// The number for no stage of a quest.
const NO_STAGE: u16 = u16::MAX;

/// Something that actors do and say together, one phase after the other.
///
/// Actors are numbers in the scene's quest.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The quest that it belongs to.
    pub quest: Option<Link<Quest>>,
    /// The scene that it takes phases and actions from.
    pub template: Option<Link<Scene>>,
    /// Bits that say how it goes.
    pub flags: u32,
    /// Who takes part.
    pub actors: Vec<SceneActor>,
    /// Its phases in their order.
    pub phases: Vec<Phase>,
    /// What the actors do.
    pub actions: Vec<Action>,
    /// When it can be repeated.
    pub conditions: Conditions,
    /// What it is labeled with.
    pub keywords: Keywords,
    /// How far the camera is from those who speak, or 0 for what is usual.
    pub camera_distance: f32,
    /// How much the camera sees at most, in degrees, or 0 for what is usual.
    pub max_fov: f32,
    /// How far the player can go away before it ends, or 0 for what is usual.
    pub max_distance: f32,
    /// The stages that the quest gets when it begins and when it ends, or 65,535 for none.
    pub quest_stages: [u16; 2],
    reading: Part,
}

/// Somebody who takes part in a [`Scene`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneActor {
    /// Who it is.
    pub alias: u32,
    /// Bits that say what the actor does.
    pub flags: u32,
    /// Bits that say what ends the scene for the actor.
    pub progression: u32,
}

/// A part of a [`Scene`].
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    /// When it can begin.
    pub start: Conditions,
    /// When it is over.
    pub completion: Conditions,
    /// Bits that say how it goes.
    pub flags: u16,
    /// The stages that the quest gets when it begins and when it ends, or 65,535 for none.
    pub quest_stages: [u16; 2],
}

/// Something that an actor does in a [`Scene`].
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// Its number in the scene.
    pub number: u32,
    /// Who does it.
    pub actor: u32,
    /// The phase in which it begins.
    pub first_phase: u16,
    /// The phase in which it ends.
    pub last_phase: u16,
    /// Bits that say how it is done.
    pub flags: u32,
    /// What it is.
    pub kind: ActionKind,
}

impl ActionKind {
    /// Leaves out packages that do not exist or are for something else.
    fn link(&mut self, forms: &Forms) {
        /// The number of packages for when somebody gives an order.
        const FOR_ORDERS: i8 = 4;

        if let Self::Packages(packages) = self {
            packages.retain(|package| {
                let package = package.and_then(|package| forms.get(package));
                package.is_some_and(|package| package.data.interrupt != FOR_ORDERS)
            });
        }
    }
}

/// What an [`Action`] is.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionKind {
    /// The actor says something.
    Speech(Speech),
    /// The actor follows these packages.
    Packages(Vec<Option<Link<Package>>>),
    /// Nothing happens for a time.
    Timer(Timer),
    /// The player chooses what to say, and the actor answers.
    PlayerChoice {
        /// What the player can say.
        player: Conversation,
        /// To whom, or [`Action::NOBODY`].
        target: u32,
        /// What the actor says to each of these.
        replies: [Line; 4],
    },
    /// Other scenes begin.
    StartScenes {
        /// The first one that can begin does.
        scenes: Vec<NextScene>,
        /// Whether the player is greeted when that one ends.
        greets_after: bool,
    },
    /// The actor answers what the player chose.
    Replies(Conversation),
    /// Something is on the radio.
    Radio(Radio),
}

/// Something that is said, by its topic or by the occasion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    /// The topic.
    pub topic: Option<Link<Topic>>,
    /// The label of the occasion.
    pub occasion: Option<Link<Keyword>>,
}

/// What an actor says in [`ActionKind::Speech`].
#[derive(Clone, Debug, PartialEq)]
pub struct Speech {
    /// What is said.
    pub line: Line,
    /// The longest time in seconds until it is said again.
    pub max_loop_time: f32,
    /// The shortest time in seconds until it is said again.
    pub min_loop_time: f32,
    /// Whom the actor looks at.
    pub head_targets: Vec<u32>,
    /// The kind of face.
    pub face: Option<Link<Keyword>>,
    /// How it sounds.
    pub output: Option<Link<SoundOutput>>,
    /// How much the camera sees at most, in degrees, or 0 for what is usual.
    pub max_fov: f32,
    /// How fast that changes.
    pub fov_change_rate: f32,
}

/// The time of [`ActionKind::Timer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    /// The longest time in seconds.
    pub max_seconds: f32,
    /// The shortest time in seconds.
    pub min_seconds: f32,
    /// The stage that the quest gets when it ends, or 65,535 for none.
    pub quest_stage: u16,
}

/// Four things to say: for yes, for no, for neither and for a question.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversation {
    /// What is said.
    pub lines: [Line; 4],
    /// How it sounds.
    pub output: Option<Link<SoundOutput>>,
    /// Whom the actor looks at.
    pub head_targets: Vec<u32>,
}

/// A scene that [`ActionKind::StartScenes`] can begin.
#[derive(Clone, Debug, PartialEq)]
pub struct NextScene {
    /// The scene.
    pub scene: Link<Scene>,
    /// The phase in which it begins.
    pub first_phase: u16,
    /// When it can begin.
    pub conditions: CountedConditions,
}

/// What is on the radio in [`ActionKind::Radio`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radio {
    /// What is said.
    pub line: Line,
    /// What is played.
    pub sound: Option<Link<Sound>>,
    /// How it sounds.
    pub output: Option<Link<SoundOutput>>,
}

/// What the next field of a record belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Part {
    #[default]
    Scene,
    /// The conditions for the start of the last phase, and the rest of it.
    Phase,
    /// The conditions for the end of the last phase, and the rest of it.
    PhaseEnd,
    /// What all actions have.
    Action,
    /// What only actions of its kind have.
    ActionKind,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            quest: None,
            template: None,
            flags: 0,
            actors: Vec::new(),
            phases: Vec::new(),
            actions: Vec::new(),
            conditions: Conditions::default(),
            keywords: Keywords::default(),
            camera_distance: 0.0,
            max_fov: 0.0,
            max_distance: 0.0,
            quest_stages: [NO_STAGE; 2],
            reading: Part::Scene,
        }
    }
}

impl FormType for Scene {
    const TAG: Tag = Tag(*b"SCEN");

    fn again(&self) -> Self {
        Self {
            quest: self.quest,
            flags: self.flags,
            camera_distance: self.camera_distance,
            max_fov: self.max_fov,
            max_distance: self.max_distance,
            ..Self::default()
        }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match self.reading {
            Part::Scene => self.read_own(field),
            Part::Phase | Part::PhaseEnd => self.read_phase(field),
            Part::Action => self.read_action(field),
            Part::ActionKind if field.tag == Tag(*b"ANAM") => {
                field.skip();
                self.reading = Part::Scene;
            }
            Part::ActionKind => {
                if let Some(action) = self.actions.last_mut() {
                    action.kind.read(field);
                }
            }
        }
    }

    fn finish(&mut self, _: u32) {
        self.reading = Part::Scene;
    }

    fn link(&mut self, forms: &Forms) {
        self.keywords.link(forms);
        let Some(quest) = self.quest.and_then(|quest| forms.get(quest)) else {
            // Nothing can happen in a scene without a quest.
            self.quest = None;
            self.actors.clear();
            self.phases.clear();
            self.actions.clear();
            return;
        };
        let is_alias = |number: u32| quest.data.aliases.iter().any(|alias| alias.number == number);
        // The original only takes the numbers of these actors out. The others get the bits of those before them.
        let known: Vec<_> = self.actors.iter().map(|actor| actor.alias).filter(|&alias| is_alias(alias)).collect();
        self.actors.truncate(known.len());
        self.actors.iter_mut().zip(known).for_each(|(actor, alias)| actor.alias = alias);
        let has_template = self.template.is_some_and(|template| forms.has(template));
        for phase in &mut self.phases {
            if has_template || phase.flags & Phase::IS_FOR_WALK_AWAY == 0 {
                phase.flags &= !Phase::IS_INHERITED;
            }
        }
        if quest.data.event == Some(Self::TALK_EVENT) {
            self.flags |= Self::IS_TALK;
        }
        let is_radio = |action: &Action| matches!(action.kind, ActionKind::Radio(_));
        if self.actions.iter().any(is_radio) {
            self.flags |= Self::IS_RADIO;
        }
        if self.actions.last().is_some_and(is_radio) {
            self.keep_going(SceneActor::ALL_ACTIONS);
        }
        self.actions.retain(|action| is_alias(action.actor));
        self.actions.iter_mut().for_each(|action| action.kind.link(forms));
    }
}

impl Scene {
    fn read_own(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FNAM" => field.set(&mut self.flags),
            b"HNAM" => {
                field.skip();
                self.phases.push(Phase::default());
                self.reading = Part::Phase;
            }
            b"ALID" => {
                let alias = field.number().unwrap_or(u32::MAX);
                self.actors.push(SceneActor { alias, flags: 0, progression: SceneActor::PROGRESSION });
            }
            b"LNAM" => {
                let flags = field.number().unwrap_or(0);
                self.actors.last_mut().into_iter().for_each(|actor| actor.flags = flags);
            }
            b"DNAM" => {
                let progression = field.number().unwrap_or(0);
                self.actors.last_mut().into_iter().for_each(|actor| actor.progression = progression);
            }
            b"ANAM" => {
                if let Some(kind) = ActionKind::from_number(field.number::<u16>().unwrap_or(0)) {
                    self.actions.push(Action { kind, ..Action::default() });
                    self.reading = Part::Action;
                }
            }
            b"PNAM" => self.quest = field.link(),
            b"TNAM" => self.template = field.link(),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"KSIZ" | b"KWDA" => self.keywords.read(field),
            b"SCQS" => self.quest_stages.iter_mut().for_each(|stage| field.set(stage)),
            b"CNAM" => self.camera_distance = positive(field).unwrap_or(self.camera_distance),
            b"ACTV" => self.max_distance = positive(field).unwrap_or(self.max_distance),
            b"CRIS" => self.max_fov = positive(field).filter(|&fov| fov > 20.0).unwrap_or(0.0),
            // For the editor.
            b"INAM" | b"NNAM" | b"VNAM" | b"XNAM" => field.skip(),
            _ => {}
        }
    }

    fn read_phase(&mut self, field: &mut Field<'_>) {
        let Some(phase) = self.phases.last_mut() else { return };
        match &field.tag.0 {
            b"HNAM" | b"NEXT" => {
                field.skip();
                self.reading = if field.tag == Tag(*b"NEXT") { Part::PhaseEnd } else { Part::Scene };
            }
            b"CTDA" | b"CIS1" | b"CIS2" if self.reading == Part::Phase => phase.start.read(field),
            b"CTDA" | b"CIS1" | b"CIS2" => phase.completion.read(field),
            b"FNAM" => field.set(&mut phase.flags),
            b"SCQS" => phase.quest_stages.iter_mut().for_each(|stage| field.set(stage)),
            // Its name, and something for the editor.
            b"NAM0" | b"WNAM" => field.skip(),
            _ => {}
        }
    }

    fn read_action(&mut self, field: &mut Field<'_>) {
        let Some(action) = self.actions.last_mut() else { return };
        match &field.tag.0 {
            // Its name.
            b"NAM0" => field.skip(),
            b"ALID" => field.set(&mut action.actor),
            // The original has two other things in the highest bits.
            b"INAM" => action.number = field.number().unwrap_or(0) & 0x3fff_ffff,
            b"FNAM" => field.set(&mut action.flags),
            b"SNAM" => action.first_phase = field.number::<u32>().unwrap_or(0) as u16,
            b"ENAM" => {
                action.last_phase = field.number::<u32>().unwrap_or(0) as u16;
                self.reading = Part::ActionKind;
            }
            _ => {}
        }
    }
}

/// Reads a number that only counts if it is greater than 0.
fn positive(field: &mut Field<'_>) -> Option<f32> {
    field.number().filter(|&number: &f32| number > 0.0)
}

impl Scene {
    /// The bit of [`flags`](Self::flags) for scenes in which the player chooses what to say.
    pub(crate) const PLAYER_TALKS: u32 = 1 << 5;
    /// The bit for scenes of quests that begin when two people talk.
    const IS_TALK: u32 = 1 << 4;
    /// The bit for scenes on the radio.
    const IS_RADIO: u32 = 1 << 8;
    /// The event of two people who talk.
    const TALK_EVENT: [u8; 4] = *b"ADIA";

    /// Lets the scene go on whatever its actors do in the actions with these bits of their
    /// [`progression`](SceneActor::progression).
    pub(crate) fn keep_going(&mut self, actions: u32) {
        for place in 0..self.actors.len() {
            let alias = self.actors[place].alias;
            // The original finds actors by their numbers: of those with the same one, only the first.
            if !self.actors[..place].iter().any(|actor| actor.alias == alias) {
                self.actors[place].progression &= !actions;
            }
        }
    }
}

impl SceneActor {
    /// The bits of [`progression`](Self::progression) for dialogue, and for all four things that can stop a scene.
    pub(crate) const DIALOGUE: u32 = 0b11 << 4;
    const ALL_ACTIONS: u32 = 0xff;
    /// The bits for actors whose record does not say.
    const PROGRESSION: u32 = 26;
}

impl Phase {
    /// The bit of [`flags`](Self::flags) for phases that come when the player walks away.
    const IS_FOR_WALK_AWAY: u16 = 1;
    /// The bit for phases that scenes with this one as their template have, too. Only those for when the player walks
    /// away can have it, in scenes without a template.
    const IS_INHERITED: u16 = 1 << 2;
}

impl Default for Phase {
    fn default() -> Self {
        Self { start: Conditions::default(), completion: Conditions::default(), flags: 0, quest_stages: [NO_STAGE; 2] }
    }
}

impl Action {
    /// The number for no actor.
    pub const NOBODY: u32 = u32::MAX;
}

impl Default for Action {
    fn default() -> Self {
        let kind = ActionKind::Packages(Vec::new());
        Self { number: 0, actor: Self::NOBODY, first_phase: 0, last_phase: 0, flags: 0, kind }
    }
}

impl ActionKind {
    /// An empty one of the kind that a record has this number for.
    fn from_number(number: u16) -> Option<Self> {
        Some(match number {
            0 => Self::Speech(Speech::default()),
            1 => Self::Packages(Vec::new()),
            2 => Self::Timer(Timer { max_seconds: 0.0, min_seconds: 0.0, quest_stage: NO_STAGE }),
            3 => Self::PlayerChoice {
                player: Conversation::default(),
                target: Action::NOBODY,
                replies: [Line::default(); 4],
            },
            4 => Self::StartScenes { scenes: Vec::new(), greets_after: false },
            5 => Self::Replies(Conversation::default()),
            6 => Self::Radio(Radio::default()),
            _ => return None,
        })
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match self {
            Self::Speech(speech) => speech.read(field),
            Self::Packages(packages) => {
                if field.tag == Tag(*b"PNAM") {
                    packages.push(field.link());
                }
            }
            Self::Timer(timer) => match &field.tag.0 {
                b"SNAM" => {
                    field.set(&mut timer.max_seconds);
                    timer.min_seconds = timer.max_seconds;
                }
                b"TNAM" => field.set(&mut timer.min_seconds),
                // The original has one place for both.
                b"SCQS" | b"INTV" => field.set(&mut timer.quest_stage),
                _ => {}
            },
            Self::PlayerChoice { player, target, replies } => match &field.tag.0 {
                b"DTGT" => field.set(target),
                b"DTID" if field.version < Conversation::HEAD_TARGETS => field.set(target),
                tag => {
                    let topics = [b"NPOT", b"NNGT", b"NNUT", b"NQUT"].iter().position(|&topic| topic == tag);
                    let occasions = [b"NPOS", b"NNGS", b"NNUS", b"NQUS"].iter().position(|&topic| topic == tag);
                    match (topics, occasions) {
                        (Some(place), _) => replies[place].topic = field.link(),
                        (_, Some(place)) => replies[place].occasion = field.link(),
                        _ => player.read(field),
                    }
                }
            },
            Self::StartScenes { scenes, greets_after } => match &field.tag.0 {
                b"LCEP" | b"STSC" => {
                    if let Some(scene) = field.link() {
                        scenes.push(NextScene { scene, first_phase: 0, conditions: CountedConditions::default() });
                    }
                }
                b"HTID" => {
                    field.skip();
                    *greets_after = true;
                }
                // The name of the phase.
                b"SSPN" => field.skip(),
                tag => match (tag, scenes.last_mut()) {
                    (b"INTT" | b"ACTV", Some(last)) => field.set(&mut last.first_phase),
                    (b"CITC" | b"CTDA" | b"CIS1" | b"CIS2", Some(last)) => last.conditions.read(field),
                    _ => {}
                },
            },
            Self::Replies(conversation) => conversation.read(field),
            Self::Radio(radio) => match &field.tag.0 {
                b"DATA" => radio.line.topic = field.link(),
                b"VENC" => radio.line.occasion = field.link(),
                b"HTID" => radio.sound = field.link(),
                b"DMAX" => radio.output = field.link(),
                _ => {}
            },
        }
    }
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            line: Line::default(),
            max_loop_time: 10.0,
            min_loop_time: 1.0,
            head_targets: Vec::new(),
            face: None,
            output: None,
            max_fov: 0.0,
            fov_change_rate: 0.0,
        }
    }
}

impl Speech {
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => self.line.topic = field.link(),
            b"VENC" => self.line.occasion = occasion(field),
            b"HTID" => set_targets(&mut self.head_targets, field),
            b"ONAM" => self.output = field.link(),
            b"PNAM" => self.face = field.link(),
            b"DMIN" => field.set(&mut self.min_loop_time),
            b"DMAX" => field.set(&mut self.max_loop_time),
            b"CRIS" => {
                let fov = positive(field);
                let rate = field.number().unwrap_or(0.0);
                if let Some(fov) = fov {
                    (self.max_fov, self.fov_change_rate) = (fov, rate);
                }
            }
            // For the editor.
            b"DEMO" | b"DEVA" => field.skip(),
            _ => {}
        }
    }
}

impl Conversation {
    /// The first version whose records say whom the actor looks at.
    const HEAD_TARGETS: u16 = 0x42;

    fn read(&mut self, field: &mut Field<'_>) {
        let [yes, no, neither, question] = &mut self.lines;
        match &field.tag.0 {
            b"PTOP" => yes.topic = field.link(),
            b"NTOP" => no.topic = field.link(),
            b"NETO" => neither.topic = field.link(),
            b"QTOP" => question.topic = field.link(),
            b"VENC" => yes.occasion = occasion(field),
            b"PLVD" => no.occasion = occasion(field),
            b"JOUT" => neither.occasion = occasion(field),
            b"DALC" => question.occasion = occasion(field),
            b"ONAM" => self.output = field.link(),
            b"DTID" => set_targets(&mut self.head_targets, field),
            _ => {}
        }
    }
}

/// Reads the label of an occasion. The original takes 2 for none.
fn occasion(field: &mut Field<'_>) -> Option<Link<Keyword>> {
    let (number, id) = field.number_and_form();
    if number == 2 { None } else { id.link() }
}

/// Reads whom an actor looks at. An empty field changes nothing.
fn set_targets(targets: &mut Vec<u32>, field: &mut Field<'_>) {
    let new: Vec<u32> = std::iter::from_fn(|| (field.left() >= 4).then(|| field.number()).flatten()).collect();
    if !new.is_empty() {
        *targets = new;
    }
}
