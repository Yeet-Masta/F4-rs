//! What people remember who walk with others or about, in saves.

use f4_formats::Result;
use f4_navigation::Path;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{
    escort::{Escort, Escorter},
    follow::{Companion, Ends, Follow, FollowSettings, Inputs, Next},
    order::{Order, WayKey},
    patrol::{Ahead, Patrol, Sought},
    route::Route,
    wander::{Asked, Wander},
};
use crate::packages::{
    places::{
        Area, Surroundings,
        saves::{load_count, save_count},
    },
    range::Moment,
};

/// Ways in saves.
///
/// A save has each way only once, however many parts of somebody it belongs to. So whoever has the ways writes them, and
/// also what was asked for them.
pub trait SavedWays {
    /// Writes what was asked for a way, or that there is none.
    fn save_way(&mut self, way: Option<WayKey>, writer: &mut Writer<'_>);

    /// Reads that.
    ///
    /// # Errors
    ///
    /// If the data is broken. This is so for all that are read here.
    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<WayKey>>;

    /// Whether a way that was read is a search for any place to go to.
    fn is_search(&self, way: WayKey) -> bool;

    /// Writes what is asked for a way that nobody goes yet, or that there is none.
    fn save_order(&mut self, order: Option<&Order>, writer: &mut Writer<'_>);

    /// Reads that.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<Order>>;

    /// Writes a way that was found, or that there is none.
    fn save_path(&mut self, path: Option<&Path>, writer: &mut Writer<'_>);

    /// Reads that.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_path(&mut self, reader: &mut Reader<'_>) -> Result<Option<Path>>;
}

/// What people do at the points of their patrol, in saves. Procedures of their own remember that.
pub trait SavedStays: SavedWays {
    /// Writes what somebody does at an idle marker.
    fn save_marker(&mut self, writer: &mut Writer<'_>);

    /// Reads that.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_marker(&mut self, reader: &mut Reader<'_>) -> Result<()>;

    /// Writes how far somebody is with sitting down.
    fn save_sitting(&mut self, writer: &mut Writer<'_>);

    /// Reads that.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_sitting(&mut self, reader: &mut Reader<'_>) -> Result<()>;
}

pub(super) fn save_flags<const N: usize>(flags: [bool; N], writer: &mut Writer<'_>) {
    writer.bytes(flags.map(u8::from));
}

pub(super) fn load_flags<const N: usize>(reader: &mut Reader<'_>) -> Result<[bool; N]> {
    Ok(reader.bytes(N)?.first_chunk::<N>().map_or([false; N], |flags| flags.map(|flag| flag != 0)))
}

fn save_number(number: f32, writer: &mut Writer<'_>) {
    writer.bytes(number.to_le_bytes());
}

/// Saves have how many seconds are left until a moment.
fn save_moment(moment: Moment, now: f32, writer: &mut Writer<'_>) {
    save_number(moment.seconds_left(now), writer);
}

fn load_moment(now: f32, reader: &mut Reader<'_>) -> Result<Moment> {
    Ok(Moment::after(now, reader.read()?))
}

impl Follow {
    /// Writes it into a save.
    pub fn save(&self, world: &impl Surroundings, ways: &mut impl SavedWays, writer: &mut Writer<'_>) {
        writer.form(self.leader.and_then(|leader| world.id(leader)).unwrap_or_default());
        let Inputs { needs_sight, accompanies, until_seen, warns, protects, ends, .. } = &self.inputs;
        for area in [&ends.follower_at, &ends.leader_at, &ends.leader_leaves] {
            Area::save(area.as_ref(), world, writer);
        }
        for number in [self.seconds_unseen, self.range[0], self.range[1]] {
            save_number(number, writer);
        }
        ways.save_way(self.way, writer);
        save_flags([*needs_sight, *accompanies, *until_seen, *warns, *protects], writer);
        let next = self.next.as_ref();
        ways.save_order(next.map(|next| &next.order), writer);
        ways.save_path(next.and_then(|next| next.path.as_ref()), writer);
        // The smallest number stands for the end of the way.
        save_number(next.and_then(|next| next.joins_at).unwrap_or(f32::MIN), writer);
        save_flags([self.is_leader_free], writer);
    }

    /// Reads it from a save. [`Self::after_loading`] has to follow once everything is loaded.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, ways: &mut impl SavedWays, reader: &mut Reader<'_>) -> Result<Self> {
        let leader = world.reference(reader.form()?);
        let mut area = || Area::load(world, reader);
        let ends = Ends { follower_at: area()?, leader_at: area()?, leader_leaves: area()? };
        let [seconds_unseen, one, other] = reader.read()?;
        let way = ways.load_way(reader)?;
        let [needs_sight, accompanies, until_seen, warns, protects] = load_flags(reader)?;
        let (order, path) = (ways.load_order(reader)?, ways.load_path(reader)?);
        let joins_at = Some(reader.read()?).filter(|&mark| mark != f32::MIN);
        let [is_leader_free] = load_flags(reader)?;
        Ok(Self {
            leader,
            inputs: Inputs { needs_sight, accompanies, until_seen, warns, protects, ends, ..Inputs::default() },
            range: if one > other { [other, one] } else { [one, other] },
            way,
            next: order.map(|order| Next { order, search: None, path, joins_at }),
            is_leader_free,
            seconds_unseen,
            ..Self::default()
        })
    }

    /// Goes on after loading.
    pub fn after_loading(&mut self, settings: &FollowSettings, companion: &mut impl Companion) {
        companion.set_leader(self.leader);
        if self.is_leader_free && !settings.leads_freely {
            (self.is_leader_free, self.next) = (false, None);
        }
        if self.is_leader_free
            && let Some(next) = self.next.as_mut().filter(|next| next.path.is_none())
        {
            next.search = Some(companion.prepare(&next.order));
        }
    }
}

impl Wander {
    /// Writes it into a save. `now` is the time on the clock of the AI, in seconds.
    pub fn save(&self, now: f32, world: &impl Surroundings, ways: &mut impl SavedWays, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), world, writer);
        save_moment(self.pause, now, writer);
        save_flags([self.prefers_roads], writer);
        save_number(self.least_distance, writer);
        ways.save_way(self.asked.map(|(Asked::Way(way) | Asked::Search(way))| way), writer);
    }

    /// Reads it from a save.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        now: f32,
        world: &impl Surroundings,
        ways: &mut impl SavedWays,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let (area, pause) = (Area::load(world, reader)?, load_moment(now, reader)?);
        let [prefers_roads] = load_flags(reader)?;
        let least_distance = reader.read()?;
        let asked = ways.load_way(reader)?;
        let asked = asked.map(|way| if ways.is_search(way) { Asked::Search(way) } else { Asked::Way(way) });
        Ok(Self { area, pause, least_distance, prefers_roads, asked, frames_waited: 0 })
    }
}

impl Escort {
    /// Writes it into a save. `now` is the time on the clock of the AI, in seconds.
    pub fn save(&self, now: f32, world: &impl Surroundings, ways: &mut impl SavedWays, writer: &mut Writer<'_>) {
        Area::save(self.goal.as_ref(), world, writer);
        save_count(self.escorted.len(), writer);
        for &person in &self.escorted {
            writer.form(world.id(person).unwrap_or_default());
        }
        save_flags([self.has_begun, self.prefers_roads], writer);
        ways.save_way(self.way, writer);
        save_number(self.delay, writer);
        save_moment(self.next_wave, now, writer);
        save_flags([self.waits, self.has_arrived, self.is_done], writer);
        for distance in self.distances {
            save_number(distance, writer);
        }
    }

