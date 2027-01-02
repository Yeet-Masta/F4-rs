//! What the frame of a fight asks of everything else that belongs to a fighter.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};

use super::{Acting, Lent, Senses, World, mind::Steps, of_parts};
use crate::{
    combat::{
        aim::{self, Aimer},
        area::{AreaNews, Purpose},
        board::{Board, keys},
        controller::{
            AimKey, AimManner, AreaKey, Boards, Condition, DangerReport, Fighter, Line, LookAt, Mood, Parts, Readiness,
            SelectorKey, StanceStep, Thing, ViewKey,
        },
        events::{Event, HoldArea, Listener},
        group,
        state::{Report, Weighing},
        target::Choosing,
        tree::{Machine, Moment},
    },
    detection::Awareness,
};

/// Passes questions on to the world.
macro_rules! ask_world {
    (
        $of:ident
        asks { $(fn $ask:ident($($arg:ident: $type:ty),*) $(-> $answer:ty)?;)* }
        does { $(fn $deed:ident($($with:ident: $kind:ty),*) $(-> $result:ty)?;)* }
    ) => {
        $(fn $ask(&self, $($arg: $type),*) $(-> $answer)? { Senses::$ask(&self.tools.lent.world, $($arg),*) })*
        $(fn $deed(&mut self, $($with: $kind),*) $(-> $result)? {
            Senses::$deed(&mut self.tools.lent.world, $($with),*)
        })*
    };
}

impl<W: World, S: Steps<Self>> Parts for Acting<W, S> {
    of_parts!(ask_world);

    fn is_dead(&self, actor: ActorKey) -> bool {
        group::Scene::is_dead(&self.tools.lent.world, actor)
    }

    fn look(&mut self, fighter: &Fighter, target: ActorKey) -> Option<Awareness> {
        group::Scene::look(&mut self.tools.lent.world, fighter.actor, target)
    }

    fn is_quiet(&self, fighter: &Fighter, line: Line) -> bool {
        let Lent { field, tick, .. } = &self.tools.lent;
        let nobody = Board::default();
        let group = field.fights.group(fighter.group).map_or(&nobody, |group| &group.board);
        !line.is_due(&fighter.board, group, None, tick.clock)
    }

    fn say(&mut self, fighter: &mut Fighter, line: Line, interrupts: bool, quiet_for: Option<f32>) -> bool {
        let settings = &self.guide.rules.fight.lines;
        let Lent { field, world, random, tick } = &mut self.tools.lent;
        // The board of the group is elsewhere for a moment, as those of all fights lie side by side.
        let mut group_board =
            field.fights.group_mut(fighter.group).map(|group| std::mem::take(&mut group.board)).unwrap_or_default();
        let mut boards = Boards { own: &mut fighter.board, group: &mut group_board, all: &mut field.fights.board };
        let [distance_squared, audible] = world.hearing();
        let was_said = line.can_be_heard(&boards, quiet_for, distance_squared, audible, settings, tick.clock) && {
            let words = world.find_words(line);
            line.say(words, |words| world.speak(words, interrupts), &mut boards, settings, random, tick.clock)
        };
        if let Some(group) = field.fights.group_mut(fighter.group) {
            group.board = group_board;
        }
        was_said
    }

    fn postpone(&mut self, fighter: &mut Fighter, line: Line, [min, max]: [f32; 2]) {
        let settings = &self.guide.rules.fight.lines;
        let Lent { random, tick, .. } = &mut self.tools.lent;
        let seconds = random.between(min, max);
        line.keep_quiet(Some(seconds), &mut fighter.board, settings, random, tick.clock);
    }

    fn report(&self, fighter: &Fighter, target: ActorKey) -> Report {
        let group = self.tools.lent.field.fights.group(fighter.group);
        group.and_then(|group| group.target(target)).map_or(Report::NOTHING, group::Target::report)
    }

