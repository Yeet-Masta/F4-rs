//! One frame of the steps of packages in which people talk, each from a state that is made up.

use f4_ai::{
    conversation::{
        Subject, occasions,
        steps::{SayStep, SeekTalk, TalkStep, orders::SayOrders},
    },
    packages::{
        places::{Area, Around},
        tree::Outcome,
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, dialogue::Topic, package::TopicChoice};
use f4_world::ReferenceKey;

use crate::{
    original::{self, read, write, zeros},
    passing::Both,
    street::{CROWD, once_in, pick},
};

/// A step, with people by their places.
#[derive(Clone, Copy, Debug)]
pub enum Steps {
    Seek(Seek),
    /// The same is given up.
    End(Seek),
    Talk(Talk),
    Say {
        has_begun: bool,
        wanted: Option<TopicChoice>,
        listener: Option<Option<usize>>,
        switches: [Option<bool>; 3],
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Seek {
    with: Option<usize>,
    places: [Option<usize>; 2],
    wanted: TopicChoice,
    looks: bool,
    until_scene: Option<f32>,
    has_scene: bool,
    is_together: bool,
    talk: Option<Talk>,
}

#[derive(Clone, Copy, Debug)]
pub struct Talk {
    both: [Option<usize>; 2],
    wanted: TopicChoice,
    until_scene: f32,
    is_done: bool,
}

fn choice(random: &mut Random, topics: &[Link<Topic>]) -> TopicChoice {
    match random.below(4) {
        0 => TopicChoice::Topic(Some(pick(random, topics))),
        1 => TopicChoice::Occasion(occasions::HELLO.0),
        2 => TopicChoice::Occasion(occasions::GREETING.0),
        _ => TopicChoice::Topic(None),
    }
}

fn somebody(random: &mut Random) -> Option<usize> {
    match random.below(8) {
        0 => None,
        1..4 => Some(0),
        _ => Some(random.below(CROWD as u32) as usize),
    }
}

impl Talk {
    pub fn random(random: &mut Random, topics: &[Link<Topic>]) -> Self {
        Self {
            both: [(); 2].map(|()| somebody(random)),
            wanted: choice(random, topics),
            until_scene: pick(random, &[-1.0, 0.0, 0.2, 5.0]),
            is_done: once_in(random, 8),
        }
    }

    pub fn ours(&self, keys: [ReferenceKey; CROWD]) -> TalkStep {
        let [first, second] = self.both.map(|who| who.map(|who| keys[who]));
        TalkStep { first, second, wanted: self.wanted, until_scene: self.until_scene, is_done: self.is_done }
    }

    /// Writes it into an object of the game.
    pub fn put(&self, at: usize) {
        write(at, 0x1_42cf_0158_usize);
        write(at + 0x8, self.until_scene);
        write(at + 0xc, self.both.map(|who| who.map_or(0, |who| who as u32 + 1)));
        write(at + 0x14, numbers(self.wanted));
        write(at + 0x1c, self.is_done);
    }
}

/// How the game has what somebody wants to say: whether it is an occasion, and the number of that or of a topic.
fn numbers(choice: TopicChoice) -> [u32; 2] {
    match choice {
        TopicChoice::Topic(topic) => [0, topic.map_or(0, |topic| topic.id.0)],
        TopicChoice::Occasion(letters) => [1, occasions::number(Tag(letters)).unwrap()],
    }
}

/// The same for what a package wants somebody to say to the player.
pub fn numbers_of(subject: Subject) -> [u32; 2] {
    numbers(match subject {
        Subject::Topic(topic) => TopicChoice::Topic(Some(topic)),
        Subject::Occasion(letters) => TopicChoice::Occasion(letters.0),
    })
}

fn choice_at(at: usize) -> TopicChoice {
    match read::<[u32; 2]>(at) {
        [0, id] => TopicChoice::Topic((id != 0).then(|| Link::new(FormId(id)))),
        [_, number] => TopicChoice::Occasion(occasions::by_number(number).unwrap().0),
    }
}

fn person_at(at: usize, keys: [ReferenceKey; CROWD]) -> Option<ReferenceKey> {
    (read::<u32>(at) as usize).checked_sub(1).map(|who| keys[who])
}

pub fn talk_at(at: usize, keys: [ReferenceKey; CROWD]) -> TalkStep {
    TalkStep {
        first: person_at(at + 0xc, keys),
        second: person_at(at + 0x10, keys),
        wanted: choice_at(at + 0x14),
        until_scene: read(at + 0x8),
        is_done: read(at + 0x1c),
    }
}

/// An area that stands for one of the two places.
fn area(number: usize, key: ReferenceKey) -> Area {
    let radius = 1000.0 * number as f32 + 1.0;
    Area::Around(Around { reference: key, radius, height: 0.0, angle_tolerance: 0.0, prefers_soft_path: false })
}

impl Seek {
    pub fn random(random: &mut Random, topics: &[Link<Topic>]) -> Self {
        Self {
            with: somebody(random),
            places: [0, 1].map(|number| once_in(random, 2).then_some(number)),
            wanted: choice(random, topics),
            looks: once_in(random, 2),
            until_scene: once_in(random, 2).then(|| pick(random, &[0.0, 0.3, 7.0])),
            has_scene: once_in(random, 2),
            is_together: once_in(random, 4),
            talk: once_in(random, 8).then(|| Talk::random(random, topics)),
        }
    }

    pub fn ours(&self, keys: [ReferenceKey; CROWD]) -> SeekTalk {
        let [place, trigger] = self.places.map(|place| place.map(|number| area(number, keys[0])));
        SeekTalk {
            with: self.with.map(|who| keys[who]),
            place,
            trigger,
            wanted: self.wanted,
            looks: self.looks,
            until_scene: self.until_scene,
            has_scene: self.has_scene,
            is_together: self.is_together,
            talk: self.talk.map(|talk| talk.ours(keys)),
        }
    }

    /// The same with what saves have of it, and without places.
    pub fn without_places(self) -> Self {
        Self { places: [None; 2], until_scene: None, has_scene: false, is_together: false, ..self }
    }

    pub fn theirs(&self) -> usize {
        let it = zeros(0x40);
        for (at, place) in [0x8, 0x10].into_iter().zip(self.places) {
            write(it + at, place.map_or(0, |number| original::places()[number]));
        }
        write(it + 0x20, self.with.map_or(0, |who| who as u32 + 1));
        write(it + 0x24, self.until_scene.unwrap_or(-1.0));
        write(it + 0x28, numbers(self.wanted));
        if let Some(talk) = &self.talk {
            let object = zeros(0x20);
            talk.put(object);
            write(it + 0x30, object);
        }
        write(it + 0x38, [self.looks, self.has_scene, self.is_together]);
        it
    }
}

impl Steps {
    pub fn random(random: &mut Random, topics: &[Link<Topic>]) -> Self {
        match random.below(5) {
            // What belongs to the step is freed by others.
            4 => Self::End(Seek { talk: None, ..Seek::random(random, topics).without_places() }),
            0 => Self::Talk(Talk::random(random, topics)),
            1 => Self::Say {
                has_begun: once_in(random, 4),
                wanted: (!once_in(random, 8)).then(|| choice(random, topics)),
                listener: (!once_in(random, 4)).then(|| somebody(random)),
                switches: [(); 3].map(|()| once_in(random, 2).then(|| once_in(random, 2))),
            },
            _ => Self::Seek(Seek::random(random, topics)),
        }
    }
}

/// What a step remembers afterwards.
#[derive(Debug, PartialEq)]
enum After {
    Seek(Box<SeekTalk>),
    Talk(TalkStep),
    Say(SayStep),
    Ended,
}

/// What the game gives to a step: who does it, and the seconds of the frame.
struct Context {
    at: usize,
}

impl Context {
    fn new(who: usize, state: usize, seconds: f32) -> Self {
        let [parameters, at] = [zeros(0x40), zeros(0x20)];
        write(parameters, original::body(who).actor);
        write(parameters + 0x28, seconds);
        write(at, parameters);
        write(at + 0x8, state);
        Self { at }
    }

    fn outcome(&self) -> Outcome {
        match read::<[bool; 2]>(self.at + 0x10) {
            [false, _] => Outcome::Continues,
            [true, true] => Outcome::Succeeded,
            [true, false] => Outcome::Failed,
        }
    }
}

/// Lets somebody do a step for a frame on both sides.
pub fn go_on(both: &mut Both<'_, '_>, who: usize, steps: Steps, seed: u32) {
    type WithContext = unsafe extern "win64" fn(usize, usize);

    let keys = both.ours.keys;
    let key = keys[who];
    let seconds = both.seconds();
    let shown = both.ours.crowd[who].clone();
    both.compare(
        format_args!("{who}: {steps:#?}, {shown:#?}"),
        seed,
        |talks, stage| match steps {
            Steps::Seek(seek) => {
                let mut step = seek.ours(keys);
                let outcome = step.go_on(talks, stage, key);
                (outcome, After::Seek(Box::new(step)))
            }
            Steps::End(seek) => {
                seek.ours(keys).end(stage);
                (Outcome::Continues, After::Ended)
            }
            Steps::Talk(talk) => {
                let mut step = talk.ours(keys);
                let outcome = step.go_on(talks, stage, key);
                (outcome, After::Talk(step))
            }
            Steps::Say { has_begun, wanted, listener, switches: [waits, looks, shows] } => {
                let orders = SayOrders {
                    wanted,
                    listener: listener.flatten().map(|who| keys[who]),
                    waits: waits.unwrap_or(true),
                    looks: looks.unwrap_or(true),
                    shows_subtitle: shows.unwrap_or(false),
                };
                let mut step = SayStep { has_begun };
                let outcome = step.go_on(talks, stage, key, &orders);
                (outcome, After::Say(step))
            }
        },
        |stage, _| {
            let game = &stage.game;
            // SAFETY: the signatures are those of `Process` of `BGSProcedureDialogueActivateExecState`,
            // `BGSProcedureDialogueExecState` and `BGSProcedureSay`.
            unsafe {
                match steps {
                    Steps::Seek(seek) => {
                        let state = seek.theirs();
                        let context = Context::new(who, state, seconds);
                        game.function::<WithContext>(0x1_406c_9e20)(state, context.at);
                        (context.outcome(), After::Seek(Box::new(seek_at(state, keys))))
                    }
                    Steps::End(seek) => {
                        game.function::<unsafe extern "win64" fn(usize)>(0x1_406c_9cb0)(seek.theirs());
                        (Outcome::Continues, After::Ended)
                    }
                    Steps::Talk(talk) => {
                        let state = zeros(0x20);
                        talk.put(state);
                        let context = Context::new(who, state, seconds);
                        game.function::<WithContext>(0x1_406c_84b0)(state, context.at);
                        (context.outcome(), After::Talk(talk_at(state, keys)))
                    }
                    Steps::Say { has_begun, wanted, listener, switches } => {
                        original::set_orders(wanted.map(numbers), listener, switches);
                        let state = zeros(0x10);
                        write(state + 0x8, has_begun);
                        let context = Context::new(who, state, seconds);
                        game.function::<WithContext>(0x1_406f_dd00)(zeros(0x40), context.at);
                        (context.outcome(), After::Say(SayStep { has_begun: read(state + 0x8) }))
                    }
                }
            }
        },
    );
}

pub fn seek_at(at: usize, keys: [ReferenceKey; CROWD]) -> SeekTalk {
    let place = |place: usize| original::places().iter().position(|known| *known == read::<usize>(at + place));
    let until_scene: f32 = read(at + 0x24);
    let talk: usize = read(at + 0x30);
    SeekTalk {
        with: person_at(at + 0x20, keys),
        place: place(0x8).map(|number| area(number, keys[0])),
        trigger: place(0x10).map(|number| area(number, keys[0])),
        wanted: choice_at(at + 0x28),
        looks: read(at + 0x38),
        until_scene: Some(until_scene).filter(|&seconds| seconds >= 0.0),
        has_scene: read(at + 0x39),
        is_together: read(at + 0x3a),
        talk: (talk != 0).then(|| talk_at(talk, keys)),
    }
}
