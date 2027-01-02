//! What the player's keys, sticks and mouse do in the world.
//!
//! - [`Controls`] gives each [`Input`] of a frame to the parts that want it, in the order of the game: moving, looking,
//!   the weapon, walking on, running, using things, jumping, sprinting, turning what is carried, attacks, sneaking, the
//!   view, and throwing.
//! - [`Now`] is how things are around the player, and [`Deed`] what the controls ask for. Both go through
//!   [`Surroundings`], as some deeds change what the next part sees.
//! - [`course`] makes speeds and angles out of sticks, with the curves of [`Curves`].
//! - [`sprinting`] says when sprinting begins and ends.
//! - [`acting`] is how an action of the player is carried out by everybody who follows the controls.
//! - [`using`] is what the player uses, and what they hear if that does not work.
//! - [`commanding`] is what they tell companions, and [`sending`] where companions go.
//! - [`sneaking`] is what follows when they sneak.
//! - [`recent`] is what the player did in the last seconds, for remarks of others.
//!
//! How looking around feels is in [`controls`](crate::controls).

pub mod acting;
mod activating;
mod attacking;
mod buttons;
pub mod commanding;
pub mod course;
pub mod curves;
mod input;
pub mod recent;
mod rights;
pub mod sending;
pub mod sneaking;
pub mod sprinting;
mod surroundings;
pub mod using;

use f4_core::settings::settings;
use glam::Vec2;

use self::{
    activating::Activating,
    attacking::Attacking,
    buttons::{Jumping, Readying, Throwing, Viewing},
};
pub use self::{
    curves::{Curve, Curves},
    input::{Action, Input, Press},
    rights::Hindrances,
    surroundings::{
        Caster, Casting, Deed, Hand, HeldWeapon, Hold, Layer, Lesson, MagicHand, Now, Person, Picked, Play, Spell,
        Surroundings, Tape, Thrown,
    },
};
use crate::controls;

settings! {
    /// How long keys have to be held, and the like.
    pub struct ControlSettings {
        /// Whether the player runs at first. Otherwise they walk.
        runs: bool = Preferences("bAlwaysRunByDefault:Controls", true),
        /// Seconds until the first power attack, while the key for attacks is held.
        power_attack: f32 = Ini("fInitialPowerAttackDelay:Controls", 0.3),
        /// Seconds from one power attack to the next.
        next_power_attack: f32 = Ini("fSubsequentPowerAttackDelay:Controls", 2.0),
        /// Seconds until the first power bash.
        power_bash: f32 = Ini("fInitialPowerBashDelay:Controls", 0.3),
        /// Seconds from one power bash to the next.
        next_power_bash: f32 = Ini("fSubsequentPowerBashDelay:Controls", 2.0),
        /// Within how many seconds both attack keys have to go down to count as one.
        both_hands: f32 = Ini("fDualCastChordTime:Controls", 0.05),
        /// How much farther a trigger has to be pulled for a shot, as part of its way.
        trigger_pull: f32 = Ini("fTriggerLatchEngagePercent:Controls", 0.33),
        /// How far a trigger has to be let go before it can shoot again, as part of its way.
        trigger_release: f32 = Ini("fTriggerLatchReleasePercent:Controls", 0.15),
        /// An attack is remembered if the next one is possible within this many seconds.
        remembers_attack: f32 = Ini("fAttackQueueThresholdSec:Controls", 0.1667),
        /// Seconds after a shot without enemies in which nobody hears of another one.
        silence_after_shot: f32 = Game("fPlayerFireWeaponEvent", 10.0),
        /// Seconds until a spell is cast again while its key is held.
        cast_again: f32 = Game("fMagicPostDrawCastDelay", 1.5),
        /// Seconds until the key for blows throws something instead.
        throw: f32 = Ini("fThrowDelay:Controls", 0.3),
        /// Seconds until the key for reloading puts the weapon away instead.
        put_away: f32 = Ini("fReloadReadyDelay:Controls", 0.4),
        /// Seconds until the key for using things picks one up instead.
        pick_up: f32 = Ini("fZKeyDelay:Controls", 0.2),
        /// Seconds until the key for using things leaves power armor.
        leave_power_armor: f32 = Ini("fPowerArmorExitDelay:Controls", 0.4),
        /// Seconds until the key for jumping leaves furniture in the other way.
        leave_furniture: f32 = Ini("fAlternateFurnitureExitDelay:Controls", 0.4),
        /// Seconds until the key for the view counts as held.
        toggle_view: f32 = Ini("fTogglePOVDelay:Controls", 0.0),
        /// Seconds until the key for the view opens a workshop that is near.
        open_workshop: f32 = Ini("fEnterWorkshopDelay:Controls", 1.5),
        /// How far the player has to move the stick to sprint, as part of its way.
        sprint_push: f32 = Ini("fSprintStopSpeedPercentageThreshold:Controls", 0.5),
    }
}

