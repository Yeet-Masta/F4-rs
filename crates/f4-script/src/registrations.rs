//! What scripts have asked to be told: who wants to know what, and when that ends.
//!
//! Most events go to the scripts on the thing that they are about. Those here go to whoever has asked for them, with
//! functions of `ScriptObject` such as `RegisterForHitEvent`. Some are told once and have to be asked for again, and
//! others until the script does not want them any more:
//!
//! | What | Events | Until |
//! |---|---|---|
//! | [`Distances`] | `OnDistanceLessThan`, `OnDistanceGreaterThan` | told once |
//! | [`Sights`] | `OnGainLOS`, `OnLostLOS` | told once |
//! | [`Hits`] | `OnHit` | told once for each filter |
//! | [`MagicEffects`] | `OnMagicEffectApply` | told once for each filter |
//! | [`Radiation`] | `OnRadiationDamage` | told once |
//! | [`Tutorials`] | `OnTutorialEvent` | told once |
//! | [`Menus`] | `OnMenuOpenCloseEvent`, `OnLooksMenuEvent` | the script ends it |
//! | [`Audience`] | `OnPlayerSleepStart` and others about the player | the script ends it |
//! | [`Animations`] | `OnAnimationEvent` | the script ends it, or the animations of the thing go away |
//! | [`Timers`] | `OnTimer`, `OnTimerGameTime` | told once |
//!
//! [`Items`] are filters for events that go to the scripts on a thing. [`Waits`] are not events: these scripts stand
//! still until something has ended.
//!
//! Nothing here runs a script. What they are told comes out as [`Request`]s, in the order of the original.

mod animation;
mod audience;
mod distance;
mod filtered;
pub mod functions;
mod item;
mod menu;
mod nature;
mod sight;
mod violence;
mod wait;

use f4_core::name::Name;

pub use self::{
    animation::Animations,
    audience::{Audience, Crowd, PlayerEvent},
    distance::{Distances, Places, Side, Spot},
    item::{ItemEvent, ItemHappening, Items},
    menu::{Menus, Tutorials},
    nature::{FilterKind, Nature},
    sight::{Eyes, Look, Nodes, Sight, Sights},
    violence::{Hit, HitFilter, Hits, MagicEffectFilter, MagicEffects, Radiation, Wanted},
    wait::{QuestOutcome, Waits, quest_shutdown},
};
use crate::{Event, Handle, Request, Scripted, Value, timers::Timers};

/// A script that is told something. Others on the same thing do not notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Listener {
    /// What the script is on.
    pub handle: Handle,
    /// The class of the script.
    pub class: Name,
}

impl Listener {
    /// The listener that a script is, or nothing if it is on nothing. Then it cannot be told anything.
    pub fn new(script: Scripted) -> Option<Self> {
        Some(Self { handle: script.handle?, class: script.class })
    }

    /// Tells the script something.
    pub(crate) fn tell(self, event: &str, arguments: Vec<Value>) -> Request {
        let Self { handle, class } = self;
        Request::Event(Event { class: Some(class), ..Event::new(handle, Name::new(event), arguments) })
    }
}

/// A thing in an event.
fn object(handle: Option<Handle>, class: &str) -> Value {
    handle.map_or(Value::None, |handle| Value::Object { handle, class: Name::new(class) })
}

/// The class of everything that has a place in the world.
const REFERENCE: &str = "ObjectReference";
/// The class of everything that plugins have.
const FORM: &str = "Form";

/// All that scripts have asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Registrations {
    /// Times.
    pub timers: Timers,
    /// How far two things are from each other.
    pub distances: Distances,
    /// Who sees whom.
    pub sights: Sights,
    /// Who is hit.
    pub hits: Hits,
    /// On whom effects of magic begin to work.
    pub magic_effects: MagicEffects,
    /// Who is hurt by radiation.
    pub radiation: Radiation,
    /// What the player does.
    pub player: Audience,
    /// Menus that open and close.
    pub menus: Menus,
    /// Hints for new players.
    pub tutorials: Tutorials,
    /// What animations say.
    pub animations: Animations,
    /// Which items scripts want to know of.
    pub items: Items,
    /// What scripts wait for.
    pub waits: Waits,
}

