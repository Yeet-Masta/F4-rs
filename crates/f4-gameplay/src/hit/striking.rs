//! From the swing of a weapon, or from something that flew and arrived, to the hit that lands.
//!
//! [`Attack::swing`] is the moment of a blow in which it can hit somebody: what it costs, whom it meets, and what
//! happens if it meets nobody. [`Attack::strike`] hits one person, by a blow or a shot. It asks for the [`Hit`], which a
//! [`Bout`](super::Bout) makes, and lets it land, which is up to [`taken`](super::taken). Then the spells of perks, the
//! magic of the weapon and the poison on it work.
//!
//! What others have to do goes to [`Fighting`] as [`Deed`]s, in the order of the original.

mod cost;
mod spread;

use f4_ai::perks::Place;
use f4_core::settings::{Settings, Source, Value, settings};
use f4_forms::{
    Any, Forms, Link,
    actor_value::ActorValue,
    equipment::WeaponKind,
    instance::MadeWeapon,
    magic::{Casting, Delivery, Enchantment, Ingestible},
    person,
};
use f4_world::ReferenceKey;

pub use self::{cost::AttackCost, spread::spreads};
use super::{Hit, Marks, whole};
use crate::magic::MagicItem;

/// The places where perks are asked about an attack.
mod places {
    use f4_ai::perks::Place;

    pub(super) const POWER_ATTACK_COST: Place = Place(27);
    pub(super) const SWEEPS: Place = Place(50);
    pub(super) const RICOCHET_CHARGE: Place = Place(89);
}

/// What an attack of an animation does, as bits of its [flags](person::Attack::flags).
mod flag {
    /// It is a blow with a gun or a shield.
    pub const BASH: u32 = 1 << 1;
    /// It is a strong one.
    pub const POWER: u32 = 1 << 2;
}

settings! {
    /// What comes with attacks.
    pub struct StrikingSettings {
        /// How much wider a blow is that hits everybody around.
        sweep_factor: f32 = Game("fMeleeSweepViewAngleMult", 2.0),
        /// How much of a fusion core a blow in power armor uses up.
        power_per_blow: f32 = Game("fPowerArmorPowerDrainPerMeleeAttack", 5.0),
        /// How much fills the meter for critical hits.
        full_meter: f32 = Game("fVATSCriticalChargeLimit", 100.0),
    }
}

/// The settings for attacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// What comes with them.
    pub striking: StrikingSettings,
    /// What they cost.
    pub cost: AttackCost,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.striking.visit(visit);
        self.cost.visit(visit);
    }
}

/// Who attacks, as they are at the moment.
#[derive(Clone, Copy, Debug)]
pub struct Striker<'a> {
    /// Who it is.
    pub key: ReferenceKey,
    /// Whether that is the player.
    pub is_player: bool,
    /// Whether the game thinks for them at all.
    pub is_processed: bool,
    /// The attack that they make.
    pub attack: Option<person::Attack>,
    /// What they attack with.
    pub weapon: Option<&'a MadeWeapon<'a>>,
    /// In which of the hands and places it is.
    pub equip_index: u32,
    /// Their fists, or what they have instead.
    pub fists: &'a MadeWeapon<'a>,
    /// The value that attacks cost.
    pub cost: Link<ActorValue>,
    /// Whether they are in the middle of a blow with a gun or a shield.
    pub is_bashing: bool,
    /// Whether nothing can hurt them. Their attacks cost nothing then.
    pub is_invulnerable: bool,
    /// Whether they wear power armor.
    pub is_in_power_armor: bool,
    /// Whether they are part of an animation that kills somebody. It has its own effects.
    pub is_in_kill_move: bool,
    /// Whether they are part of an animation with others.
    pub is_in_shared_animation: bool,
    /// Whom they fight.
    pub combat_target: Option<ReferenceKey>,
    /// What V.A.T.S. has to do with it.
    pub vats: Vats,
    /// Who hits whom in what V.A.T.S. shows now.
    pub command: Option<[ReferenceKey; 2]>,
}