/// What becomes of an input after a part of the controls has seen it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    /// The next part sees it as well.
    GoesOn,
    /// Nobody else sees it.
    Ends,
}

/// The parts of the controls, in the order in which they see an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Moving,
    Looking,
    Readying,
    WalkingOn,
    TogglingRun,
    Activating,
    Jumping,
    Sprinting,
    Turning,
    Attacking,
    Running,
    Sneaking,
    Viewing,
    Throwing,
}

impl Part {
    const ALL: [Self; 14] = [
        Self::Moving,
        Self::Looking,
        Self::Readying,
        Self::WalkingOn,
        Self::TogglingRun,
        Self::Activating,
        Self::Jumping,
        Self::Sprinting,
        Self::Turning,
        Self::Attacking,
        Self::Running,
        Self::Sneaking,
        Self::Viewing,
        Self::Throwing,
    ];
    /// The parts that remember whether their key is held, in the order in which they are told to let go.
    const HOLDING: [Self; 7] = [
        Self::Activating,
        Self::Sprinting,
        Self::Turning,
        Self::Attacking,
        Self::Running,
        Self::Viewing,
        Self::Throwing,
    ];
}

/// Whether the key of a part is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Holding {
    is_held: bool,
    /// It counted as held when a menu opened, and is let go after that.
    is_let_go_later: bool,
}

/// Which parts of the controls count their key as held, as a save has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldKeys {
    /// The key for sprinting.
    pub sprints: bool,
    /// A key for attacks.
    pub attacks: bool,
    /// The key for walking instead of running.
    pub runs: bool,
}

/// What came out of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steps {
    /// Where the player wants to go, to the right and forward, between -1 and 1.
    pub movement: Vec2,
    /// What they did to look around, if anything.
    pub look: Option<controls::Hand>,
}

/// The player's controls, with what they remember from frame to frame.
#[derive(Clone, Debug)]
pub struct Controls {
    /// Whether the player runs. Otherwise they walk.
    pub runs: bool,
    /// Whether [`Self::runs`] is the other way round for as long as a key is held.
    is_pace_changed: bool,
    /// Whether they walk on without a key.
    pub walks_on: bool,
    /// Whether the key for the view is held, so that they only look around.
    pub is_toggling_view: bool,
    /// Whether the camera may move around them.
    pub may_look_around: bool,
    /// Whether something else has the controls. A scope still lets them through.
    pub is_blocked: bool,
    /// Whether the small list of a container is on the screen, which takes some keys.
    is_list_open: bool,
    /// Whether the menu for waiting is open, in which nobody jumps.
    is_waiting: bool,
    /// Keys that were held when a menu opened are let go in the next frame.
    lets_go: bool,
    holding: [Holding; Part::HOLDING.len()],
    before: Vec2,
    /// The axis around which something that is carried turns.
    axis: Axis,
    activating: Activating,
    attacking: Attacking,
    jumping: Jumping,
    readying: Readying,
    throwing: Throwing,
    viewing: Viewing,
}

/// An axis around which something that is carried turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    /// To the right.
    #[default]
    X,
    /// Forward.
    Y,
    /// Up.
    Z,
}

impl Axis {
    fn next(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::Z,
            Self::Z => Self::X,
        }
    }
}

/// What all parts get for an input.
struct Scene<'a, S> {
    settings: &'a ControlSettings,
    /// The time in milliseconds.
    clock: u64,
    around: &'a mut S,
}

impl<S: Surroundings> Scene<'_, S> {
    fn now(&self) -> Now {
        self.around.now()
    }

    fn act(&mut self, deed: Deed) -> bool {
        self.around.act(deed)
    }

    fn play(&mut self, play: Play) -> bool {
        self.around.act(Deed::Play(play))
    }
}

