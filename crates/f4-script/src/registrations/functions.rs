//! Functions of `ScriptObject` and `Utility` with which scripts ask for something that comes later.
//!
//! They only look whether what a script wants can be, and say in the log if not. Left out are those that need more: the
//! machine itself has those for events of other scripts, and statistics those for their numbers. `UnregisterForAllEvents`
//! has to end all of them together.

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;

use super::{
    Distances, HitFilter, Listener, MagicEffectFilter, Nodes, Registrations, Side, Sight, Wanted, audience::Crowd,
};
use crate::{
    Call, Class, Handle, Natives, Object, Request, Scripted, Surroundings, Waiting, native::Severity, timers::Moment,
};

/// What these functions need of the game.
pub trait Host: Surroundings {
    /// What scripts have asked for, and the list of what the machine has to do.
    fn registrations(&mut self) -> (&mut Registrations, &mut Vec<Request>);

    /// What time it is.
    fn now(&self) -> Moment;

    /// Whether there is a menu with this name.
    fn has_menu(&self, name: Name) -> bool;

    /// Whether a reference has animations now.
    fn has_animations(&self, reference: FormId) -> bool;

    /// Whether this is the reference of the player.
    fn is_player(&self, reference: Handle) -> bool;

    /// Whether a form can have references.
    fn has_references(&self, form: FormId) -> bool;

    /// Whether a form can be in an inventory.
    fn is_item(&self, form: FormId) -> bool;
}