/// What V.A.T.S. has to do with an attack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vats {
    /// It is off.
    #[default]
    Off,
    /// It is on, and they are not the one who attacks in it.
    OfOthers,
    /// It is on, and they attack in it: this person, if it is one.
    Theirs(Option<ReferenceKey>),
}

/// Somebody who can be hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Goal {
    /// Whether nothing touches them.
    pub is_ghost: bool,
    /// Whether they are turned off or deleted.
    pub is_gone: bool,
    /// Whether they are a child.
    pub is_child: bool,
}

/// What flew, if it is a shot that hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missile {
    /// Whether it never hurts.
    pub is_harmless: bool,
    /// Whether it hurts only if who shot it is in a fight.
    pub needs_fight: bool,
}

/// Magic on a weapon that needs some of its charge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    /// The value of the one who attacks that has the charge.
    pub value: Link<ActorValue>,
    /// What using it costs. Only whole points count.
    pub cost: f32,
}

/// Everybody who has to do with an attack. Questions are about who attacks unless they say something else.
pub trait Fighting<'a> {
    /// Does one thing.
    fn act(&mut self, deed: Deed<'_>);

    /// A value now.
    fn value(&self, value: Link<ActorValue>) -> f32;

    /// How much of a value comes back in a second.
    fn recovery(&self, value: Link<ActorValue>) -> f32;

    /// What their perks make of a number. `target` and `weapon` are for the places that look at them.
    fn ask_perks(
        &mut self,
        place: Place,
        target: Option<ReferenceKey>,
        weapon: Option<&MadeWeapon<'_>>,
        number: f32,
    ) -> f32;

    /// The spell that their perks let work on whom they hit: for bashes (`Apply Bashing Spell`), or else for all other
    /// hits (`Apply Combat Hit Spell`), which also look at the weapon.
    fn perk_spell(&mut self, is_bash: bool, target: ReferenceKey, weapon: &MadeWeapon<'_>) -> Option<Link<Any>>;

    /// How somebody is who may be hit.
    fn goal(&self, who: ReferenceKey) -> Goal;

    /// Whether they are in a fight, be it only to look for somebody.
    fn is_in_combat(&self) -> bool;

    /// Whether they are in a [fight that goes on](f4_ai::combat::actor::status::is_in_active_combat).
    fn is_in_fight(&self) -> bool;

    /// Whether they fight this one.
    fn fights(&self, who: ReferenceKey) -> bool;

    /// Whether the group that somebody fights with fights the player.
    fn is_group_after_player(&self, who: ReferenceKey) -> bool;

    /// Whom a script wants them to attack, if it does.
    fn forced_target(&self) -> Option<Forced>;

    /// Who is in an animation with them.
    fn partner(&self) -> Option<ReferenceKey>;

    /// Who stands where they strike. See [`facing`](f4_ai::combat::questions::strikes::StrikeSettings::facing).
    fn faced(&self) -> Option<ReferenceKey>;

    /// Whether somebody blocks, and looks so that they can hold a blow of this one off.
    fn holds_off(&self, who: ReferenceKey) -> bool;

    /// Looks what is in front of them, and hits it if it is a thing. Returns somebody who is there.
    fn strike_ahead(&mut self) -> Option<ReferenceKey>;

    /// All who are close to the player, and whether the blow reaches them if it is so many times as wide as usual.
    fn swept(&self, width: f32) -> Vec<ReferenceKey>;

    /// Works out the hit on somebody, of a blow or a shot. `is_commanded` says whether it is the one that V.A.T.S. shows
    /// now, whose command counts then.
    fn hit(&mut self, target: ReferenceKey, missile: Option<Missile>, is_commanded: bool) -> Hit<'a>;

    /// The magic of this very weapon among their things, and the poison on it, of which one dose is used up.
    fn use_up(&mut self) -> (Option<Link<Enchantment>>, Option<Link<Ingestible>>);

    /// What magic on the weapon needs. Nothing if it is free.
    fn charge_for(&self, enchantment: Link<Enchantment>) -> Option<Charge>;
}

/// Whom a script wants somebody to attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forced {
    /// A person.
    Person(ReferenceKey),
    /// A thing, which no blow is meant for.
    Thing,
}

