//! Reads graphs out of Havok's files.

use std::{collections::HashMap, num::NonZeroU32, sync::Arc};

use f4_formats::{
    Result,
    hkx::{Object, Packfile, Value},
};

use super::{
    aim::{self, BoneModifier},
    curve::Curve,
    expression::{self, Expression},
    family::{Family, Source},
    names::{LocalEvent, LocalVariable, Names},
    node::*,
    ragdoll::{self, Finding, RagdollModifier},
    variables,
};
use crate::{animation::Animation, members::Members};

bitflags::bitflags! {
    /// What a file says about an event.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct EventFlags: u32 {
        /// Animations do not send it.
        const IS_SILENT = 1;
        /// Animations keep step by it.
        const IS_MARK = 1 << 1;
    }
}

/// What came out of a file.
pub(super) struct Found {
    /// Its graph.
    pub root: LocalNode,
    /// The nodes that stand for graphs of other files, with their paths.
    pub references: Vec<(LocalNode, String)>,
}

/// Turns the numbers of a file into those of its family.
struct Reader<'a> {
    family: &'a mut Family,
    graph: usize,
    nodes: HashMap<usize, LocalNode>,
    events: Vec<LocalEvent>,
    variables: Vec<(LocalVariable, variables::Kind)>,
    properties: Vec<(u32, variables::Kind)>,
    /// By the object that they come from, as several signals can share one.
    payloads: HashMap<usize, Payload>,
    references: Vec<(LocalNode, String)>,
    /// What stands for a state of the whole character, with what it plays.
    tags: HashMap<LocalNode, (Tag, Option<LocalNode>)>,
    has_place_for_added: bool,
    /// Clips whose animation is chosen from outside.
    chosen: Vec<LocalNode>,
}

/// The kind of a variable by its number.
fn kind_of_variable(number: i64) -> variables::Kind {
    match number {
        0 => variables::Kind::Bool,
        1 => variables::Kind::Byte,
        2 => variables::Kind::Short,
        3 => variables::Kind::Integer,
        4 => variables::Kind::Real,
        6..=8 => variables::Kind::Vector,
        _ => variables::Kind::Other,
    }
}

fn narrow<T: TryFrom<i64>>(members: Members, name: &str) -> Result<T> {
    members.integer(name)?.try_into().map_err(|_| members.invalid(format!("{name} is out of range")))
}

fn optional_index(number: i64) -> Option<usize> {
    usize::try_from(number).ok()
}

/// Names with the kinds of what they stand for.
fn kinds(names: Vec<String>, infos: Vec<Object>) -> Result<Vec<(String, variables::Kind)>> {
    names
        .into_iter()
        .zip(infos)
        .map(|(name, info)| Ok((name, kind_of_variable(Members(info).integer("type")?))))
        .collect()
}

/// Reads the graph of a file into a family.
pub(super) fn graph(file: &Packfile, family: &mut Family, has_place_for_added: bool) -> Result<Found> {
    let root = file.objects().find(|object| object.class_name() == "hkbBehaviorGraph");
    let root = Members(root.ok_or_else(|| f4_formats::Error::Invalid { position: 0, problem: "no graph".into() })?);
    let data = root.object("data")?.map(Members).ok_or_else(|| root.invalid("a graph without data"))?;
    let strings = data.object("stringData")?.map(Members).ok_or_else(|| data.invalid("a graph without names"))?;

    let events: Vec<_> = strings.texts("eventNames")?.iter().map(|name| LocalEvent(family.events.add(name))).collect();
    let mut flags = data.objects("eventInfos")?.into_iter();
    let mut infos = HashMap::new();
    for event in &events {
        let info = flags.next().map(|info| Members(info).integer("flags")).transpose()?.unwrap_or_default();
        infos.insert(*event, EventFlags::from_bits_truncate(info as u32));
    }
    let variables = variables(data, strings, family)?;
    let properties = kinds(strings.texts("characterPropertyNames")?, data.objects("characterPropertyInfos")?)?;
    let properties = properties.into_iter().map(|(name, kind)| (family.properties.add(&name), kind)).collect();

    let graph = family.graphs.len();
    family.graphs.push(infos);
    let objects: Vec<_> = file.objects().filter(|object| object.is_a("hkbNode")).collect();
    let nodes = objects
        .iter()
        .map(|object| {
            let node = Node { name: Box::default(), graph, bindings: Bindings::default(), kind: Kind::Rest };
            (object.place(), family.add(node))
        })
        .collect();
    let mut reader = Reader {
        family,
        graph,
        nodes,
        events,
        variables,
        properties,
        payloads: HashMap::new(),
        references: Vec::new(),
        tags: HashMap::new(),
        has_place_for_added,
        chosen: Vec::new(),
    };
    for object in objects {
        reader.node(object)?;
    }
    reader.tag_states();
    for number in std::mem::take(&mut reader.chosen) {
        if let Some(Node { kind: Kind::Clip(clip), .. }) = reader.family.nodes.get_mut(number.0 as usize) {
            clip.is_chosen_outside = true;
        }
    }
    let root = reader.nodes.get(&root.0.place()).copied().ok_or_else(|| root.invalid("a graph that is no node"))?;
    Ok(Found { root, references: reader.references })
}

