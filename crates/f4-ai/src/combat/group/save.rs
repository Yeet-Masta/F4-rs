//! Groups in saves.

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{
    Balance, Clue, ClueKind, ClueState, Cluster, DoorToSearch, Hunt, Member, SeenKey, Side, Sighting, Squad, Target,
    strength::Strength, target::Marks, together::swap_retain,
};
use crate::{
    combat::{
        board::{Board, load_time, load_timer, save_time, save_timer},
        controller::{Group, GroupId, Loaded, Saved, Thing, Things},
        shapes::{self, Shape, Solid},
        state::Place,
    },
    detection::Levels,
    packages::places::{
        Space,
        saves::{load_count, save_count},
    },
};

/// The first version whose saves have all marks of somebody at once. Before, those of targets and members stood apart.
const WITH_MARKS: u8 = 18;
/// Somebody whose [`Strength`] is old.
const IS_OLD: u32 = 1;
/// A member who really belongs to their cluster.
const IN_CLUSTER: u32 = 1 << 16;
/// A clue that nobody can follow.
const OUT_OF_REACH: u32 = 1;

/// Writes and reads what a group has seen of the area that it searches, which belongs to somebody else.
pub trait SavedSeen {
    /// Writes it.
    fn save_seen(&self, seen: SeenKey, writer: &mut Writer<'_>);
    /// Reads what [`save_seen`](Self::save_seen) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_seen(&mut self, reader: &mut Reader<'_>) -> Result<SeenKey>;
}

impl Squad {
    /// Writes all but its number.
    pub fn save(
        &self,
        things: &dyn Things,
        seen: &impl SavedSeen,
        saved: &mut Saved,
        clock: Clock,
        writer: &mut Writer<'_>,
    ) {
        save_count(self.targets.len(), writer);
        self.targets.iter().for_each(|target| save_target(target, things, clock, writer));
        save_count(self.members.len(), writer);
        for Member { actor, strength, cluster, is_in_cluster } in &self.members {
            let marks = if *is_in_cluster { IN_CLUSTER } else { 0 };
            save_combatant(*actor, strength, marks, things, writer);
            saved.save(cluster.map(Thing::Cluster), things, clock, writer);
        }
        save_count(self.clusters.len(), writer);
        self.clusters.iter().for_each(|&it| saved.save(Some(Thing::Cluster(it)), things, clock, writer));
        save_timer(self.update_timer, clock, writer);
        save_timer(self.stealth_timer, clock, writer);
        writer.bytes(self.hunt.as_ref().map_or(0, |hunt| hunt.round).to_le_bytes());
        if let Some(hunt) = &self.hunt {
            save_actor(self.searcher, things, writer);
            hunt.save(things, seen, clock, writer);
        }
        let Balance { members, targets, timer } = self.balance;
        save_timer(timer, clock, writer);
        for Side { health, damage, strength } in [members, targets] {
            [health, damage, strength].into_iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        }
        save_timer(self.music_timer, clock, writer);
        writer.bytes(self.deserves_music.map_or(-1, i8::from).to_le_bytes());
        self.board.save(things, saved, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote. Who is not there any more is left out.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        id: GroupId,
        things: &mut dyn Things,
        seen: &mut impl SavedSeen,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let mut squad = Self::new(id);
        let mut targets = Vec::new();
        for _ in 0..load_count(reader)? {
            targets.push(load_target(things, clock, reader)?);
        }
        squad.targets = who_is_left(targets);
        let mut members = Vec::new();
        for _ in 0..load_count(reader)? {
            members.push(load_member(things, loaded, clock, reader)?);
        }
        squad.members = who_is_left(members);
        for _ in 0..load_count(reader)? {
            if let Some(Thing::Cluster(cluster)) = loaded.load(things, clock, reader)? {
                squad.clusters.push(cluster);
            }
        }
        squad.update_timer = load_timer(clock, reader)?;
        squad.stealth_timer = load_timer(clock, reader)?;
        let round = reader.read()?;
        if round > 0 {
            squad.searcher = things.actor(reader.form()?);
            squad.hunt = Some(Hunt::load(round, things, seen, clock, reader)?);
        }
        let timer = load_timer(clock, reader)?;
        let mut side =
            || -> Result<_> { Ok(Side { health: reader.read()?, damage: reader.read()?, strength: reader.read()? }) };
        squad.balance = Balance { members: side()?, targets: side()?, timer };
        squad.music_timer = load_timer(clock, reader)?;
        squad.deserves_music = match reader.read::<i8>()? {
            -1 => None,
            number => Some(number == 1),
        };
        squad.board = Board::load(things, loaded, clock, reader)?;
        Ok(squad)
    }
}

impl Hunt {
    fn save(&self, things: &dyn Things, seen: &impl SavedSeen, clock: Clock, writer: &mut Writer<'_>) {
        save_timer(self.timer, clock, writer);
        save_timer(self.area_timer, clock, writer);
        save_time(self.began_at, clock, writer);
        save_place(self.center, writer);
        writer.bytes(self.radius.to_le_bytes());
        save_count(self.clues.len(), writer);
        for &Clue { actor, place, kind, state, radius, is_out_of_reach } in &self.clues {
            save_actor(actor, things, writer);
            save_place(place, writer);
            match state {
                ClueState::Open(at) => save_time(at, clock, writer),
                ClueState::Investigated => writer.bytes(f32::MAX.to_le_bytes()),
                ClueState::Replaced => writer.bytes(f32::MIN.to_le_bytes()),
            }
            writer.bytes(kind_number(kind).to_le_bytes());
            writer.bytes(radius.to_le_bytes());
            writer.bytes(if is_out_of_reach { OUT_OF_REACH } else { 0 }.to_le_bytes());
        }
        save_count(self.doors.len(), writer);
        for DoorToSearch { door, other_side, failures, is_investigated, is_reserved } in &self.doors {
            save_door(*door, things, writer);
            save_door(*other_side, things, writer);
            writer.bytes([*failures, u8::from(*is_investigated), u8::from(*is_reserved)]);
        }
        writer.bytes([u8::from(self.seen.is_some())]);
        if let Some(key) = self.seen {
            seen.save_seen(key, writer);
        }
    }

