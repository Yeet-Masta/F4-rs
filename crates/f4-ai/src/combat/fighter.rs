//! Somebody who fights, as a whole: one [`Warrior`] with everything that belongs to them, and the order in which it has
//! its turn.
//!
//! Each part is a module of its own: the [frame](super::controller::Fighter), [weapons](super::weapons),
//! [aims](super::aim), [magic](super::magic), and the [trees](super::tree) with [attacks](super::attacks). They ask for
//! each other through traits, and here is who answers:
//!
//! - A [`Warrior`] is what stays from frame to frame.
//! - A [`Field`] has what all fighters share: groups, areas, places.
//! - A [`World`] knows everything else: bodies, things, and what they do. Whoever has actors implements it.
//! - An [`Acting`] is a warrior whose turn it is, to whom the other two are lent. It answers for all parts, as
//!   [`Parts`](super::controller::Parts), [`Combatant`](super::attacks::Combatant) and
//!   [`Thinker`](mind::Thinker).
//!
//! # A fight
//!
//! 1. [`actor::entry`](super::actor::entry) decides that somebody fights, and with whom. Then [`Acting::begin`] makes a
//!    warrior of them.
//! 2. [`Acting::turn`] is what happens in each frame, and says whether the fight is over.
//! 3. [`Acting::end`] ends it.
//!
//! What moves the legs is not there yet. It has a place as [`Steps`](mind::Steps), and [`Standing`](mind::Standing) is
//! in it for now.

mod answers;
pub mod mind;
mod parts;
mod passing;
mod save;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, fmt, sync::Arc};

use f4_core::{name::Name, random::Random};
use f4_forms::{Link, combat::CombatStyle, package::Package};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::SlotMap;

pub use self::passing::{Body, Senses, Sorcery};
use self::{
    mind::{Steps, Trees},
    passing::{of_combatant, of_mage, of_parts},
};
use super::{
    aim::{self, Aimer, Aims, Surroundings, View, ViewRank},
    area::{Area, AreaSettings, Areas, Grounds, HeldArea, PlaceKeeper, Places, PlacesSettings, Way},
    attacks,
    board::keys,
    controller::{
        AimKey, Entry, FightSettings, Fighter, Fights, Group, GroupId, KeptKey, Line, Loaded, Saved, Stance,
        StyleTraits, Thing, Things, Tick, ViewKey,
    },
    events::{Event, EventKind, Listener, PathState},
    group::{Clusters, Scene, Squad, SquadSettings},
    magic::{self, Plans},
    state::{Place, TargetSight},
    target::{Opponents, Selector, SelectorSettings, Selectors},
    tree::Machine,
    weapons::{self, Holdings, Weapons, Wielder},
};

/// The name of the tree with everything that somebody near the player does, and of the one for those who are far away.
const TREES: [&str; 2] = ["Combat", "LowCombat"];

/// The settings of all parts.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// The frame.
    pub fight: FightSettings,
    /// What the hands do.
    pub attacks: Arc<attacks::Rules>,
    /// The choice of weapons.
    pub weapons: weapons::Rules,
    /// The use of magic.
    pub magic: magic::Rules,
    /// Where people look.
    pub views: aim::ViewSettings,
    /// Where they stay.
    pub areas: AreaSettings,
    /// Which places they take.
    pub places: PlacesSettings,
    /// Whom they fight.
    pub selectors: SelectorSettings,
    /// What groups know and do.
    pub squads: SquadSettings,
}

/// What all fighters share.
#[derive(Debug, Default)]
pub struct Field {
    /// Who fights with whom, and against whom.
    pub fights: Fights<Squad>,
    /// Who of a group is near whom.
    pub clusters: Clusters,
    /// The areas that people stay in.
    pub areas: Areas,
    /// The places that are taken.
    pub places: Places,
    /// What chooses targets.
    pub selectors: Selectors,
}

