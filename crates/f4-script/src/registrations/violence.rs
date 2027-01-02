//! Who wants to know of hits, effects of magic and radiation.

use f4_forms::FormId;

use super::{
    FORM, Listener, REFERENCE,
    filtered::Filtered,
    nature::{FilterKind, Nature, lets_through},
    object,
};
use crate::{Handle, Request, Value};

/// Something that is true or not, and what a filter wants of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wanted {
    /// It does not matter.
    #[default]
    Either,
    /// It has to be so.
    Yes,
    /// It must not be so.
    No,
}

impl Wanted {
    /// What a script wants with a number: a negative one means that it does not matter, and 0 that it must not be so.
    pub fn from_number(number: i32) -> Self {
        match number {
            ..0 => Self::Either,
            0 => Self::No,
            1.. => Self::Yes,
        }
    }

    fn fits(self, is_so: bool) -> bool {
        match self {
            Self::Either => true,
            Self::Yes => is_so,
            Self::No => !is_so,
        }
    }
}

/// Which hits a script wants to know of. What is nothing does not matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitFilter {
    /// Who does it: a reference, the base of one, a faction, a keyword, a list of these, or an alias.
    pub aggressor: Option<Handle>,
    /// With what: a weapon, spell or the like, a keyword, or a list of these.
    pub source: Option<FormId>,
    /// The projectile, a keyword, or a list of these.
    pub projectile: Option<FormId>,
    /// Whether it was a power attack.
    pub power: Wanted,
    /// Whether the aggressor was sneaking.
    pub sneak: Wanted,
    /// Whether it was done with the wrong end of a gun, or with a shield.
    pub bash: Wanted,
    /// Whether it was blocked.
    pub block: Wanted,
    /// Whether the script wants to know of hits for which all of this is true. Otherwise it wants all others.
    pub is_match_wanted: bool,
}

/// Somebody or something is hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit<'a> {
    /// Who.
    pub target: Handle,
    /// Who does it.
    pub aggressor: Option<FormId>,
    /// With what.
    pub source: Option<FormId>,
    /// The projectile.
    pub projectile: Option<FormId>,
    /// Whether it was a power attack.
    pub is_power: bool,
    /// Whether the aggressor was sneaking.
    pub is_sneak: bool,
    /// Whether it was done with the wrong end of a gun, or with a shield.
    pub is_bash: bool,
    /// Whether it was blocked.
    pub is_blocked: bool,
    /// The name of the material that is hit.
    pub material: &'a str,
}

impl HitFilter {
    fn fits(&self, hit: &Hit<'_>, nature: &impl Nature) -> bool {
        let is_source = |form, filter: Option<FormId>| filter.is_none_or(|filter| is_from(nature, form, filter));
        let is_match = self.power.fits(hit.is_power)
            && self.sneak.fits(hit.is_sneak)
            && self.bash.fits(hit.is_bash)
            && self.block.fits(hit.is_blocked)
            && is_by(nature, hit.aggressor, self.aggressor)
            && is_source(hit.source, self.source)
            && is_source(hit.projectile, self.projectile);
        is_match == self.is_match_wanted
    }
}

/// Whether a filter for forms lets one through. One that is gone lets through everything.
fn is_from(nature: &impl Nature, form: Option<FormId>, filter: FormId) -> bool {
    let Some(form) = form else { return nature.kind(filter).is_none() };
    lets_through(nature, filter, |filter, kind| {
        form == filter
            || match kind {
                FilterKind::Keyword => nature.has_keyword(form, filter),
                FilterKind::Faction => nature.is_member(form, filter),
                FilterKind::List | FilterKind::Component | FilterKind::Other => nature.is_made_from(form, filter),
            }
    })
}

/// Whether a filter lets somebody through. Nobody only gets through if there is no filter.
fn is_by(nature: &impl Nature, somebody: Option<FormId>, filter: Option<Handle>) -> bool {
    let Some(filter) = filter else { return true };
    let Some(somebody) = somebody else { return false };
    match filter {
        // A form that is gone is not found here, and lets through nobody.
        Handle::Form(filter) => nature.kind(filter).is_some() && is_from(nature, Some(somebody), filter),
        Handle::Alias { .. } => nature.fills(somebody, filter),
        Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => false,
    }
}

/// Scripts that are told once when something is hit, for each of their filters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits(Filtered<Handle, HitFilter>);

impl Hits {
    /// Tells a script once when a reference is hit, or what fills an alias, if the filter lets that through. This is
    /// `RegisterForHitEvent`.
    pub fn register(&mut self, listener: Listener, target: Handle, filter: HitFilter) {
        self.0.register(target, listener, filter);
    }

    /// Removes the filter that is just like this one. This is `UnregisterForHitEvent`.
    pub fn unregister(&mut self, listener: Listener, target: Handle, filter: &HitFilter) {
        self.0.unregister(&target, listener, filter);
    }

    /// Lets a script no longer know of hits of one target, or of any. This is `UnregisterForAllHitEvents`.
    pub fn unregister_all(&mut self, listener: Listener, target: Option<Handle>) {
        self.0.unregister_all(listener, target.as_ref());
    }