    fn load(
        round: u32,
        things: &dyn Things,
        seen: &mut impl SavedSeen,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let timer = load_timer(clock, reader)?;
        let area_timer = load_timer(clock, reader)?;
        let began_at = load_time(clock, reader)?;
        let center = load_place(things, reader)?;
        let radius = reader.read()?;
        let mut clues = Vec::new();
        for _ in 0..load_count(reader)? {
            clues.push(Clue {
                actor: things.actor(reader.form()?),
                place: load_place(things, reader)?,
                state: clue_state(reader.read()?, clock),
                kind: clue_kind(reader.read()?)?,
                radius: reader.read()?,
                is_out_of_reach: reader.read::<u32>()? & OUT_OF_REACH != 0,
            });
        }
        let mut doors = Vec::new();
        for _ in 0..load_count(reader)? {
            let door = things.reference(reader.form()?);
            let other_side = things.reference(reader.form()?);
            let [failures, is_investigated, is_reserved] = reader.read()?;
            let [is_investigated, is_reserved] = [is_investigated, is_reserved].map(|it| it != 0);
            doors.push(DoorToSearch { door, other_side, failures, is_investigated, is_reserved });
        }
        let seen = if reader.read::<u8>()? != 0 { Some(seen.load_seen(reader)?) } else { None };
        Ok(Self { round, timer, area_timer, began_at, center, radius, clues, doors, seen })
    }
}

impl Cluster {
    /// Writes it, for whoever has all [`Things`].
    pub fn save(&self, things: &dyn Things, writer: &mut Writer<'_>) {
        /// What saves have for no box.
        const NO_BOUNDS: u32 = u32::MAX;

        save_count(self.members.len(), writer);
        self.members.iter().for_each(|&member| save_actor(Some(member), things, writer));
        match self.bounds {
            Some(bounds) => {
                let shape = Shape::from(Solid::Box(bounds));
                shapes::Member { id: 0, shape, is_forbidden: false }.save(writer);
            }
            None => writer.bytes(NO_BOUNDS.to_le_bytes()),
        }
        writer.bytes(self.heading.unwrap_or(f32::MAX).to_le_bytes());
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Self> {
        let mut members = Vec::new();
        for _ in 0..load_count(reader)? {
            members.extend(things.actor(reader.form()?));
        }
        let bounds = match shapes::Member::load(reader)?.map(|member| member.shape.solid) {
            None => None,
            Some(Solid::Box(bounds)) => Some(bounds),
            Some(_) => return Err(invalid("the shape around fighters is no box")),
        };
        let heading = Some(reader.read()?).filter(|&heading: &f32| heading != f32::MAX);
        Ok(Self { members, bounds, heading })
    }
}

/// Those who are still there. The last one takes the place of each who is not, as when somebody leaves a group.
fn who_is_left<T>(mut people: Vec<Option<T>>) -> Vec<T> {
    swap_retain(&mut people, Option::is_some);
    people.into_iter().flatten().collect()
}

fn save_target(target: &Target, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
    save_combatant(target.actor, &target.strength, target.marks.bits(), things, writer);
    target.levels.save(writer);
    writer.bytes(target.stealth_points.to_le_bytes());
    writer.bytes(target.attackers.to_le_bytes());
    save_actor(target.observer, things, writer);
    let Target { known, detected, seen, visible_place, attacked, heard, .. } = target;
    [known.place, detected.place, seen.place, *visible_place, attacked.place, heard.place]
        .into_iter()
        .for_each(|place| save_place(place, writer));
    [detected.at, known.at, seen.at, target.lost_at, attacked.at, heard.at, target.suspected_at]
        .into_iter()
        .for_each(|time| save_time(time, clock, writer));
}

fn load_target(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Option<Target>> {
    let (actor, strength, mut marks) = load_combatant(things, reader)?;
    let levels = Levels::load(reader)?;
    let stealth_points = reader.read()?;
    let attackers = reader.read()?;
    if reader.version() < WITH_MARKS {
        marks |= u32::from(reader.read::<u16>()?) << 16;
    }
    let observer = things.actor(reader.form()?);
    let mut place = || load_place(things, reader);
    let places = [place()?, place()?, place()?, place()?, place()?, place()?];
    let mut time = || load_time(clock, reader);
    let times = [time()?, time()?, time()?, time()?, time()?, time()?, time()?];
    let [known, detected, seen, visible_place, attacked, heard] = places;
    let [detected_at, known_at, seen_at, lost_at, attacked_at, heard_at, suspected_at] = times;
    Ok(actor.map(|actor| Target {
        actor,
        strength,
        levels,
        stealth_points,
        known: Sighting { place: known, at: known_at },
        detected: Sighting { place: detected, at: detected_at },
        seen: Sighting { place: seen, at: seen_at },
        visible_place,
        attacked: Sighting { place: attacked, at: attacked_at },
        heard: Sighting { place: heard, at: heard_at },
        suspected_at,
        lost_at,
        observer,
        attackers,
        marks: Marks::from_bits_truncate(marks),
    }))
}

fn load_member(
    things: &mut dyn Things,
    loaded: &mut Loaded,
    clock: Clock,
    reader: &mut Reader<'_>,
) -> Result<Option<Member>> {
    let (actor, strength, mut marks) = load_combatant(things, reader)?;
    let cluster = match loaded.load(things, clock, reader)? {
        Some(Thing::Cluster(cluster)) => Some(cluster),
        _ => None,
    };
    if reader.version() < WITH_MARKS {
        marks |= reader.read::<u32>()? << 16;
    }
    Ok(actor.map(|actor| Member { actor, strength, cluster, is_in_cluster: marks & IN_CLUSTER != 0 }))
}

/// Writes what members and targets have in common.
fn save_combatant(actor: ActorKey, strength: &Strength, marks: u32, things: &dyn Things, writer: &mut Writer<'_>) {
    save_actor(Some(actor), things, writer);
    writer.bytes(strength.damage.to_le_bytes());
    writer.bytes(strength.total.to_le_bytes());
    writer.bytes((marks | if strength.is_old { IS_OLD } else { 0 }).to_le_bytes());
}

fn load_combatant(things: &dyn Things, reader: &mut Reader<'_>) -> Result<(Option<ActorKey>, Strength, u32)> {
    let actor = things.actor(reader.form()?);
    let (damage, total) = (reader.read()?, reader.read()?);
    let marks: u32 = if reader.version() >= WITH_MARKS { reader.read()? } else { 0 };
    Ok((actor, Strength { damage, total, is_old: marks & IS_OLD != 0 }, marks))
}

fn save_actor(actor: Option<ActorKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    save_door(actor.map(ReferenceKey::from), things, writer);
}

fn save_door(door: Option<ReferenceKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    writer.form(door.map_or(FormId(0), |door| things.id(door)));
}

fn save_place(Place { position, space }: Place, writer: &mut Writer<'_>) {
    position.to_array().into_iter().for_each(|number| writer.bytes(number.to_le_bytes()));
    writer.form(match space {
        Some(Space::Room(room)) => room.id,
        Some(Space::World(world)) => world.id,
        None => FormId(0),
    });
}

fn load_place(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Place> {
    let position = Vec3::from_array(reader.read()?);
    Ok(Place { position, space: things.space(reader.form()?) })
}

fn kind_number(kind: ClueKind) -> u32 {
    match kind {
        ClueKind::Alert => 0,
        ClueKind::Lost => 1,
        ClueKind::Event => 2,
        ClueKind::Attack => 3,
    }
}

fn clue_kind(number: u32) -> Result<ClueKind> {
    Ok(match number {
        0 => ClueKind::Alert,
        1 => ClueKind::Lost,
        2 => ClueKind::Event,
        3 => ClueKind::Attack,
        _ => return Err(invalid(format!("a place to search is of the kind {number}"))),
    })
}

fn clue_state(seconds: f32, clock: Clock) -> ClueState {
    match seconds {
        f32::MAX => ClueState::Investigated,
        f32::MIN => ClueState::Replaced,
        seconds => ClueState::Open(TimeStamp::from_saved(seconds, clock)),
    }
}

fn invalid(problem: impl Into<String>) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}

#[cfg(test)]
mod tests {
    use f4_world::time::{Clock, TimeStamp};

    use super::{ClueState, clue_kind, clue_state, kind_number, who_is_left};

    #[test]
    fn what_became_of_a_clue_is_in_its_time() {
        let mut clock = Clock::default();
        clock.advance(10.0);
        assert_eq!(clue_state(f32::MAX, clock), ClueState::Investigated);
        assert_eq!(clue_state(f32::MIN, clock), ClueState::Replaced);
        assert_eq!(clue_state(-4.0, clock), ClueState::Open(TimeStamp::from_now(-4.0, clock)));
    }

    #[test]
    fn there_are_four_kinds_of_clues() {
        assert!((0..4).all(|number| kind_number(clue_kind(number).unwrap()) == number));
        assert!(clue_kind(4).is_err());
    }

    #[test]
    fn the_last_one_takes_the_place_of_who_is_gone() {
        assert_eq!(who_is_left(vec![Some(1), None, Some(3), Some(4)]), [1, 4, 3]);
        assert_eq!(who_is_left(vec![None, Some(2), None::<i32>]), [2]);
    }
}