/// How somebody is on whom it depends whether they fight in this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is asked for by itself")]
pub struct Presence {
    /// Whether the fight stands still for them, as they are held by something else.
    pub is_suspended: bool,
    /// Whether they are dead, or as good as that.
    pub is_dead: bool,
    /// Whether the AI moves them.
    pub is_processed: bool,
    /// Whether somebody rides on them, and they do not fight then.
    pub is_only_ridden: bool,
    /// Whether they are tied up.
    pub is_restrained: bool,
    /// Whether they sit or sleep in something that is not for fights.
    pub is_seated: bool,
    /// Whether they are in a fight as far as others can tell.
    pub is_in_combat: bool,
    /// Whether they are near enough to the player to do everything.
    pub is_near: bool,
}

/// What is left to do in a frame after a fighter has chosen their target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Course {
    /// Nobody is left to fight.
    Ends,
    /// Nothing happens for now.
    Waits,
    /// The fight goes on.
    GoesOn {
        /// Whether the fighter has to get up from what they sit in.
        gets_up: bool,
    },
}

impl Presence {
    /// Whether somebody can fight at all. Who cannot is out of the fight.
    pub fn can_fight(&self) -> bool {
        !self.is_dead && self.is_processed && !self.is_only_ridden
    }

    /// How it goes on for somebody who can. `is_over` says whether their fight [should stop](Fighter::should_stop),
    /// `is_target_out_of_it` whether they fight the player, who ignores it, and `is_paused` whether they ignore it
    /// themselves.
    pub fn course(&self, is_over: bool, is_target_out_of_it: bool, is_paused: bool) -> Course {
        if is_over {
            Course::Ends
        } else if self.is_restrained || is_target_out_of_it {
            Course::Waits
        } else {
            Course::GoesOn { gets_up: self.is_seated && self.is_in_combat && !is_paused }
        }
    }

    /// Whom somebody fights as others see it, and whether their group searches.
    pub fn shown(&self, target: Option<ActorKey>, is_searching: bool) -> (Option<ActorKey>, bool) {
        if self.is_in_combat { (target, is_searching) } else { (None, false) }
    }
}

/// How somebody begins a fight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beginning {
    /// How they stand and what they ignore.
    pub entry: Entry,
    /// How they fight.
    pub style: Option<(Link<CombatStyle>, StyleTraits)>,
    /// Whether what they do at the moment goes on until they know that there is a fight, as
    /// [`NO_COMBAT_ALERT`](crate::packages::rules::flags::Flags::NO_COMBAT_ALERT) of the package that runs says.
    pub is_absorbed: bool,
    /// Where they are.
    pub here: Place,
    /// How much room they need.
    pub radius: f32,
    /// Whether they turn their head. Without that they have nothing that says where they look.
    pub turns_head: bool,
    /// Whether they can go sideways, and so look elsewhere than where they go.
    pub can_strafe: bool,
}

/// Everything that fighters need to know of the world, and can do in it.
///
/// Each of its parts belongs to a module that asks for it. The fighter that they mean is the one whom the world
/// [attends to](Self::attend).
pub trait World: Body + Sorcery + Senses + Wielder + Surroundings + Opponents + Grounds + Things + Holdings {
    /// The words of a line.
    type Words;

    /// From now on, questions are about this fighter and their target.
    fn attend(&mut self, fighter: &Fighter);
    /// Whether and how the fighter can fight in this frame.
    fn presence(&self) -> Presence;
    /// Whether the player fights the fighter, but ignores all fights, as in a scene.
    fn is_target_out_of_it(&self) -> bool;
    /// Lets the fighter get up from what they sit in.
    fn get_up(&mut self);
    /// Lets others know whom the fighter fights now, and whether their group searches.
    fn show(&mut self, target: Option<ActorKey>, is_searching: bool);

    /// How far the arms of the fighter reach to both sides with a weapon without turning the body, in radians, if they
    /// have any.
    fn arm_reach(&self) -> Option<[f32; 2]>;
    /// How many degrees do not matter when the body of the fighter turns, as their race has it.
    fn race_tolerance(&self) -> f32;
    /// How much room the fighter needs.
    fn radius(&self) -> f32;
    /// What is known of the way that the fighter takes, and which has just changed.
    fn way(&self, from: PathState, to: PathState) -> Way;

