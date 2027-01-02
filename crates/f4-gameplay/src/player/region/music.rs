//! The music that follows the player.

use f4_forms::{Link, music::MusicType};

/// What the player of music is told about a kind of music.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MusicMessage {
    /// It is wanted from now on. Of all that is wanted, the most important one is played.
    Begin(Link<MusicType>),
    /// It is not wanted any more, and ends as its tracks want it.
    End(Link<MusicType>),
    /// It is not wanted any more, and ends at once.
    Stop(Link<MusicType>),
}

/// The music of the cell that the player is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerMusic {
    of_cell: Option<Link<MusicType>>,
}

impl PlayerMusic {
    /// The music of the last cell that the player came into.
    pub fn of_cell(&self) -> Option<Link<MusicType>> {
        self.of_cell
    }

    /// The player came into a cell with this music.
    pub fn enter(&mut self, music: Option<Link<MusicType>>) -> Vec<MusicMessage> {
        self.change(music, MusicMessage::End)
    }

    /// Takes the music from a save.
    pub fn load(&mut self, music: Option<Link<MusicType>>) -> Vec<MusicMessage> {
        self.change(music, MusicMessage::Stop)
    }

    /// Ends the music, before another game begins.
    pub fn stop(&mut self) -> Option<MusicMessage> {
        self.of_cell.take().map(MusicMessage::Stop)
    }

    fn change(
        &mut self,
        music: Option<Link<MusicType>>,
        end: fn(Link<MusicType>) -> MusicMessage,
    ) -> Vec<MusicMessage> {
        if music == self.of_cell {
            return Vec::new();
        }
        let old = std::mem::replace(&mut self.of_cell, music);
        old.map(end).into_iter().chain(music.map(MusicMessage::Begin)).collect()
    }
}

/// What is heard if the player dies. `music` is the default object `DeathMusic_DO`, and its flags.
pub fn on_death(music: Option<(Link<MusicType>, u32)>) -> Option<MusicMessage> {
    /// The flag of music that plays one of its tracks.
    const PLAYS_ONE: u32 = 1;
    music.filter(|(_, flags)| flags & PLAYS_ONE != 0).map(|(music, _)| MusicMessage::Begin(music))
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::{MusicMessage, PlayerMusic};

    #[test]
    fn music_changes_with_the_cell() {
        let [city, wild] = [1, 2].map(|id| Link::new(FormId(id)));
        let mut music = PlayerMusic::default();
        assert_eq!(music.enter(Some(city)), [MusicMessage::Begin(city)]);
        assert_eq!(music.enter(Some(city)), []);
        assert_eq!(music.enter(Some(wild)), [MusicMessage::End(city), MusicMessage::Begin(wild)]);
        assert_eq!(music.load(None), [MusicMessage::Stop(wild)]);
        assert_eq!(music.stop(), None);
    }
}
