//! What a hit does to whom it hits, and who has to hear of it.
//!
//! [`Encounter::take`] goes through all of it in the order of the original: who is hit loses health and the condition of
//! limbs, staggers, twitches, bleeds and is pushed, limbs break, blocking costs action points, the player feels it, and
//! at the end they answer to who did it. Whatever is not decided here goes to [`Involved`] as a [`Deed`].

mod deeds;
mod flinch;
mod limbs;
mod restraint;

use std::f32::consts::TAU;

use f4_ai::{life::Protection, values::Known};
use f4_core::{
    formulas::{
        difficulty::{Difficulty, DifficultyFactors},
        hits::{BlockCost, Knockback},
    },
    maths,
    random::Random,
    settings::{Settings, Source as SettingSource, Value, settings},
};
use f4_formats::plugin::Tag;
use f4_forms::{Forms, body::BodyParts, equipment::WeaponKind, instance::MadeWeapon};
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::{
    deeds::{Cause, Deed, Involved, Question, Remark, Rumble, Stagger},
    flinch::Skeleton,
    restraint::{Restraint, RestraintRules, SlowFrame},
};
use super::{Hit, Marks};

/// The places where perks are asked about a hit that has landed.
mod places {
    use f4_ai::perks::Place;

    pub(super) const INCOMING_LIMB_DAMAGE: Place = Place(4);
    pub(super) const EXPLOSION_LIMB_DAMAGE: Place = Place(76);
    pub(super) const PUSH: Place = Place(104);
    pub(super) const LIMB_DAMAGE: Place = Place(115);
    pub(super) const RESTORED_BY_DAMAGE: Place = Place(116);
    pub(super) const BEHEADS: Place = Place(143);
}

/// Who is hit, as they are when it happens.
#[derive(Clone, Copy, Debug)]
pub struct Struck<'a> {
    /// Who it is.
    pub key: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
    /// Whether the game thinks for them at all. Nothing happens to others.
    pub is_processed: bool,
    /// Where they stand.
    pub place: Vec3,
    /// Where they look, in radians to the right of north.
    pub heading: f32,
    /// The parts of their body.
    pub body: Option<&'a BodyParts>,
    /// What keeps them from being killed.
    pub protection: Protection,
    /// Whether they are part of an animation that kills somebody. They do not react to anything else then.
    pub is_in_kill_move: bool,
    /// Whether they are part of an animation with others.
    pub is_in_shared_animation: bool,
    /// Whether they wear power armor, which takes the damage to limbs.
    pub is_in_power_armor: bool,
    /// Whether they sit in something in which they stay when they die.
    pub stays_seated: bool,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether living people of their kind can lose limbs: they do not have the keyword `NoLiveDismember`.
    pub can_lose_limbs_alive: bool,
    /// Whether they never talk.
    pub is_silent: bool,
    /// Whether they are greeting somebody.
    pub is_greeting: bool,
    /// How fast they are, compared to others of their race. Who cannot move is not pushed.
    pub speed_factor: f32,
    /// Whether nothing pushes their race.
    pub is_never_pushed: bool,
    /// Whether they ride something that flies.
    pub rides_flying: bool,
    /// Whether they can twitch: others see them from near, and the last time is long enough ago. The player does not.
    pub can_flinch: bool,
    /// How much the game holds back for them at the moment.
    pub slow_frame: SlowFrame,
}

/// Who did it, or who is to blame for a trap or an explosion.
#[derive(Clone, Copy, Debug)]
pub struct Opponent {
    /// Who it is.
    pub key: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
    /// Where they stand.
    pub place: Vec3,
    /// Whether they are part of an animation that kills somebody. Then the hit is that one.
    pub is_in_kill_move: bool,
    /// Whether nobody fights them, whatever they do.
    pub starts_no_fights: bool,
}

/// What came from the aggressor and hit, such as a projectile.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// What it is.
    pub kind: SourceKind<'a>,
    /// The type of the form that it was made from. For somebody from a leveled list, that list's form is asked first.
    pub form: Option<Tag>,
    /// Who is to blame for it.
    pub blamed: Option<Opponent>,
}