    /// The square of the distance from the fighter to who listens, and how far voices usually carry.
    fn hearing(&self) -> [f32; 2];
    /// Looks for words for a line.
    fn find_words(&mut self, line: Line) -> Option<Self::Words>;
    /// Lets the fighter say them. Says whether they do. With `interrupts` they stop what they say now.
    fn speak(&mut self, words: Self::Words, interrupts: bool) -> bool;
}

/// Somebody who fights, from frame to frame.
pub struct Warrior<W: World, S: Steps<Acting<W, S>>> {
    /// The fight as it goes for them.
    pub fighter: Fighter,
    /// Their weapons.
    pub weapons: Weapons,
    /// Where they aim.
    pub aims: Aims,
    /// Where they look.
    pub views: SlotMap<ViewKey, View>,
    /// How they use the magic in their hands.
    pub plans: Plans,
    /// What keeps their place, by the name that it has among what they [keep](Fighter::kept).
    pub keeper: Option<(KeptKey, PlaceKeeper)>,
    /// What they do.
    pub machine: Machine<Acting<W, S>>,
}

impl<W: World, S: Steps<Acting<W, S>>> fmt::Debug for Warrior<W, S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Warrior")
            .field("fighter", &self.fighter)
            .field("weapons", &self.weapons)
            .finish_non_exhaustive()
    }
}

/// What does not change while fights go on: the settings, and the trees that everybody walks through.
pub struct Guide<W: World, S: Steps<Acting<W, S>>> {
    /// The settings.
    pub rules: Rules,
    /// The trees.
    pub trees: Trees<Acting<W, S>>,
}

/// What is lent to somebody whose turn it is.
#[derive(Debug)]
pub struct Lent<W> {
    /// What all fighters share.
    pub field: Field,
    /// Everything else.
    pub world: W,
    /// The dice.
    pub random: Random,
    /// The time.
    pub tick: Tick,
}

/// What a fighter uses for weapons and magic while it is their turn.
pub struct Tools<W> {
    weapons: Weapons,
    aims: Aims,
    lent: Lent<W>,
    /// Who aims, as magic asks for its aims without a fighter.
    aimer: Option<(ActorKey, Option<ActorKey>, TargetSight)>,
    aim_settings: aim::AimSettings,
}

/// Somebody who fights and whose turn it is.
///
/// It owns what it was given, as the [`Machine`] keeps the type of who walks through the trees.
/// [`finish`](Self::finish) gives it back.
pub struct Acting<W: World, S: Steps<Self>> {
    fighter: Fighter,
    tools: Tools<W>,
    views: SlotMap<ViewKey, View>,
    plans: Plans,
    keeper: Option<(KeptKey, PlaceKeeper)>,
    machine: Machine<Self>,
    guide: Arc<Guide<W, S>>,
    /// Whether the machine runs, and is not in its place.
    is_walking: bool,
    /// What happened while the machine ran. It is told after that.
    news: Vec<Event>,
    /// What a save has already that is written now.
    saved: RefCell<Saved>,
    /// What was read of a save.
    loaded: Loaded,
}

impl<W: World, S: Steps<Self>> fmt::Debug for Acting<W, S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Acting").field("fighter", &self.fighter).finish_non_exhaustive()
    }
}

/// What the trees tell their tasks, which is everything. Whatever else listens to the same hears it first.
const TOLD_TO_TREES: [EventKind; 18] = [
    EventKind::Hit,
    EventKind::Killed,
    EventKind::Animation,
    EventKind::AreaChanged,
    EventKind::GroupMerged,
    EventKind::HoldAreaInvalidated,
    EventKind::MeleeAttack,
    EventKind::MotionChanged,
    EventKind::Moved,
    EventKind::MovementRequested,
    EventKind::NewThreat,
    EventKind::Bumped,
    EventKind::PathStarted,
    EventKind::PathChanged,
    EventKind::PathTeleported,
    EventKind::ProjectileFired,
    EventKind::SuppressiveFireRequested,
    EventKind::UnreachableTarget,
];

