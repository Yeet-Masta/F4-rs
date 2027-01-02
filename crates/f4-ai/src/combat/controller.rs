//! One fighter: whom they fight, and the frame in which all parts of a fight have their turn.
//!
//! A [`Fighter`] is there from the moment in which somebody begins to fight until they stop. They belong to a group,
//! whose [`Fights`] are in here too. What a fighter does is decided elsewhere: trees choose the next step, and others
//! choose weapons, targets and ways. They are the [`Parts`], and the fighter calls them in the right order.
//!
//! Several of them can want different things of a fighter at the same time, such as where to look. Each such wish has a
//! rank, and a [`Choice`] keeps the one that counts.

mod choice;
mod fights;
mod frame;
mod lines;
mod music;
mod objects;
mod places;
mod save;
mod stance;

use f4_core::{name::Name, random::Random, settings::settings};
use f4_forms::{Link, combat::CombatStyle};
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};

pub use self::{
    choice::Choice,
    fights::{Fights, Group, GroupId, Joining, Search, SearchSettings},
    frame::{
        AimManner, Condition, DangerReport, Disarming, FightSettings, LookAt, Mood, Parts, Readiness, StyleTraits,
        Tick, Turning,
    },
    lines::{Boards, Line, LineSettings},
    music::{Battle, Duel, Music, MusicSettings, TrackChange},
    objects::{Class, Loaded, Saved, Thing, Things},
    places::{InCluster, PlaceChecks, PlaceJudge, SideSettings, StraightPath, StraightPathSettings},
    save::SavedParts,
    stance::{Stance, StanceStep, Stances},
};
use super::{
    board::{Board, Flags},
    events::{Event, EventKind, Listener, Listeners, PathState},
    state::State,
};

slotmap::new_key_type! {
    /// Holds on to something that says where a fighter aims.
    pub struct AimKey;
    /// Holds on to something that says where a fighter looks.
    pub struct ViewKey;
    /// Holds on to an area that a fighter stays in.
    pub struct AreaKey;
    /// Holds on to something that chooses the target of a fighter.
    pub struct SelectorKey;
    /// Holds on to a way.
    pub struct PathKey;
    /// Holds on to fighters of a group who are near each other.
    pub struct ClusterKey;
    /// Holds on to something that somebody wants another fighter to do.
    pub struct RequestKey;
    /// Holds on to something that only has to last as long as its fighter.
    pub struct KeptKey;
}

/// Somebody who fights.
#[derive(Clone, Debug)]
pub struct Fighter {
    /// Who it is.
    pub actor: ActorKey,
    /// The group that they fight in.
    pub group: GroupId,
    /// Whom they fight. [`set_target`](Self::set_target) changes it.
    target: Option<ActorKey>,
    /// Whom they fought in the last frame.
    pub last_target: Option<ActorKey>,
    /// How the fight goes for them.
    pub state: State,
    /// What they keep in mind.
    pub board: Board,
    /// Who hears what happens to them.
    pub listeners: Listeners<Listener>,
    /// How they stand.
    pub stances: Stances,
    /// The way in which they fight.
    style: Option<(Link<CombatStyle>, StyleTraits)>,
    /// What says where they aim.
    pub aims: Choice<AimKey>,
    /// What says where their body turns to. It is chosen from the same, but by the rank that each has at the moment.
    current_aim: Option<AimKey>,
    /// What says where they look.
    pub views: Choice<ViewKey>,
    /// The areas that they could stay in.
    pub areas: Choice<AreaKey>,
    /// What can choose their target.
    pub selectors: Choice<SelectorKey>,
    /// What chooses the target if nothing else does.
    pub default_selector: Option<SelectorKey>,
    /// What lasts as long as they fight. It can also be in one of the lists above.
    pub kept: Vec<Thing>,
    /// Trees that they have instead of the usual ones, by the names of those.
    own_trees: Vec<(Name, Name)>,
    /// Runs until the next update of somebody who is far from the player.
    far_timer: Timer,
    /// How many seconds somebody far away has to walk at once, as they are updated so rarely. It is negative after
    /// they came near or went away.
    pub walk_seconds: f32,
    /// Whether the first update is over.
    has_begun: bool,
    /// Whether the fight has to end.
    pub must_stop: bool,
    /// Whether the fight ends as soon as a blow is finished.
    is_stopping: bool,
    /// Whether the fighter ignores the fight for now.
    is_paused: bool,
    /// Whether the fighter does not know of a fight yet and goes on with what they did.
    is_inactive: bool,
}

settings! {
    /// How often somebody fights who is far from the player.
    pub struct FarSettings {
        /// Seconds between two updates.
        interval: f32 = Game("fCombatLowCombatUpdateTime", 1.0),
    }
}

