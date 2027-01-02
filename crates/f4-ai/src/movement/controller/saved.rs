//! What a save keeps of a controller.
//!
//! There are the messages that wait, who or what moves somebody, the stages, and all parts that somebody has, whether
//! they run or not. Each stage and each part begins with its number.
//!
//! How requests and paths are written belongs to those who make them, so that comes in as [`Papers`].

use std::marker::PhantomData;

use f4_core::maths::is_position;
use f4_formats::Error;
use f4_forms::{Any, FormId, Link, navmesh::Place};
use f4_navigation::{
    avoid::{others, saved::AvoidArchive},
    controller::trip::News,
    follow::{Course, PathAnimations, Task, saved::PathArchive},
    walk::{
        animated::Animated,
        player::Player,
        saved::{Archive, Saved},
    },
};
use f4_save::{Reader, Text, Writer};
use glam::Vec3;

use super::{
    Controller, Parts, Person, Scene,
    errand::{Errand, Keeper},
    messages::{Jump, Legs, Message, MessageKind, Play, WaitingWarp},
    modes::{Mode, Now},
    parts::{OldPart, Part, Stage},
    sets::Detail,
};
use crate::movement::agents::{
    saved::{Input, Output, SavedWithForms, Shared, Spot, Stream, kind},
    warp::Arrival,
};

/// What a save of somebody who moves needs from others. `A` tells one animation from another.
///
/// Saves have several kinds of requests, as somebody who fights asks for paths in other ways than somebody who strolls.
/// So each request and each path has the number of its kind before it, which is [`kind`] of a name.
pub trait Papers<A> {
    /// The number of the kind of a request.
    fn errand_kind(&self, errand: &Errand) -> u32;

    /// Shows a request of a kind to a save. It is nothing before it is read, and stays so if the kind is not known.
    fn errand(&mut self, kind: u32, errand: &mut Option<Errand>, stream: &mut impl Stream);

    /// The number of the kind of a path.
    fn course_kind(&self, course: &Course) -> u32;

    /// Shows a path of a kind to a save, as [`Self::errand`] does.
    fn course(&mut self, kind: u32, course: &mut Option<Course>, stream: &mut impl Stream);

    /// The name of an animation, and its number beside that.
    fn animation(&self, animation: A) -> (Text, u32);

    /// The animation with a name and a number.
    fn find_animation(&self, name: &Text, number: u32) -> Option<A>;

    /// The form that names an animation.
    fn idle(&self, animation: A) -> FormId;

    /// The animation that a form names.
    fn find_idle(&self, idle: FormId) -> Option<A>;
}

/// Who wants to know when an animation is over that leads to a path or away from it: the part that follows the path.
pub const FOLLOWER: u32 = 1;

/// The kinds of doors and of what says who can open them.
const DOOR: &str = "PathingDoor";
const LOCKS: &str = "PathingLockData";
const NOTHING: u32 = 0;

/// A save in which some things are only once, however many parts have them.
trait SharingStream: Stream {
    /// Whether values are taken out of it.
    const IS_READ: bool;

    /// Shows something that others can have as well. Where it comes first, its kind and its contents follow.
    fn shared<T: Clone + PartialEq>(
        &mut self,
        known: &mut Shared<T>,
        thing: &mut Option<T>,
        kind: u32,
        contents: impl FnOnce(u32, &mut Option<T>, &mut Self),
    );

    /// Shows only the number of something. What is not known yet when it is read is `new` from now on.
    fn shared_number(&mut self, known: &mut Shared<u32>, thing: &mut Option<u32>, new: Option<u32>);

    /// Notes that the rest cannot be read.
    fn refuse(&mut self, problem: &str);
}

impl SharingStream for Output<'_, '_> {
    const IS_READ: bool = false;