impl<W: World, S: Steps<Self>> Acting<W, S> {
    /// Gives somebody their turn.
    pub fn new(warrior: Warrior<W, S>, guide: Arc<Guide<W, S>>, lent: Lent<W>) -> Self {
        let Warrior { fighter, weapons, aims, views, plans, keeper, machine } = warrior;
        let mut this = Self { plans, keeper, views, machine, ..Self::with(fighter, guide, lent) };
        (this.tools.weapons, this.tools.aims) = (weapons, aims);
        this
    }

    /// Somebody with nothing but the frame of a fight.
    fn with(fighter: Fighter, guide: Arc<Guide<W, S>>, mut lent: Lent<W>) -> Self {
        lent.world.attend(&fighter);
        let weapons = Weapons::new(&guide.rules.weapons, lent.tick.clock);
        let aim_settings = guide.rules.attacks.aims;
        Self {
            fighter,
            tools: Tools { weapons, aims: Aims::default(), lent, aimer: None, aim_settings },
            views: SlotMap::default(),
            plans: Plans::new(),
            keeper: None,
            machine: Machine::default(),
            guide,
            is_walking: false,
            news: Vec::new(),
            saved: RefCell::default(),
            loaded: Loaded::default(),
        }
    }

    /// Ends the turn.
    pub fn finish(self) -> (Warrior<W, S>, Lent<W>) {
        let Self { fighter, tools, views, plans, keeper, machine, .. } = self;
        let Tools { weapons, aims, lent, .. } = tools;
        (Warrior { fighter, weapons, aims, views, plans, keeper, machine }, lent)
    }

    /// Lets somebody begin to fight who is in a group [since now](super::controller::Joining::Begins).
    pub fn begin(
        actor: ActorKey,
        group: GroupId,
        beginning: Beginning,
        guide: Arc<Guide<W, S>>,
        mut lent: Lent<W>,
    ) -> Self {
        let clock = lent.tick.clock;
        let fighter = Fighter::new(actor, group, beginning.entry, &guide.rules.fight, &mut lent.random, clock);
        let mut this = Self::with(fighter, guide, lent);
        this.apart(|fighter, this| {
            this.change_package(beginning.style, None, fighter);
            let group = this.tools.lent.field.fights.group(fighter.group);
            if beginning.is_absorbed && group.is_none_or(|group| group.highest_level() <= 0) {
                fighter.set_inactive(true, this);
            }
            this.settle_down(beginning, fighter);
            this.restart(fighter);
            for event in TOLD_TO_TREES {
                fighter.listeners.listen(event, Listener::Tree);
            }
        });
        this
    }

    /// Gives a new fighter what chooses their target and says where they stay and look.
    fn settle_down(&mut self, beginning: Beginning, fighter: &mut Fighter) {
        /// The rank of what everybody has. Anything else comes first.
        const USUAL: u32 = 1;

        let Beginning { here, radius, turns_head, can_strafe, .. } = beginning;
        let Rules { areas, places, .. } = &self.guide.rules;
        let field = &mut self.tools.lent.field;
        fighter.default_selector = Some(field.selectors.add(fighter, Selector::best(USUAL)));
        field.areas.add(fighter, Area::standard(here, &areas.standard));
        let mut views = Vec::new();
        if turns_head {
            views.push(View::of_target(ViewRank::Low));
            if can_strafe {
                views.push(View::of_way(ViewRank::High));
            }
        }
        for view in views {
            let key = self.views.insert(view);
            fighter.views.add(key);
            fighter.kept.push(Thing::View(key));
            fighter.listeners.listen(EventKind::PathChanged, Listener::View(key));
        }
        let keeper = PlaceKeeper::begin(fighter, here.position, radius, &mut field.places, places);
        let key = Wielder::new_key(&mut self.tools.lent.world);
        fighter.kept.push(Thing::Kept(key));
        self.keeper = Some((key, keeper));
    }