    fn was_observed(&self, fighter: &Fighter, target: ActorKey) -> bool {
        let group = self.tools.lent.field.fights.group(fighter.group);
        group.and_then(|group| group.target(target)).is_some_and(group::Target::is_observed)
    }

    fn is_searching(&self, fighter: &Fighter) -> bool {
        self.tools.is_searching(fighter.group)
    }

    fn count_attacker(&mut self, fighter: &Fighter, target: ActorKey, attacks: bool) {
        let Some(group) = self.tools.lent.field.fights.group_mut(fighter.group) else { return };
        if attacks { group.add_attacker(target) } else { group.remove_attacker(target) }
    }

    fn tell_group_of_attack(&mut self, fighter: &Fighter, attacker: ActorKey) {
        let settings = &self.guide.rules.squads;
        let Lent { field, world, random, tick } = &mut self.tools.lent;
        let Some(squad) = field.fights.group_mut(fighter.group) else { return };
        let clusters = &mut field.clusters;
        let mut moment = group::Moment { scene: world, clusters, settings, random, clock: tick.clock };
        squad.be_attacked(fighter.actor, attacker, &mut moment);
    }

    fn prepare_weapons(&mut self, fighter: &mut Fighter) {
        self.tools.lent.world.attend(fighter);
        self.tools.weapons.prepare(&mut self.tools.lent.world, &self.guide.rules.weapons);
    }

    fn update_weapons(&mut self, fighter: &mut Fighter) {
        let Lent { world, tick, .. } = &mut self.tools.lent;
        world.attend(fighter);
        self.tools.weapons.update(world, &self.guide.rules.weapons, tick.clock);
    }

    fn renew_weapons(&mut self, _: &mut Fighter, has_new_style: bool) {
        let clock = self.tools.lent.tick.clock;
        if has_new_style {
            self.tools.weapons.start_over(&self.guide.rules.weapons, clock);
        } else {
            self.tools.weapons.choose_soon(clock);
        }
    }

    fn update_tree(&mut self, fighter: &mut Fighter) {
        self.walk(fighter, Machine::update);
    }

    fn restart_tree(&mut self, fighter: &mut Fighter) {
        self.restart(fighter);
    }

    fn abort_tree(&mut self, fighter: &mut Fighter, tree: Name) {
        self.walk(fighter, |machine, moment| {
            if let Some(root) = moment.forest.root(tree) {
                machine.abort_at(root);
            }
        });
    }

    fn end_tree(&mut self, fighter: &mut Fighter) {
        self.walk(fighter, Machine::stop);
    }

    fn update_area(&mut self, fighter: &mut Fighter, key: AreaKey) -> Option<u32> {
        let settings = &self.guide.rules.areas;
        let Lent { field, world, tick, .. } = &mut self.tools.lent;
        let group = field.fights.group(fighter.group);
        let target = group.zip(fighter.target()).and_then(|(group, target)| group.target(target));
        let news = field.areas.get_mut(key)?.update(fighter, target, world, settings, tick.clock);
        self.tell_of_area(key, news, fighter);
        self.tools.lent.field.areas.get(key)?.current_rank()
    }

    fn update_selector(&mut self, fighter: &mut Fighter, selector: SelectorKey) -> u32 {
        let Lent { field, world, .. } = &mut self.tools.lent;
        let Some(selector) = field.selectors.get_mut(selector) else { return 0 };
        if let Some(group) = field.fights.group(fighter.group) {
            selector.update(group, world);
        }
        selector.rank()
    }

    fn select(&mut self, fighter: &Fighter, selector: SelectorKey) -> Option<ActorKey> {
        let settings = &self.guide.rules.selectors;
        let Lent { field, world, random, tick } = &mut self.tools.lent;
        let squad = field.fights.group(fighter.group)?;
        let (areas, places) = (&field.areas, &field.places);
        let choosing = Choosing { fighter, squad, areas, places, scene: &*world, settings, clock: tick.clock };
        field.selectors.get_mut(selector)?.select(&choosing, random)
    }

