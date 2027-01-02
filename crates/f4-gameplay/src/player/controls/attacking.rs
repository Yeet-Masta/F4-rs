//! The two keys for attacks: shooting, striking, blocking, aiming, and spells.

use super::{Action, Caster, Casting, ControlSettings, Deed, Hand, Lesson, Play, Press, Scene, Surroundings};

/// What the keys for attacks remember.
#[derive(Clone, Copy, Debug)]
pub(super) struct Attacking {
    /// Whether the key for the main attack is down.
    pub(super) is_main_down: bool,
    /// Whether the key for the other attack is down.
    pub(super) is_other_down: bool,
    /// For how many seconds the key for the main attack has been held since the last attack. It is negative if somebody
    /// has asked to forget it.
    pub(super) held: f32,
    /// For how many seconds it was held for the last attack, once that is over.
    pub(super) was_held: Option<f32>,
    /// When the last main attack began, in milliseconds.
    began: u64,
    /// Seconds until the next shot is possible.
    pause: f32,
    /// A shot has begun, and its pause is not known yet.
    awaits_shot: bool,
    /// An attack is to be made as soon as that is possible.
    is_queued: bool,
    /// There was one in this frame already.
    is_attacking: bool,
    /// The player struck in the last frame.
    struck: bool,
    /// The player threw something in the last frame.
    threw: bool,
    trigger: Trigger,
    chord: Chord,
    /// Only this key being let go is waited for, as both were used together.
    ignores_until: Option<Action>,
    power: Option<Power>,
    /// A spell was begun with the key that is held.
    has_cast: bool,
}

impl Default for Attacking {
    fn default() -> Self {
        Self {
            is_main_down: false,
            is_other_down: false,
            held: 0.0,
            was_held: None,
            began: 0,
            pause: 0.0,
            awaits_shot: false,
            is_queued: false,
            is_attacking: false,
            struck: false,
            threw: false,
            trigger: Trigger::default(),
            chord: Chord::default(),
            ignores_until: None,
            power: None,
            has_cast: false,
        }
    }
}

/// How far the trigger of a gamepad was when something happened. One does not have to let go of it all the way to shoot
/// again.
#[derive(Clone, Copy, Debug, Default)]
struct Trigger {
    /// At the last shot.
    pulled: f32,
    /// The least since then.
    released: f32,
}

impl Trigger {
    /// Whether moving it to `value` shoots.
    fn pull(&mut self, value: f32, settings: &ControlSettings) -> bool {
        if self.released >= value {
            self.released = value;
        }
        let was_released = self.released == 0.0 || self.pulled - self.released >= settings.trigger_release;
        let shoots = value - self.released > settings.trigger_pull && was_released;
        if shoots {
            *self = Self { pulled: value, released: value };
        }
        shoots
    }
}

/// Finds out whether both keys went down together.
#[derive(Clone, Copy, Debug, Default)]
struct Chord {
    /// The key that went down first, while the other one can still follow.
    first: Option<Action>,
    /// When the second one went down, in milliseconds, while both count as one.
    both_since: Option<u64>,
}

impl Chord {
    /// What a press counts as. Gives nothing while it is not clear yet.
    fn press(&mut self, press: Press, settings: &ControlSettings, clock: u64) -> Option<Press> {
        let mut counts = Some(press);
        if press.is_new() {
            match self.first {
                None => {
                    self.first = Some(press.action);
                    counts = None;
                }
                Some(first) if first != press.action => {
                    self.both_since = Some(clock);
                    self.first = None;
                }
                Some(_) => {}
            }
        } else if let Some(first) = self.first {
            let is_alone = press.is_held_for(settings.both_hands) && press.action == first;
            if is_alone || press.is_released() {
                if press.is_held_for(0.0) {
                    // Only now it is clear that it went down for itself.
                    counts = Some(Press { held: 0.0, ..press });
                }
                self.first = None;
            }
        }
        if let Some(since) = self.both_since {
            let held = if press.is_new() { 0.0 } else { seconds_between(since, clock) };
            counts = Some(Press { action: Action::DualAttack, value: press.value, held });
            if press.is_released() {
                self.both_since = None;
            }
        }
        counts
    }
}

/// Power attacks or power bashes that follow each other while a key is held.
#[derive(Clone, Copy, Debug)]
struct Power {
    kind: Play,
    is_bash: bool,
    count: u32,
}