/// Kinds of sources.
#[derive(Clone, Copy, Debug)]
pub enum SourceKind<'a> {
    /// An explosion.
    Explosion {
        /// The limbs of who is hit that it reached.
        limbs: &'a [Option<u8>],
        /// Whether it is one of the list for mini nukes.
        is_nuke: bool,
        /// Whether it shakes the controller. See [`NO_VIBRATION`](f4_forms::explosion::Explosion::NO_VIBRATION).
        vibrates: bool,
    },
    /// Something that flies.
    Projectile,
    /// Anything else, such as a trap or a person.
    Other,
}

settings! {
    /// What comes with a hit besides its damage.
    pub struct TakenSettings {
        /// How likely the effect of critical hits comes with a deadly one that is none, in percent.
        critical_effect_chance: f32 = Game("fCritEffectOnDeathPercent", 10.0),
        /// Who loses more than this part of their health says something.
        remark_threshold: f32 = Game("fCombatSpeakHitThreshold", 0.1),
        /// How likely others say something, from 0 to 1.
        remark_chance: f32 = Game("fCombatSpeakHitChance", 0.35),
        /// How likely a shot makes others stagger and not only stumble, in percent.
        stagger_chance: i32 = Game("iStaggerAttackChance", 100),
        /// Whether the player always staggers, and never only stumbles.
        player_always_staggers: bool = Ini("bPlayerAlwaysStaggered:Combat", true),
        /// Whether there is no blood, and no effects of critical hits.
        has_no_gore: bool = Ini("bDisableAllGore:General", false),
        /// The highest speed with which a hit pushes somebody back.
        most_push: f32 = Game("fKnockbackForceMax", 512.0),
        /// For how many seconds.
        push_seconds: f32 = Game("fKnockbackTime", 1.0),
        /// For how many seconds nobody twitches again.
        flinch_seconds: f32 = Game("fHitReactionTimer", 0.2),
        /// How strongly the picture shows that the player was hit.
        pain: f32 = Game("fGetHitPainMult", 1.5),
        /// How long the controller shakes if the player is hit.
        struck_seconds: f32 = Game("fRumbleStruckTime", 0.3),
        /// How strongly.
        struck_strength: f32 = Game("fRumbleStruckStrength", 0.75),
        /// How long it shakes if somebody blocks.
        block_seconds: f32 = Game("fRumbleBlockTime", 0.3),
        /// How strongly.
        block_strength: f32 = Game("fRumbleBlockStrength", 0.5),
        /// How long it shakes if the player hits somebody.
        hit_seconds: f32 = Game("fRumbleHitTime", 0.3),
        /// How strongly.
        hit_strength: f32 = Game("fRumbleHitStrength", 0.5),
    }
}

/// The settings for what a hit does.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// What comes with it.
    pub taken: TakenSettings,
    /// How fast it pushes somebody back.
    pub knockback: Knockback,
    /// What blocking costs.
    pub block_cost: BlockCost,
    /// What the difficulty changes.
    pub difficulty: DifficultyFactors,
    /// When the game holds back.
    pub restraint: RestraintRules,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(SettingSource, &'static str, Value<'_>)) {
        self.taken.visit(visit);
        self.knockback.visit(visit);
        self.block_cost.visit(visit);
        self.difficulty.visit(visit);
        self.restraint.visit(visit);
    }
}

/// What goes on besides the hit.
#[derive(Clone, Copy, Debug)]
pub struct Circumstances {
    /// How hard the game is.
    pub difficulty: Difficulty,
    /// Whether V.A.T.S. is on.
    pub is_in_vats: bool,
    /// Whether a menu is open that stops the game.
    pub is_paused: bool,
    /// How fast time goes by: below 1 in slow motion.
    pub time_factor: f32,
}

/// A hit that lands, and everybody who has to do with it.
pub struct Encounter<'a, 'b, W> {
    /// The records.
    pub forms: &'a Forms,
    /// The settings.
    pub rules: &'b Rules,
    /// The hit.
    pub hit: &'b Hit<'a>,
    /// Who is hit.
    pub target: &'b Struck<'a>,
    /// Who did it.
    pub aggressor: Option<&'b Opponent>,
    /// What came from them.
    pub source: Option<&'b Source<'a>>,
    /// The fists of the aggressor, or the usual ones. They count where the hit names no weapon.
    pub fists: Option<&'b MadeWeapon<'a>>,
    /// What else goes on.
    pub circumstances: Circumstances,
    /// Who acts on it.
    pub world: &'b mut W,
    /// Where chance comes from.
    pub random: &'b mut Random,
}