    /// Notes that the fighter has another package than before, or that it says something else about fights.
    /// `is_absorbed` says whether it goes on until they know of a fight, if they have any.
    fn change_package(
        &mut self,
        style: Option<(Link<CombatStyle>, StyleTraits)>,
        is_absorbed: Option<bool>,
        fighter: &mut Fighter,
    ) {
        if let Some((style, traits)) = style {
            fighter.change_style(style, traits, self);
        }
        if fighter.is_inactive() && is_absorbed == Some(false) {
            fighter.set_inactive(false, self);
        }
    }

    /// Notes that the fighter does something else now, with a way to fight of its own. Who did not know of the fight
    /// does so now, unless the new package [goes on](Beginning::is_absorbed) as well.
    pub fn take_package(&mut self, style: Option<(Link<CombatStyle>, StyleTraits)>, is_absorbed: bool) {
        self.apart(|fighter, this| this.change_package(style, Some(is_absorbed), fighter));
    }

    /// Does everything that belongs in one frame. Says whether the fight is over, and should be [ended](Self::end).
    pub fn turn(&mut self) -> bool {
        let presence = self.tools.lent.world.presence();
        if presence.is_suspended {
            return false;
        }
        let is_over = !presence.can_fight() || self.fight(presence);
        let is_searching = self.tools.is_searching(self.fighter.group);
        let (target, is_searching) = presence.shown(self.fighter.target(), is_searching);
        self.tools.lent.world.show(target, is_searching);
        is_over
    }

    /// Goes on with the fight. Says whether nobody is left to fight.
    fn fight(&mut self, presence: Presence) -> bool {
        let guide = Arc::clone(&self.guide);
        let (settings, tick) = (&guide.rules.fight, self.tools.lent.tick);
        self.apart(|fighter, this| {
            fighter.update_target(this, settings, tick.clock);
            let is_over = fighter.should_stop(this);
            let world = &mut this.tools.lent.world;
            world.attend(fighter);
            match presence.course(is_over, world.is_target_out_of_it(), fighter.is_paused()) {
                Course::Ends => return true,
                Course::Waits => return false,
                Course::GoesOn { gets_up: true } => world.get_up(),
                Course::GoesOn { gets_up: false } => {}
            }
            if presence.is_near {
                fighter.update(this, settings, tick);
            } else {
                fighter.update_far(this, settings, tick);
            }
            false
        })
    }

    /// Ends the fight for good, and takes the fighter out of their group.
    pub fn end(mut self) -> Lent<W> {
        let blank = self.blank();
        let mut fighter = std::mem::replace(&mut self.fighter, blank);
        let (actor, group) = (fighter.actor, fighter.group);
        if let Some((key, keeper)) = self.keeper.take() {
            keeper.end(&mut fighter, &mut self.tools.lent.field.places);
            Wielder::drop_key(&mut self.tools.lent.world, key);
        }
        fighter.end(&mut self);
        let Tools { weapons, mut lent, .. } = self.tools;
        weapons.end(&mut lent.world);
        if let Some(group) = lent.field.fights.group_mut(group) {
            group.remove_member(actor);
        }
        lent.world.show(None, false);
        lent
    }

    /// Notes that the fighter came near to the player, or went away. That is not for fighters who just come out of a
    /// save. The world has to [say so](World::presence) already. Says where the fighter has to turn at once, if the target is near: how far it is from them.
    pub fn change_distance(&mut self, was_near: bool, is_near: bool) -> Option<Vec3> {
        let world = &self.tools.lent.world;
        let place = |who| Scene::place(world, who).position;
        let target = self.fighter.target().map(|target| place(target) - place(self.fighter.actor));
        self.with_fighter(|fighter, this, settings, _| {
            fighter.change_distance(was_near, is_near, target, this, &settings.turning)
        })
    }

    /// Lets the fighter hold the positions that a package names. What the group gave up is not held again. Says whether
    /// there are any. They count after the next update.
    pub fn hold(&mut self, package: Option<Link<Package>>, areas: [Option<HeldArea>; 3]) -> bool {
        let Self { fighter, tools, .. } = self;
        let Lent { field, world, tick, .. } = &mut tools.lent;
        let group = field.fights.group(fighter.group);
        let lost = group.and_then(|group| group.board.get(keys::LOST_AREAS)).map_or(&[][..], Vec::as_slice);
        let player = Scene::player(world).into();
        field.areas.hold(fighter, package, areas, lost, player, tick.clock).is_some()
    }