macro_rules! classes {
    ($($(#[$doc:meta])* $name:ident = $class:literal;)*) => {
        $(
            $(#[$doc])*
            pub enum $name {}

            impl Class for $name {
                const NAME: &'static str = $class;
            }
        )*
    };
}

classes! {
    /// The class that all scripts extend.
    AnyScript = "ScriptObject";
    /// Functions that belong to nothing.
    Utility = "Utility";
    /// Everything that has a place in the world.
    Reference = "ObjectReference";
    /// Somebody.
    Person = "Actor";
    /// Everything that plugins have.
    AnyForm = "Form";
}

/// Adds the functions of both classes.
pub fn add_to<E: Host + 'static>(natives: &mut Natives<E>) {
    natives
        .class::<Utility>()
        .function("Wait", wait::<E>)
        .function("WaitMenuMode", wait_with_menus::<E>)
        .function("WaitGameTime", wait_in_world::<E>);

    macro_rules! at_once {
        ($($name:literal = $function:ident,)*) => {
            natives.class::<AnyScript>()$(.method($name, $function::<E>))*.immediate(&[$($name),*]);
        };
    }
    at_once! {
        "StartTimer" = start_timer,
        "StartTimerGameTime" = start_timer_in_world,
        "CancelTimer" = cancel_timer,
        "CancelTimerGameTime" = cancel_timer_in_world,
        "RegisterForDistanceLessThanEvent" = register_for_nearer,
        "RegisterForDistanceGreaterThanEvent" = register_for_farther,
        "UnregisterForDistanceEvents" = unregister_for_distance,
        "RegisterForDetectionLOSGain" = register_for_detection,
        "RegisterForDetectionLOSLost" = register_for_lost_detection,
        "RegisterForDirectLOSGain" = register_for_sight,
        "RegisterForDirectLOSLost" = register_for_lost_sight,
        "UnregisterForLOS" = unregister_for_sight,
        "RegisterForPlayerSleep" = register_for_sleep,
        "UnregisterForPlayerSleep" = unregister_for_sleep,
        "RegisterForPlayerWait" = register_for_wait,
        "UnregisterForPlayerWait" = unregister_for_wait,
        "RegisterForPlayerTeleport" = register_for_teleport,
        "UnregisterForPlayerTeleport" = unregister_for_teleport,
        "RegisterForHitEvent" = register_for_hit,
        "UnregisterForHitEvent" = unregister_for_hit,
        "UnregisterForAllHitEvents" = unregister_for_all_hits,
        "RegisterForMagicEffectApplyEvent" = register_for_magic_effect,
        "UnregisterForMagicEffectApplyEvent" = unregister_for_magic_effect,
        "UnregisterForAllMagicEffectApplyEvents" = unregister_for_all_magic_effects,
        "RegisterForRadiationDamageEvent" = register_for_radiation,
        "UnregisterForRadiationDamageEvent" = unregister_for_radiation,
        "UnregisterForAllRadiationDamageEvents" = unregister_for_all_radiation,
        "RegisterForMenuOpenCloseEvent" = register_for_menu,
        "UnregisterForMenuOpenCloseEvent" = unregister_for_menu,
        "UnregisterForAllMenuOpenCloseEvents" = unregister_for_all_menus,
        "RegisterForLooksMenuEvent" = register_for_looks,
        "UnregisterForLooksMenuEvent" = unregister_for_looks,
        "RegisterForTutorialEvent" = register_for_tutorial,
        "UnregisterForTutorialEvent" = unregister_for_tutorial,
        "RegisterForAnimationEvent" = register_for_animation,
        "UnregisterForAnimationEvent" = unregister_for_animation,
        "AddInventoryEventFilter" = add_item_filter,
        "RemoveInventoryEventFilter" = remove_item_filter,
        "RemoveAllInventoryEventFilters" = remove_all_item_filters,
    }
}

type Target = Option<Scripted>;
type Form = Option<Object<AnyForm>>;

fn handle(target: Target) -> Option<Handle> {
    target.and_then(|script| script.handle)
}

fn form_of<K>(object: Option<Object<K>>) -> Option<FormId> {
    match object?.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    }
}

/// The script that wants to be told something. If it is on nothing, the log says that it cannot be.
fn bound(call: &mut Call<'_>, script: Scripted, events: &str) -> Option<Listener> {
    let listener = Listener::new(script);
    if listener.is_none() {
        call.complain(Severity::Error, format!("Cannot register unbound script to receive {events} events"));
    }
    listener
}

/// Whether something is of one of these classes.
fn is_any(engine: &impl Surroundings, handle: Handle, classes: &[&str]) -> bool {
    classes.iter().any(|class| engine.is_kind(handle, Name::new(class)) == Some(true))
}

/// Says in the log what is wrong with a thing.
fn complain_about(call: &mut Call<'_>, engine: &impl Surroundings, handle: Option<Handle>, problem: &str) {
    call.complain(Severity::Error, format!("{}: {problem}.", engine.describe(handle)));
}

/// `Function Wait(float afSeconds) native global latent`
fn wait<E: Host>(call: &mut Call<'_>, engine: &mut E, seconds: f32) -> Option<Waiting<()>> {
    let (now, waiting) = (engine.now(), call.waiting());
    let (registrations, requests) = engine.registrations();
    registrations.timers.wait(waiting, seconds, now, requests);
    Some(waiting)
}

/// `Function WaitMenuMode(float afSeconds) native global latent`
fn wait_with_menus<E: Host>(call: &mut Call<'_>, engine: &mut E, seconds: f32) -> Option<Waiting<()>> {
    let (now, waiting) = (engine.now(), call.waiting());
    let (registrations, requests) = engine.registrations();
    registrations.timers.wait_with_menus(waiting, seconds, now, requests);
    Some(waiting)
}

/// `Function WaitGameTime(float afHours) native global latent`
fn wait_in_world<E: Host>(call: &mut Call<'_>, engine: &mut E, hours: f32) -> Option<Waiting<()>> {
    let (now, waiting) = (engine.now(), call.waiting());
    let (registrations, requests) = engine.registrations();
    registrations.timers.wait_in_world(waiting, hours, now, requests);
    Some(waiting)
}

/// The script that starts a timer.
fn with_timer(call: &mut Call<'_>, script: Scripted) -> Option<Listener> {
    let listener = Listener::new(script);
    if listener.is_none() {
        call.complain(Severity::Error, "Unbound scripts cannot start timers");
    }
    listener
}

/// `Function StartTimer(float afInterval, int aiTimerID = 0) native`
fn start_timer<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, seconds: f32, number: u32) {
    let now = engine.now();
    if let Some(listener) = with_timer(call, script) {
        engine.registrations().0.timers.start(listener, number, seconds, now);
    }
}