impl Power {
    fn new(kind: Play, is_bash: bool) -> Self {
        Self { kind, is_bash, count: 0 }
    }

    /// Whether the next one is due after the key was held for this many seconds.
    fn is_due(&self, held: f32, settings: &ControlSettings) -> bool {
        let (first, next) = if self.is_bash {
            (settings.power_bash, settings.next_power_bash)
        } else {
            (settings.power_attack, settings.next_power_attack)
        };
        match self.count {
            0 => held > first,
            1 => held - first > next,
            count => held - first - (count - 1) as f32 * next > next,
        }
    }
}

impl Attacking {
    /// Whether one of the keys counts as held.
    pub(super) fn is_held(&self) -> bool {
        self.is_main_down || self.is_other_down
    }

    pub(super) fn forget_keys(&mut self) {
        (self.is_main_down, self.is_other_down) = (false, false);
    }

    pub(super) fn press(&mut self, press: Press, was_held: bool, scene: &mut Scene<'_, impl Surroundings>) {
        if let Some(ignored) = self.ignores_until {
            if press.is_released() && press.action == ignored {
                self.ignores_until = None;
            }
            return;
        }
        if was_held && press.action == Action::ForceRelease {
            self.chord.press(press, scene.settings, scene.clock);
            self.press_both(press, scene);
            self.press_other(press, scene);
            self.press_main(press, scene);
            self.forget_keys();
            return;
        }
        let counts =
            if self.can_use_both(scene) { self.chord.press(press, scene.settings, scene.clock) } else { Some(press) };
        let Some(counts) = counts else { return };
        let is_down = !counts.is_released();
        match counts.action {
            Action::DualAttack => {
                (self.is_main_down, self.is_other_down) = (is_down, is_down);
                self.press_both(counts, scene);
                if !is_down {
                    let is_other = press.action == Action::SecondaryAttack;
                    self.ignores_until = Some(if is_other { Action::PrimaryAttack } else { Action::SecondaryAttack });
                }
            }
            Action::SecondaryAttack => {
                self.is_other_down = is_down;
                self.press_other(counts, scene);
            }
            Action::PrimaryAttack => {
                self.is_main_down = is_down;
                self.press_main(counts, scene);
            }
            _ => {}
        }
    }

    /// Whether the keys have to be watched for going down together: with spells for both hands, or if nothing in them
    /// needs the other one.
    fn can_use_both(&self, scene: &Scene<'_, impl Surroundings>) -> bool {
        /// The kinds of weapons up to this one are for one hand: fists, swords, daggers, axes, maces, and, as in the
        /// original, also what takes two hands for a blow, and bows.
        const LAST: u8 = 6;

        let now = scene.now();
        now.can_cast_with_both
            || now.kinds.iter().all(|kind| kind.is_none_or(|kind| kind <= LAST))
            || self.chord.both_since.is_some()
    }

    fn press_both(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        if now.hands.iter().all(|hand| hand.can_cast) {
            if !press.is_new() {
                self.press_for_spell(press, Hand::Left, scene);
            } else if now.is_drawn() {
                self.cast(Hand::Left, true, scene);
            } else {
                scene.act(Deed::Draw(true));
            }
        } else if press.is_new() {
            scene.play(Play::DualAttack);
            self.power.get_or_insert(Power::new(Play::DualPowerAttack, true));
        } else if self.has_power(Play::DualPowerAttack) && press.is_held_for(0.0) {
            self.repeat_power(press.held, scene);
        } else if press.is_released() {
            scene.play(Play::DualRelease);
            self.end_power(Play::DualPowerAttack);
        }
    }

    /// The key for the other attack: it aims a gun, and otherwise blocks or strikes with the left hand.
    fn press_other(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        let is_gun = now.held.is_some_and(|weapon| weapon.is_gun);
        if is_gun && press.is_new() && now.can_aim {
            scene.act(Deed::AimTogether(true));
        } else if press.is_released() {
            scene.act(Deed::AimTogether(false));
        }
        if !now.is_drawn() && press.is_new() {
            scene.act(Deed::Draw(true));
        } else if now.hands[Hand::Left as usize].can_cast && !now.blocks {
            self.press_for_spell(press, Hand::Left, scene);
        } else if press.is_new() {
            self.begin_other(is_gun, scene);
        } else if self.has_power(Play::LeftPowerAttack) && press.is_held_for(0.0) {
            self.repeat_power(press.held, scene);
        } else if press.is_released() {
            if !now.is_aiming() {
                scene.play(Play::LeftRelease);
            } else if scene.act(Deed::Aim(false)) {
                scene.act(Deed::Teach(Lesson::StopsAiming));
            }
            self.end_power(Play::LeftPowerAttack);
        } else if press.is_held_for(0.0) && self.is_free_again(scene) {
            self.begin_other(is_gun, scene);
        }
    }

