//! One frame of somebody who talks with the player in a scene, each from a state that is made up.

use f4_ai::conversation::{
    Subject,
    greeting::Wanted,
    with_player::{AtMenu, Bounds, Listening, Scenes, Voice},
};
use f4_core::random::Random;
use f4_forms::{Link, answer::Answer, scene::Scene};
use f4_world::ReferenceKey;

use crate::{
    original::{self, read, set_bits, write, zeros},
    passing::Both,
    street::{CROWD, Choices, Note, Street, once_in, pick},
};

/// A flag of a scene that goes on if the player walks away.
const HOLDS_PLAYER: u32 = 0x40;
/// A flag of a scene that runs: the player has walked away.
pub const LOST: u32 = 1 << 9;
/// A flag of a scene that runs: it looks ahead for something to choose.
pub const LOOKS_AHEAD: u32 = 1 << 10;

/// How far a response is, and whether the player can interrupt it then. The setting for it is 8 percent.
#[derive(Clone, Copy, Debug)]
pub struct Response {
    left: f32,
    length: f32,
    percentage: u16,
    is_last: bool,
    could_skip: bool,
    is_interruptible: bool,
}

const fn response(left: f32, percentage: u16, is_last: bool, could_skip: bool, is_interruptible: bool) -> Response {
    Response { left, length: 10.0, percentage, is_last, could_skip, is_interruptible }
}

const RESPONSES: [Response; 11] = [
    response(9.0, 50, false, false, false),
    response(4.0, 50, false, false, true),
    response(4.0, 50, true, false, true),
    response(9.5, 0, true, false, false),
    response(9.0, 0, true, false, true),
    response(9.0, 0, true, false, true),
    response(9.0, 0, false, false, false),
    response(9.0, 0, false, true, true),
    response(9.0, 50, false, true, true),
    response(0.0, 50, true, false, false),
    response(-1.0, 0, true, false, false),
];

/// What can change about somebody who talks with the player.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// Who talks with the player.
    pub who: usize,
    line: Option<Link<Answer>>,
    response: Response,
    is_fading: bool,
    /// Whether a package has sent them, and whether the menu is open meanwhile.
    is_sent: bool,
    is_menu_open: bool,
    /// Whether the line of before is over, if nothing is left of it.
    is_line_over: bool,
    has_waiting: bool,
    wants_gesture: bool,
    wanted: Wanted,
    pub listening: Listening,
    pub aims_at: Option<usize>,
    menu: AtMenu,
    /// The square of how far the player is from the middle.
    pub to_middle: f32,
    /// What the scene says of how far the player can go, and how far from the middle the others are.
    pub distance: f32,
    pub width: f32,
    /// Whether there is something to choose.
    pub has_choice: bool,
}

impl Moment {
    pub fn random(random: &mut Random, choices: &Choices) -> Self {
        let aims_at = (!once_in(random, 4)).then(|| random.below(CROWD as u32) as usize);
        let occasion = Subject::Occasion(f4_ai::conversation::occasions::HELLO);
        let steps = [None, None, Some(occasion), Some(Subject::Topic(pick(random, &choices.topics)))];
        Self {
            who: 1 + random.below(CROWD as u32 - 1) as usize,
            line: (!once_in(random, 4)).then(|| pick(random, &choices.answers)),
            response: pick(random, &RESPONSES),
            is_fading: once_in(random, 10),
            is_sent: once_in(random, 3),
            is_menu_open: once_in(random, 2),
            is_line_over: !once_in(random, 4),
            has_waiting: once_in(random, 6),
            wants_gesture: once_in(random, 2),
            wanted: Wanted {
                by_steps: pick(random, &steps),
                by_package: once_in(random, 2).then(|| pick(random, &choices.topics)),
            },
            listening: Listening {
                aims_at: None,
                may_go_on: once_in(random, 2),
                can_skip: once_in(random, 4),
                is_closing: once_in(random, 6),
                stays_open: once_in(random, 2),
                is_in_camera: once_in(random, 4),
                hears_nothing: once_in(random, 6),
            },
            aims_at,
            menu: AtMenu {
                is_slow: once_in(random, 2),
                offers_choice: once_in(random, 2),
                can_choose: once_in(random, 2),
                until_shown: pick(random, &[0.0, 0.0, -1.0, 0.1, 1.0, 20.0]),
                heeding: pick(random, &[None, Some(1.0), Some(0.2), Some(0.0), Some(-0.5)]),
            },
            to_middle: pick(random, &[0.0f32, 100.0, 189.0, 190.0, 250.0, 251.0, 350.0, 500.0]).powi(2),
            distance: pick(random, &[0.0, 0.0, 100.0, 400.0, -10.0]),
            width: pick(random, &[0.0, 50.0, 100.0]),
            has_choice: !once_in(random, 3),
        }
    }