/// `Function StartTimerGameTime(float afInterval, int aiTimerID = 0) native`, in hours.
fn start_timer_in_world<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, hours: f32, number: u32) {
    let now = engine.now();
    if let Some(listener) = with_timer(call, script) {
        engine.registrations().0.timers.start_in_world(listener, number, hours, now);
    }
}

/// `Function CancelTimer(int aiTimerID = 0) native`
fn cancel_timer<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, number: u32) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.timers.cancel(listener, number);
    }
}

/// `Function CancelTimerGameTime(int aiTimerID = 0) native`
fn cancel_timer_in_world<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, number: u32) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.timers.cancel_in_world(listener, number);
    }
}

fn register_for_distance<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    things: [Target; 2],
    distance: f32,
    side: Side,
) {
    let events = match side {
        Side::Nearer => "distance",
        // So it is in the original, which must have copied this from another function.
        Side::Farther => "animation",
    };
    let Some(listener) = bound(call, script, events) else { return };
    let mut found = Vec::new();
    for thing in things.map(handle) {
        match thing.filter(|&thing| is_any(engine, thing, &["ObjectReference", "ReferenceAlias"])) {
            Some(thing) => found.push(thing),
            None => return complain_about(call, engine, thing, "is not a valid object to check distance with"),
        }
    }
    let &[one, other] = &found[..] else { return };
    if distance >= 0.0 {
        let distances: &mut Distances = &mut engine.registrations().0.distances;
        distances.register(listener, [one, other], side, distance);
    } else {
        let side = match side {
            Side::Nearer => "less",
            Side::Farther => "greater",
        };
        let problem = format!("Cannot register for a distance {side} than event with a negative distance");
        call.complain(Severity::Error, problem);
    }
}

/// `Function RegisterForDistanceLessThanEvent(ScriptObject akObj1, ScriptObject akObj2, float afDistance) native`
fn register_for_nearer<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    one: Target,
    other: Target,
    distance: f32,
) {
    register_for_distance(call, engine, script, [one, other], distance, Side::Nearer);
}

/// `Function RegisterForDistanceGreaterThanEvent(ScriptObject akObj1, ScriptObject akObj2, float afDistance) native`
fn register_for_farther<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    one: Target,
    other: Target,
    distance: f32,
) {
    register_for_distance(call, engine, script, [one, other], distance, Side::Farther);
}

/// `Function UnregisterForDistanceEvents(ScriptObject akObj1, ScriptObject akObj2) native`
fn unregister_for_distance<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, one: Target, other: Target) {
    let problem = match (handle(one), handle(other)) {
        (Some(one), Some(other)) => {
            if let Some(listener) = Listener::new(script) {
                engine.registrations().0.distances.unregister(listener, [one, other]);
            }
            return;
        }
        (None, _) => "Cannot unregister for distance events from a None source",
        (_, None) => "Cannot unregister for distance events for a None target",
    };
    call.complain(Severity::Error, problem);
}

type Seen = Option<Object<Reference>>;

fn register_detection<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    viewer: Option<Object<Person>>,
    target: Seen,
    sight: Sight,
) {
    let Some(listener) = bound(call, script, "LOS") else { return };
    let problem = match (viewer, target) {
        (None, _) => "Cannot check for detection LOS from a None actor",
        (_, None) => "Cannot check for detection LOS with a None target",
        (Some(Object { handle: viewer, .. }), Some(Object { handle: target, .. })) => {
            if is_any(engine, target, &["Actor"]) || engine.is_player(viewer) {
                engine.registrations().0.sights.register(listener, viewer, target, sight, None);
                return;
            }
            "Non-player actors cannot request detection-based LOS to a non-actor"
        }
    };
    call.complain(Severity::Error, problem);
}