    /// Reads it from a save, without those who are gone. [`Self::after_loading`] has to follow once everything is loaded.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        now: f32,
        world: &impl Surroundings,
        ways: &mut impl SavedWays,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        /// Since these versions, a save says whether somebody has arrived, and who was done before does not begin again.
        const SAYS_ARRIVED: u8 = 0x25;
        const GOES_ON_WHEN_DONE: u8 = 0x17;

        let goal = Area::load(world, reader)?;
        let mut escorted = Vec::new();
        for _ in 0..load_count(reader)? {
            escorted.extend(world.reference(reader.form()?));
        }
        let [has_begun, prefers_roads] = load_flags(reader)?;
        let way = ways.load_way(reader)?;
        let (delay, next_wave) = (reader.read()?, load_moment(now, reader)?);
        let [waits] = load_flags(reader)?;
        let [has_arrived] = if reader.version() >= SAYS_ARRIVED { load_flags(reader)? } else { [false] };
        let [is_done] = load_flags(reader)?;
        let distances = reader.read()?;
        let begins_again = is_done && reader.version() < GOES_ON_WHEN_DONE;
        Ok(Self {
            goal,
            escorted,
            way,
            is_measuring: false,
            delay,
            next_wave,
            distances,
            has_begun: has_begun && !begins_again,
            prefers_roads,
            waits,
            has_arrived,
            is_done: is_done && !begins_again,
        })
    }

    /// Goes on after loading.
    pub fn after_loading(&self, escorter: &mut impl Escorter) {
        let is_player = |&person: &ReferenceKey| escorter.escorted(person).is_some_and(|escorted| escorted.is_player);
        let escorts_player = self.escorted.iter().any(is_player);
        escorter.set_escorts_player(escorts_player);
    }
}

impl Patrol {
    /// Writes it into a save.
    pub fn save(&self, world: &impl Surroundings, stays: &mut impl SavedStays, writer: &mut Writer<'_>) {
        save_number(self.radius, writer);
        self.route.save(|point| world.id(point), writer);
        save_flags([self.uses_marker], writer);
        if self.uses_marker {
            stays.save_marker(writer);
        }
        save_flags([self.sits_down], writer);
        if self.sits_down {
            stays.save_sitting(writer);
        }
        stays.save_way(self.way, writer);
        save_flags([self.passes, self.is_done, self.takes_off], writer);
        let Ahead { next, path, arrival, departure, .. } = &self.ahead;
        let order = |sought: &Option<Sought>| sought.map(|sought| sought.order);
        stays.save_order(order(next).as_ref(), writer);
        stays.save_path(path.as_ref(), writer);
        stays.save_order(order(arrival).as_ref(), writer);
        stays.save_order(order(departure).as_ref(), writer);
    }

    /// Reads it from a save. [`Self::after_loading`] has to follow once everything is loaded.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, stays: &mut impl SavedStays, reader: &mut Reader<'_>) -> Result<Self> {
        let radius = reader.read()?;
        let route = Route::load(|number| world.reference(number), reader)?;
        let [uses_marker] = load_flags(reader)?;
        if uses_marker {
            stays.load_marker(reader)?;
        }
        let [sits_down] = load_flags(reader)?;
        if sits_down {
            stays.load_sitting(reader)?;
        }
        let way = stays.load_way(reader)?;
        let [passes, is_done, takes_off] = load_flags(reader)?;
        let sought = |order: Option<Order>| order.map(|order| Sought { order, search: None });
        let next = sought(stays.load_order(reader)?);
        let path = stays.load_path(reader)?;
        let arrival = sought(stays.load_order(reader)?);
        let departure = sought(stays.load_order(reader)?);
        let ahead = Ahead { is_searching: false, arrival, departure, next, path };
        Ok(Self { radius, route, way, ahead, passes, is_done, takes_off, uses_marker, sits_down })
    }
}
