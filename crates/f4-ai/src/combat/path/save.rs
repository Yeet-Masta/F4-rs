//! Paths in saves.

use std::sync::Arc;

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_navigation::Path;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{
    Ask, CombatPath, Course, Destination, GuideKey, Kind, Landing, Near, Order, Pace, Queued, Rules, Sharing, Target,
    Ticket,
    kind::{AskKind, DestinationKind},
};
use crate::{
    combat::{
        board::{load_timer, save_timer},
        controller::{Class, Loaded, PathKey, RequestKey, Saved, Thing, Things},
        events::PathState,
        state::Place,
    },
    packages::places::{
        Space,
        saves::{load_count, save_count},
    },
};

/// What stands for a radius that is that of the fighter.
pub(super) const NO_RADIUS: f32 = -1.0;

/// The class of paths that animations go.
const ANIMATED: &str = "CombatAnimatedPath";

/// Saves what belongs to paths, but is not theirs: orders and ways, which have formats of their own, and what other parts
/// of a fight keep about them.
pub trait SavedPaths: Things {
    /// Writes an order, or that there is none. Whoever moves the actor may have saved it already, by its ticket.
    fn save_order(&self, order: Option<&Order>, ticket: Option<Ticket>, writer: &mut Writer<'_>);
    /// Reads what [`save_order`](Self::save_order) wrote. It has a ticket if whoever moves the actor has it too.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<(Order, Option<Ticket>)>>;

    /// Writes a way, or that there is none.
    fn save_way(&self, way: Option<&Path>, writer: &mut Writer<'_>);
    /// Reads what [`save_way`](Self::save_way) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<Arc<Path>>>;

    /// Writes a goal in the air.
    fn save_goal(&self, goal: &f4_navigation::Destination, writer: &mut Writer<'_>);
    /// Reads what [`save_goal`](Self::save_goal) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_goal(&mut self, reader: &mut Reader<'_>) -> Result<f4_navigation::Destination>;

    /// Writes what a [search](AskKind::Search) looks for, or a way [from cover to cover](AskKind::Covered).
    fn save_search(&self, path: &CombatPath, clock: Clock, writer: &mut Writer<'_>);
    /// Reads what [`save_search`](Self::save_search) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_search(&mut self, ask: AskKind, clock: Clock, reader: &mut Reader<'_>) -> Result<()>;

    /// Writes the guides of a path. Each has the next one in it, and the last one has none.
    fn save_guides(&self, guides: &[GuideKey], saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>);
    /// Reads what [`save_guides`](Self::save_guides) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_guides(&mut self, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<Vec<GuideKey>>;

    /// Writes what belongs to a path from cover to cover.
    fn save_cover(&self, path: &CombatPath, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>);
    /// Reads what [`save_cover`](Self::save_cover) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_cover(&mut self, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()>;
}

impl CombatPath {
    /// The class that saves have for it.
    pub fn class(&self) -> Class {
        self.kind().map_or_else(|| Class::named(ANIMATED), Kind::class)
    }

    /// A path with nothing in it, if saves can have such a class. [`load`](Self::load) fills it.
    pub fn of_class(class: Class, actor: ActorKey) -> Option<Self> {
        if class == Class::named(ANIMATED) {
            return Some(Self::animated(actor, Vec3::ZERO, Rules::empty()));
        }
        let Kind { walk, ask, destination } = Kind::of_class(class)?;
        Some(Self::new(actor, empty_ask(ask), empty_destination(destination), walk, Rules::empty()))
    }

    /// Writes it.
    pub fn save(&self, parts: &impl SavedPaths, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        writer.form(parts.id(self.actor.into()));
        for number in [state_number(self.state), state_number(self.last_state), pace_number(self.pace)] {
            writer.bytes(number.to_le_bytes());
        }
        save_timer(self.wait, clock, writer);
        save_numbers([self.trying_since.saved(clock), self.patience.unwrap_or(f32::MIN)], writer);
        writer.bytes(((self.rules.bits() & OWN_RULES) as u32).to_le_bytes());
        parts.save_guides(&self.guides, saved, clock, writer);
        let Course::Asked(ask, destination) = &self.course else {
            if let Course::Animated(destination) = self.course {
                save_numbers(destination.to_array(), writer);
            }
            return;
        };
        if self.is_covered {
            parts.save_cover(self, saved, clock, writer);
        }
        if let Some(sharing) = &self.sharing {
            self.save_sharing(sharing, parts, saved, clock, writer);
        }
        parts.save_order(self.order.as_ref(), self.ticket, writer);
        self.save_ask(ask, parts, clock, writer);
        destination.save(parts, clock, writer);
        if self.own_stage() == PathState::Built {
            parts.save_way(self.found().map(Arc::as_ref), writer);
        }
    }

    fn save_sharing(
        &self,
        sharing: &Sharing,
        parts: &impl SavedPaths,
        saved: &mut Saved,
        clock: Clock,
        writer: &mut Writer<'_>,
    ) {
        parts.save_way(sharing.way.as_deref(), writer);
        for path in [sharing.meeting, sharing.partner_path, sharing.follow_path] {
            saved.save(path.map(Thing::Path), parts, clock, writer);
        }
        saved.save_mention(sharing.request.map(Thing::Request), parts, writer);
        save_count(sharing.partners.len(), writer);
        for partner in &sharing.partners {
            writer.form(parts.id((*partner).into()));
        }
        writer.bytes(state_number(sharing.stage).to_le_bytes());
        writer.bytes(((self.rules.bits() >> 32) as u32).to_le_bytes());
        save_timer(sharing.look, clock, writer);
        save_numbers([sharing.length, sharing.follow_length], writer);
    }

    fn save_ask(&self, ask: &Ask, parts: &impl SavedPaths, clock: Clock, writer: &mut Writer<'_>) {
        match ask {
            Ask::Fly | Ask::ToAny | Ask::Turn | Ask::Walk | Ask::GoStraight => {}
            Ask::AttackFromAir(target) => save_thing(*target, parts, writer),
            Ask::Hover(goals) => {
                save_count(goals.len(), writer);
                goals.iter().for_each(|goal| parts.save_goal(goal, writer));
            }
            Ask::Land(landing) => {
                save_thing(landing.at, parts, writer);
                save_numbers([landing.heading], writer);
                writer.bytes(landing.manner.to_le_bytes());
                save_numbers([landing.search_radius], writer);
            }
            Ask::Orbit(radius) => save_numbers([*radius], writer),
            Ask::ToCheapest(costs) => {
                save_count(costs.len(), writer);
                costs.iter().for_each(|cost| save_numbers([*cost], writer));
            }
            Ask::Covered | Ask::LookFor(_) => parts.save_search(self, clock, writer),
        }
    }

    /// Reads what [`save`](Self::save) wrote, into a path [of the same class](Self::of_class). A search that was not over
    /// goes on with [`resume_search`](Self::resume_search).
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        &mut self,
        parts: &mut impl SavedPaths,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<()> {
        // Nobody has the key of who is gone. Without an actor, the path does nothing any more.
        self.actor = parts.actor(reader.form()?).unwrap_or_default();
        self.state = state(reader.read()?)?;
        self.last_state = state(reader.read()?)?;
        self.pace = pace(reader.read()?)?;
        self.wait = load_timer(clock, reader)?;
        let [since, patience]: [f32; 2] = reader.read()?;
        self.trying_since = TimeStamp::from_saved(since, clock);
        self.patience = (patience > f32::MIN).then_some(patience);
        self.rules = Rules::from_bits_retain(u64::from(reader.read::<u32>()?));
        self.guides = parts.load_guides(loaded, clock, reader)?;
        if let Course::Animated(destination) = &mut self.course {
            *destination = Vec3::from_array(reader.read()?);
            return Ok(());
        }
        if self.is_covered {
            parts.load_cover(loaded, clock, reader)?;
        }
        if let Some(sharing) = &mut self.sharing {
            let needs = sharing.load(parts, loaded, clock, reader)?;
            self.rules |= Rules::from_bits_retain(u64::from(needs) << 32);
        }
        (self.order, self.ticket) =
            parts.load_order(reader)?.map_or((None, None), |(order, ticket)| (Some(order), ticket));
        if let Some(order) = &self.order {
            self.rules |= order.rules;
        }
        if let Course::Asked(ask, destination) = &mut self.course {
            ask.load(parts, clock, reader)?;
            destination.load(parts, clock, reader)?;
        }
        if self.own_stage() == PathState::Built {
            self.queued = parts.load_way(reader)?.map_or(Queued::Nothing, Queued::Found);
        }
        Ok(())
    }
}

impl Sharing {
    /// Reads it. Also gives the rules about partners.
    fn load(
        &mut self,
        parts: &mut impl SavedPaths,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<u32> {
        self.way = parts.load_way(reader)?;
        self.meeting = load_path(parts, loaded, clock, reader)?;
        self.partner_path = load_path(parts, loaded, clock, reader)?;
        self.follow_path = load_path(parts, loaded, clock, reader)?;
        self.request = load_request(parts, loaded, reader)?;
        self.partners.clear();
        for _ in 0..load_count(reader)? {
            self.partners.push(parts.actor(reader.form()?).unwrap_or_default());
        }
        self.stage = state(reader.read()?)?;
        let needs = reader.read()?;
        self.look = load_timer(clock, reader)?;
        [self.length, self.follow_length] = reader.read()?;
        Ok(needs)
    }
}

impl Ask {
    fn load(&mut self, parts: &mut impl SavedPaths, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        match self {
            Self::Fly | Self::ToAny | Self::Turn | Self::Walk | Self::GoStraight => {}
            Self::AttackFromAir(target) => *target = parts.reference(reader.form()?),
            Self::Hover(goals) => {
                *goals = (0..load_count(reader)?).map(|_| parts.load_goal(reader)).collect::<Result<_>>()?;
            }
            Self::Land(landing) => {
                let at = parts.reference(reader.form()?);
                let (heading, manner, search_radius) = (reader.read()?, reader.read()?, reader.read()?);
                *landing = Landing { at, heading, manner, search_radius };
            }
            Self::Orbit(radius) => *radius = reader.read()?,
            Self::ToCheapest(costs) => {
                *costs = (0..load_count(reader)?).map(|_| reader.read()).collect::<Result<_>>()?;
            }
            Self::Covered | Self::LookFor(_) => parts.load_search(self.kind(), clock, reader)?,
        }
        Ok(())
    }
}

impl Destination {
    fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        match self {
            Self::Nowhere => {}
            Self::Place(near) => near.save(writer),
            Self::Places(places) => {
                save_count(places.len(), writer);
                places.iter().for_each(|near| near.save(writer));
            }
            Self::Thing(target) => target.save(things, clock, writer),
            Self::Things { target, all } => {
                target.save(things, clock, writer);
                save_count(all.len(), writer);
                for (thing, radius) in all {
                    save_thing(*thing, things, writer);
                    save_numbers([radius.unwrap_or(NO_RADIUS)], writer);
                }
            }
            Self::Person { target, height } => {
                target.save(things, clock, writer);
                save_numbers([*height], writer);
            }
            Self::Leader { target, height, heading } => {
                target.save(things, clock, writer);
                save_numbers([*height, *heading], writer);
            }
        }
    }

    fn load(&mut self, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        match self {
            Self::Nowhere => {}
            Self::Place(near) => *near = Near::load(things, reader)?,
            Self::Places(places) => {
                *places = (0..load_count(reader)?).map(|_| Near::load(things, reader)).collect::<Result<_>>()?;
            }
            Self::Thing(target) => *target = Target::load(things, clock, reader)?,
            Self::Things { target, all } => {
                *target = Target::load(things, clock, reader)?;
                all.clear();
                for _ in 0..load_count(reader)? {
                    all.push((things.reference(reader.form()?), radius(reader.read()?)));
                }
            }
            Self::Person { target, height } => {
                *target = Target::load(things, clock, reader)?;
                *height = reader.read()?;
            }
            Self::Leader { target, height, heading } => {
                *target = Target::load(things, clock, reader)?;
                [*height, *heading] = reader.read()?;
            }
        }
        Ok(())
    }
}

impl Near {
    fn save(self, writer: &mut Writer<'_>) {
        save_numbers(self.place.position.to_array(), writer);
        writer.form(match self.place.space {
            Some(Space::Room(room)) => room.id,
            Some(Space::World(world)) => world.id,
            None => FormId(0),
        });
        save_numbers([self.radius.unwrap_or(NO_RADIUS)], writer);
    }

    fn load(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Self> {
        let position = Vec3::from_array(reader.read()?);
        let place = Place { position, space: things.space(reader.form()?) };
        Ok(Self { place, radius: radius(reader.read()?) })
    }
}

impl Target {
    fn save(self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        self.near.save(writer);
        save_thing(self.thing, things, writer);
        save_timer(self.look, clock, writer);
    }

    fn load(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let near = Near::load(things, reader)?;
        let thing = things.reference(reader.form()?);
        Ok(Self { near, thing, look: load_timer(clock, reader)? })
    }
}

/// The rules that belong to the path itself. Those for the search are saved with the order.
const OWN_RULES: u64 = 0xfff8;

fn save_numbers<const N: usize>(numbers: [f32; N], writer: &mut Writer<'_>) {
    numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn save_thing(thing: Option<ReferenceKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    writer.form(thing.map_or(FormId(0), |thing| things.id(thing)));
}

fn radius(number: f32) -> Option<f32> {
    (number >= 0.0).then_some(number)
}

fn load_path(
    parts: &mut impl SavedPaths,
    loaded: &mut Loaded,
    clock: Clock,
    reader: &mut Reader<'_>,
) -> Result<Option<PathKey>> {
    Ok(loaded.load(parts, clock, reader)?.and_then(|thing| if let Thing::Path(key) = thing { Some(key) } else { None }))
}

fn load_request(
    parts: &mut impl SavedPaths,
    loaded: &mut Loaded,
    reader: &mut Reader<'_>,
) -> Result<Option<RequestKey>> {
    let thing = loaded.load_mention(parts, reader)?;
    Ok(thing.and_then(|thing| if let Thing::Request(key) = thing { Some(key) } else { None }))
}

fn empty_ask(kind: AskKind) -> Ask {
    match kind {
        AskKind::Covered => Ask::Covered,
        AskKind::Flight => Ask::Fly,
        AskKind::FlyingAttack => Ask::AttackFromAir(None),
        AskKind::Hover => Ask::Hover(Vec::new()),
        AskKind::Landing => Ask::Land(Landing { at: None, heading: 0.0, manner: 0, search_radius: 0.0 }),
        AskKind::MultiGoal => Ask::ToAny,
        AskKind::Orbit => Ask::Orbit(0.0),
        AskKind::RotatePath => Ask::Turn,
        AskKind::Standard => Ask::Walk,
        AskKind::StraightPath => Ask::GoStraight,
        AskKind::WeightedMultiGoal => Ask::ToCheapest(Vec::new()),
        AskKind::Search(search) => Ask::LookFor(search),
    }
}

fn empty_destination(kind: DestinationKind) -> Destination {
    let target = Target::unknown();
    match kind {
        DestinationKind::None => Destination::Nowhere,
        DestinationKind::Location => Destination::Place(target.near),
        DestinationKind::Locations => Destination::Places(Vec::new()),
        DestinationKind::Ref => Destination::Thing(target),
        DestinationKind::Refs => Destination::Things { target, all: Vec::new() },
        DestinationKind::Actor => Destination::Person { target, height: 0.0 },
        DestinationKind::FollowActor => Destination::Leader { target, height: 0.0, heading: 0.0 },
    }
}

const STATES: [PathState; 10] = [
    PathState::None,
    PathState::Building,
    PathState::Following,
    PathState::Retrying,
    PathState::Paused,
    PathState::Completed,
    PathState::Failed,
    PathState::Queued,
    PathState::Built,
    PathState::Requeuing,
];

const PACES: [Pace; 8] =
    [Pace::None, Pace::Walk, Pace::FastWalk, Pace::Jog, Pace::SlowRun, Pace::Run, Pace::FastRun, Pace::Sprint];

fn state_number(state: PathState) -> u32 {
    // Both lists are in the order of the original, and so are the variants.
    state as u32
}

fn pace_number(pace: Pace) -> u32 {
    pace as u32
}

fn state(number: u32) -> Result<PathState> {
    STATES.get(number as usize).copied().ok_or_else(|| unknown("state of a path", number))
}

fn pace(number: u32) -> Result<Pace> {
    PACES.get(number as usize).copied().ok_or_else(|| unknown("pace", number))
}

fn unknown(what: &str, number: u32) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: format!("there is no {what} with the number {number}") }
}

#[cfg(test)]
mod tests {
    use super::{PACES, STATES, pace_number, state_number};

    #[test]
    fn numbers_fit_the_lists() {
        assert!(STATES.iter().enumerate().all(|(number, state)| state_number(*state) as usize == number));
        assert!(PACES.iter().enumerate().all(|(number, pace)| pace_number(*pace) as usize == number));
    }
}
