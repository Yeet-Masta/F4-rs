//! Which lamps light the things in which room.
//!
//! A level designer can divide a cell into rooms, with passages between them. Things in a room then get the light of the
//! lamps that reach the room, and what stands in a passage that of the lamps in its rooms. All other things, and all
//! in cells without rooms, get the light of any lamp.

/// Where something is, for which lamps can light it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// In a room, with its number.
    Room(usize),
    /// In the passage between two rooms, with its number.
    Passage(usize),
    /// In none of them.
    Open,
}

/// The lamps of each room and passage of a cell. `L` is whatever tells lamps apart.
///
/// Lamps with shadows do not belong here, as they only light solid things.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomLamps<L> {
    rooms: Vec<Room<L>>,
    passages: Vec<Vec<L>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Room<L> {
    passages: Vec<usize>,
    lamps: Vec<L>,
}

impl<L: Copy + PartialEq> RoomLamps<L> {
    /// Without lamps. Each room comes with the numbers of its passages.
    pub fn new(rooms: impl IntoIterator<Item = Vec<usize>>) -> Self {
        let rooms: Vec<_> = rooms.into_iter().map(|passages| Room { passages, lamps: Vec::new() }).collect();
        let count = rooms.iter().flat_map(|room| &room.passages).map(|&passage| passage + 1).max().unwrap_or(0);
        Self { rooms, passages: vec![Vec::new(); count] }
    }

    /// Puts a lamp into the rooms that its light reaches, and takes it out of the others. To be called for a new lamp, and
    /// again when it may have moved.
    ///
    /// The original takes it out of a passage as soon as one of its rooms is not reached, although the one before it is.
    /// Then what stands there does not get its light, until the lamp has left the room and comes back. It also leaves a
    /// lamp where it was while its strength is below 0.05, as that of one that flickers can be.
    pub fn place(&mut self, lamp: L, is_reached: impl Fn(usize) -> bool) {
        for (number, room) in self.rooms.iter_mut().enumerate() {
            if !is_reached(number) {
                take_out(&mut room.lamps, lamp);
                for &passage in &room.passages {
                    take_out(&mut self.passages[passage], lamp);
                }
            } else if !room.lamps.contains(&lamp) {
                room.lamps.push(lamp);
                for &passage in &room.passages {
                    if !self.passages[passage].contains(&lamp) {
                        self.passages[passage].push(lamp);
                    }
                }
            }
        }
    }

    /// Takes a lamp out of all rooms.
    pub fn remove(&mut self, lamp: L) {
        self.place(lamp, |_| false);
    }

    /// The lamps that can light something there, in the order that decides which ones a large thing keeps.
    /// Nothing if any lamp can.
    pub fn lamps(&self, space: Space) -> Option<&[L]> {
        let lamps = match space {
            Space::Room(room) => self.rooms.get(room).map(|room| &room.lamps),
            Space::Passage(passage) => self.passages.get(passage),
            Space::Open => return None,
        };
        Some(lamps.map_or(&[], Vec::as_slice))
    }
}

/// Takes a lamp out of a list. The last one gets its place, as in the original, which one sees if something has more lamps
/// than it can be drawn with.
fn take_out<L: PartialEq>(lamps: &mut Vec<L>, lamp: L) {
    if let Some(index) = lamps.iter().position(|other| *other == lamp) {
        lamps.swap_remove(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two rooms with a passage between them, and one behind the second.
    fn rooms() -> RoomLamps<char> {
        RoomLamps::new([vec![0], vec![0, 1], vec![1]])
    }

    #[test]
    fn lamps_light_the_rooms_that_they_reach() {
        let mut lamps = rooms();
        lamps.place('a', |room| room == 1);
        lamps.place('b', |_| true);
        let at = |lamps: &RoomLamps<char>, space| lamps.lamps(space).unwrap().iter().collect::<String>();
        let rooms = |lamps: &RoomLamps<char>| [0, 1, 2].map(|room| at(lamps, Space::Room(room)));
        assert_eq!(rooms(&lamps), ["b", "ab", "b"]);
        assert_eq!(at(&lamps, Space::Passage(0)), "ab");
        assert_eq!(lamps.lamps(Space::Open), None);
        lamps.remove('b');
        assert_eq!(rooms(&lamps), ["", "a", ""]);
    }

    #[test]
    fn a_later_room_out_of_reach_darkens_the_passage() {
        let mut lamps = rooms();
        lamps.place('a', |room| room == 1);
        // Room 0 is out of reach too, but came before. Room 2 came after.
        assert_eq!(lamps.lamps(Space::Passage(0)), Some(&['a'][..]));
        assert_eq!(lamps.lamps(Space::Passage(1)), Some(&[][..]));
    }
}