    fn shared<T: Clone + PartialEq>(
        &mut self,
        known: &mut Shared<T>,
        thing: &mut Option<T>,
        kind: u32,
        contents: impl FnOnce(u32, &mut Option<T>, &mut Self),
    ) {
        if known.write_number(thing.as_ref(), self).is_some() {
            self.whole(&mut { kind });
            contents(kind, thing, self);
        }
    }

    fn shared_number(&mut self, known: &mut Shared<u32>, thing: &mut Option<u32>, _: Option<u32>) {
        known.write_number(thing.as_ref(), self);
    }

    fn refuse(&mut self, _: &str) {}
}

impl SharingStream for Input<'_, '_> {
    const IS_READ: bool = true;

    fn shared<T: Clone + PartialEq>(
        &mut self,
        known: &mut Shared<T>,
        thing: &mut Option<T>,
        _: u32,
        contents: impl FnOnce(u32, &mut Option<T>, &mut Self),
    ) {
        *thing = known.read_number(self, |input| {
            let (mut kind, mut found) = (NOTHING, None);
            input.whole(&mut kind);
            if kind != NOTHING {
                contents(kind, &mut found, input);
            }
            if found.is_none() && kind != NOTHING {
                input.refuse(format!("nobody knows a request or path of the kind {kind:#x}"));
            }
            found
        });
    }

    fn shared_number(&mut self, known: &mut Shared<u32>, thing: &mut Option<u32>, new: Option<u32>) {
        *thing = known.read_number(self, |_| new);
    }

    fn refuse(&mut self, problem: &str) {
        Input::refuse(self, problem);
    }
}

/// What is in a save only once.
#[derive(Debug, Default)]
struct Sharing {
    errands: Shared<Errand>,
    courses: Shared<Course>,
    listeners: Shared<u32>,
}

/// A save of one controller.
struct Ledger<'l, S, P> {
    stream: &'l mut S,
    papers: &'l mut P,
    sharing: Sharing,
    /// Who it is, and the cell around them.
    me: FormId,
    place: Option<Place>,
}

impl<S: SharingStream, P> Archive for Ledger<'_, S, P> {
    fn version(&self) -> u32 {
        self.stream.version()
    }

    fn number(&mut self, value: &mut f32) {
        self.stream.number(value);
    }

    fn whole(&mut self, value: &mut u32) {
        self.stream.whole(value);
    }

    fn flag(&mut self, value: &mut bool) {
        self.stream.flag(value);
    }
}