impl Registrations {
    /// Forgets all that a script has asked for. This is a part of `UnregisterForAllEvents`. The machine
    /// [does the other](crate::Machine::stop_listening).
    ///
    /// A timer can be left over, see [`Timers::cancel_all`].
    pub fn forget(&mut self, listener: Listener) {
        let Self {
            timers,
            distances,
            sights,
            hits,
            magic_effects,
            radiation,
            player,
            menus,
            tutorials,
            animations,
            items,
            waits: _,
        } = self;
        timers.cancel_all(listener);
        distances.unregister_all(listener);
        sights.unregister_all(listener);
        hits.unregister_all(listener, None);
        magic_effects.unregister_all(listener, None);
        radiation.unregister_all(listener);
        player.unregister_all(listener);
        menus.unregister_all(listener);
        tutorials.unregister_all(listener);
        animations.unregister_all(listener);
        items.remove_all(listener);
    }

    /// Forgets a thing that is gone for good: what its scripts have asked for, and what others want to know about it.
    /// `classes` are those of its scripts. The machine has to [forget](crate::Machine::forget) it too.
    ///
    /// Who waits for its animations goes on waiting, as in the original, and so does who waits for somebody to come near
    /// an alias that it filled.
    pub fn forget_thing(&mut self, thing: Handle, classes: impl IntoIterator<Item = Name>) {
        for class in classes {
            self.forget(Listener { handle: thing, class });
        }
        self.hits.forget_thing(thing);
        self.magic_effects.forget_thing(thing);
        self.radiation.forget_thing(thing);
        self.distances.forget_thing(thing);
        self.sights.forget_thing(thing);
    }