/// The variables of a file. Those that are new to the family begin with the values of this file.
fn variables(data: Members, strings: Members, family: &mut Family) -> Result<Vec<(LocalVariable, variables::Kind)>> {
    let names = kinds(strings.texts("variableNames")?, data.objects("variableInfos")?)?;
    let (values, vectors) = match data.object("variableInitialValues")?.map(Members) {
        Some(values) => (values.objects("wordVariableValues")?, values.vectors("quadVariableValues")?),
        None => Default::default(),
    };
    let mut values = values.into_iter();
    let mut variables = Vec::with_capacity(names.len());
    for (name, kind) in names {
        let value: i32 = values.next().map(|value| narrow(Members(value), "value")).transpose()?.unwrap_or_default();
        let number = family.variables.add(&name);
        if number as usize == family.starts.len() {
            let value = match kind {
                variables::Kind::Vector => {
                    let vector = optional_index(value.into()).and_then(|index| vectors.get(index));
                    family.vectors.push(vector.copied().unwrap_or_default());
                    family.vectors.len() as i32 - 1 // a file cannot have that many
                }
                // No file has an object there.
                variables::Kind::Other => {
                    family.grips += 1;
                    family.grips as i32 - 1 // as above
                }
                _ => value,
            };
            family.starts.push((kind, value));
        }
        variables.push((LocalVariable(number), kind));
    }
    Ok(variables)
}

/// Reads the weights of a `hkbBoneWeightArray`.
pub(super) fn bone_weights(members: Members) -> Result<Arc<[f32]>> {
    Ok(members.reals("boneWeights")?.into())
}

/// Reads the numbers of a `hkbBoneIndexArray`.
pub(super) fn bone_numbers(members: Members) -> Result<Arc<[i16]>> {
    let number = |number: i64| number.try_into().map_err(|_| members.invalid(format!("no bone {number}")));
    members.integers("boneIndices")?.into_iter().map(number).collect()
}

/// Reads an animation, and the events in it. There is none if the file has no animation.
pub(super) fn source(file: &Packfile, events: &Names) -> Result<Option<Source>> {
    let Some(binding) = file.objects().find(|object| object.is_a("hkaAnimationBinding")).map(Members) else {
        return Ok(None);
    };
    let Some(animation) = binding.object("animation")?.map(Members) else { return Ok(None) };
    let mut notes = Vec::new();
    for track in animation.objects("annotationTracks")? {
        for note in Members(track).objects("annotations")? {
            let note = Members(note);
            let text = note.text("text")?;
            // What follows a dot is sent with the event, unless the whole is the name of one.
            let found = if let Some(event) = events.find(&text) {
                Some((event, None))
            } else {
                text.split_once('.').and_then(|(name, payload)| Some((events.find(name)?, Some(payload))))
            };
            if let Some((event, payload)) = found {
                let payload = payload.map(|payload| Payload(Arc::from(payload)));
                notes.push((note.real("time")?, LocalEvent(event), payload));
            }
        }
    }
    let is_additive = binding.integer("blendHint")? != 0;
    let duration = animation.real("duration")?;
    // What goes by its time and its events still does without the bones, so that one broken animation stops nobody.
    let animation = Animation::read(binding.0).ok();
    Ok(Some(Source { duration, is_additive, notes: notes.into(), animation }))
}