impl<S: SharingStream, P> Ledger<'_, S, P> {
    fn errand<A>(&mut self, errand: &mut Option<Errand>)
    where
        P: Papers<A>,
    {
        let Self { stream, papers, sharing, .. } = self;
        let kind = errand.as_ref().map_or(NOTHING, |errand| papers.errand_kind(errand));
        stream.shared(&mut sharing.errands, errand, kind, |kind, errand, stream| papers.errand(kind, errand, stream));
    }

    fn course<A>(&mut self, course: &mut Option<Course>)
    where
        P: Papers<A>,
    {
        let Self { stream, papers, sharing, .. } = self;
        let kind = course.as_ref().map_or(NOTHING, |course| papers.course_kind(course));
        stream.shared(&mut sharing.courses, course, kind, |kind, course, stream| papers.course(kind, course, stream));
    }

    fn door(&mut self, door: &mut Option<Link<Any>>) {
        let mut number = if door.is_some() { kind(DOOR) } else { NOTHING };
        self.stream.whole(&mut number);
        let mut form = door.map_or(FormId(0), |door| door.id);
        if number != NOTHING {
            self.stream.form(&mut form);
        }
        *door = form.link().filter(|_| number != NOTHING);
    }

    fn arrival(&mut self, arrival: &mut Arrival) {
        arrival.spot.visit(self.stream);
        arrival.angles.visit(self.stream);
    }

    /// Shows a message that waits. Old saves can have gaps between them.
    fn message<A>(&mut self, message: &mut Option<Message>)
    where
        P: Papers<A>,
    {
        let mut number = message.as_ref().map_or(NOTHING, |message| message.kind().saved_number());
        self.stream.whole(&mut number);
        if number == NOTHING {
            *message = None;
            return;
        }
        let Some(kind) = MessageKind::from_saved_number(number) else {
            self.stream.refuse("a message that nobody knows");
            return;
        };
        let old = message.take().or_else(|| empty(kind));
        *message = match old {
            Some(Message::ApproachesDoor(door)) => Some(Message::ApproachesDoor(self.message_door(door))),
            Some(Message::UsesDoor(door)) => Some(Message::UsesDoor(self.message_door(door))),
            Some(Message::Jump(mut jump)) => {
                /// From this version on, saves know whether a jump is limited.
                const WITH_LIMIT: u32 = 0x13;
                self.stream.number(&mut jump.height);
                if self.stream.version() >= WITH_LIMIT {
                    self.stream.flag(&mut jump.is_limited);
                }
                Some(Message::Jump(jump))
            }
            Some(Message::Legs(legs)) => {
                let (mut number, mut heading) = legs.parts();
                self.stream.whole(&mut number);
                self.stream.number(&mut heading);
                Some(Message::Legs(Legs::from_parts(number, heading)))
            }
            Some(Message::Warp(mut arrival)) => {
                self.arrival(&mut arrival);
                Some(Message::Warp(arrival))
            }
            Some(Message::WarpAlong(mut arrivals)) => {
                visit_list(&mut arrivals, nowhere, self, |arrival, ledger| ledger.arrival(arrival));
                Some(Message::WarpAlong(arrivals))
            }
            Some(Message::Play(mut play)) => {
                self.play(&mut play);
                Some(Message::Play(play))
            }
            Some(Message::Path(News::Fixed(mut is_fixed))) => {
                self.stream.flag(&mut is_fixed);
                Some(Message::Path(News::Fixed(is_fixed)))
            }
            Some(Message::Path(News::New { request, path })) => self.news(kind, Some(request), Some(path)),
            Some(Message::Path(News::Arrived { request, path } | News::Failed { request, path })) => {
                self.news(kind, Some(request), path)
            }
            Some(known @ (Message::Blocked | Message::RanInto(_) | Message::FightWarp | Message::Renew { .. })) => {
                Some(known)
            }
            None => self.news(kind, None, None),
        };
    }

    fn message_door(&mut self, mut door: Option<Link<Any>>) -> Option<Link<Any>> {
        let mut has_door = door.is_some();
        self.stream.flag(&mut has_door);
        if has_door {
            self.door(&mut door);
        }
        door.filter(|_| has_door)
    }

    /// Shows news of a path. Only those of a new one say which it is. Of others, only what was asked for is kept.
    fn news<A>(&mut self, kind: MessageKind, mut errand: Option<Errand>, mut path: Option<Course>) -> Option<Message>
    where
        P: Papers<A>,
    {
        self.errand(&mut errand);
        if kind == MessageKind::NewPath {
            self.course(&mut path);
        }
        let news = match (kind, errand, path) {
            (MessageKind::NewPath, Some(request), Some(path)) => News::New { request, path },
            (MessageKind::PathComplete, Some(request), path) => News::Arrived { request, path },
            (MessageKind::PathFailed, Some(request), path) => News::Failed { request, path },
            _ => {
                self.stream.refuse("news of a path that nobody asked for, or that is not there");
                return None;
            }
        };
        Some(Message::Path(news))
    }

    /// Shows an animation that somebody is to play. Who wants to know of its end is only known if they came before it.
    fn play(&mut self, play: &mut Play) {
        self.stream.form(&mut play.idle);
        play.correction.visit(self.stream);
        self.stream.shared_number(&mut self.sharing.listeners, &mut play.listener, None);
        self.stream.text(&mut play.name);
    }

    fn part<A: Copy>(&mut self, part: Part, parts: &mut Parts<A>)
    where
        P: Papers<A>,
    {
        match part {
            Part::Follower => keep(&mut parts.follower, self, |part, archive| part.visit(archive)),
            Part::Flyer => keep(&mut parts.flyer, self, |part, archive| part.visit::<A>(archive)),
            Part::Traveler => keep(&mut parts.traveler, self, |part, archive| part.visit::<A>(archive)),
            Part::Others => keep::<_, A, _, _>(&mut parts.others, self, |part, archive| part.visit(archive)),
            Part::Bounds => keep::<_, A, _, _>(&mut parts.bounds, self, |part, archive| part.visit(archive)),
            Part::Progress => keep::<_, A, _, _>(&mut parts.progress, self, |part, archive| part.visit(archive)),
            Part::Clearance => keep::<_, A, _, _>(&mut parts.clearance, self, |part, archive| part.visit(archive)),
            Part::Ahead => {
                /// From this version on, this part also knows what was asked for.
                const WITH_ERRAND: u32 = 11;
                if self.stream.version() >= WITH_ERRAND {
                    self.errand(&mut parts.ahead.errand);
                }
                self.course(&mut parts.ahead.course);
            }
            Part::Gaze => parts.gaze.visit(self.stream),
            Part::Warp if S::IS_READ => parts.warp.load(&mut { self.me }, self.stream),
            Part::Warp => parts.warp.visit(&mut { self.me }, self.stream),
            Part::Planned => parts.planned.visit(self.stream),
            Part::Steering => parts.steering.visit(self.stream),
            Part::Player => parts.player.visit(self.stream),
            Part::Sprint => parts.sprint.visit(self.stream),
            Part::Animation => parts.animation.visit(self.stream),
            Part::AddedAnimation => Animated::default().visit(self.stream),
            Part::Glide => parts.glide.visit(self.stream),
            Part::Approach => parts.approach.visit(self.stream),
            // Scripts have to begin anew, and the others only look at somebody, or remember nothing.
            Part::Forced
            | Part::Ordered
            | Part::Attached
            | Part::Stairs
            | Part::SeenOnPath
            | Part::SeenUncorrected
            | Part::FlightTurn
            | Part::PlannedTurn
            | Part::PlannedMotion
            | Part::PlannedSpeed
            | Part::PlannedDirection
            | Part::PlayerActions => {}
        }
    }

    /// Reads over a part that somebody had in an early version.
    fn old_part(&mut self, part: OldPart) {
        let (mut whole, mut number, mut flag, mut form) = (0, 0.0, false, FormId(0));
        match part {
            OldPart::AngleController | OldPart::HorseControls => {}
            OldPart::LargeDelta => self.stream.whole(&mut whole),
            OldPart::TranslationController => {
                self.stream.flag(&mut flag);
                self.stream.whole(&mut whole);
            }
            OldPart::KeepOffset => {
                /// How many numbers say where somebody is to stay.
                const NUMBERS: usize = 8;
                self.stream.form(&mut form);
                (0..NUMBERS).for_each(|_| self.stream.number(&mut number));
            }
        }
    }
}