impl Controls {
    /// The controls at the start of the program.
    pub fn new(settings: &ControlSettings) -> Self {
        Self {
            runs: settings.runs,
            is_pace_changed: false,
            walks_on: false,
            is_toggling_view: false,
            may_look_around: false,
            is_blocked: false,
            is_list_open: false,
            is_waiting: false,
            lets_go: false,
            holding: [Holding::default(); Part::HOLDING.len()],
            before: Vec2::ZERO,
            axis: Axis::default(),
            activating: Activating::default(),
            attacking: Attacking::default(),
            jumping: Jumping::default(),
            readying: Readying::default(),
            throwing: Throwing::default(),
            viewing: Viewing::default(),
        }
    }

    /// What the player did in a frame, in the order in which it happened. `clock` is the time in milliseconds, and
    /// `seconds` how long the frame takes in real time.
    ///
    /// Nothing comes back while the player has no control over themselves.
    pub fn frame(
        &mut self,
        settings: &ControlSettings,
        inputs: &[Input],
        clock: u64,
        seconds: f32,
        around: &mut impl Surroundings,
    ) -> Option<Steps> {
        if self.activating.is_pip_boy_forbidden {
            self.activating.allow_pip_boy(around);
        }
        let steps = self.has_control(&around.now()).then(|| {
            let mut scene = Scene { settings, clock, around };
            let mut steps = Steps::default();
            for input in inputs {
                self.hand_on(*input, &mut steps, &mut scene);
            }
            self.attacking.update(seconds, &mut scene);
            if self.lets_go {
                self.let_go(&mut scene);
                self.lets_go = false;
            }
            if self.walks_on {
                steps.movement.y = 1.0;
            }
            self.before = steps.movement;
            steps
        });
        if inputs.contains(&Input::Connection) {
            self.walks_on = false;
        }
        steps
    }

    /// Whether the controls do anything at the moment.
    pub fn has_control(&self, now: &Now) -> bool {
        now.hindrances.is_empty() && (!self.is_blocked || now.is_scope_open)
    }

    /// Lets each part that wants an input have it, until one keeps it for itself.
    fn hand_on(&mut self, input: Input, steps: &mut Steps, scene: &mut Scene<'_, impl Surroundings>) {
        for part in Part::ALL {
            let flow = if self.is_on(part) && self.wants(part, input, scene) {
                self.handle(part, input, steps, scene)
            } else {
                Flow::GoesOn
            };
            // Asked again, as it can have changed what it wants.
            if let Input::Press(press) = input
                && let Some(index) = Part::HOLDING.iter().position(|&holding| holding == part)
                && self.wants(part, input, scene)
            {
                let is_held = if part == Part::Attacking { self.attacking.is_held() } else { !press.is_released() };
                self.holding[index] = Holding { is_held, is_let_go_later: false };
            }
            if flow == Flow::Ends {
                return;
            }
        }
    }

    fn is_on(&self, part: Part) -> bool {
        part != Part::Jumping || !self.is_waiting
    }

    fn wants(&self, part: Part, input: Input, scene: &Scene<'_, impl Surroundings>) -> bool {
        let action = match input {
            Input::Press(press) => press.action,
            Input::Stick { action, .. } => action,
            Input::Mouse(_) => Action::Look,
            Input::Connection => return false,
        };
        match part {
            Part::Moving => matches!(
                action,
                Action::Forward | Action::Back | Action::StrafeLeft | Action::StrafeRight | Action::Move
            ),
            Part::Looking => action == Action::Look,
            Part::Readying => action == Action::ReadyWeapon,
            Part::WalkingOn => action == Action::AutoMove,
            Part::TogglingRun => action == Action::ToggleAlwaysRun,
            Part::Activating => action == Action::Activate || (self.is_list_open && action == Action::TakeItem),
            Part::Jumping => action == Action::Jump,
            Part::Sprinting => {
                action == Action::Sprint
                    && scene.now().can_run
                    && course::length(self.before) > scene.settings.sprint_push
            }
            Part::Turning => {
                matches!(action, Action::PrimaryAttack | Action::SecondaryAttack | Action::Sprint)
                    && scene.now().hold.is_some()
            }
            Part::Attacking => {
                matches!(action, Action::PrimaryAttack | Action::SecondaryAttack) && scene.now().may_fight
            }
            Part::Running => action == Action::Run,
            Part::Sneaking => action == Action::Sneak && !scene.now().is_in_shot,
            Part::Viewing => action == Action::TogglePointOfView,
            Part::Throwing => action == Action::Melee,
        }
    }