/// How somebody is when they begin to fight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// How they stand.
    pub stance: Stance,
    /// Whether they ignore fights, as a package can say.
    pub is_ignoring_combat: bool,
    /// Whether they may look for ways that are safe from fire.
    pub can_tunnel: bool,
}

impl Fighter {
    /// Somebody who begins to fight, without a target.
    ///
    /// The caller adds what says where they aim, look and stay, and then [chooses the style](Self::change_style).
    pub fn new(
        actor: ActorKey,
        group: GroupId,
        entry: Entry,
        settings: &FightSettings,
        random: &mut Random,
        clock: Clock,
    ) -> Self {
        let mut board = Board::default();
        board.flags.set(Flags::CAN_TUNNEL, entry.can_tunnel);
        let state = State::new(&settings.courage, random, clock);
        // Nobody taunts right at the beginning.
        Line::Taunt.keep_quiet(None, &mut board, &settings.lines, random, clock);
        let mut listeners = Listeners::default();
        listeners.listen(EventKind::PathChanged, Listener::Fighter);
        listeners.listen(EventKind::PathStarted, Listener::Fighter);
        Self {
            actor,
            group,
            target: None,
            last_target: None,
            state,
            board,
            listeners,
            stances: Stances::new(entry.stance),
            style: None,
            aims: Choice::default(),
            current_aim: None,
            views: Choice::default(),
            areas: Choice::default(),
            selectors: Choice::default(),
            default_selector: None,
            kept: Vec::new(),
            own_trees: Vec::new(),
            far_timer: Timer::start(settings.far.interval, clock),
            walk_seconds: 0.0,
            has_begun: false,
            must_stop: false,
            is_stopping: false,
            is_paused: entry.is_ignoring_combat,
            is_inactive: false,
        }
    }

    /// Whom they fight.
    pub fn target(&self) -> Option<ActorKey> {
        self.target
    }

    /// Whether they flee.
    pub fn is_fleeing(&self) -> bool {
        self.state.is_fleeing
    }

    /// Whether they hide.
    pub fn is_hiding(&self) -> bool {
        self.board.flags.contains(Flags::HIDING)
    }

    /// Whether they neither flee nor hide.
    pub fn is_fighting(&self) -> bool {
        !self.is_fleeing() && !self.is_hiding()
    }

    /// Whether they ignore the fight for now.
    pub fn is_paused(&self) -> bool {
        self.is_paused
    }

    /// Whether they do not know of a fight yet.
    pub fn is_inactive(&self) -> bool {
        self.is_inactive
    }

    /// The way in which they fight.
    pub fn style(&self) -> Option<Link<CombatStyle>> {
        self.style.map(|(style, _)| style)
    }

    /// What says where their body turns to.
    pub fn current_aim(&self) -> Option<AimKey> {
        self.current_aim
    }

    /// The tree that they have instead of the one with a name.
    pub fn own_tree(&self, name: Name) -> Option<Name> {
        self.own_trees.iter().find(|(known, _)| *known == name).map(|&(_, tree)| tree)
    }

    /// Lets them use another tree instead of the one with a name.
    ///
    /// Gives the tree that they have used so far, if it is another one. Whoever calls this has to break off whatever
    /// goes on in it.
    #[must_use]
    pub fn set_own_tree(&mut self, name: Name, tree: Name) -> Option<Name> {
        let before = self.own_tree(name);
        match self.own_trees.iter_mut().find(|(known, _)| *known == name) {
            Some((_, known)) => *known = tree,
            None => self.own_trees.push((name, tree)),
        }
        Some(before.unwrap_or(name)).filter(|before| *before != tree)
    }

    /// Lets them use the usual tree again. Gives the one that they have used so far, as [`set_own_tree`] does.
    ///
    /// [`set_own_tree`]: Self::set_own_tree
    #[must_use]
    pub fn forget_own_tree(&mut self, name: Name) -> Option<Name> {
        let before = self.own_tree(name);
        self.own_trees.retain(|(known, _)| *known != name);
        before
    }

    /// What the fighter itself does when it hears of something.
    pub(super) fn hear(&mut self, event: &Event, parts: &mut impl Parts, clock: Clock) {
        match event {
            Event::PathStarted(_) => self.state.past.path_started_at = f4_world::time::TimeStamp::now(clock),
            // Who was only paused on a way just goes on.
            Event::PathChanged { from, to: PathState::Following, .. } if *from != PathState::Paused => {
                parts.follow_path(self);
                self.update_stance(parts);
            }
            _ => {}
        }
    }
}