    fn begin_other(&mut self, is_gun: bool, scene: &mut Scene<'_, impl Surroundings>) {
        if is_gun {
            if scene.now().can_aim && scene.act(Deed::Aim(true)) {
                scene.act(Deed::Teach(Lesson::Aims));
            }
            return;
        }
        scene.play(Play::LeftAttack);
        if !scene.now().blocks {
            self.power.get_or_insert(Power::new(Play::LeftPowerAttack, false));
        }
    }

    /// Whether a blow or a throw is over that was still going on in the last frame.
    fn is_free_again(&self, scene: &Scene<'_, impl Surroundings>) -> bool {
        let now = scene.now();
        (self.struck && !now.is_striking) || (self.threw && !now.is_throwing)
    }

    fn press_main(&mut self, press: Press, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        let pulls = if now.has_gamepad { self.trigger.pull(press.value, scene.settings) } else { press.is_new() };
        self.is_queued |= pulls;
        let is_automatic = now.held.is_some_and(|weapon| weapon.is_automatic);
        if now.is_sprinting && now.kinds[0] == Some(GUN) {
            // Nobody shoots while sprinting. The shot waits until that is over.
            if now.wants_to_sprint {
                scene.play(Play::SprintStop);
                scene.act(Deed::ToggleSprint);
            }
        } else {
            self.attack(press, is_automatic, scene);
        }
        if press.is_released() {
            self.end_main(press, is_automatic, scene);
        }
    }

    fn attack(&mut self, press: Press, is_automatic: bool, scene: &mut Scene<'_, impl Surroundings>) {
        if self.pause > scene.settings.remembers_attack {
            self.is_queued = false;
        }
        let now = scene.now();
        if !now.is_drawn() && self.is_queued {
            scene.act(Deed::Draw(true));
        } else if now.hands[Hand::Right as usize].can_cast && !now.blocks {
            self.press_for_spell(press, Hand::Right, scene);
        } else if self.is_queued {
            self.shoot(scene);
            self.held = 0.0;
        } else if press.is_held_for(0.0) {
            if self.has_power(Play::RightPowerAttack) {
                self.repeat_power(press.held, scene);
            }
            self.held = press.held;
            self.is_queued |= is_automatic && self.is_free_again(scene);
        }
    }

    fn end_main(&mut self, press: Press, is_automatic: bool, scene: &mut Scene<'_, impl Surroundings>) {
        scene.play(Play::RightRelease);
        self.end_power(Play::RightPowerAttack);
        if self.was_held.is_none() {
            self.was_held = Some(seconds_between(self.began, scene.clock));
        }
        self.held = 0.0;
        if self.pause >= scene.settings.remembers_attack || is_automatic || press.action == Action::ForceRelease {
            self.is_queued = false;
        }
    }

    /// The main attack, if the weapon is ready for it.
    fn shoot(&mut self, scene: &mut Scene<'_, impl Surroundings>) {
        if self.pause > 0.0 || self.is_attacking {
            return;
        }
        self.is_queued = false;
        let attack = scene.now().attack;
        if scene.play(attack) {
            self.was_held = None;
            (self.is_attacking, self.awaits_shot) = (true, true);
            self.began = scene.clock;
            if scene.now().is_peaceful {
                scene.act(Deed::TellOfShot { silence: scene.settings.silence_after_shot });
            }
        }
        let blocks = scene.now().blocks;
        self.power.get_or_insert(Power::new(Play::RightPowerAttack, blocks));
    }