    fn handle(
        &mut self,
        part: Part,
        input: Input,
        steps: &mut Steps,
        scene: &mut Scene<'_, impl Surroundings>,
    ) -> Flow {
        match input {
            Input::Press(press) => self.press(part, press, steps, scene),
            Input::Stick { position, .. } => {
                match part {
                    Part::Moving => steps.movement = position.into(),
                    Part::Looking => look(controls::Hand::Stick(position), position, steps, scene),
                    _ => {}
                }
                Flow::GoesOn
            }
            Input::Mouse(way) => {
                if part == Part::Looking {
                    look(controls::Hand::Mouse(way), way.map(|way| way as f32), steps, scene);
                }
                Flow::GoesOn
            }
            Input::Connection => Flow::GoesOn,
        }
    }

    fn press(&mut self, part: Part, press: Press, steps: &mut Steps, scene: &mut Scene<'_, impl Surroundings>) -> Flow {
        let is_held = |part| {
            let index = Part::HOLDING.iter().position(|&holding| holding == part);
            index.is_some_and(|index| self.holding[index].is_held)
        };
        match part {
            Part::Moving => {
                self.step(press, steps);
                Flow::GoesOn
            }
            Part::Looking => Flow::GoesOn,
            Part::Readying => self.readying.press(press, self.is_list_open, scene),
            Part::WalkingOn => {
                self.walks_on ^= press.is_released();
                Flow::Ends
            }
            Part::TogglingRun => {
                self.runs ^= press.is_released();
                Flow::Ends
            }
            Part::Activating => self.activating.press(press, self.is_list_open, self.is_toggling_view, scene),
            Part::Jumping => self.jumping.press(press, scene),
            Part::Sprinting => {
                sprinting::press(press, scene);
                Flow::Ends
            }
            Part::Turning => {
                self.turn(press, scene);
                Flow::Ends
            }
            Part::Attacking => {
                self.attacking.press(press, is_held(part), scene);
                Flow::Ends
            }
            Part::Running => {
                // While the key is held, the player walks instead of running, or the other way round.
                if if self.is_pace_changed { press.is_released() } else { press.is_new() } {
                    self.is_pace_changed = !self.is_pace_changed;
                    self.runs = !self.runs;
                }
                Flow::Ends
            }
            Part::Sneaking => {
                buttons::sneak(press, scene);
                Flow::Ends
            }
            Part::Viewing => {
                let view = self.viewing.press(press, scene);
                (self.is_toggling_view, self.may_look_around) = (view.is_toggling, view.may_look_around);
                Flow::GoesOn
            }
            Part::Throwing => {
                self.throwing.press(press, scene);
                Flow::Ends
            }
        }
    }

    /// A key for moving.
    fn step(&mut self, press: Press, steps: &mut Steps) {
        if press.value == 0.0 || press.held < 0.0 {
            return;
        }
        match press.action {
            Action::Forward => (steps.movement.y, self.walks_on) = (1.0, false),
            Action::Back => (steps.movement.y, self.walks_on) = (-1.0, false),
            Action::StrafeLeft => steps.movement.x = -1.0,
            Action::StrafeRight => steps.movement.x = 1.0,
            _ => {}
        }
    }

    /// Turns what the player carries. The key for sprinting changes the axis.
    fn turn(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) {
        /// How far it turns in a frame, in radians.
        const STEP: f32 = 0.05;

        if press.action == Action::Sprint {
            if press.is_released() {
                self.axis = self.axis.next();
            }
            return;
        }
        let direction = if press.action == Action::PrimaryAttack { 1.0 } else { -1.0 };
        scene.act(Deed::TurnCarried { axis: self.axis, angle: direction * press.value * STEP });
    }

    /// Notes which keys are held, to let go of them once the controls count again. Call it when a menu opens that stops
    /// them, and after loading.
    pub fn note_held(&mut self) {
        for holding in &mut self.holding {
            holding.is_let_go_later |= holding.is_held;
        }
    }

    /// The last menu that stopped the controls has closed, or a game was loaded.
    pub fn resume(&mut self) {
        self.lets_go = true;
    }