fn nowhere() -> Arrival {
    Arrival { spot: Spot::default(), angles: Vec3::ZERO }
}

/// A message of a kind, for a reader to fill. Nothing for those that need a path.
fn empty(kind: MessageKind) -> Option<Message> {
    let play = Play { idle: FormId(0), correction: None, name: Text::default(), listener: None };
    match kind {
        MessageKind::Blocked => Some(Message::Blocked),
        MessageKind::RanInto => Some(Message::RanInto(None)),
        MessageKind::ApproachesDoor => Some(Message::ApproachesDoor(None)),
        MessageKind::UsesDoor => Some(Message::UsesDoor(None)),
        MessageKind::Jump => Some(Message::Jump(Jump { height: 0.0, is_limited: false })),
        MessageKind::Warp => Some(Message::Warp(nowhere())),
        MessageKind::WarpAlong => Some(Message::WarpAlong(Vec::new())),
        MessageKind::Play => Some(Message::Play(Box::new(play))),
        MessageKind::Legs => Some(Message::Legs(Legs::default())),
        MessageKind::FightWarp => Some(Message::FightWarp),
        MessageKind::FixedPath => Some(Message::Path(News::Fixed(false))),
        MessageKind::NewPath | MessageKind::PathComplete | MessageKind::PathFailed | MessageKind::Renew => None,
    }
}