/// One thing that somebody has to do for an attack. It is about who attacks unless it says something else.
#[derive(Clone, Copy, Debug)]
pub enum Deed<'a> {
    // What it costs.
    /// Rest before the next strong attack.
    RestFromPowerAttack,
    /// Lose so much of the value that attacks cost.
    Pay(f32),
    /// Let that value not come back for so many seconds.
    DelayRecovery(f32),
    /// Stop sprinting, aiming through a scope and striking, as nothing of it is left.
    BeExhausted,
    /// Let the meter flash that shows it to the player.
    FlashMeter,
    /// Use up so much of the fusion core.
    DrainCore(f32),

    // The attack.
    /// Be heard: as loud as the weapon is, or as they are themselves without one.
    MakeNoise,
    /// Begin the attack: be striking, or bashing.
    Begin {
        /// Whether it is a bash.
        is_bash: bool,
    },
    /// Let others know that they are threatened by it.
    Threaten,
    /// Remember where the weapon is now, to see later how it moves.
    KeepWeaponPosition,
    /// Let this one get ready for the blow, as they block.
    LetExpect(ReferenceKey),
    /// Show that the blow hit nobody.
    Miss,
    /// Tell who leads their fight whom they struck, if they did.
    NoteBlow(Option<ReferenceKey>),
    /// Tell all who wait for it that the weapon was used.
    AnnounceUse,

    // The hit.
    /// Show and let hear what happens where it hit.
    ShowImpact(&'a Hit<'a>),
    /// Let it [land](super::taken) on this one.
    Land {
        /// Who is hit.
        target: ReferenceKey,
        /// The hit.
        hit: &'a Hit<'a>,
    },
    /// Lose so much health, as the hit came back from this one.
    SufferReflection {
        /// How much.
        damage: f32,
        /// From whom.
        from: ReferenceKey,
    },
    /// Let the player fight this one.
    BeginPlayersFight(ReferenceKey),
    /// Fill the meter for critical hits at least up to here.
    FillCriticalMeter(f32),
    /// Count a shot of the player that hit after it was thrown back.
    CountRicochet,
    /// Let the picture shake from the blow with the gun.
    ShowGunButt,

    // Magic.
    /// Cast a spell on somebody, from the weapon.
    Cast {
        /// The spell, the poison or the magic of the weapon.
        magic: Link<Any>,
        /// On whom.
        target: ReferenceKey,
    },
    /// Cast what the attack does besides on nobody. See [`spreads`].
    CastEffect(Link<Any>),
    /// Tell the player that the weapon has no charge left.
    SayNoCharge,
    /// End magic that attacking ends, such as being invisible.
    EndAlteredStates,
}

/// An attack, and everybody who has to do with it.
pub struct Attack<'a, 'b, W> {
    /// The records.
    pub forms: &'a Forms,
    /// The settings.
    pub rules: &'b Rules,
    /// Who attacks.
    pub striker: &'b Striker<'a>,
    /// Who acts on it.
    pub world: &'b mut W,
}

impl<'a, W: Fighting<'a>> Attack<'a, '_, W> {
    /// Begins a blow.
    pub fn begin(&mut self) {
        let is_bash = self.striker.attack.is_some_and(|attack| attack.flags & flag::BASH != 0);
        self.world.act(Deed::Begin { is_bash });
        self.world.act(Deed::Threaten);
    }

    /// Lets who is about to be hit get ready for it.
    pub fn announce(&mut self) {
        if self.striker.is_processed {
            self.world.act(Deed::KeepWeaponPosition);
        }
        if let Some(target) = self.find_target().filter(|target| self.world.holds_off(*target)) {
            self.world.act(Deed::LetExpect(target));
        }
    }