    /// Says that a thing has another handle from now on, as the machine
    /// [does for its scripts](crate::Machine::move_scripts): a reference that somebody takes, for example.
    pub fn rename(&mut self, from: Handle, to: Handle) {
        let Self {
            timers,
            distances,
            sights,
            hits,
            magic_effects,
            radiation,
            player,
            menus,
            tutorials,
            animations,
            items,
            waits: _,
        } = self;
        hits.rename(from, to);
        magic_effects.rename(from, to);
        radiation.rename(from, to);
        distances.rename(from, to);
        sights.rename(from, to);
        items.rename(from, to);

        let listeners = timers
            .listeners_mut()
            .chain(distances.listeners_mut())
            .chain(sights.listeners_mut())
            .chain(hits.listeners_mut())
            .chain(magic_effects.listeners_mut())
            .chain(radiation.listeners_mut())
            .chain(player.listeners_mut())
            .chain(menus.listeners_mut())
            .chain(tutorials.listeners_mut())
            .chain(animations.listeners_mut());
        for listener in listeners.filter(|listener| listener.handle == from) {
            listener.handle = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_forms::FormId;

    use super::{
        FilterKind, Hit, HitFilter, Listener, MagicEffectFilter, Nature, PlayerEvent, Registrations, Side, Sight,
        Wanted,
    };
    use crate::{Event, Handle, Request, timers::Moment};

    const DOOR: Handle = Handle::Form(FormId(0x800));
    const GUARD: Handle = Handle::Form(FormId(0x801));
    const GUN: FormId = FormId(0x900);
    const KNIFE: FormId = FormId(0x901);

    fn listener(number: u32) -> Listener {
        Listener { handle: Handle::Form(FormId(number)), class: Name::new("Alarm") }
    }

    /// Every hit, by anybody and with anything.
    const ANY_HIT: HitFilter = HitFilter {
        aggressor: None,
        source: None,
        projectile: None,
        power: Wanted::Either,
        sneak: Wanted::Either,
        bash: Wanted::Either,
        block: Wanted::Either,
        is_match_wanted: true,
    };

    /// A world in which nothing has a keyword, a faction or a base.
    struct Plain;

    impl Nature for Plain {
        fn kind(&self, _: FormId) -> Option<FilterKind> {
            Some(FilterKind::Other)
        }

        fn items(&self, _: FormId) -> Vec<FormId> {
            Vec::new()
        }

        fn has_keyword(&self, _: FormId, _: FormId) -> bool {
            false
        }

        fn is_member(&self, _: FormId, _: FormId) -> bool {
            false
        }

        fn is_made_from(&self, _: FormId, _: FormId) -> bool {
            false
        }

        fn contains(&self, _: FormId, _: FormId) -> bool {
            false
        }

        fn fills(&self, _: FormId, _: Handle) -> bool {
            false
        }
    }

    /// Asks for one of each.
    fn ask_for_everything(all: &mut Registrations, listener: Listener) {
        let now = Moment::default();
        all.timers.start(listener, 1, 2.0, now);
        all.timers.start_in_world(listener, 1, 2.0, now);
        all.distances.register(listener, [DOOR, GUARD], Side::Nearer, 100.0);
        all.sights.register(listener, GUARD, DOOR, Sight::Gained, None);
        all.hits.register(listener, GUARD, ANY_HIT);
        let filter = MagicEffectFilter { caster: None, effect: None, is_match_wanted: true };
        all.magic_effects.register(listener, GUARD, filter);
        all.radiation.register(listener, GUARD);
        all.player.sleep.register(listener);
        all.player.wait.register(listener);
        all.player.teleport.register(listener);
        all.menus.register(listener, Name::new("PipboyMenu"));
        all.menus.register_for_looks(listener);
        all.tutorials.register(listener, Name::new("OnCooking"));
        all.animations.register(listener, FormId(0x800), Name::new("open"), true);
        all.items.add(listener, None);
    }

    #[test]
    fn nothing_is_left_of_a_script() {
        let mut all = Registrations::default();
        ask_for_everything(&mut all, listener(1));
        all.forget(listener(1));
        assert_eq!(all, Registrations::default());

        // Somebody else stays.
        ask_for_everything(&mut all, listener(1));
        let before = all.clone();
        ask_for_everything(&mut all, listener(2));
        all.forget_thing(listener(2).handle, [Name::new("Alarm")]);
        assert_eq!(all, before);
    }

    #[test]
    fn scripts_and_things_keep_what_they_have_with_another_handle() {
        let mut all = Registrations::default();
        ask_for_everything(&mut all, listener(1));
        all.rename(listener(1).handle, listener(2).handle);
        let mut expected = Registrations::default();
        ask_for_everything(&mut expected, listener(2));
        assert_eq!(all, expected);

        let other = Handle::Item { owner: FormId(0x14), item: 3 };
        all.rename(GUARD, other);
        let mut requests = Vec::new();
        all.radiation.tell(GUARD, false, &[], &mut requests);
        assert_eq!(requests, []);
        all.radiation.tell(other, false, &[], &mut requests);
        assert_eq!(requests.len(), 1);
    }

    #[test]
    fn each_filter_is_good_for_one_hit() {
        let (mut all, mut requests) = (Registrations::default(), Vec::new());
        let with = |source| HitFilter { source: Some(source), ..ANY_HIT };
        all.hits.register(listener(1), GUARD, with(GUN));
        all.hits.register(listener(1), GUARD, with(KNIFE));
        let mut hit = |source| {
            let hit = Hit {
                target: GUARD,
                aggressor: None,
                source: Some(source),
                projectile: None,
                is_power: false,
                is_sneak: false,
                is_bash: false,
                is_blocked: false,
                material: "",
            };
            requests.clear();
            all.hits.tell(&hit, &[], &Plain, &mut requests);
            requests.len()
        };
        assert_eq!([GUN, GUN, KNIFE, KNIFE].map(&mut hit), [1, 0, 1, 0]);
    }

    #[test]
    fn who_wants_to_know_of_the_player_is_told_each_time() {
        let (mut all, mut requests) = (Registrations::default(), Vec::new());
        all.player.teleport.register(listener(1));
        all.player.teleport.register(listener(1));
        for _ in 0..2 {
            all.player.tell(PlayerEvent::Teleported, &mut requests);
        }
        let event = |request: &Request| match request {
            Request::Event(Event { class, name, .. }) => (*class, *name),
            Request::Run(_) | Request::Return { .. } => panic!("only events"),
        };
        let expected = (Some(Name::new("Alarm")), Name::new("OnPlayerTeleport"));
        assert_eq!(requests.iter().map(event).collect::<Vec<_>>(), [expected; 2]);
    }
}