/// The member that a path in a file means, for the nodes that do something with it.
fn member(class: &str, path: &str) -> Option<Member> {
    /// The number at the end of a name, which begins with `first` there and with 0 here.
    fn numbered(path: &str, name: &str, first: usize) -> Option<usize> {
        path.strip_prefix(name)?.parse::<usize>().ok()?.checked_sub(first)
    }
    if path == "enable" {
        return Some(Member::IsEnabled);
    }
    Some(match (class, path) {
        ("hkbBlenderGenerator" | "hkbPoseMatchingGenerator", "blendParameter") => Member::BlendPlace,
        ("BSCyclicBlendTransitionGenerator", "fBlendParameter") => Member::BlendPlace,
        ("hkbBlendingTransitionEffect", "duration") => Member::Duration,
        ("hkbBlendingTransitionEffect", "toGeneratorStartTimeFraction") => Member::StartPart,
        ("hkbClipGenerator", "playbackSpeed") => Member::Speed,
        ("hkbClipGenerator", "startTime") => Member::StartTime,
        ("hkbClipGenerator", "enforcedDuration") => Member::EnforcedDuration,
        ("hkbClipGenerator", "userControlledTimeFraction") => Member::UserPart,
        ("hkbClipGenerator", "cropStartAmountLocalTime") => Member::Cropped(0),
        ("hkbClipGenerator", "cropEndAmountLocalTime") => Member::Cropped(1),
        ("hkbManualSelectorGenerator", "selectedGeneratorIndex") => Member::Selected,
        ("BSOffsetAnimationGenerator", "fOffsetVariable") => Member::OffsetPlace,
        ("hkbStateMachine", "startStateId") => Member::StartState,
        ("hkbStateMachine", "currentStateId") => Member::CurrentState,
        ("hkbStateMachine", "isActive") => Member::IsRunning,
        ("BGSGamebryoSequenceGenerator", "fPercent") => Member::SequencePart,
        ("BGSGamebryoSequenceGenerator", "fTimePercent") => Member::SequenceTimePart,
        ("BSGetTimeStepModifier", "timeStep") => Member::Output,
        ("BSTimerModifier" | "hkbTimerModifier", "alarmTimeSeconds") => Member::Seconds,
        ("BSRandomAlarmModifier", "alarmTimeSecondsMin") => Member::LeastSeconds,
        ("BSRandomAlarmModifier", "alarmTimeSecondsMax") => Member::MostSeconds,
        ("BSInterpValueModifier", "source") => Member::Input,
        ("BSInterpValueModifier", "target") => Member::Goal,
        ("BSInterpValueModifier", "gain") => Member::Gain,
        ("BSInterpValueModifier", "result") => Member::Output,
        ("hkbDampingModifier", "kP") => Member::Proportional,
        ("hkbDampingModifier", "kI") => Member::Integral,
        ("hkbDampingModifier", "kD") => Member::Derivative,
        ("hkbDampingModifier", "rawValue") => Member::Input,
        ("hkbDampingModifier", "dampedValue") => Member::Output,
        ("hkbEventsFromRangeModifier", "inputValue") => Member::Input,
        ("BSEventEveryNEventsModifier", "numberOfEventsBeforeSend") => Member::EventsBeforeSend,
        ("BSEventEveryNEventsModifier", "minimumNumberOfEventsBeforeSend") => Member::LeastEventsBeforeSend,
        ("BSSpeedSamplerModifier", "state") => Member::SpeedState,
        ("BSSpeedSamplerModifier", "direction") => Member::Direction,
        ("BSSpeedSamplerModifier", "goalSpeed") => Member::GoalSpeed,
        ("BSSpeedSamplerModifier", "speedOut") => Member::Output,
        ("BSEventOnFalseToTrueModifier", _) => numbered(path, "bVariableToTest", 1)
            .map(Member::Tested)
            .or_else(|| numbered(path, "bEnableEvent", 1).map(Member::IsSendingOnTrue))?,
        ("BSIsActiveModifier", _) => numbered(path, "bIsActive", 0)
            .map(Member::IsActive)
            .or_else(|| numbered(path, "bInvertActive", 0).map(Member::IsInverted))?,
        ("BSAssignVariablesModifier", _) => numbered(path, "floatVariable", 1)
            .map(Member::AssignedReal)
            .or_else(|| numbered(path, "floatValue", 1).map(Member::RealToAssign))
            .or_else(|| numbered(path, "intVariable", 1).map(Member::AssignedInteger))
            .or_else(|| numbered(path, "intValue", 1).map(Member::IntegerToAssign))?,
        _ => return None,
    })
}

impl Member {
    /// Whether variables follow it, and not the other way round.
    fn is_output(self) -> bool {
        matches!(
            self,
            Self::CurrentState
                | Self::IsRunning
                | Self::Output
                | Self::IsActive(_)
                | Self::AssignedReal(_)
                | Self::AssignedInteger(_)
        ) || matches!(self, Self::OfBones(setting) if setting.is_output())
    }
}