    /// The moment in which a blow can hit. If it `connects`, it looks for somebody: some animations only want to be
    /// paid for here.
    pub fn swing(&mut self, connects: bool) {
        if !self.striker.is_processed {
            return;
        }
        if let Some(attack) = self.striker.attack.filter(|_| !self.striker.is_invulnerable) {
            self.pay(&attack);
        }
        self.world.act(Deed::MakeNoise);
        if !connects {
            return;
        }
        let target = self.meet();
        if self.world.ask_perks(places::SWEEPS, None, self.striker.weapon, 0.0) != 0.0 {
            self.sweep(target);
        }
        if let Some(target) = target {
            self.strike(target, None);
            self.world.act(Deed::EndAlteredStates);
        } else {
            self.world.act(Deed::Miss);
            if let Some(effect) = self.striker.attack.and_then(|attack| attack.spell) {
                self.world.act(Deed::CastEffect(effect));
            }
        }
        self.world.act(Deed::NoteBlow(target));
        self.world.act(Deed::AnnounceUse);
    }

    /// Pays for an attack. Whoever has nothing left after that has to rest.
    fn pay(&mut self, attack: &person::Attack) {
        if attack.flags & flag::POWER != 0 {
            self.world.act(Deed::RestFromPowerAttack);
        }
        let price = self.price(attack);
        if price > 0.0 {
            let value = self.striker.cost;
            let before = self.world.value(value);
            self.world.act(Deed::Pay(price));
            let is_some_left = self.world.value(value) > 0.0;
            if !is_some_left {
                self.world.act(Deed::DelayRecovery((price - before) / self.world.recovery(value)));
                self.world.act(Deed::BeExhausted);
                if self.striker.is_player {
                    self.world.act(Deed::FlashMeter);
                }
            }
        } else if self.striker.is_player && self.striker.is_in_power_armor {
            self.world.act(Deed::DrainCore(self.rules.striking.power_per_blow));
        }
    }

    /// What an attack costs.
    pub fn price(&mut self, attack: &person::Attack) -> f32 {
        let (is_bash, is_power) = (attack.flags & flag::BASH != 0, attack.flags & flag::POWER != 0);
        let mut price = self.rules.cost.of(is_bash, is_power, self.striker.weapon.map(|weapon| weapon.stats.weight));
        if is_power && !is_bash {
            let weapon = self.striker.weapon.unwrap_or(self.striker.fists);
            price = self.world.ask_perks(places::POWER_ATTACK_COST, None, Some(weapon), price);
        }
        price * attack.action_points_factor
    }

    /// Whom the blow meets. Things that it meets are hit here.
    fn meet(&mut self) -> Option<ReferenceKey> {
        let can_be_hit = |world: &W, who: &ReferenceKey| !world.goal(*who).is_ghost;
        let meant = match self.striker.vats {
            Vats::Off => self.find_target(),
            Vats::OfOthers | Vats::Theirs(None) => None,
            Vats::Theirs(target) => target,
        };
        let target = meant.filter(|who| can_be_hit(self.world, who)).or_else(|| {
            // Others do not hit whom they did not mean to.
            let ahead = self.world.strike_ahead();
            ahead.filter(|who| self.striker.is_player || self.striker.combat_target == Some(*who))
        });
        target.filter(|who| can_be_hit(self.world, who) && *who != self.striker.key)
    }

    /// Whom a blow is meant for.
    fn find_target(&self) -> Option<ReferenceKey> {
        let forced = self.world.forced_target().filter(|_| !self.world.is_in_combat());
        let meant = match forced {
            Some(Forced::Person(target)) => Some(target),
            Some(Forced::Thing) => None,
            None => self.world.partner(),
        };
        meant.or_else(|| self.world.faced())
    }

    /// Hits everybody around but `target`, who is hit after them. Who attacks is no exception in the original, if they
    /// are among those near the player: whether a blow reaches the one who strikes is up to the one who answers that.
    fn sweep(&mut self, target: Option<ReferenceKey>) {
        for who in self.world.swept(self.rules.striking.sweep_factor) {
            if Some(who) != target {
                self.strike(who, None);
            }
        }
    }