    fn let_go(&mut self, scene: &mut Scene<'_, impl Surroundings>) {
        for (index, part) in Part::HOLDING.into_iter().enumerate() {
            if self.holding[index].is_let_go_later {
                self.press(part, Press::LET_GO, &mut Steps::default(), scene);
                self.set_held(part, false);
                self.holding[index].is_let_go_later = false;
            }
        }
    }

    fn set_held(&mut self, part: Part, is_held: bool) {
        if let Some(index) = Part::HOLDING.iter().position(|&holding| holding == part) {
            self.holding[index].is_held = is_held;
        }
        if part == Part::Attacking && !is_held {
            self.attacking.forget_keys();
        }
    }

    /// The menu of a dialogue has opened: the player stands still and attacks no more. `clock` is the time in
    /// milliseconds.
    pub fn begin_dialogue(&mut self, settings: &ControlSettings, clock: u64, around: &mut impl Surroundings) {
        if around.now().wants_to_sprint {
            around.act(Deed::Play(Play::SprintStop));
        }
        self.walks_on = false;
        let mut scene = Scene { settings, clock, around };
        self.press(Part::Attacking, Press::LET_GO, &mut Steps::default(), &mut scene);
    }

    /// The menu for waiting opens or closes.
    pub fn set_waiting(&mut self, is_waiting: bool) {
        self.is_waiting = is_waiting;
    }

    /// The small list of a container appears or goes.
    pub fn set_list_open(&mut self, is_open: bool) {
        self.is_list_open = is_open;
    }

    /// The player sat down.
    pub fn sit_down(&mut self) {
        self.walks_on = false;
    }

    /// Somebody forbade the player to move.
    pub fn forbid_movement(&mut self, around: &mut impl Surroundings) {
        around.act(Deed::Play(Play::SprintStop));
        self.walks_on = false;
    }

    /// How long the key for the main attack has been held since the last shot, in seconds.
    pub fn attack_held(&self) -> f32 {
        self.attacking.held
    }

    /// How long it was held for the last attack, in seconds, or `None` while that is not over.
    pub fn attack_was_held(&self) -> Option<f32> {
        self.attacking.was_held
    }

    /// Forgets how long the key for the main attack has been held.
    pub fn forget_attack_held(&mut self) {
        self.attacking.held = -1.0;
    }

    /// Whether the key for the main attack is down.
    pub fn is_main_attack_down(&self) -> bool {
        self.attacking.is_main_down
    }

    /// Whether the key for the other attack is down.
    pub fn is_other_attack_down(&self) -> bool {
        self.attacking.is_other_down
    }

    /// Forgets that the key for the view is down.
    pub fn forget_toggling(&mut self) {
        self.is_toggling_view = false;
        self.viewing.forget();
    }

    /// What a save has of the controls.
    pub fn saved(&self) -> HeldKeys {
        let is_held =
            |part| Part::HOLDING.iter().zip(&self.holding).any(|(&holding, state)| holding == part && state.is_held);
        HeldKeys { sprints: is_held(Part::Sprinting), attacks: is_held(Part::Attacking), runs: is_held(Part::Running) }
    }

    /// Takes over what a save has. These keys are let go in the first frame after [`Self::resume`].
    pub fn load(&mut self, keys: HeldKeys) {
        self.set_held(Part::Sprinting, keys.sprints);
        self.set_held(Part::Attacking, keys.attacks);
        self.set_held(Part::Running, keys.runs);
        self.note_held();
    }

    /// Forgets the keys that a save would have, before another game begins.
    pub fn revert(&mut self) {
        for part in [Part::Sprinting, Part::Attacking, Part::Running] {
            self.set_held(part, false);
        }
    }
}

/// The player moved the mouse or a stick to look around, by `way` to the right and up or down.
fn look(hand: controls::Hand, way: [f32; 2], steps: &mut Steps, scene: &mut Scene<'_, impl Surroundings>) {
    /// Less does not stop the camera of a dialogue. Only ways to the right, and up or down, count.
    const NOTICED: f32 = 0.05;

    let now = scene.now();
    let notices = now.is_talking && way.iter().any(|&way| way > NOTICED) && now.is_turned_by_dialogue;
    if notices && scene.act(Deed::AskToLookAway) {
        scene.act(Deed::StopTurning);
    }
    if !scene.now().is_turned_by_dialogue {
        steps.look = Some(hand);
    }
}