    /// The same, when the person aimed at is the one who talks more often.
    pub fn with(mut self, who: usize, random: &mut Random) -> Self {
        self.who = who;
        if !once_in(random, 3) {
            self.aims_at = Some(who);
        }
        self
    }

    fn voice(&self) -> Voice {
        let Response { left, percentage, is_interruptible, .. } = self.response;
        Voice {
            line: self.line,
            // Without a line, there is nothing that can be interrupted.
            is_interruptible: is_interruptible && self.line.is_some(),
            has_percentage: percentage != 0 && self.line.is_some(),
            is_fading: self.is_fading,
            is_over: left <= 0.0 && self.is_line_over,
            has_waiting: self.has_waiting,
            wants_gesture: self.wants_gesture,
            wanted: self.wanted,
        }
    }
}

/// Whether a scene goes on if the player walks away, as it or its template says.
pub fn holds_player(street: &Street<'_>, scene: Link<Scene>) -> bool {
    let forms = street.words.forms;
    let scene = forms.get(scene).unwrap();
    let template = scene.data.template.and_then(|template| forms.get(template));
    template.unwrap_or(scene).data.flags & HOLDS_PLAYER != 0
}

impl Scenes for Street<'_> {
    fn bounds(&self, scene: Link<Scene>) -> Bounds {
        Bounds {
            holds_player: holds_player(self, scene),
            has_lost_player: self.lost.contains(&scene),
            distance: self.moment.distance,
            width: self.moment.width,
        }
    }

    fn listening(&self) -> Listening {
        Listening { aims_at: self.moment.aims_at.map(|who| self.keys[who]), ..self.moment.listening }
    }

    fn distance_to_middle(&self) -> f32 {
        self.moment.to_middle
    }

    fn at_menu(&mut self) -> &mut AtMenu {
        &mut self.moment.menu
    }

    fn find_middle(&mut self) {
        self.notes.push(Note::FindsMiddle);
    }

    fn offer_choice(&mut self, scene: Link<Scene>, looks_ahead: bool) -> bool {
        self.notes.push(Note::Offers(scene, looks_ahead));
        self.moment.has_choice
    }

    fn allow_skipping(&mut self) {
        self.notes.push(Note::AllowsSkipping);
        self.moment.listening.can_skip = true;
    }

    fn walk_away(&mut self, scene: Link<Scene>) {
        self.walks_away(scene);
    }

    fn end_talk(&mut self, who: ReferenceKey, scene: Option<Link<Scene>>) {
        self.notes.push(Note::EndsTalk(self.who(who), scene));
    }

    fn join(&mut self, who: ReferenceKey, scene: Link<Scene>) {
        self.joins(self.who(who), scene);
    }
}

/// Where the game has what this frame is about.
mod places {
    pub const LINE: usize = 0x438;
    pub const WAITING: usize = 0x318;
    pub const WANTS_GESTURE: usize = 0x571;
    pub const FLAGS: usize = 0x2d0;
    pub const LEFT: usize = 0x38c;
    pub const MORE_FLAGS: usize = 0x440;
    pub const CAN_SKIP: usize = 0x3d;
    /// Of the menu.
    pub const UNTIL_SHOWN: usize = 0x2c;
    pub const HEEDING: usize = 0x30;
    pub const MIDDLE: usize = 0x3c;
    pub const IS_OPEN: usize = 0x4c;
    pub const IS_CLOSING: usize = 0x4d;
    pub const MENU_CAN_SKIP: usize = 0x4e;
    pub const IS_SLOW: usize = 0x50;
    pub const STAYS_OPEN: usize = 0x52;
    pub const OFFERS_CHOICE: usize = 0x53;
    pub const CAN_CHOOSE: usize = 0x55;
}

const IS_LINE_OVER: u32 = 1 << 8;
const IS_SENT: u32 = 1 << 12;
const IS_FADING: u32 = 1 << 7;
const MAY_GO_ON: u8 = 1 << 5;