    fn is_valid_target(&self, fighter: &Fighter, target: ActorKey) -> bool {
        let Lent { field, world, .. } = &self.tools.lent;
        field.fights.group(fighter.group).is_some_and(|group| group.is_valid_target(target, world))
    }

    fn update_aim(&mut self, fighter: &mut Fighter, aim: AimKey) {
        self.tools.with_aim(aim, Aimer::from(&*fighter), aim::Aim::update_if_due);
    }

    fn rank_aim(&self, aim: AimKey) -> Option<[u32; 2]> {
        self.tools.aims.get(aim)?.ranks()
    }

    fn renew_aim(&mut self, fighter: &Fighter, aim: AimKey) {
        self.tools.with_aim(aim, Aimer::from(fighter), aim::Aim::renew);
    }

    fn is_aim_new(&self, aim: AimKey, clock: Clock) -> bool {
        self.tools.aims.get(aim).is_some_and(|aim| aim.is_new(clock))
    }

    fn aim_manner(&self, _: &Fighter, aim: AimKey) -> AimManner {
        let world = &self.tools.lent.world;
        let aim = self.tools.aims.get(aim);
        aim.map_or(AimManner::Free, |aim| aim.body_manner(world.arm_reach(), world.race_tolerance()))
    }

    fn update_view(&mut self, fighter: &mut Fighter, key: ViewKey) -> Option<u32> {
        let (views, fight) = (&self.guide.rules.views, &self.guide.rules.fight);
        let Lent { world, random, tick, .. } = &mut self.tools.lent;
        let settings = &self.tools.aim_settings;
        let aimer = Aimer::from(&*fighter);
        let mut moment = aim::Moment { aimer, world, settings, random, clock: tick.clock, seconds: tick.seconds };
        let aim = fighter.current_aim().and_then(|aim| self.tools.aims.get(aim));
        let view = self.views.get_mut(key)?;
        view.update(aim, views, &fight.visibility, &mut moment);
        let rank = view.rank();
        if view.has_ended() && matches!(view.gaze, aim::Gaze::Glance { .. }) {
            self.views.remove(key);
            fighter.views.remove(key);
            fighter.kept.retain(|&kept| kept != Thing::View(key));
        }
        rank.map(|rank| rank as u32)
    }

    fn end_aim(&mut self, _: &Fighter, aim: AimKey) {
        self.tools.aims.remove(aim, &mut self.tools.lent.world);
    }

    fn end_view(&mut self, _: &Fighter, view: ViewKey) {
        self.views.remove(view);
    }

    fn end_area(&mut self, _: &Fighter, area: AreaKey) {
        self.tools.lent.field.areas.remove(area);
    }

    fn end_selector(&mut self, _: &Fighter, selector: SelectorKey) {
        // The fighter goes as well, and with them their lists.
        self.tools.lent.field.selectors.remove(&mut self.blank(), selector);
    }

    fn hear(&mut self, fighter: &mut Fighter, listener: Listener, event: &Event) {
        match (listener, event) {
            (Listener::Fighter, _) => {}
            (Listener::Tree, _) if self.is_walking => self.news.push(event.clone()),
            (Listener::Tree, _) => self.walk(fighter, |machine, moment| machine.tell(event, moment)),
            (Listener::Area(key), _) => {
                let news = self.tell_area(key, event, fighter);
                self.tell_of_area(key, news, fighter);
            }
            (Listener::View(view), Event::PathChanged { from, to, .. }) => {
                if let Some(view) = self.views.get_mut(view) {
                    view.change_way(*from, *to);
                }
            }
            (Listener::Selector(selector), Event::UnreachableTarget { target, .. }) => {
                if let Some(selector) = self.tools.lent.field.selectors.get_mut(selector) {
                    selector.hear_unreachable(*target);
                }
            }
            (Listener::Places, _) => self.tell_places(event, fighter),
            (Listener::View(_) | Listener::Selector(_), _) => {}
        }
    }
}