/// `Function RegisterForDetectionLOSGain(Actor akViewer, ObjectReference akTarget) native`
fn register_for_detection<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    viewer: Option<Object<Person>>,
    target: Seen,
) {
    register_detection(call, engine, script, viewer, target, Sight::Gained);
}

/// `Function RegisterForDetectionLOSLost(Actor akViewer, ObjectReference akTarget) native`
fn register_for_lost_detection<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    viewer: Option<Object<Person>>,
    target: Seen,
) {
    register_detection(call, engine, script, viewer, target, Sight::Lost);
}

fn register_sight<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    [viewer, target]: [Seen; 2],
    nodes: [&str; 2],
    sight: Sight,
) {
    let Some(listener) = bound(call, script, "LOS") else { return };
    let missing = match (viewer, target) {
        (Some(viewer), Some(target)) => {
            let [of_viewer, of_target] = nodes.map(Name::new);
            let nodes = Some(Nodes { viewer: of_viewer, target: of_target });
            engine.registrations().0.sights.register(listener, viewer.handle, target.handle, sight, nodes);
            return;
        }
        (None, _) => "source",
        (_, None) => "target",
    };
    let change = match sight {
        Sight::Gained => "gain",
        Sight::Lost => "lost",
    };
    call.complain(Severity::Error, format!("Cannot register for LOS {change} events with a None {missing}"));
}

/// `Function RegisterForDirectLOSGain(ObjectReference akViewer, ObjectReference akTarget, string asViewerNode = "",
/// string asTargetNode = "") native`
fn register_for_sight<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    viewer: Seen,
    target: Seen,
    of_viewer: Arc<str>,
    of_target: Arc<str>,
) {
    register_sight(call, engine, script, [viewer, target], [&of_viewer, &of_target], Sight::Gained);
}

/// `Function RegisterForDirectLOSLost(ObjectReference akViewer, ObjectReference akTarget, string asViewerNode = "",
/// string asTargetNode = "") native`
fn register_for_lost_sight<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    viewer: Seen,
    target: Seen,
    of_viewer: Arc<str>,
    of_target: Arc<str>,
) {
    register_sight(call, engine, script, [viewer, target], [&of_viewer, &of_target], Sight::Lost);
}

/// `Function UnregisterForLOS(ObjectReference akViewer, ObjectReference akTarget) native`
fn unregister_for_sight<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, viewer: Seen, target: Seen) {
    let problem = match (viewer, target) {
        (Some(viewer), Some(target)) => {
            if let Some(listener) = Listener::new(script) {
                engine.registrations().0.sights.unregister(listener, viewer.handle, target.handle);
            }
            return;
        }
        (None, _) => "Cannot unregister for a LOS event from a None actor",
        (_, None) => "Cannot unregister for a LOS event for a None target",
    };
    call.complain(Severity::Error, problem);
}

/// Lets a script know when the player does something.
fn join<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    events: &str,
    crowd: impl Fn(&mut Registrations) -> &mut Crowd,
) {
    if let Some(listener) = bound(call, script, events) {
        crowd(engine.registrations().0).register(listener);
    }
}

fn leave<E: Host>(engine: &mut E, script: Scripted, crowd: impl Fn(&mut Registrations) -> &mut Crowd) {
    if let Some(listener) = Listener::new(script) {
        crowd(engine.registrations().0).unregister(listener);
    }
}

/// `Function RegisterForPlayerSleep() native`
fn register_for_sleep<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted) {
    join(call, engine, script, "player sleep", |all| &mut all.player.sleep);
}

/// `Function UnregisterForPlayerSleep() native`
fn unregister_for_sleep<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    leave(engine, script, |all| &mut all.player.sleep);
}

/// `Function RegisterForPlayerWait() native`
fn register_for_wait<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted) {
    join(call, engine, script, "player wait", |all| &mut all.player.wait);
}

/// `Function UnregisterForPlayerWait() native`
fn unregister_for_wait<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    leave(engine, script, |all| &mut all.player.wait);
}

/// `Function RegisterForPlayerTeleport() native`
fn register_for_teleport<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted) {
    join(call, engine, script, "player teleport", |all| &mut all.player.teleport);
}