    /// Hits somebody with the weapon, or with something that came from it.
    pub fn strike(&mut self, target: ReferenceKey, missile: Option<Missile>) {
        let goal = self.world.goal(target);
        if goal.is_ghost || goal.is_gone || !self.striker.is_processed {
            return;
        }
        let is_commanded = self.striker.command == Some([self.striker.key, target]);
        let mut hit = self.world.hit(target, missile, is_commanded);
        let hurts = |missile: Missile| !missile.is_harmless && (!missile.needs_fight || self.world.is_in_fight());
        if !missile.is_none_or(hurts) {
            hit.take_damage_away();
        }
        let Striker { is_player, weapon, fists, .. } = *self.striker;
        if is_player && hit.is(Marks::RICOCHET) && !goal.is_child && hit.health > 0.0 {
            self.hit_by_ricochet(target);
        }
        if !self.striker.is_in_kill_move {
            self.world.act(Deed::ShowImpact(&hit));
        }
        // Who is in a fight does not hurt others by chance.
        if !is_player && self.world.is_in_fight() && !self.world.fights(target) {
            return;
        }
        self.world.act(Deed::Land { target, hit: &hit });
        if hit.reflected > 0.0 {
            self.world.act(Deed::SufferReflection { damage: hit.reflected, from: target });
        }
        if is_player && self.world.is_group_after_player(target) {
            self.world.act(Deed::BeginPlayersFight(target));
        }
        let weapon = weapon.unwrap_or(fists);
        if let Some(magic) = self.world.perk_spell(self.striker.is_bashing, target, weapon) {
            self.world.act(Deed::Cast { magic, target });
        }
        if missile.is_some() {
            return;
        }
        if weapon.form.data.stats.kind != Some(WeaponKind::Gun) {
            self.use_magic(target, weapon);
        } else if is_player && !self.striker.is_in_shared_animation {
            self.world.act(Deed::ShowGunButt);
        }
    }

    fn hit_by_ricochet(&mut self, target: ReferenceKey) {
        let part = self.world.ask_perks(places::RICOCHET_CHARGE, Some(target), None, 0.0);
        if part != 0.0 {
            self.world.act(Deed::FillCriticalMeter(part * self.rules.striking.full_meter));
        }
        self.world.act(Deed::CountRicochet);
    }

    /// Lets all magic work that is on the weapon, and the poison.
    fn use_magic(&mut self, target: ReferenceKey, weapon: &MadeWeapon<'_>) {
        let (own, poison) = self.world.use_up();
        if let Some(own) = own {
            self.cast(own, target);
        }
        if let Some(poison) = poison {
            self.world.act(Deed::Cast { magic: Link::new(poison.id), target });
        }
        let of_form = weapon.form.data.equipment.enchantment;
        for enchantment in weapon.additions.enchantments.iter().copied().chain(of_form) {
            self.cast(enchantment, target);
        }
    }

    /// Lets magic of the weapon work that needs a touch, if there is enough charge.
    fn cast(&mut self, enchantment: Link<Enchantment>, target: ReferenceKey) {
        let Some(form) = self.forms.get(enchantment) else { return };
        let magic = MagicItem::new(&form.data, self.forms);
        if magic.casting() != Some(Casting::OnceStarted) || magic.delivery() != Some(Delivery::Touched) {
            return;
        }
        let is_enough = self.world.charge_for(enchantment).is_none_or(|charge| {
            let cost = whole(charge.cost) as f32;
            let cost = if charge.cost - cost < 0.0 { cost - 1.0 } else { cost };
            self.world.value(charge.value) >= cost
        });
        if is_enough {
            self.world.act(Deed::Cast { magic: Link::new(enchantment.id), target });
        } else if self.striker.is_player {
            self.world.act(Deed::SayNoCharge);
        }
    }
}