impl<'a, W: Involved> Encounter<'a, '_, W> {
    /// Lets the hit land.
    pub fn take(&mut self) {
        if !self.target.is_processed {
            return;
        }
        self.world.act(Deed::Remember);
        self.world.act(Deed::Announce);
        self.show_direction();
        let mut says_something = false;
        if self.hit.health > 0.0 || self.hit.limb_damage != 0.0 {
            says_something = self.hurt();
        }
        if self.target.has_model {
            if self.hit.part_blocked > 0.0 {
                self.hold_off();
            } else {
                self.feel();
            }
            self.follow_up();
        }
        self.answer(says_something);
        self.give_back();
    }

    /// Takes health and limbs, and lets who is hit react to that. Returns whether they want to say something.
    fn hurt(&mut self) -> bool {
        let was_alive = !self.world.is_dead();
        let health = self.world.value(Known::Health.link());
        self.world.act(Deed::ShowHitPart);
        let by = self.blamed().map(|blamed| blamed.key);
        let dies = self.world.lose_health(self.hit.health, by)
            || self.aggressor.is_some_and(|aggressor| aggressor.is_in_kill_move)
            || self.world.is_about_to_die();
        let dies_now = dies && was_alive;
        if dies_now {
            self.count_nuke();
            self.kill_critically();
        }
        let in_explosion = matches!(self.source, Some(Source { kind: SourceKind::Explosion { .. }, .. }));
        self.world.act(Deed::SetFallsLimp(in_explosion && !self.target.stays_seated));
        let harm = self.harm_limbs(dies, dies_now);
        let mut says_something = false;
        if self.target.has_model {
            if !self.target.is_in_kill_move {
                if dies_now {
                    self.push_body();
                }
                if !dies {
                    says_something = self.wants_to_speak(health);
                    self.lose_balance();
                }
            }
            self.break_limbs(&harm, dies);
        }
        self.stagger_from_limb(&harm);
        says_something
    }

    /// Tells the graph from where the hit came.
    fn show_direction(&mut self) {
        let way = self.aggressor.map_or(Vec3::ZERO, |aggressor| aggressor.place - self.target.place);
        let turn = maths::heading(way).map_or(0.0, |heading| {
            let turn = (self.target.heading - heading) % TAU;
            (if turn < 0.0 { turn + TAU } else { turn }) / TAU
        });
        let quarter = ((turn * 4.0 + 0.5) as u8) % 4;
        self.world.act(Deed::SetDirection { turn, quarter });
    }

    /// Writes down that the player died from a mini nuke.
    fn count_nuke(&mut self) {
        let is_nuke = matches!(self.source, Some(Source { kind: SourceKind::Explosion { is_nuke: true, .. }, .. }));
        if self.target.is_player && is_nuke {
            self.world.act(Deed::CountNukeDeath);
        }
    }

    /// Lets the effect of a critical hit come with a deadly one, sometimes also if it was none, and fills the weapon up.
    fn kill_critically(&mut self) {
        let hit = self.hit;
        let strikes_with_gun =
            hit.weapon.is_some_and(|weapon| weapon.form.data.stats.kind == Some(WeaponKind::Gun)) && hit.ammo.is_none();
        if self.target.protection.holds(false) || strikes_with_gun {
            return;
        }
        let rules = &self.rules.taken;
        let of_hit = hit.critical_effect.filter(|_| hit.is(Marks::CRITICAL));
        let spell = of_hit.or_else(|| {
            let weapon = hit.weapon?;
            (self.random.between(0.0, 100.0) <= rules.critical_effect_chance)
                .then_some(weapon.critical_effect)
                .flatten()
        });
        let caster = self.aggressor.map_or(self.target.key, |aggressor| aggressor.key);
        if let Some(spell) = spell.filter(|_| !rules.has_no_gore) {
            self.world.act(Deed::CastCritical { spell, caster });
        }
        // The original looks at the weapon of who is hit, and not at the one that killed them.
        if self.aggressor.is_some()
            && let Some(enchantment) = self.world.weapon_enchantment(hit.equip_index)
        {
            self.world.act(Deed::Recharge { equip_index: hit.equip_index, enchantment });
        }
    }

    fn push_body(&mut self) {
        let can_die = !self.target.protection.holds(false)
            && self.world.can_be_killed(self.aggressor.map(|aggressor| aggressor.key));
        if can_die && self.target.speed_factor > 0.0 && self.aggressor.is_some() {
            let later = self.world.is_about_to_die();
            self.world.act(Deed::PushBody { later });
        }
    }

    /// Whether who is hit wants to say something. Who had this much `health` always does if the hit took a large part
    /// of it.
    fn wants_to_speak(&mut self, health: f32) -> bool {
        let can_speak = !self.target.is_silent && !self.world.is_talking() && !self.target.is_greeting;
        let rules = &self.rules.taken;
        can_speak && (self.hit.health / health > rules.remark_threshold || self.random.unit() <= rules.remark_chance)
    }

    /// Lets who is hit recoil, stagger or stumble.
    fn lose_balance(&mut self) {
        if self.world.is_knocked_out() || self.world.lies_crippled() {
            return;
        }
        let hit = self.hit;
        if hit.is(Marks::TIMED_BASH) {
            self.world.act(Deed::Recoil { who: self.target.key, is_large: true });
        } else if hit.stagger > 0 || self.is_by_player() {
            let rules = &self.rules.taken;
            let is_shot = hit.weapon.is_some_and(|weapon| !is_blow_of(weapon));
            let staggers = self.target.is_player && rules.player_always_staggers
                || hit.is(Marks::BASH | Marks::BLOCKED)
                || is_shot
                || self.random.below(u32::MAX) % 100 < rules.stagger_chance.cast_unsigned();
            let why = if staggers && hit.stagger > 0 { Stagger::Blow } else { Stagger::Stumble };
            self.world.act(Deed::Stagger { strength: hit.stagger, why });
        }
    }

    /// What blocking costs, and how the player feels it.
    fn hold_off(&mut self) {
        self.world.act(Deed::Block);
        self.world.act(Deed::Say(Remark::Blocked));
        if let Some(aggressor) = self.aggressor
            && self.source.is_none()
            && !self.hit.is(Marks::BASH)
            && !self.world.is_dead()
        {
            self.world.act(Deed::Recoil { who: aggressor.key, is_large: false });
        }
        let points = Known::ActionPoints.link();
        if self.world.value(points) > 0.0 {
            let hit = self.hit;
            let cost = self.rules.block_cost.action_points(hit.total, hit.part_blocked, hit.stagger);
            if cost > 0.0 {
                self.world.act(Deed::ChangeValue { value: points, amount: -cost, by: None });
            }
        }
        let rules = &self.rules.taken;
        if self.target.is_player && !self.circumstances.is_in_vats {
            self.world.act(Deed::ShowPain { strength: rules.pain, from: None });
        }
        if self.target.is_player || self.is_by_player() && self.source.is_none() {
            self.shake(Rumble::Block, rules.block_strength, rules.block_seconds);
        }
    }

    /// Lets who is hit be pushed, twitch and bleed, and the player feel it.
    fn feel(&mut self) {
        if !self.target.is_in_kill_move {
            self.push_back();
            self.flinch();
        }
        let mut restraint = self.rules.restraint.of(&self.target.slow_frame, self.world.is_dead());
        if self.is_by_player() {
            restraint -= Restraint::SEVERE;
        }
        let bleeds = !self.hit.is(Marks::BASH | Marks::TIMED_BASH) && self.hit.health > 0.0;
        if bleeds && !restraint.intersects(Restraint::NO_EFFECTS) {
            self.world.act(Deed::Bleed);
            if self.aggressor.is_some() {
                self.world.act(Deed::StainWeapon);
            }
        }
        self.let_player_feel();
    }

    fn push_back(&mut self) {
        let Struck { is_in_shared_animation, speed_factor, is_never_pushed, place, .. } = *self.target;
        let is_projectile = matches!(self.source, Some(Source { kind: SourceKind::Projectile, .. }));
        if is_in_shared_animation || speed_factor <= 0.0 || is_never_pushed || is_projectile {
            return;
        }
        let rules = self.rules;
        let push = self.hit.push;
        let speed = if push > 0.0 { push } else { rules.knockback.speed(super::whole(self.hit.total)) };
        let speed = if speed > rules.taken.most_push { rules.taken.most_push } else { speed };
        let speed = self.ask_target(places::PUSH, speed);
        let from = self.aggressor.map_or(self.hit.touch.place, |aggressor| aggressor.place);
        let velocity = maths::direction(place - from) * speed;
        self.world.act(Deed::PushBack { velocity, seconds: rules.taken.push_seconds });
    }

    fn let_player_feel(&mut self) {
        let vibrates = !matches!(self.source, Some(Source { kind: SourceKind::Explosion { vibrates: false, .. }, .. }));
        if !(self.target.is_player && vibrates || self.is_by_player() && self.source.is_none()) {
            return;
        }
        let rules = &self.rules.taken;
        let other = self.aggressor.filter(|aggressor| !aggressor.is_player && !self.circumstances.is_in_vats);
        if let Some(other) = other {
            self.world.act(Deed::ShowPain { strength: rules.pain, from: Some(other.key) });
            self.shake(Rumble::Hit, rules.struck_strength, rules.struck_seconds);
        } else {
            // In V.A.T.S., the controller shakes as long as it looks.
            let factor = if self.circumstances.is_in_vats { self.circumstances.time_factor } else { 1.0 };
            self.shake(Rumble::Hit, rules.hit_strength, rules.hit_seconds * factor);
        }
    }

    fn shake(&mut self, kind: Rumble, strength: f32, seconds: f32) {
        if !self.circumstances.is_paused {
            self.world.act(Deed::Shake { kind, strength, seconds });
        }
    }

    /// What the attack does besides.
    fn follow_up(&mut self) {
        let Some(aggressor) = self.aggressor else { return };
        if let Some(effect) = self.hit.effect.filter(|_| self.hit.part_blocked < 1.0) {
            self.world.act(Deed::CastEffect(effect));
        }
        let force = self.hit.attack.map_or(0.0, |attack| attack.knockdown);
        if !self.target.is_in_kill_move && force > 0.0 && !self.target.rides_flying {
            self.world.act(Deed::Throw { from: aggressor.place, force });
        }
    }

    /// Lets who is hit answer to who is to blame, and say something.
    fn answer(&mut self, says_something: bool) {
        let by = self.blamed().filter(|blamed| !blamed.starts_no_fights).map(|blamed| blamed.key);
        let begins_fight = self.world.be_attacked(by);
        // The attack may have begun a conversation.
        let can_speak = !self.target.is_silent && !self.world.is_talking();
        if begins_fight {
            self.world.act(Deed::NoteDamage { by, damage: self.hit.health });
        }
        if says_something && can_speak {
            self.world.act(Deed::Say(Remark::Hit(by)));
        }
    }

    /// Gives back what perks make of the damage.
    fn give_back(&mut self) {
        if self.hit.total > 0.0 {
            let part = self.ask_target(places::RESTORED_BY_DAMAGE, 0.0);
            if part > 0.0 {
                self.world.act(Deed::RestoreAttackCost(part * self.hit.total));
            }
        }
    }

    /// Who did it, or who is to blame for what did it.
    fn blamed(&self) -> Option<&Opponent> {
        self.aggressor.or_else(|| self.source?.blamed.as_ref())
    }

    fn is_by_player(&self) -> bool {
        self.aggressor.is_some_and(|aggressor| aggressor.is_player)
    }

    /// What the difficulty makes of damage. It counts if the player is one of the two.
    fn by_difficulty(&self, damage: f32) -> f32 {
        let to_player = self.target.is_player;
        if to_player || self.is_by_player() {
            self.rules.difficulty.damage(self.circumstances.difficulty, to_player) * damage
        } else {
            damage
        }
    }

    /// What the perks of who is hit make of a number.
    fn ask_target(&mut self, place: f4_ai::perks::Place, number: f32) -> f32 {
        let other = self.aggressor.map(|aggressor| aggressor.key);
        let weapon = self.hit.weapon.or(self.fists);
        self.world.ask_perks(&Question { place, whose: self.target.key, other, weapon }, number)
    }

    /// What the perks of the aggressor make of a number, if there is one.
    fn ask_aggressor(&mut self, place: f4_ai::perks::Place, number: f32) -> f32 {
        let Some(aggressor) = self.aggressor else { return number };
        let weapon = self.hit.weapon.or(self.fists);
        self.world.ask_perks(&Question { place, whose: aggressor.key, other: Some(self.target.key), weapon }, number)
    }
}

/// Whether the form of a weapon is for striking. What its parts make of it does not count.
fn is_blow_of(weapon: &MadeWeapon<'_>) -> bool {
    use WeaponKind::{Bow, Grenade, Gun, Mine, Staff};
    !matches!(weapon.form.data.stats.kind, Some(Bow | Staff | Gun | Grenade | Mine))
}