/// `Function UnregisterForPlayerTeleport() native`
fn unregister_for_teleport<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    leave(engine, script, |all| &mut all.player.teleport);
}

/// The classes of aliases that references fill.
const ALIASES: [&str; 2] = ["ReferenceAlias", "RefCollectionAlias"];

/// Something that can be hit, or on which magic can work.
fn is_target(engine: &impl Surroundings, handle: Handle) -> bool {
    is_any(engine, handle, &["ObjectReference"]) || is_any(engine, handle, &ALIASES)
}

/// Something that a filter for the one who does it can name.
fn is_somebody<E: Host>(engine: &E, handle: Handle) -> bool {
    match handle {
        Handle::Form(form) => {
            engine.is_there(handle)
                && (is_any(engine, handle, &["FormList", "Keyword", "Faction", "ObjectReference"])
                    || engine.has_references(form))
        }
        Handle::Alias { .. } => is_any(engine, handle, &ALIASES),
        Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => false,
    }
}

/// What a filter for weapons and the like can name.
const SOURCES: [&str; 8] =
    ["FormList", "Keyword", "Enchantment", "Spell", "Ingredient", "Weapon", "Potion", "Explosion"];
const PROJECTILES: [&str; 3] = ["FormList", "Keyword", "Projectile"];
const EFFECTS: [&str; 3] = ["FormList", "Keyword", "MagicEffect"];

/// `Function RegisterForHitEvent(ScriptObject akTarget, ScriptObject akAggressorFilter = None, Form akSourceFilter = None,
/// Form akProjectileFilter = None, int aiPowerFilter = -1, int aiSneakFilter = -1, int aiBashFilter = -1,
/// int aiBlockFilter = -1, bool abMatch = true) native`
#[expect(clippy::too_many_arguments, reason = "scripts call it with as many")]
fn register_for_hit<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    target: Target,
    aggressor: Target,
    source: Form,
    projectile: Form,
    power: i32,
    sneak: i32,
    bash: i32,
    block: i32,
    is_match_wanted: bool,
) {
    let Some(listener) = bound(call, script, "hit") else { return };
    let (target, aggressor) = (handle(target), handle(aggressor));
    let Some(target) = target.filter(|&target| is_target(engine, target)) else {
        return complain_about(call, engine, target, "is not a valid OnHit target");
    };
    if aggressor.is_some_and(|aggressor| !is_somebody(engine, aggressor)) {
        return complain_about(call, engine, aggressor, "is not a valid OnHit cause filter");
    }
    for (filter, kinds, name) in [(source, &SOURCES[..], "source"), (projectile, &PROJECTILES, "projectile")] {
        if let Some(Object { handle, .. }) = filter.filter(|filter| !is_any(engine, filter.handle, kinds)) {
            return complain_about(call, engine, Some(handle), &format!("is not a valid OnHit {name} filter"));
        }
    }
    let [power, sneak, bash, block] = [power, sneak, bash, block].map(Wanted::from_number);
    let (source, projectile) = (form_of(source), form_of(projectile));
    let filter = HitFilter { aggressor, source, projectile, power, sneak, bash, block, is_match_wanted };
    engine.registrations().0.hits.register(listener, target, filter);
}

/// `Function UnregisterForHitEvent(ScriptObject akTarget, ScriptObject akAggressorFilter = None,
/// Form akSourceFilter = None, Form akProjectileFilter = None, int aiPowerFilter = -1, int aiSneakFilter = -1,
/// int aiBashFilter = -1, int aiBlockFilter = -1, bool abMatch = true) native`
#[expect(clippy::too_many_arguments, reason = "scripts call it with as many")]
fn unregister_for_hit<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    target: Target,
    aggressor: Target,
    source: Form,
    projectile: Form,
    power: i32,
    sneak: i32,
    bash: i32,
    block: i32,
    is_match_wanted: bool,
) {
    let Some(target) = handle(target) else {
        return call.complain(Severity::Error, "Cannot unregister for a hit event from a None target");
    };
    let [power, sneak, bash, block] = [power, sneak, bash, block].map(Wanted::from_number);
    let (source, projectile) = (form_of(source), form_of(projectile));
    let aggressor = handle(aggressor);
    let filter = HitFilter { aggressor, source, projectile, power, sneak, bash, block, is_match_wanted };
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.hits.unregister(listener, target, &filter);
    }
}

