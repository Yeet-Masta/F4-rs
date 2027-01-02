//! Which event of an animation triggers what, from the game's text files.

use std::collections::HashMap;

use f4_core::name::Name;

use super::Trigger;

/// What events trigger, for the player and for everybody else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answers {
    /// For everybody but the player.
    everybody: Table,
    /// For the player.
    player: Table,
}

/// What one file says.
#[derive(Clone, Debug, Default, PartialEq)]
struct Table {
    /// What events trigger.
    triggers: HashMap<Name, Trigger>,
    /// The file that answers all other events.
    backup: Option<Name>,
}

impl Answers {
    /// The file for everybody, and the name by which that for the player refers to it.
    pub const EVERYBODY: &str = "Meshes\\Responses\\ActorResponse.txt";
    /// The file for the player.
    pub const PLAYER: &str = "Meshes\\Responses\\PlayerCharacterResponse.txt";

    /// Reads both files. Without one of them, its events trigger nothing.
    pub fn read(everybody: Option<&[u8]>, player: Option<&[u8]>) -> Self {
        let table = |file: Option<&[u8]>| file.map(Table::read).unwrap_or_default();
        Self { everybody: table(everybody), player: table(player) }
    }

    /// What an event triggers.
    ///
    /// What the player's file has goes before that for everybody, which counts for the player only if their file names it
    /// as its backup.
    pub fn find(&self, event: Name, is_player: bool) -> Option<Trigger> {
        if !is_player {
            return self.everybody.triggers.get(&event).copied();
        }
        let own = self.player.triggers.get(&event);
        own.or_else(|| {
            // No other file is loaded before that for the player.
            let has_backup = self.player.backup == Some(Name::new("ActorResponse"));
            self.everybody.triggers.get(&event).filter(|_| has_backup)
        })
        .copied()
    }
}

impl Table {
    /// Reads lines such as `weaponFire : WeaponFireHandler`.
    ///
    /// If an event comes twice, the last line counts. Lines that name no trigger are left out, and do not take away what
    /// an earlier one says.
    fn read(file: &[u8]) -> Self {
        let mut table = Self::default();
        for line in file.split(|byte| *byte == b'\n') {
            let Some((event, name)) = entry(line) else {
                continue;
            };
            if event == Name::new("BackupResponse") {
                table.backup = Some(name);
            } else if let Some(trigger) = Trigger::named(name) {
                table.triggers.insert(event, trigger);
            }
        }
        table
    }
}

/// The two names of a line.
fn entry(line: &[u8]) -> Option<(Name, Name)> {
    /// What is between the first name and the second, apart from the space that ends the first one.
    const GAP: usize = 2;

    if line.starts_with(b"\r") {
        return None;
    }
    let line = String::from_utf8_lossy(line);
    let line = line.trim_start_matches([' ', ':']);
    let (event, rest) = line.split_once([' ', ':'])?;
    Some((Name::new(event), Name::new(rest.get(GAP..)?.trim_ascii_end())))
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Answers, Trigger};

    #[test]
    fn files_say_what_events_trigger() {
        let everybody = b"weaponFire : WeaponFireHandler\r\n\r\nHitFrame : NoSuchHandler\r\nsneakState : SneakStateChangeHandler \r\n";
        let player = b"BackupResponse : ActorResponse\r\nSneakState : playersneakstatechangehandler";
        let find = |answers: &Answers, event, is_player| answers.find(Name::new(event), is_player);

        let answers = Answers::read(Some(everybody), Some(player));
        assert_eq!(find(&answers, "weaponfire", false), Some(Trigger::WeaponFire));
        assert_eq!(find(&answers, "WeaponFire", true), Some(Trigger::WeaponFire));
        assert_eq!(find(&answers, "sneakState", false), Some(Trigger::SneakState));
        assert_eq!(find(&answers, "sneakState", true), Some(Trigger::PlayerSneakState));
        assert_eq!(find(&answers, "HitFrame", false), None);

        let without_backup = Answers::read(Some(everybody), Some(&player[32..]));
        assert_eq!(find(&without_backup, "weaponFire", true), None);
        assert_eq!(find(&without_backup, "sneakState", true), Some(Trigger::PlayerSneakState));
        assert_eq!(find(&Answers::read(None, None), "weaponFire", false), None);
    }

    #[test]
    fn strange_lines_are_read_as_in_the_original() {
        let file = b" : a : WeaponFireHandler\nb:: HitFrameHandler\nc\nd \ne x HitFrameHandler\nf : HitFrameHandler\nf : Unknown\n";
        let answers = Answers::read(Some(file), None);
        let found = ["a", "b", "c", "d", "e", "f"].map(|event| answers.find(Name::new(event), false));
        let hit = Some(Trigger::HitFrame);
        assert_eq!(found, [Some(Trigger::WeaponFire), hit, None, None, hit, hit]);
    }
}