    /// Counts down until the next shot, and makes the one that waits for that.
    pub(super) fn update(&mut self, seconds: f32, scene: &mut Scene<'_, impl Surroundings>) {
        self.is_attacking = false;
        let now = scene.now();
        let before = self.pause;
        self.pause = (before - seconds).max(0.0);
        if self.awaits_shot && self.pause <= 0.0 && now.is_shooting {
            self.awaits_shot = false;
            if let Some(pause) = now.held.and_then(|weapon| weapon.pause) {
                self.pause = pause;
            }
        }
        let is_over = self.pause <= 0.0 && before > 0.0;
        if is_over && self.is_main_down && now.rounds != 0 && now.held.is_some_and(|weapon| weapon.repeats) {
            self.is_queued = true;
        }
        if self.is_queued && self.pause <= 0.0 && !(now.is_sprinting && now.kinds[0] == Some(GUN)) {
            if now.may_fight {
                self.shoot(scene);
            }
            self.is_queued = false;
        }
        let now = scene.now();
        (self.struck, self.threw) = (now.is_striking, now.is_throwing);
    }

    fn has_power(&self, kind: Play) -> bool {
        self.power.is_some_and(|power| power.kind == kind)
    }

    fn end_power(&mut self, kind: Play) {
        if self.has_power(kind) {
            self.power = None;
        }
    }

    fn repeat_power(&mut self, held: f32, scene: &mut Scene<'_, impl Surroundings>) {
        if let Some(power) = &mut self.power
            && power.is_due(held, scene.settings)
        {
            scene.play(power.kind);
            power.count += 1;
        }
    }

    /// A key does what the spell of a hand needs.
    fn press_for_spell(&mut self, press: Press, hand: Hand, scene: &mut Scene<'_, impl Surroundings>) {
        let now = scene.now();
        let takes_both = now.hands[hand as usize].spell.is_some_and(|spell| spell.takes_both_hands);
        let hand = if now.casts_with_both || takes_both { Hand::Left } else { hand };
        if press.is_released() {
            self.has_cast = false;
        }
        match now.hands[hand as usize].caster {
            None => {}
            Some(Caster { spell: Some(_), state }) => go_on(press, hand, state, scene),
            Some(Caster { spell: None, .. }) => {
                let begins = press.is_new() || (!self.has_cast && press.is_held_for(scene.settings.cast_again));
                if begins && !now.casts_with_both {
                    self.cast(hand, false, scene);
                }
            }
        }
    }

    fn cast(&mut self, hand: Hand, with_both: bool, scene: &mut Scene<'_, impl Surroundings>) {
        let spell = scene.now().hands[hand as usize].spell;
        scene.act(if with_both { Deed::CastBoth } else { Deed::Cast(hand) });
        self.has_cast = true;
        scene.act(Deed::NoteSpell { is_for_oneself: spell.is_some_and(|spell| spell.is_for_oneself) });
        scene.act(Deed::TellOfSpell { hand, is_cast_already: false });
    }
}

/// The number of the kind of weapons that are guns.
const GUN: u8 = 9;

/// A key does something with a spell that is being cast.
fn go_on(press: Press, hand: Hand, state: Casting, scene: &mut Scene<'_, impl Surroundings>) {
    match state {
        Casting::Other => {}
        Casting::Charging => {
            if press.is_released() {
                scene.act(Deed::BreakOffSpell { hand, gives_back: true });
            }
        }
        Casting::Ready => {
            if press.is_released() {
                scene.act(Deed::ReleaseSpell(hand));
            }
        }
        Casting::Released if press.is_new() => {
            scene.act(Deed::BreakOffSpell { hand, gives_back: true });
        }
        Casting::Released | Casting::Casting => {
            scene.act(Deed::NoteSpell { is_for_oneself: false });
            scene.act(Deed::TellOfSpell { hand, is_cast_already: true });
            stop_going_on(press, hand, scene);
        }
        Casting::GoingOn => stop_going_on(press, hand, scene),
    }
}

/// A spell that goes on ends when its key is let go, unless it had to charge.
fn stop_going_on(press: Press, hand: Hand, scene: &mut Scene<'_, impl Surroundings>) {
    let spell = scene.now().hands[hand as usize].caster.and_then(|caster| caster.spell);
    if press.is_released() && spell.is_some_and(|spell| spell.goes_on && spell.charge <= 0.0) {
        scene.act(Deed::BreakOffSpell { hand, gives_back: false });
    }
}

fn seconds_between(since: u64, clock: u64) -> f32 {
    const MILLISECOND: f32 = 0.001;
    clock.wrapping_sub(since) as f32 * MILLISECOND
}