/// `Function UnregisterForAllHitEvents(ScriptObject akTarget = None) native`
fn unregister_for_all_hits<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, target: Target) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.hits.unregister_all(listener, handle(target));
    }
}

/// `Function RegisterForMagicEffectApplyEvent(ScriptObject akTarget, ScriptObject akCasterFilter = None,
/// Form akEffectFilter = None, bool abMatch = true) native`
fn register_for_magic_effect<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    target: Target,
    caster: Target,
    effect: Form,
    is_match_wanted: bool,
) {
    let Some(listener) = bound(call, script, "magic effect apply") else { return };
    let (target, caster) = (handle(target), handle(caster));
    let Some(target) = target.filter(|&target| is_target(engine, target)) else {
        return complain_about(call, engine, target, "is not a valid magic effect apply target");
    };
    if caster.is_some_and(|caster| !is_somebody(engine, caster)) {
        return complain_about(call, engine, caster, "is not a valid magic effect apply caster filter");
    }
    if let Some(Object { handle, .. }) = effect.filter(|effect| !is_any(engine, effect.handle, &EFFECTS)) {
        return complain_about(call, engine, Some(handle), "is not a valid magic effect apply effect filter");
    }
    let filter = MagicEffectFilter { caster, effect: form_of(effect), is_match_wanted };
    engine.registrations().0.magic_effects.register(listener, target, filter);
}

/// `Function UnregisterForMagicEffectApplyEvent(ScriptObject akTarget, ScriptObject akCasterFilter = None,
/// Form akEffectFilter = None, bool abMatch = true) native`
fn unregister_for_magic_effect<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    target: Target,
    caster: Target,
    effect: Form,
    is_match_wanted: bool,
) {
    let Some(target) = handle(target) else {
        return call.complain(Severity::Error, "Cannot unregister for a magic effect apply event from a None target");
    };
    let filter = MagicEffectFilter { caster: handle(caster), effect: form_of(effect), is_match_wanted };
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.magic_effects.unregister(listener, target, &filter);
    }
}

/// `Function UnregisterForAllMagicEffectApplyEvents(ScriptObject akTarget = None) native`
fn unregister_for_all_magic_effects<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, target: Target) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.magic_effects.unregister_all(listener, handle(target));
    }
}

/// `Function RegisterForRadiationDamageEvent(ScriptObject akTarget) native`
fn register_for_radiation<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, target: Target) {
    let Some(listener) = bound(call, script, "radiation damage") else { return };
    let target = handle(target);
    let is_valid = |&target: &Handle| is_any(engine, target, &["Actor"]) || is_any(engine, target, &ALIASES);
    match target.filter(is_valid) {
        Some(target) => engine.registrations().0.radiation.register(listener, target),
        None => complain_about(call, engine, target, "is not a valid radiation damage target"),
    }
}

/// `Function UnregisterForRadiationDamageEvent(ScriptObject akTarget) native`
fn unregister_for_radiation<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, target: Target) {
    let Some(target) = handle(target) else {
        return call.complain(Severity::Error, "Cannot unregister for a radiation damage event from a None target");
    };
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.radiation.unregister(listener, target);
    }
}

/// `Function UnregisterForAllRadiationDamageEvents() native`
fn unregister_for_all_radiation<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.radiation.unregister_all(listener);
    }
}

/// The menu with this name, if there is one.
fn menu<E: Host>(call: &mut Call<'_>, engine: &E, name: &str) -> Option<Name> {
    let menu = Some(Name::new(name)).filter(|&menu| engine.has_menu(menu));
    if menu.is_none() {
        call.complain(Severity::Error, format!("\"{name}\" is not a valid menu name."));
    }
    menu
}