impl Reader<'_> {
    /// An event by its number in the file. Negative numbers stand for none.
    fn event(&self, members: Members, name: &str) -> Result<Option<LocalEvent>> {
        let number = members.integer(name)?;
        let Some(index) = optional_index(number) else { return Ok(None) };
        let event = self.events.get(index).copied();
        event.map(Some).ok_or_else(|| members.invalid(format!("no event {number}")))
    }

    /// Another node, which can be missing.
    fn link(&self, members: Members, name: &str) -> Result<Option<LocalNode>> {
        let object = members.object(name)?;
        object.map(|object| self.number(members, object)).transpose()
    }

    fn number(&self, members: Members, object: Object) -> Result<LocalNode> {
        let number = self.nodes.get(&object.place()).copied();
        number.ok_or_else(|| members.invalid(format!("{} is no node", object.class_name())))
    }

    /// An event with what comes with it, which is a part of an object.
    fn signal(&mut self, members: Members, name: &str) -> Result<Signal> {
        self.signal_of(members.part(name)?)
    }

    fn signal_of(&mut self, members: Members) -> Result<Signal> {
        let event = self.event(members, "id")?;
        let payload = match members.object("payload")? {
            Some(object) if object.is_a("hkbStringEventPayload") => {
                let text = Members(object).text("data")?;
                let payload = self.payloads.entry(object.place()).or_insert_with(|| Payload(Arc::from(text)));
                Some(payload.clone())
            }
            _ => None,
        };
        Ok(Signal { event, payload })
    }

    fn signals(&mut self, members: Members, name: &str) -> Result<Box<[Signal]>> {
        let Some(list) = members.object(name)?.map(Members) else { return Ok(Box::default()) };
        list.objects("events")?.into_iter().map(|event| self.signal_of(Members(event))).collect()
    }

    fn node(&mut self, object: Object) -> Result<()> {
        let members = Members(object);
        let number = self.number(members, object)?;
        let mut bindings = Vec::new();
        let kind = self.kind(members, number, &mut bindings)?;
        let class = object.class_name();
        let own = self.bindings(members, |path| {
            member(class, path)
                .or_else(|| aim::Setting::find(class, path).map(Member::OfBones))
                .or_else(|| ragdoll::Setting::find(class, path).map(Member::OfRagdoll))
        })?;
        // The bindings of a node come before those of its parts.
        bindings.splice(0..0, own);
        let has_output = bindings.iter().any(|binding| binding.is_output);
        let name = members.text("name")?.into();
        let bindings = Bindings { all: bindings.into(), has_output };
        if let Some(node) = self.family.nodes.get_mut(number.0 as usize) {
            *node = Node { name, graph: self.graph, bindings, kind };
        }
        Ok(())
    }

    /// The bindings of an object, for the members that `find` knows. Others belong to what moves bones.
    fn bindings(&self, members: Members, find: impl Fn(&str) -> Option<Member>) -> Result<Vec<Binding>> {
        let Some(set) = members.object("variableBindingSet")?.map(Members) else { return Ok(Vec::new()) };
        let mut bindings = Vec::new();
        for binding in set.objects("bindings")?.into_iter().map(Members) {
            let Some(member) = find(&binding.text("memberPath")?) else { continue };
            if binding.integer("bitIndex")? != -1 {
                return Err(binding.invalid("a variable for a single bit, which no file of the game has"));
            }
            let index = binding.count("variableIndex")?;
            let (source, kind) = if binding.integer("bindingType")? == 0 {
                let variable = self.variables.get(index).copied();
                let (variable, kind) = variable.ok_or_else(|| binding.invalid(format!("no variable {index}")))?;
                (super::node::Source::Variable(variable), kind)
            } else {
                let property = self.properties.get(index).copied();
                let (property, kind) = property.ok_or_else(|| binding.invalid(format!("no property {index}")))?;
                (super::node::Source::Property(property), kind)
            };
            bindings.push(Binding { member, source, kind, is_output: member.is_output() });
        }
        Ok(bindings)
    }

    /// The weights of bones that an object has, or that the character has for it.
    fn mask(&self, members: Members, name: &str) -> Result<Mask> {
        const IS_PROPERTY: i64 = 1;
        let own = members.object(name)?.map(|weights| bone_weights(Members(weights))).transpose()?;
        let mut property = None;
        if let Some(set) = members.object("variableBindingSet")?.map(Members) {
            for binding in set.objects("bindings")?.into_iter().map(Members) {
                if binding.integer("bindingType")? == IS_PROPERTY && binding.text("memberPath")? == name {
                    property = self.properties.get(binding.count("variableIndex")?).map(|(property, _)| *property);
                }
            }
        }
        Ok(Mask { own, property })
    }

    fn kind(&mut self, members: Members, number: LocalNode, parts: &mut Vec<Binding>) -> Result<Kind> {
        Ok(match members.0.class_name() {
            "hkbBehaviorGraph" => match self.link(members, "rootGenerator")? {
                Some(root) => Kind::Graph { root },
                None => return Err(members.invalid("a graph without anything in it")),
            },
            "hkbBehaviorReferenceGenerator" => {
                self.references.push((number, members.text("behaviorName")?));
                Kind::Reference { graph: None }
            }
            "hkbStateMachine" => Kind::Machine(self.machine(members)?),
            "hkbClipGenerator" => Kind::Clip(self.clip(members)?),
            "hkbBlenderGenerator" | "hkbPoseMatchingGenerator" => Kind::Blend(self.blend(members, parts)?),
            "hkbLayerGenerator" => Kind::Layers(self.layers(members, parts)?),
            "hkbManualSelectorGenerator" => Kind::Selector(self.selector(members)?),
            "hkbModifierGenerator" => Kind::Modified {
                generator: self.link(members, "generator")?,
                modifier: self.link(members, "modifier")?,
            },
            "BSBehaviorGraphSwapGenerator" => Kind::Wrapper { child: self.place_for_added(members)? },
            "DynamicAnimationTaggingGenerator" => {
                let child = self.link(members, "pDefaultGenerator")?;
                self.chosen.extend(child);
                Kind::Wrapper { child }
            }
            "BSiStateTaggingGenerator" => {
                let child = self.link(members, "pDefaultGenerator")?;
                let tag = Tag { state: narrow(members, "iStateToSetAs")?, priority: narrow(members, "iPriority")? };
                self.tags.insert(number, (tag, child));
                Kind::Wrapper { child }
            }
            "BSOffsetAnimationGenerator" => Kind::Offset {
                child: self.link(members, "pDefaultGenerator")?,
                clip: self.link(members, "pOffsetClipGenerator")?,
                place: members.real("fOffsetVariable")?,
                range: [members.real("fOffsetRangeStart")?, members.real("fOffsetRangeEnd")?],
            },
            "BSBoneSwitchGenerator" => {
                let mut children: Vec<_> = self.link(members, "pDefaultGenerator")?.into_iter().collect();
                let mut masks = Vec::new();
                for child in members.objects("ChildrenA")?.into_iter().map(Members) {
                    if let Some(generator) = self.link(child, "pGenerator")? {
                        children.push(generator);
                        masks.push(self.mask(child, "spBoneWeight")?);
                    }
                }
                Kind::Bones { children: children.into(), masks: masks.into() }
            }
            "BSCyclicBlendTransitionGenerator" => Kind::Cyclic(Cyclic {
                blend: self.link(members, "pBlenderGenerator")?,
                place: members.real("fBlendParameter")?,
                freeze: self.signal(members, "EventToFreezeBlendValue")?.event,
                cross: self.signal(members, "EventToCrossBlend")?.event,
                out: self.signal(members, "TransitionOutEvent")?.event,
                back: self.signal(members, "TransitionInEvent")?.event,
            }),
            "BGSGamebryoSequenceGenerator" => Kind::Sequence(Sequence {
                name: members.text("pSequence")?.into(),
                part: members.real("fPercent")?,
                is_by_part: members.integer("eUseTimePercentage")? != 0,
                time_part: members.real("fTimePercent")?,
            }),
            "hkbReferencePoseGenerator" => Kind::Rest,
            "hkbBlendingTransitionEffect" | "hkbGeneratorTransitionEffect" => {
                Kind::Transition(self.transition(members)?)
            }
            _ if members.0.is_a("hkbModifier") => self.modifier(members, parts)?,
            other => return Err(members.invalid(format!("graphs with a {other} are not known"))),
        })
    }

    /// Where the states for added graphs are. Only the graph of a project has a place for them.
    fn place_for_added(&mut self, members: Members) -> Result<Option<LocalNode>> {
        if !self.has_place_for_added {
            return self.link(members, "pDefaultGenerator");
        }
        if self.family.added.is_none() {
            let node =
                |name: &str, kind| Node { name: name.into(), graph: self.graph, bindings: Bindings::default(), kind };
            let rest = self.family.add(node("", Kind::Rest));
            self.family.added = Some(self.family.add(node("SwapTemplateState", Kind::Added { rest })));
        }
        Ok(self.family.added)
    }

    /// Lets states have the tags of what they play.
    fn tag_states(&mut self) {
        for number in self.nodes.values() {
            let Some(Node { kind: Kind::Machine(machine), .. }) = self.family.nodes.get_mut(number.0 as usize) else {
                continue;
            };
            for state in &mut machine.states {
                if let Some((tag, child)) = state.generator.and_then(|generator| self.tags.get(&generator)) {
                    (state.tag, state.generator) = (Some(*tag), *child);
                }
            }
        }
    }

    fn machine(&mut self, members: Members) -> Result<Machine> {
        let mut states = Vec::new();
        for (index, state) in members.objects("states")?.into_iter().map(Members).enumerate() {
            // Only the first state can have the number 0, which others have if they were given none.
            let id = match narrow(state, "stateId")? {
                0 => index as i32,
                id => id,
            };
            states.push(State {
                id,
                name: state.text("name")?.into(),
                generator: self.link(state, "generator")?,
                is_enabled: state.flag("enable")?,
                probability: state.real("probability")?,
                enter: self.signals(state, "enterNotifyEvents")?,
                exit: self.signals(state, "exitNotifyEvents")?,
                ways: self.ways(state, "transitions")?,
                tag: None,
            });
        }
        let state_variable = match optional_index(members.integer("syncVariableIndex")?) {
            Some(index) => {
                let variable = self.variables.get(index);
                Some(variable.ok_or_else(|| members.invalid(format!("no variable {index}")))?.0)
            }
            None => None,
        };
        Ok(Machine {
            states: states.into(),
            wildcards: self.ways(members, "wildcardTransitions")?,
            start: match members.integer("startStateMode")? {
                0 => Start::Default,
                1 => Start::Variable,
                2 => Start::Random,
                other => return Err(members.invalid(format!("no way to start a state machine: {other}"))),
            },
            start_state: narrow(members, "startStateId")?,
            restart: match members.integer("selfTransitionMode")? {
                0 => Restart::Stays,
                2 => Restart::Forced,
                _ => Restart::Transition,
            },
            changed: self.signal(members, "eventToSendWhenStateOrTransitionChanges")?,
            return_event: self.event(members, "returnToPreviousStateEventId")?,
            random_event: self.event(members, "randomTransitionEventId")?,
            higher_event: self.event(members, "transitionToNextHigherStateEventId")?,
            lower_event: self.event(members, "transitionToNextLowerStateEventId")?,
            state_variable,
            wraps_around: members.flag("wrapAroundStateId")?,
            most_transitions: members.count("maxSimultaneousTransitions")?.max(1),
        })
    }

    fn ways(&self, members: Members, name: &str) -> Result<Box<[Way]>> {
        let Some(list) = members.object(name)?.map(Members) else { return Ok(Box::default()) };
        let mut ways = Vec::new();
        for way in list.objects("transitions")?.into_iter().map(Members) {
            ways.push(Way {
                event: self.event(way, "eventId")?,
                condition: self.condition(way)?,
                effect: self.link(way, "transition")?,
                to: narrow(way, "toStateId")?,
                from_nested: narrow(way, "fromNestedStateId")?,
                to_nested: narrow(way, "toNestedStateId")?,
                priority: narrow(way, "priority")?,
                flags: WayFlags::from_bits_truncate(narrow::<i16>(way, "flags")?.cast_unsigned()),
                trigger: self.window(way.part("triggerInterval")?)?,
                begin: self.window(way.part("initiateInterval")?)?,
            });
        }
        Ok(ways.into())
    }

    fn window(&self, members: Members) -> Result<Window> {
        Ok(Window {
            enter_event: self.event(members, "enterEventId")?,
            exit_event: self.event(members, "exitEventId")?,
            enter_time: members.real("enterTime")?,
            exit_time: members.real("exitTime")?,
        })
    }

    /// What has to be true for a transition, if something has to be.
    fn condition(&self, way: Members) -> Result<Option<Condition>> {
        let Some(condition) = way.object("condition")?.map(Members) else { return Ok(None) };
        match condition.0.class_name() {
            "hkbExpressionCondition" => {
                let text = condition.text("expression")?.replace(['\t', '\n'], "");
                Ok(Some(Condition(self.expression(&text))))
            }
            // The original would give its text to a function that nobody sets, and takes it for true without one.
            "hkbStringCondition" => Ok(None),
            other => Err(condition.invalid(format!("conditions of the class {other} are not known"))),
        }
    }

    /// The variable of this file that is spelled exactly like this.
    fn variable(&self, name: &str) -> Option<(LocalVariable, variables::Kind)> {
        let number = self.family.variables.exactly(name)?;
        self.variables.iter().find(|(variable, _)| variable.0 == number).copied()
    }

    fn expression(&self, text: &str) -> Option<Expression> {
        Expression::parse(text, |name| {
            if let Some((variable, kind)) = self.variable(name) {
                return Some(expression::Source::Variable(variable, kind));
            }
            let number = self.family.properties.exactly(name)?;
            let (_, kind) = self.properties.iter().find(|(property, _)| *property == number)?;
            Some(expression::Source::Property(number, *kind))
        })
    }

    fn transition(&self, members: Members) -> Result<Transition> {
        let way = if members.0.is_a("hkbGeneratorTransitionEffect") {
            TransitionKind::Through {
                generator: self.link(members, "transitionGenerator")?,
                fade_in: members.real("blendInDuration")?,
                fade_out: members.real("blendOutDuration")?,
                keeps_step: members.flag("syncToGeneratorStartTime")?,
            }
        } else {
            TransitionKind::Fade {
                duration: members.real("duration")?,
                start_part: members.real("toGeneratorStartTimeFraction")?,
                flags: FadeFlags::from_bits_truncate(narrow(members, "flags")?),
                end: match members.integer("endMode")? {
                    1 => FadeEnd::WithOld,
                    2 => FadeEnd::AtLatestWithOld,
                    _ => FadeEnd::AfterDuration,
                },
                curve: Curve::from_number(members.integer("blendCurve")?),
            }
        };
        Ok(Transition {
            way,
            to_self: match members.integer("selfTransitionMode")? {
                0 => ToSelf::IfCyclic,
                1 => ToSelf::Continue,
                2 => ToSelf::Reset,
                _ => ToSelf::Blend,
            },
            listens: listens(members.integer("eventMode")?),
        })
    }

    fn clip(&mut self, members: Members) -> Result<Clip> {
        let mut triggers = Vec::new();
        if let Some(list) = members.object("triggers")?.map(Members) {
            for trigger in list.objects("triggers")?.into_iter().map(Members) {
                triggers.push(Trigger {
                    time: trigger.real("localTime")?,
                    signal: self.signal(trigger, "event")?,
                    is_from_end: trigger.flag("relativeToEndOfClip")?,
                    is_once: trigger.flag("acyclic")?,
                });
            }
        }
        Ok(Clip {
            animation: members.text("animationName")?.into(),
            settings: ClipSettings {
                start_time: members.real("startTime")?,
                speed: members.real("playbackSpeed")?,
                enforced_duration: members.real("enforcedDuration")?,
                user_part: members.real("userControlledTimeFraction")?,
                cropped: [members.real("cropStartAmountLocalTime")?, members.real("cropEndAmountLocalTime")?],
            },
            play: match members.integer("mode")? {
                0 => Play::Once,
                1 => Play::Repeat,
                2 => Play::ByUser,
                3 => Play::ThereAndBack,
                other => return Err(members.invalid(format!("no way to play a clip: {other}"))),
            },
            flags: ClipFlags::from_bits_truncate(narrow::<i8>(members, "flags")?.cast_unsigned()),
            triggers: triggers.into(),
            is_chosen_outside: false,
        })
    }

    fn blend(&self, members: Members, parts: &mut Vec<Binding>) -> Result<Blend> {
        let mut children = Vec::new();
        for (index, child) in members.objects("children")?.into_iter().map(Members).enumerate() {
            parts.extend(self.bindings(child, |path| (path == "weight").then_some(Member::ChildWeight(index)))?);
            children.push(BlendChild {
                generator: self.link(child, "generator")?,
                weight: child.real("weight")?,
                motion_weight: child.real("worldFromModelWeight")?,
                mask: self.mask(child, "boneWeights")?,
            });
        }
        let finds_pose = if members.0.is_a("hkbPoseMatchingGenerator") {
            let (play, find) = ("startPlayingEventId", "startMatchingEventId");
            let (play, find) = (self.event(members, play)?, self.event(members, find)?);
            Some(FindsPose { play, find, finding: Finding::read(members)? })
        } else {
            None
        };
        Ok(Blend {
            children: children.into(),
            place: members.real("blendParameter")?,
            ends: [members.real("minCyclicBlendParameter")?, members.real("maxCyclicBlendParameter")?],
            leader: optional_index(members.integer("indexOfSyncMasterChild")?),
            flags: BlendFlags::from_bits_truncate(narrow::<i16>(members, "flags")?.cast_unsigned()),
            finds_pose,
        })
    }

    fn layers(&self, members: Members, parts: &mut Vec<Binding>) -> Result<Layers> {
        const KEEPS_STEP: i64 = 1;
        let mut layers = Vec::new();
        for (index, layer) in members.objects("layers")?.into_iter().map(Members).enumerate() {
            parts.extend(self.bindings(layer, |path| match path {
                "weight" => Some(Member::LayerWeight(index)),
                "onByDefault" => Some(Member::LayerIsOn(index)),
                _ => None,
            })?);
            layers.push(Layer {
                generator: self.link(layer, "generator")?,
                weight: layer.real("weight")?,
                mask: self.mask(layer, "boneWeights")?,
                fade_in: layer.real("fadeInDuration")?,
                fade_out: layer.real("fadeOutDuration")?,
                on: self.event(layer, "onEventId")?,
                off: self.event(layer, "offEventId")?,
                is_on_at_first: layer.flag("onByDefault")?,
                moves: layer.flag("useMotion")?,
                fades_fully: layer.flag("forceFullFadeDurations")?,
            });
        }
        Ok(Layers {
            layers: layers.into(),
            leader: optional_index(members.integer("indexOfSyncMasterChild")?),
            keeps_step: members.integer("flags")? & KEEPS_STEP != 0,
        })
    }

    fn selector(&self, members: Members) -> Result<Selector> {
        let mut generators = Vec::new();
        for generator in members.list("generators")?.iter() {
            generators.push(match generator {
                Value::Link(Some(object)) => Some(self.number(members, object)?),
                _ => None,
            });
        }
        Ok(Selector {
            generators: generators.into(),
            selected: narrow(members, "selectedGeneratorIndex")?,
            can_change: members.flag("selectedIndexCanChangeAfterActivate")?,
            effect: self.link(members, "generatorChangedTransitionEffect")?,
        })
    }

    fn modifier(&mut self, members: Members, parts: &mut Vec<Binding>) -> Result<Kind> {
        let is_enabled = members.flag("enable")?;
        let modifier = match members.0.class_name() {
            "hkbModifierList" => {
                let modifiers = members.objects("modifiers")?;
                let modifiers = modifiers.into_iter().map(|modifier| self.number(members, modifier));
                return Ok(Kind::Modifiers { is_enabled, modifiers: modifiers.collect::<Result<_>>()? });
            }
            "hkbEventDrivenModifier" => {
                return Ok(Kind::Driven(Driven {
                    is_enabled,
                    modifier: self.link(members, "modifier")?,
                    on: self.event(members, "activateEventId")?,
                    off: self.event(members, "deactivateEventId")?,
                    is_on_at_first: members.flag("activeByDefault")?,
                }));
            }
            "BSModifyOnceModifier" => {
                return Ok(Kind::Once {
                    is_enabled,
                    at_start: self.link(members, "pOnActivateModifier")?,
                    at_end: self.link(members, "pOnDeactivateModifier")?,
                });
            }
            "BSAssignVariablesModifier" => assign(members)?,
            "BSEventEveryNEventsModifier" => self.every_nth(members)?,
            "BSEventOnDeactivateModifier" => Modifier::AtEnd { sent: self.signal(members, "event")? },
            "BSEventOnFalseToTrueModifier" => {
                let mut on_true = |number| -> Result<OnTrue> {
                    Ok(OnTrue {
                        is_on: members.flag(&format!("bEnableEvent{number}"))?,
                        tested: members.flag(&format!("bVariableToTest{number}"))?,
                        sent: self.signal(members, &format!("EventToSend{number}"))?,
                    })
                };
                Modifier::OnTrue([on_true(1)?, on_true(2)?, on_true(3)?])
            }
            "BSGetTimeStepModifier" => Modifier::TimeStep { seconds: members.real("timeStep")? },
            "BSInterpValueModifier" => Modifier::Approach {
                from: members.real("source")?,
                to: members.real("target")?,
                gain: members.real("gain")?,
                result: members.real("result")?,
            },
            "BSIsActiveModifier" => {
                let mut values = [false; 5];
                let mut are_inverted = [false; 5];
                for (index, (value, is_inverted)) in values.iter_mut().zip(&mut are_inverted).enumerate() {
                    *value = members.flag(&format!("bIsActive{index}"))?;
                    *is_inverted = members.flag(&format!("bInvertActive{index}"))?;
                }
                Modifier::IsActive { values, are_inverted }
            }
            "BSTimerModifier" => Modifier::Alarm {
                after: members.real("alarmTimeSeconds")?,
                sent: self.signal(members, "alarmEvent")?,
                repeats: members.flag("resetAlarm")?,
                ends_when_off: false,
            },
            "hkbTimerModifier" => Modifier::Alarm {
                after: members.real("alarmTimeSeconds")?,
                sent: self.signal(members, "alarmEvent")?,
                repeats: false,
                ends_when_off: true,
            },
            "BSRandomAlarmModifier" => Modifier::RandomAlarm {
                least: members.real("alarmTimeSecondsMin")?,
                most: members.real("alarmTimeSecondsMax")?,
                sent: self.signal(members, "alarmEvent")?,
                repeats: members.flag("resetAlarm")?,
            },
            "BSSpeedSamplerModifier" => Modifier::SpeedSampler {
                state: narrow(members, "state")?,
                direction: members.real("direction")?,
                goal: members.real("goalSpeed")?,
                result: members.real("speedOut")?,
            },
            "hkbDampingModifier" => Modifier::Damping {
                gains: [members.real("kP")?, members.real("kI")?, members.real("kD")?],
                is_on: members.flag("enableScalarDamping")?,
                input: members.real("rawValue")?,
                output: members.real("dampedValue")?,
            },
            "hkbEvaluateExpressionModifier" => Modifier::Expressions(self.assignments(members)?),
            "hkbEventsFromRangeModifier" => Modifier::Ranges {
                input: members.real("inputValue")?,
                lowest: members.real("lowerBound")?,
                ranges: self.ranges(members)?,
            },
            _ => self.modifier_of_bones(members, parts)?,
        };
        Ok(Kind::Modifier { is_enabled, modifier })
    }

    fn every_nth(&mut self, members: Members) -> Result<Modifier> {
        let count: i8 = narrow(members, "numberOfEventsBeforeSend")?;
        let period = u32::try_from(count).ok().and_then(NonZeroU32::new).unwrap_or(NonZeroU32::MIN);
        let has_dice = members.flag("randomizeNumberOfEvents")?;
        Ok(Modifier::EveryNth {
            wanted: self.signal(members, "eventToCheckFor")?.event,
            sent: self.signal(members, "eventToSend")?,
            count,
            least: narrow(members, "minimumNumberOfEventsBeforeSend")?,
            period: (!has_dice).then_some(period),
        })
    }

    /// `parts` gets what the parts of the modifier are bound to.
    fn modifier_of_bones(&mut self, members: Members, parts: &mut Vec<Binding>) -> Result<Modifier> {
        let class = members.0.class_name();
        let sent = match class {
            "BSLookAtModifier" => self.signal(members, "targetOutOfLimitEvent")?,
            "BSPassByTargetTriggerModifier" => self.signal(members, "triggerEvent")?,
            "BSRagdollContactListenerModifier" => self.signal(members, "contactEvent")?,
            _ => Signal::default(),
        };
        if class == "hkbJigglerModifier" {
            for (index, group) in members.objects("jigglerGroups")?.into_iter().enumerate() {
                let bones = Member::OfBones(aim::Setting::Jiggled(index));
                parts.extend(self.bindings(Members(group), |path| (path == "boneIndices").then_some(bones))?);
            }
        }
        let event = |name: &str| match members.0.get(name) {
            Some(Value::Struct(event)) => self.event(Members(event), "id"),
            _ => self.event(members, name),
        };
        if let Some(bones) = BoneModifier::read(members, event, sent.clone())? {
            return Ok(Modifier::Bones(bones));
        }
        let weights = if class == "hkbPoweredRagdollControlsModifier" {
            self.mask(members, "boneWeights")?
        } else {
            Mask::default()
        };
        let ragdoll = RagdollModifier::read(members, weights, sent)?;
        ragdoll.map(Modifier::Ragdoll).ok_or_else(|| members.invalid("a modifier of an unknown class"))
    }

    fn ranges(&mut self, members: Members) -> Result<Arc<[Range]>> {
        const REPEATS: i64 = 1;
        let Some(list) = members.object("eventRanges")?.map(Members) else { return Ok(Arc::default()) };
        let ranges = list.objects("eventData")?.into_iter().map(Members).map(|range| {
            Ok(Range {
                highest: range.real("upperBound")?,
                sent: self.signal(range, "event")?,
                repeats: range.integer("eventMode")? == REPEATS,
            })
        });
        ranges.collect()
    }

    fn assignments(&self, members: Members) -> Result<Arc<[Assignment]>> {
        let Some(list) = members.object("expressions")?.map(Members) else { return Ok(Arc::default()) };
        let assignments = list.objects("expressionsData")?.into_iter().map(Members).map(|data| {
            let text = data.text("expression")?.replace(['\t', '\n'], " ");
            let mode = match data.integer("eventMode")? {
                0 => SendMode::Once,
                1 => SendMode::WhileTrue,
                2 => SendMode::OnTrue,
                _ => SendMode::Forever,
            };
            let (mut variable, mut event) = (None, None);
            let value = if let Some(place) = text.find(" if ").or_else(|| text.find(" if(")) {
                let name = text[..place].trim_matches(' ');
                event = self.family.events.exactly(name).map(LocalEvent).filter(|event| self.events.contains(event));
                &text[place + " if".len()..]
            } else if let Some((name, value)) = text.split_once('=') {
                variable = self.variable(name.trim_matches(' '));
                value
            } else {
                &text
            };
            Ok(Assignment { expression: self.expression(value), variable, event, mode })
        });
        assignments.collect()
    }
}

/// Whose events a file wants to count, or nothing if it leaves that to the project.
pub(super) fn listens(number: i64) -> Option<Listens> {
    match number {
        1 => Some(Listens::Both),
        2 => Some(Listens::IgnoresOld),
        3 => Some(Listens::IgnoresNew),
        _ => None,
    }
}

fn assign(members: Members) -> Result<Modifier> {
    let mut reals = [Assigned::default(); 20];
    for (number, real) in (1..).zip(&mut reals) {
        real.variable = members.real(&format!("floatVariable{number}"))?;
        real.value = members.real(&format!("floatValue{number}"))?;
    }
    let mut integers = [Assigned::default(); 4];
    for (number, integer) in (1..).zip(&mut integers) {
        integer.variable = narrow(members, &format!("intVariable{number}"))?;
        integer.value = narrow(members, &format!("intValue{number}"))?;
    }
    Ok(Modifier::Assign { reals, integers })
}