    /// Tells everybody of a hit who wants to know it. `aliases` are those that the target fills.
    pub fn tell(&mut self, hit: &Hit<'_>, aliases: &[Handle], nature: &impl Nature, requests: &mut Vec<Request>) {
        let thing = |form: Option<FormId>, class| object(form.map(Handle::Form), class);
        let arguments = vec![
            object(Some(hit.target), REFERENCE),
            thing(hit.aggressor, REFERENCE),
            thing(hit.source, FORM),
            thing(hit.projectile, "Projectile"),
            Value::Bool(hit.is_power),
            Value::Bool(hit.is_sneak),
            Value::Bool(hit.is_bash),
            Value::Bool(hit.is_blocked),
            Value::Text(hit.material.into()),
        ];
        for target in std::iter::once(&hit.target).chain(aliases) {
            let told = self.0.take(target, |filter| filter.fits(hit, nature));
            requests.extend(told.into_iter().map(|listener| listener.tell("OnHit", arguments.clone())));
        }
    }

    pub(super) fn forget_thing(&mut self, thing: Handle) {
        self.0.forget_thing(thing);
        self.0.retain_filters(|filter| filter.aggressor != Some(thing));
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        rename_all(self.0.filters_mut().map(|filter| &mut filter.aggressor), from, to);
        self.0.rename(from, to);
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.listeners_mut()
    }
}

/// Which effects of magic a script wants to know of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicEffectFilter {
    /// Who does it, as for [`HitFilter::aggressor`].
    pub caster: Option<Handle>,
    /// The effect, a keyword, or a list of these.
    pub effect: Option<FormId>,
    /// Whether the script wants to know of effects for which both are true. Otherwise it wants all others.
    pub is_match_wanted: bool,
}

/// Scripts that are told once when an effect of magic begins to work on something, for each of their filters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MagicEffects(Filtered<Handle, MagicEffectFilter>);

impl MagicEffects {
    /// Tells a script once when an effect begins to work on a reference, or on what fills an alias, if the filter lets
    /// that through. This is `RegisterForMagicEffectApplyEvent`.
    pub fn register(&mut self, listener: Listener, target: Handle, filter: MagicEffectFilter) {
        self.0.register(target, listener, filter);
    }

    /// Removes the filter that is just like this one. This is `UnregisterForMagicEffectApplyEvent`.
    pub fn unregister(&mut self, listener: Listener, target: Handle, filter: &MagicEffectFilter) {
        self.0.unregister(&target, listener, filter);
    }

    /// Lets a script no longer know of effects on one target, or on any. This is
    /// `UnregisterForAllMagicEffectApplyEvents`.
    pub fn unregister_all(&mut self, listener: Listener, target: Option<Handle>) {
        self.0.unregister_all(listener, target.as_ref());
    }

    /// Tells everybody of an effect who wants to know it. `aliases` are those that the target fills.
    pub fn tell(
        &mut self,
        target: Handle,
        caster: Option<FormId>,
        effect: Option<FormId>,
        aliases: &[Handle],
        nature: &impl Nature,
        requests: &mut Vec<Request>,
    ) {
        let thing = |form: Option<FormId>, class| object(form.map(Handle::Form), class);
        let arguments = vec![object(Some(target), REFERENCE), thing(caster, REFERENCE), thing(effect, "MagicEffect")];
        for target in std::iter::once(&target).chain(aliases) {
            let told = self.0.take(target, |filter| {
                let is_match = is_by(nature, caster, filter.caster)
                    && filter.effect.is_none_or(|filter| is_from(nature, effect, filter));
                is_match == filter.is_match_wanted
            });
            requests.extend(told.into_iter().map(|listener| listener.tell("OnMagicEffectApply", arguments.clone())));
        }
    }

    pub(super) fn forget_thing(&mut self, thing: Handle) {
        self.0.forget_thing(thing);
        self.0.retain_filters(|filter| filter.caster != Some(thing));
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        rename_all(self.0.filters_mut().map(|filter| &mut filter.caster), from, to);
        self.0.rename(from, to);
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.listeners_mut()
    }
}

/// Scripts that are told once when somebody is hurt by radiation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Radiation(Filtered<Handle, ()>);

impl Radiation {
    /// Tells a script once when an actor is hurt by radiation, or who fills an alias. This is
    /// `RegisterForRadiationDamageEvent`.
    pub fn register(&mut self, listener: Listener, target: Handle) {
        self.0.register(target, listener, ());
    }

    /// Lets a script no longer wait for that. This is `UnregisterForRadiationDamageEvent`.
    pub fn unregister(&mut self, listener: Listener, target: Handle) {
        self.0.unregister(&target, listener, &());
    }

    /// Lets a script no longer wait for anybody. This is `UnregisterForAllRadiationDamageEvents`.
    pub fn unregister_all(&mut self, listener: Listener) {
        self.0.unregister_all(listener, None);
    }

    /// Tells everybody who waits for it that somebody is hurt by radiation, and whether that one has eaten or drunk it.
    /// `aliases` are those that the target fills.
    pub fn tell(&mut self, target: Handle, is_ingested: bool, aliases: &[Handle], requests: &mut Vec<Request>) {
        let arguments = vec![object(Some(target), REFERENCE), Value::Bool(is_ingested)];
        for target in std::iter::once(&target).chain(aliases) {
            let told = self.0.take(target, |()| true);
            requests.extend(told.into_iter().map(|listener| listener.tell("OnRadiationDamage", arguments.clone())));
        }
    }

    pub(super) fn forget_thing(&mut self, thing: Handle) {
        self.0.forget_thing(thing);
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        self.0.rename(from, to);
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.listeners_mut()
    }
}

fn rename_all<'a>(things: impl Iterator<Item = &'a mut Option<Handle>>, from: Handle, to: Handle) {
    for thing in things.filter(|thing| **thing == Some(from)) {
        *thing = Some(to);
    }
}