/// `Function RegisterForMenuOpenCloseEvent(string asMenuName) native`
fn register_for_menu<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, name: Arc<str>) {
    let Some(listener) = bound(call, script, "menu") else { return };
    if let Some(menu) = menu(call, engine, &name) {
        engine.registrations().0.menus.register(listener, menu);
    }
}

/// `Function UnregisterForMenuOpenCloseEvent(string asMenuName) native`
fn unregister_for_menu<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, name: Arc<str>) {
    if let Some((menu, listener)) = menu(call, engine, &name).zip(Listener::new(script)) {
        engine.registrations().0.menus.unregister(listener, menu);
    }
}

/// `Function UnregisterForAllMenuOpenCloseEvents() native`
fn unregister_for_all_menus<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.menus.unregister_from_menus(listener);
    }
}

/// `Function RegisterForLooksMenuEvent() native`
fn register_for_looks<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted) {
    if let Some(listener) = bound(call, script, "menu") {
        engine.registrations().0.menus.register_for_looks(listener);
    }
}

/// `Function UnregisterForLooksMenuEvent() native`
fn unregister_for_looks<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.menus.unregister_for_looks(listener);
    }
}

/// `Function RegisterForTutorialEvent(string asEventName) native`
fn register_for_tutorial<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, event: Arc<str>) {
    let Some(listener) = bound(call, script, "tutorial") else { return };
    if event.is_empty() {
        let problem = "Cannot register script to receive tutorial events with no event name";
        return call.complain(Severity::Error, problem);
    }
    engine.registrations().0.tutorials.register(listener, Name::new(&event));
}

/// `Function UnregisterForTutorialEvent(string asEventName) native`
fn unregister_for_tutorial<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, event: Arc<str>) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.tutorials.unregister(listener, Name::new(&event));
    }
}

/// `bool Function RegisterForAnimationEvent(ObjectReference akSender, string asEventName) native`
fn register_for_animation<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    sender: Seen,
    event: Arc<str>,
) -> bool {
    let Some(listener) = bound(call, script, "animation") else { return false };
    let Some(sender) = form_of(sender) else {
        call.complain(Severity::Error, "Cannot register for an animation event on an None object");
        return false;
    };
    let has_animations = engine.has_animations(sender);
    engine.registrations().0.animations.register(listener, sender, Name::new(&event), has_animations)
}

/// `Function UnregisterForAnimationEvent(ObjectReference akSender, string asEventName) native`
fn unregister_for_animation<E: Host>(
    call: &mut Call<'_>,
    engine: &mut E,
    script: Scripted,
    sender: Seen,
    event: Arc<str>,
) {
    let Some(sender) = form_of(sender) else {
        return call.complain(Severity::Error, "Cannot unregister for an animation event on an None object");
    };
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.animations.unregister(listener, sender, Name::new(&event));
    }
}

/// `Function AddInventoryEventFilter(Form akFilter) native`
fn add_item_filter<E: Host>(call: &mut Call<'_>, engine: &mut E, script: Scripted, filter: Form) {
    let Some(listener) = Listener::new(script) else {
        return call.complain(Severity::Error, "Cannot add an inventory filter to an unbound script");
    };
    let filter = form_of(filter);
    if let Some(form) = filter {
        let handle = Handle::Form(form);
        if !is_any(engine, handle, &["FormList", "Keyword", "Component"]) && !engine.is_item(form) {
            return complain_about(call, engine, Some(handle), "is not a valid inventory item or form list");
        }
    }
    engine.registrations().0.items.add(listener, filter);
}

/// `Function RemoveInventoryEventFilter(Form akFilter) native`
fn remove_item_filter<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted, filter: Form) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.items.remove(listener, form_of(filter));
    }
}

/// `Function RemoveAllInventoryEventFilters() native`
fn remove_all_item_filters<E: Host>(_: &mut Call<'_>, engine: &mut E, script: Scripted) {
    if let Some(listener) = Listener::new(script) {
        engine.registrations().0.items.remove_all(listener);
    }
}