    /// Lets the fighter no longer hold what a package named.
    pub fn stop_holding(&mut self, package: Option<Link<Package>>) {
        if self.tools.lent.field.areas.stop_holding(&mut self.fighter, package) {
            self.tell(&Event::AreaChanged(self.fighter.actor));
        }
    }

    /// Lets the fighter have a short look at somebody or something, after `delay` seconds. Without `seconds`, chance
    /// decides how long it is. It is gone when it is over.
    pub fn glance(&mut self, at: ReferenceKey, delay: f32, seconds: Option<f32>, rank: ViewRank) {
        let Lent { random, tick, .. } = &mut self.tools.lent;
        let view = View::glance(at, delay, seconds, rank, &self.guide.rules.views, random, tick.clock);
        let key = self.views.insert(view);
        self.fighter.views.add(key);
        self.fighter.kept.push(Thing::View(key));
    }

    /// Tells the fighter, and everything of theirs that listens, what happened. Says whether anybody did.
    pub fn tell(&mut self, event: &Event) -> bool {
        let clock = self.tools.lent.tick.clock;
        self.apart(|fighter, this| fighter.tell(event, this, clock))
    }

    /// The fighter.
    pub fn fighter(&self) -> &Fighter {
        &self.fighter
    }

    /// Does something with the fighter that needs the settings of fights, such as [`Fighter::be_hit`].
    pub fn with_fighter<R>(&mut self, act: impl FnOnce(&mut Fighter, &mut Self, &FightSettings, Clock) -> R) -> R {
        let (guide, clock) = (Arc::clone(&self.guide), self.tools.lent.tick.clock);
        self.apart(|fighter, this| act(fighter, this, &guide.rules.fight, clock))
    }

    /// Lets the fighter and everything else do something with each other. While that goes on, the fighter is not in
    /// their place.
    fn apart<R>(&mut self, act: impl FnOnce(&mut Fighter, &mut Self) -> R) -> R {
        let blank = self.blank();
        let mut fighter = std::mem::replace(&mut self.fighter, blank);
        let result = act(&mut fighter, self);
        self.fighter = fighter;
        result
    }

    /// Stands in the place of the fighter while they are elsewhere.
    fn blank(&self) -> Fighter {
        let entry = Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false };
        // Nobody sees what these dice decide.
        let (settings, clock) = (&self.guide.rules.fight, self.tools.lent.tick.clock);
        Fighter::new(self.fighter.actor, self.fighter.group, entry, settings, &mut Random::new(0), clock)
    }

    /// Breaks off everything that goes on in the trees, and begins at the top again, unless the fight is paused.
    fn restart(&mut self, fighter: &mut Fighter) {
        let is_near = self.tools.lent.world.presence().is_near;
        let name = Name::new(TREES[usize::from(!is_near)]);
        let is_paused = fighter.is_paused();
        self.walk(fighter, |machine, moment| {
            machine.stop(moment);
            let root = if is_paused { None } else { moment.forest.root(name) };
            if let Some(root) = root {
                machine.start(root, moment);
            }
        });
    }
}

impl<W: World> Tools<W> {
    /// Does something with an aim, if it is still there.
    fn with_aim<R>(
        &mut self,
        aim: AimKey,
        aimer: Aimer<'_>,
        act: impl FnOnce(&mut aim::Aim, &mut aim::Moment<'_, W>) -> R,
    ) -> Option<R> {
        let Lent { world, random, tick, .. } = &mut self.lent;
        let settings = &self.aim_settings;
        let mut moment = aim::Moment { aimer, world, settings, random, clock: tick.clock, seconds: tick.seconds };
        self.aims.get_mut(aim).map(|aim| act(aim, &mut moment))
    }

    /// Whether a group searches for its targets.
    fn is_searching(&self, group: GroupId) -> bool {
        self.lent.field.fights.group(group).is_some_and(|group| group.hunt().is_some())
    }
}