/// Shows a list, which begins with its length. That is not trusted, so there is a limit.
fn visit_list<T, S: SharingStream, P>(
    list: &mut Vec<T>,
    empty: impl Fn() -> T,
    ledger: &mut Ledger<'_, S, P>,
    mut visit: impl FnMut(&mut T, &mut Ledger<'_, S, P>),
) {
    /// Nobody ever has more of anything.
    const MOST: u32 = 1 << 12;
    let mut count = u32::try_from(list.len()).unwrap_or(u32::MAX);
    ledger.stream.whole(&mut count);
    if count > MOST {
        ledger.stream.refuse("more messages than anybody could have");
        return;
    }
    list.resize_with(count as usize, empty);
    list.iter_mut().for_each(|item| visit(item, ledger));
}

/// A save of a part that looks after a path, with the path that the part knows.
struct KeeperStream<'k, 'l, S, P, A> {
    ledger: &'k mut Ledger<'l, S, P>,
    errand: &'k mut Option<Errand>,
    course: &'k mut Option<Course>,
    animations: PhantomData<A>,
}

fn keep<'l, T, A, S: SharingStream, P: Papers<A>>(
    keeper: &mut Keeper<T>,
    ledger: &mut Ledger<'l, S, P>,
    visit: impl FnOnce(&mut T, &mut KeeperStream<'_, 'l, S, P, A>),
) {
    let Keeper { part, errand, course } = keeper;
    visit(part, &mut KeeperStream { ledger, errand, course, animations: PhantomData });
}

impl<S: SharingStream, P, A> Archive for KeeperStream<'_, '_, S, P, A> {
    fn version(&self) -> u32 {
        self.ledger.stream.version()
    }

    fn number(&mut self, value: &mut f32) {
        self.ledger.stream.number(value);
    }

    fn whole(&mut self, value: &mut u32) {
        self.ledger.stream.whole(value);
    }

    fn flag(&mut self, value: &mut bool) {
        self.ledger.stream.flag(value);
    }
}

impl<S: SharingStream, P: Papers<A>, A: Copy> PathArchive<A> for KeeperStream<'_, '_, S, P, A> {
    fn task(&mut self, task: &mut Option<Task>) {
        self.ledger.errand(self.errand);
        *task = self.errand.as_ref().map(|errand| errand.task);
    }

    fn course(&mut self, course: &mut Option<Course>) {
        self.ledger.course(self.course);
        course.clone_from(self.course);
    }

    fn listener(&mut self) {
        let Ledger { stream, sharing, .. } = &mut *self.ledger;
        stream.shared_number(&mut sharing.listeners, &mut Some(FOLLOWER), Some(FOLLOWER));
    }

    fn animation(&mut self, animation: &mut Option<A>) {
        let Ledger { stream, papers, .. } = &mut *self.ledger;
        let (mut name, mut number) = animation.map_or((Text::default(), 0), |animation| papers.animation(animation));
        stream.text(&mut name);
        stream.whole(&mut number);
        *animation = papers.find_animation(&name, number);
    }

    fn animation_number(&mut self, animation: &mut Option<A>) {
        let Ledger { stream, papers, .. } = &mut *self.ledger;
        let mut idle = animation.map_or(FormId(0), |animation| papers.idle(animation));
        stream.form(&mut idle);
        *animation = papers.find_idle(idle);
    }
}

impl<S: SharingStream, P: Papers<A>, A> AvoidArchive<FormId> for KeeperStream<'_, '_, S, P, A> {
    fn errand(&mut self, errand: &mut Option<others::Errand<FormId>>) {
        self.ledger.errand(self.errand);
        *errand = self.errand.as_ref().map(|errand| errand.others.clone());
    }

