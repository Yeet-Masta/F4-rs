//! Casting step by step, from the wish to the end.

use f4_forms::{
    FormId, Link,
    magic::{Archetype, Casting, Delivery, SpellKind},
};
use f4_world::{ActorKey, ReferenceKey, events::Event};

use super::{Action, AtWork, Channel, Progress, Release, Scene, Sign, Who};
use crate::{conditions::people::magic::Hand, magic::MagicItem};

/// Magic that somebody casts at once: a potion, an ability, or the enchantment of what they put on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuickRelease {
    /// At whom, if not at themselves.
    pub target: Option<ReferenceKey>,
    /// The piece of clothing whose enchantment it is.
    pub object: Option<FormId>,
    /// Whether it comes back with a loaded game.
    pub is_loaded: bool,
}

/// What became of the wish to cast something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// Nothing. The [`Progress`] says why.
    Refused,
    /// The hand gets ready.
    Begun,
    /// No hand is needed, as it is something that is always with somebody. Their channel for [`Hand::Instant`] has to
    /// [release it](AtWork::quick_release) now.
    AtOnce,
}

impl<S: Scene> AtWork<'_, S> {
    /// Somebody wants to cast some magic, so that the hand gets ready.
    pub fn cast(&mut self, magic: FormId, target: Option<ReferenceKey>) -> Start {
        let rules = self.rules;
        let Some(item) = rules.item(magic) else { return Start::Refused };
        let person = self.channel.who.person();
        self.channel.use_both_hands(person.is_some_and(|person| self.scene.casts_with_both_hands(person)));
        self.channel.cost = self.cost_of(item, person, self.channel.with_both_hands);
        if item.is_disabled() {
            self.channel.progress = Progress::Disabled;
            return Start::Refused;
        }
        if item.is_permanent() {
            return Start::AtOnce;
        }
        if self.channel.magic.is_some() {
            self.channel.progress = Progress::Busy;
            return Start::Refused;
        }
        self.choose(Some(magic));
        self.channel.target = target;
        self.channel.progress = Progress::Requested;
        self.request();
        if self.channel.magic.is_none() {
            return Start::Refused;
        }
        self.sign(Sign::Begins);
        Start::Begun
    }

    /// Casts some magic without any hand and animation, and without a check. Gives how many effects did something.
    ///
    /// `magnitude` is in place of that of each effect.
    pub fn cast_at_once(
        &mut self,
        magic: FormId,
        target: Option<ReferenceKey>,
        magnitude: Option<f32>,
        release: Release,
    ) -> u32 {
        if target.is_some() {
            self.channel.target = target;
        }
        self.choose(Some(magic));
        self.channel.magnitude = magnitude;
        let hits = self.hit_targets(release);
        self.channel.magnitude = None;
        if matches!(self.channel.who, Who::Object { .. }) {
            self.sign_of(magic, Sign::IsReleased);
        }
        hits.unwrap_or(0)
    }

    /// The enchantment of something that somebody wears begins to work on them.
    ///
    /// It works as if it was cast with no strength, which changes nothing since what is worn always has its own.
    pub fn cast_worn(&mut self, enchantment: FormId, object: Option<FormId>, is_loaded: bool) {
        self.choose(Some(enchantment));
        self.hit_targets(Release { strength: 0.0, only_hostile: false, object, is_loaded });
    }

    /// Casts a potion, or something that is always with somebody. Gives whether it began. The caller takes a potion
    /// out of the inventory then.
    ///
    /// What is always with them does not begin again while it works.
    pub fn quick_release(&mut self, magic: FormId, quick: &QuickRelease) -> bool {
        let rules = self.rules;
        let Some(item) = rules.item(magic) else { return false };
        self.choose(Some(magic));
        self.channel.target = quick.target;
        if !item.is_permanent() {
            return self.release(quick.object, false);
        }
        let themselves = (item.delivery() == Some(Delivery::Caster)).then(|| self.channel.who.reference());
        let whom = quick.target.or(themselves);
        let is_new = whom.is_some_and(|whom| self.scene.has_magic(whom, magic) == Some(false));
        let release = Release { object: quick.object, is_loaded: quick.is_loaded, ..Release::default() };
        let begins = is_new && self.hit_targets(release).is_some();
        if !begins {
            self.interrupt(false);
        }
        begins
    }

    /// Sets what is cast, and how long it charges.
    fn choose(&mut self, magic: Option<FormId>) {
        self.channel.magic = magic;
        self.channel.progress = Progress::Idle;
        let Some(item) = magic.and_then(|magic| self.rules.item(magic)) else {
            (self.channel.next_hit, self.channel.timer, self.channel.cost) = (0.0, 0.0, Channel::NO_COST);
            return;
        };
        let seconds = item.charge_seconds();
        let both_hands = &self.rules.tuning.dual_casting;
        self.channel.timer = if self.channel.with_both_hands { both_hands.charge_time(seconds) } else { seconds };
    }

    /// Asks the body of the caster to begin, if nothing keeps them from it. An object has none, and goes through all
    /// steps at once.
    fn request(&mut self) {
        let Who::Person(person, hand) = self.channel.who else { return self.charge() };
        if self.check(self.channel.magic, self.channel.with_both_hands).is_ok() {
            if !self.scene.want_to_cast(person, hand, true) {
                self.finish();
            }
        } else {
            self.act(Action::BreakOff);
            self.choose(None);
            self.clear_flags();
        }
    }

    /// The animation got to where the magic begins to charge.
    pub fn charge(&mut self) {
        let magic = self.channel.magic;
        self.channel.progress = Progress::Charging;
        let has_begun = match self.channel.who {
            Who::Person(..) => self.charge_with_body(),
            Who::Object { .. } => {
                self.be_ready();
                true
            }
        };
        // What takes no time may be over by now.
        if let Some(magic) = magic.filter(|_| has_begun) {
            self.sign_of(magic, Sign::Charges);
        }
    }

    fn charge_with_body(&mut self) -> bool {
        if self.channel.magic.is_none() {
            self.finish();
            return false;
        }
        self.channel.charged = 0.0;
        let acts = self.act(Action::Charge);
        if self.channel.timer <= 0.0 {
            (self.channel.next_hit, self.channel.timer) = (0.0, 0.0);
            self.be_ready();
        } else if !acts {
            self.interrupt(false);
        }
        acts
    }

    /// It is charged. Held magic is released at once.
    fn be_ready(&mut self) {
        self.channel.progress = Progress::Ready;
        self.get_ready();
        if self.channel.progress == Progress::Ready {
            self.sign(Sign::IsReady);
        }
    }

    fn get_ready(&mut self) {
        let Who::Person(..) = self.channel.who else { return self.start() };
        let Some(item) = self.channel.magic.and_then(|magic| self.rules.item(magic)) else {
            self.finish();
            return;
        };
        if item.casting() == Some(Casting::WhileHeld) || !self.act(Action::BeReady) {
            self.start();
        }
    }

    /// The caster lets go, so that the animation begins that releases it.
    pub fn start(&mut self) {
        self.channel.progress = Progress::Starting;
        let Some(item) = self.channel.magic.and_then(|magic| self.rules.item(magic)) else {
            self.finish();
            return;
        };
        if item.casting() == Some(Casting::WhileHeld) {
            self.channel.next_shot = 0.0;
        }
        let Who::Person(..) = self.channel.who else {
            self.release(None, true);
            return;
        };
        if self.check(self.channel.magic, self.channel.with_both_hands).is_ok() {
            if !self.act(Action::Release) {
                self.interrupt(true);
            }
        } else {
            self.act(Action::BreakOff);
            self.choose(None);
            self.clear_flags();
        }
    }

    /// The animation got to where the magic leaves the hand. Gives whether it did.
    pub fn release(&mut self, object: Option<FormId>, is_heard: bool) -> bool {
        let rules = self.rules;
        let Some(magic) = self.channel.magic else {
            self.finish();
            return false;
        };
        let Some(item) = rules.item(magic) else { return false };
        // Held magic comes back here for each of its hits.
        let is_first = self.channel.progress != Progress::Hitting;
        self.channel.progress = Progress::Releasing;
        let checked = self.check(Some(magic), self.channel.with_both_hands);
        let hits = match checked {
            Ok(strength) => self.hit_targets(Release { strength, object, ..Release::default() }),
            Err(_) => None,
        };
        let Some(hits) = hits else {
            self.sign_of(magic, Sign::Fails(checked.err().flatten()));
            self.interrupt(true);
            return false;
        };
        if is_first {
            self.was_cast(item, magic, hits);
            if is_heard {
                self.sign_of(magic, Sign::IsReleased);
            }
            self.channel.next_hit = self.channel.timer + rules.tuning.limits.hit_interval;
        }
        true
    }

    /// Magic has left the hand of somebody: they pay for it, and everybody gets to know.
    fn was_cast(&mut self, item: &MagicItem<'_>, magic: FormId, hits: u32) {
        let Who::Person(person, hand) = self.channel.who else { return };
        if matches!(item.kind(), Some(SpellKind::Power | SpellKind::LesserPower)) {
            self.scene.use_power(person, magic);
        }
        self.pay_for_release(item, (person, hand), hits);
        self.scene.reveal(person, hides_with(item));
        if item.kind() == Some(SpellKind::Scroll) {
            self.scene.use_up_scroll(person, hand, magic);
        }
        let caster = self.scene.id(person.into());
        self.scene.tell(Event::SpellCast { caster, spell: Link::new(magic) });
    }

    /// Lets time go by: it charges, or it is held and hits again and again.
    pub fn update(&mut self, seconds: f32) {
        let rules = self.rules;
        if let Who::Person(person, hand) = self.channel.who
            && let Some(item) = self.channel.magic.and_then(|magic| rules.item(magic))
        {
            self.learn_while_held(item, person, seconds);
            self.pay_over_time(item, (person, hand), seconds);
        }
        match self.channel.progress {
            Progress::Charging => {
                self.channel.timer -= seconds;
                if self.channel.timer <= 0.0 {
                    (self.channel.timer, self.channel.next_hit) = (0.0, 0.0);
                    self.be_ready();
                }
            }
            Progress::Hitting => self.hold(seconds),
            _ => {}
        }
    }

    fn learn_while_held(&mut self, item: &MagicItem<'_>, person: ActorKey, seconds: f32) {
        let is_held = item.casting() == Some(Casting::WhileHeld) && self.channel.progress == Progress::Hitting;
        if is_held
            && item.delivery() != Some(Delivery::Aimed)
            && let Some(lesson) = item.skill_use(&self.rules.tuning.costs, None)
            && !lesson.in_its_own_way
        {
            self.scene.learn(person, lesson.skill, lesson.amount * seconds, None);
        }
    }

    /// Held magic comes out of the hand, until it was held for too long.
    fn hold(&mut self, seconds: f32) {
        let Some((magic, item)) = self.channel.magic.and_then(|magic| Some((magic, self.rules.item(magic)?))) else {
            return;
        };
        self.channel.timer += seconds;
        if item.casting() != Some(Casting::WhileHeld) {
            return;
        }
        if item.delivery() == Some(Delivery::Aimed) {
            self.channel.next_shot -= seconds;
            if self.channel.next_shot <= 0.0 {
                self.channel.next_shot = self.launch(item);
                self.sign_of(magic, Sign::IsReleased);
            }
        }
        let longest = item.seconds_held();
        if longest > 0.0 && longest < self.channel.timer {
            self.interrupt(false);
        } else if self.channel.next_hit <= self.channel.timer {
            self.release(None, true);
            self.channel.next_hit = self.channel.timer + self.rules.tuning.limits.hit_interval;
        }
    }

    /// Breaks off what is cast. With `gives_back`, what was paid for charging comes back.
    pub fn interrupt(&mut self, gives_back: bool) {
        let Some(magic) = self.channel.magic else { return };
        self.break_off(magic, gives_back);
        self.sign_of(magic, Sign::IsOver);
        self.channel.progress = Progress::Interrupted;
        self.finish();
    }

    fn break_off(&mut self, magic: FormId, gives_back: bool) {
        let Who::Person(person, hand) = self.channel.who else { return };
        if let Some(item) = self.rules.item(magic).filter(|_| gives_back) {
            self.refund(item, (person, hand));
        }
        self.act(Action::BreakOff);
        self.clear_flags();
    }

    /// Nothing is cast any more.
    pub fn finish(&mut self) {
        if let Who::Person(person, hand) = self.channel.who {
            self.scene.want_to_cast(person, hand, false);
            self.channel.charged = 0.0;
        }
        let (who, next_shot) = (self.channel.who, self.channel.next_shot);
        *self.channel = Channel {
            next_shot,
            magnitude: self.channel.magnitude,
            charged: self.channel.charged,
            ..Channel::new(who)
        };
    }

    fn clear_flags(&mut self) {
        (self.channel.with_both_hands, self.channel.is_free) = (false, false);
    }

    /// Lets the body of the caster do something. Nothing is done for what is cast at once.
    fn act(&mut self, action: Action) -> bool {
        match self.channel.who {
            Who::Person(person, hand) if hand != Hand::Instant => self.scene.act(person, hand, action),
            _ => false,
        }
    }

    fn sign(&mut self, sign: Sign) {
        if let Some(magic) = self.channel.magic {
            self.sign_of(magic, sign);
        }
    }

    pub(super) fn sign_of(&mut self, magic: FormId, sign: Sign) {
        self.scene.sign(self.channel.who, magic, sign);
    }
}

/// What some magic hides its caster with, so that casting it does not make them seen again.
fn hides_with(item: &MagicItem<'_>) -> Option<Archetype> {
    [Archetype::Invisibility, Archetype::Etherealize].into_iter().find(|&archetype| item.has_archetype(archetype))
}