/// Lets somebody go on talking with the player on both sides.
pub fn go_on(both: &mut Both<'_, '_>, seed: u32) {
    let moment = both.ours.moment;
    let who = moment.who;
    let (key, it, player) = (both.ours.keys[who], original::body(who), original::body(0));
    let menu = both.theirs.menu;
    let line = put(both, &moment, menu);
    both.talks.get_mut(key).unwrap().is_sent_to_player = moment.is_sent;
    set_bits(it.actor + places::FLAGS, IS_SENT, moment.is_sent);
    let was_open = std::mem::replace(&mut both.around.is_menu_open, moment.is_menu_open);
    write(menu + places::IS_OPEN, moment.is_menu_open);
    let voice = moment.voice();
    let shown = both.ours.crowd[who].clone();
    both.compare(
        format_args!("{moment:#?}, {shown:#?}"),
        seed,
        |talks, stage| {
            talks.go_on_with_player(stage, key, &voice);
            let can_skip = moment.response.could_skip || stage.people.can_skip;
            (stage.people.moment.menu, can_skip && moment.line.is_some())
        },
        |stage, _| {
            // SAFETY: the signature is that of `Actor::UpdateInDialogue`.
            unsafe {
                stage.game.function::<unsafe extern "win64" fn(usize, usize, bool) -> bool>(0x1_40d9_1410)(
                    it.actor, 0, false,
                );
            }
            let heeding: f32 = read(menu + places::HEEDING);
            let after = AtMenu {
                is_slow: read(menu + places::IS_SLOW),
                offers_choice: read(menu + places::OFFERS_CHOICE),
                can_choose: read(menu + places::CAN_CHOOSE),
                until_shown: read(menu + places::UNTIL_SHOWN),
                heeding: Some(heeding).filter(|&seconds| seconds != f32::MAX),
            };
            (after, line != 0 && read(line + places::CAN_SKIP))
        },
    );
    // Others look at these, too, and are compared without them.
    both.around.is_menu_open = was_open;
    write(menu + places::IS_OPEN, was_open);
    write(it.near + places::LINE, 0usize);
    write(it.near + places::WAITING, 0u32);
    set_bits(it.actor + places::FLAGS, IS_LINE_OVER, false);
    set_bits(it.actor + places::MORE_FLAGS, IS_FADING, false);
    set_bits(player.actor + 0xe00, MAY_GO_ON, false);
}

/// Puts all of it into the game, and gives where the line is.
fn put(both: &mut Both<'_, '_>, moment: &Moment, menu: usize) -> usize {
    let (it, player) = (original::body(moment.who), original::body(0));
    let Response { left, length, percentage, is_last, could_skip, .. } = moment.response;
    let line = moment.line.map_or(0, |answer| {
        let [line, responses, response] = [0x80, 0x10, 0x40].map(zeros);
        write(response + 0x10, percentage);
        write(responses, [response; 2]);
        write(line, responses);
        write(line + 0x10, 2u32);
        write(line + 0x18, both.stage.game_forms.address(&both.stage.game, Some(answer)));
        // Any topic does, as long as there is one.
        write(line + 0x20, response);
        write(line + 0x38, u32::from(is_last));
        write(line + places::CAN_SKIP, could_skip);
        line
    });
    write(it.near + places::LINE, line);
    write(it.near + places::WAITING, u32::from(moment.has_waiting));
    write(it.near + places::WANTS_GESTURE, moment.wants_gesture);
    write(it.actor + places::LEFT, [left, length]);
    set_bits(it.actor + places::FLAGS, IS_LINE_OVER, moment.is_line_over);
    set_bits(it.actor + places::MORE_FLAGS, IS_FADING, moment.is_fading);
    set_bits(player.actor + 0xe00, MAY_GO_ON, moment.listening.may_go_on);

    let Listening { can_skip, is_closing, stays_open, .. } = moment.listening;
    let AtMenu { is_slow, offers_choice, can_choose, until_shown, heeding } = moment.menu;
    for (place, is_on) in [
        (places::IS_CLOSING, is_closing),
        (places::MENU_CAN_SKIP, can_skip),
        (places::IS_SLOW, is_slow),
        (places::STAYS_OPEN, stays_open),
        (places::OFFERS_CHOICE, offers_choice),
        (places::CAN_CHOOSE, can_choose),
    ] {
        write(menu + place, is_on);
    }
    write(menu + places::UNTIL_SHOWN, until_shown);
    write(menu + places::HEEDING, heeding.unwrap_or(f32::MAX));
    write(menu + places::MIDDLE, original::MIDDLE);
    original::set_moment(moment, moment.wanted.by_steps.map(crate::steps::numbers_of));
    line
}

impl Moment {
    /// What a package wants somebody to say.
    pub fn topic_of_package(&self) -> Option<Link<f4_forms::dialogue::Topic>> {
        self.wanted.by_package
    }
}