    fn radius(&mut self, radius: &mut Option<f32>) {
        self.ledger.errand(self.errand);
        *radius = self.errand.as_ref().map(|errand| errand.search.walker.radius);
    }

    fn path(&mut self) {
        self.ledger.course(self.course);
    }

    fn person(&mut self, who: &mut FormId) {
        self.ledger.stream.form(who);
    }

    fn place(&mut self, position: &mut Vec3) {
        // Nowhere is in no cell.
        let place = self.ledger.place.filter(|_| is_position(*position));
        let mut spot = Spot { position: *position, place, ..Spot::default() };
        spot.visit(self.ledger.stream);
        *position = spot.position;
    }

    fn door(&mut self, door: &mut Option<Link<Any>>) {
        self.ledger.door(door);
    }

    fn locks(&mut self, has_locks: &mut bool) {
        let Ledger { stream, me, .. } = &mut *self.ledger;
        let mut number = if *has_locks { kind(LOCKS) } else { NOTHING };
        stream.whole(&mut number);
        *has_locks = number != NOTHING;
        if !*has_locks {
            return;
        }
        // Whether there is somebody, who it is, and whether a door that they use seldom counts as locked.
        let (mut is_known, mut opener, mut keeps_rules) = (me.0 != 0, *me, true);
        stream.flag(&mut is_known);
        if is_known {
            stream.form(&mut opener);
            stream.flag(&mut keeps_rules);
        }
    }
}

/// Saves.
impl<A: Copy> Controller<A> {
    /// Writes a controller. `place` is the cell around somebody.
    ///
    /// Only some have their animations in a save, as `has_animations` says. For others, those that are to play are
    /// forgotten.
    pub fn save(
        &self,
        place: Option<Place>,
        has_animations: bool,
        papers: &mut impl Papers<A>,
        writer: &mut Writer<'_>,
    ) {
        // Reading and writing share their code, and that changes what it reads.
        let mut this = self.clone();
        if !has_animations {
            this.mail.forget(MessageKind::Play);
            this.waiting = None;
        }
        let (detail, can_fly) = (self.modes.detail(), self.modes.can_fly());
        let mut output = Output(writer);
        let mut ledger = Ledger { stream: &mut output, papers, sharing: Sharing::default(), me: self.me, place };
        this.visit_mail(&mut ledger);
        this.modes.visit(ledger.stream);

        let stages = detail.map_or(&[][..], Detail::stages);
        ledger.stream.whole(&mut (stages.len() as u32));
        for &stage in stages {
            ledger.stream.byte(&mut stage.number());
            this.visit_stage(stage, &mut ledger);
        }
        let parts: Vec<_> = detail.into_iter().flat_map(|detail| detail.parts(can_fly)).collect();
        ledger.stream.whole(&mut (parts.len() as u32));
        for part in parts {
            ledger.stream.byte(&mut part.number());
            ledger.part(part, &mut this.parts);
        }

        ledger.stream.flag(&mut { has_animations });
        if has_animations {
            this.visit_waiting(&mut ledger);
        }
    }