impl<W: World, S: Steps<Self>> Acting<W, S> {
    /// Lets the machine do something. The fighter is in their place meanwhile, as the trees ask for them there.
    pub(super) fn walk(&mut self, fighter: &mut Fighter, act: impl FnOnce(&mut Machine<Self>, &mut Moment<'_, Self>)) {
        if self.is_walking {
            // Nothing that a task does breaks off the trees in which it is.
            return;
        }
        std::mem::swap(&mut self.fighter, fighter);
        self.is_walking = true;
        self.tools.lent.world.attend(&self.fighter);
        let guide = Arc::clone(&self.guide);
        let clock = self.tools.lent.tick.clock;
        let mut machine = std::mem::take(&mut self.machine);
        // The dice go along. Whatever asks for some without them gets others.
        let spare = Random::new(self.tools.lent.random.clone().number());
        let mut random = std::mem::replace(&mut self.tools.lent.random, spare);
        act(&mut machine, &mut Moment { forest: &guide.trees, clock, random: &mut random, mind: self });
        while !self.news.is_empty() {
            for event in std::mem::take(&mut self.news) {
                machine.tell(&event, &mut Moment { forest: &guide.trees, clock, random: &mut random, mind: self });
            }
        }
        self.tools.lent.random = random;
        self.machine = machine;
        self.is_walking = false;
        std::mem::swap(&mut self.fighter, fighter);
    }

    /// Tells an area what happened, if it cares for that.
    fn tell_area(&mut self, key: AreaKey, event: &Event, fighter: &Fighter) -> Vec<AreaNews> {
        let Lent { field, world, .. } = &mut self.tools.lent;
        let Some(area) = field.areas.get_mut(key) else { return Vec::new() };
        match event {
            Event::Killed { actor, .. } => area.hear_death(group::Scene::place(world, *actor).position),
            Event::GroupMerged { new, .. } => {
                let lost = field.fights.group(*new).and_then(|group| group.board.get(keys::LOST_AREAS));
                area.hear_merge(lost.map_or(&[], Vec::as_slice))
            }
            Event::HoldAreaInvalidated { actor, area: given_up, purpose } if *actor != fighter.actor => {
                area.hear_given_up(*given_up, *purpose)
            }
            _ => Vec::new(),
        }
    }

    /// Tells everybody what came of an area.
    fn tell_of_area(&mut self, key: AreaKey, news: Vec<AreaNews>, fighter: &mut Fighter) {
        for news in news {
            let event = news.event(fighter.actor);
            match news {
                AreaNews::Moved if fighter.areas.best() == Some(key) => {
                    let clock = self.tools.lent.tick.clock;
                    fighter.tell(&event, self, clock);
                }
                AreaNews::Moved => {}
                AreaNews::GivenUp { area, purpose } => {
                    let Lent { field, world, .. } = &mut self.tools.lent;
                    let Some(group) = field.fights.group_mut(fighter.group) else { continue };
                    if let (Some(area), HoldArea::UntilEngaged) = (area, purpose) {
                        group.board.add(keys::LOST_AREAS, area);
                    }
                    group.tell(&event, Some(fighter.actor), world);
                }
            }
        }
    }

    /// Tells the map of places where the fighter goes.
    fn tell_places(&mut self, event: &Event, fighter: &Fighter) {
        let settings = &self.guide.rules.places;
        let Lent { field, world, .. } = &mut self.tools.lent;
        let (actor, radius) = (fighter.actor, world.radius());
        match event {
            Event::Moved { to, .. } => {
                field.places.take(actor, Purpose::Main, *to, radius, settings);
            }
            Event::PathChanged { from, to, .. } => {
                let here = group::Scene::place(world, actor).position;
                field.places.follow_way(actor, &world.way(*from, *to), here, radius, settings);
            }
            _ => {}
        }
    }
}