    /// Takes a controller out of a save, for somebody who can fly or not. They stand as `person` says.
    ///
    /// As in the original, a script that moved somebody has to begin anew, and so does a search for a path.
    ///
    /// # Errors
    ///
    /// If the save ends too early or has something that nobody knows. Then the controller is of no use.
    pub fn load<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        can_fly: bool,
        papers: &mut impl Papers<A>,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
        reader: &mut Reader<'_>,
    ) -> Result<(), Error> {
        *self = Self::new(self.me);
        let mut input = Input::new(reader);
        let mut ledger =
            Ledger { stream: &mut input, papers, sharing: Sharing::default(), me: self.me, place: Some(person.place) };
        self.visit_mail(&mut ledger);
        self.modes.visit(ledger.stream);
        // Parts that were forgotten in between begin anew, and then take what the save has of them.
        let set = self.modes.restore(can_fly, Now::default());
        self.enter(set, person, scene);
        let detail = self.modes.detail();

        // What somebody does not have any more is read all the same.
        let mut lost = Self::new(self.me);
        let mut count = 0;
        ledger.stream.whole(&mut count);
        for _ in 0..count {
            let mut number = 0;
            ledger.stream.byte(&mut number);
            let Some(stage) = Stage::from_number(number).filter(|_| ledger.stream.is_good()) else {
                ledger.stream.refuse("a stage that nobody knows");
                break;
            };
            let is_there = detail.is_some_and(|detail| detail.stages().contains(&stage));
            let this = if is_there { &mut *self } else { &mut lost };
            this.visit_stage(stage, &mut ledger);
        }
        let has = |part: Part| detail.is_some_and(|detail| detail.parts(can_fly).any(|other| other == part));
        ledger.stream.whole(&mut count);
        for _ in 0..count {
            let mut number = 0;
            ledger.stream.byte(&mut number);
            if !ledger.stream.is_good() {
                break;
            }
            match (Part::from_number(number), OldPart::from_number(number)) {
                (Some(part), _) => ledger.part(part, if has(part) { &mut self.parts } else { &mut lost.parts }),
                (None, Some(part)) => ledger.old_part(part),
                (None, None) => {
                    ledger.stream.refuse("a part that nobody knows");
                    break;
                }
            }
        }

        let mut has_animations = false;
        ledger.stream.flag(&mut has_animations);
        if has_animations {
            self.visit_waiting(&mut ledger);
        }
        /// These versions have another flag at the end, which nothing needs.
        const WITH_FLAG: std::ops::Range<u32> = 2..4;
        if WITH_FLAG.contains(&ledger.stream.version()) {
            ledger.stream.flag(&mut false);
        }
        input.finish()?;

        if self.modes.mode() == Mode::Played {
            self.correction = None;
        }
        self.parts.bounds.part.ask_again();
        self.parts.clearance.part.ask_again();
        self.parts.follower.part.restore(Some(&mut *scene.animations));
        let (trip, mut company) = self.company(person, scene);
        trip.resume(Course::is_valid, &mut company);
        Ok(())
    }

    fn visit_mail<S: SharingStream, P: Papers<A>>(&mut self, ledger: &mut Ledger<'_, S, P>) {
        visit_list(&mut self.mail.messages, || None, ledger, |message, ledger| ledger.message(message));
        visit_list(&mut self.mail.warps, WaitingWarp::default, ledger, |warp, ledger| {
            let WaitingWarp { spot, angles, after } = warp;
            spot.visit(ledger.stream);
            angles.visit(ledger.stream);
            ledger.stream.whole(after);
        });
    }

    fn visit_stage<S: SharingStream, P: Papers<A>>(&mut self, stage: Stage, ledger: &mut Ledger<'_, S, P>) {
        match stage {
            Stage::Paths => {
                self.trip.visit(ledger, |errand, ledger| ledger.errand(errand), |course, ledger| ledger.course(course));
            }
            Stage::Plans => self.planner.visit(ledger.stream),
            Stage::Steps => {}
            Stage::Nudges => {
                self.correction.visit(ledger.stream);
                self.drift.visit(ledger.stream);
            }
            Stage::Last => self.last.visit(ledger.stream),
        }
    }

    fn visit_waiting<S: SharingStream, P: Papers<A>>(&mut self, ledger: &mut Ledger<'_, S, P>) {
        let mut waits = self.waiting.is_some();
        ledger.stream.flag(&mut waits);
        if waits {
            let empty = Play { idle: FormId(0), correction: None, name: Text::default(), listener: None };
            ledger.play(self.waiting.get_or_insert(empty));
        } else {
            self.waiting = None;
        }
    }
}
