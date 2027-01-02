//! What there is to show on the compass.

use f4_core::settings::settings;
use glam::Vec3;

use crate::hud::markers::{self, Icon, Marker, Place, Target, Viewer};

settings! {
    /// What the compass shows.
    pub struct Showing {
        /// Whether the player wants to see where quests lead to.
        quests: bool = Preferences("bShowQuestMarkers:GamePlay", true),
        /// Up to which distance places are shown.
        places_reach: f32 = Game("fHUDCompassLocationMaxDist", 8000.0),
        /// The same, when the game is at its hardest.
        survival_places_reach: f32 = Game("fSurvivalCompassLocationMaxDist", 5000.0),
        /// Up to which distance enemies are shown to somebody without perception.
        enemies_reach: f32 = Game("fPerceptionCompassBase", 768.0),
        /// How much further for each point of perception.
        reach_per_perception: f32 = Game("fPerceptionCompassMult", 128.0),
        /// The same as [`Self::enemies_reach`], when the game is at its hardest.
        survival_enemies_reach: f32 = Game("fSurvivalPerceptionCompassBase", 0.0),
        /// The same as [`Self::reach_per_perception`], when the game is at its hardest.
        survival_reach_per_perception: f32 = Game("fSurvivalPerceptionCompassMult", 0.0),
        /// Whether the player's power armor is shown.
        power_armor: bool = Ini("bShowPowerArmorCompassMarker:Interface", false),
    }
}

impl Showing {
    /// Up to which distance the compass shows enemies to a player with so much perception.
    pub fn reach_for_enemies(&self, perception: f32, is_survival: bool) -> f32 {
        if is_survival {
            perception * self.survival_reach_per_perception + self.survival_enemies_reach
        } else {
            perception * self.reach_per_perception + self.enemies_reach
        }
    }
}

/// What a quest wants the player to find.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestTarget {
    /// Whether the player follows the quest.
    pub is_followed: bool,
    /// Whether the quest says that it is hostile.
    pub is_hostile: bool,
    /// Where it is, which can be several places.
    pub places: Vec<QuestPlace>,
}

/// A place to which a quest leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuestPlace {
    /// What the marker is at: the thing itself, or the door on the way to it. There can be none, such as when it is the
    /// player.
    pub target: Option<Target>,
    /// Whether there is a door on the way.
    pub is_behind_door: bool,
    /// Whether the quest does not want it to be shown.
    pub is_hidden: bool,
    /// What place the thing itself is, if it has the keyword that says that it is to be shown as one: the default object
    /// `QMLO`, "Quest Marker Location".
    pub place: Option<Place>,
    /// Whether the thing itself is somebody alive and conscious who fights the player.
    pub fights_player: bool,
}

/// A place on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landmark {
    /// Where it is.
    pub target: Target,
    /// What it is, if its reference says so.
    pub place: Option<Place>,
    /// Whether the map does not show it yet.
    pub is_hidden: bool,
    /// Whether its reference is switched off.
    pub is_disabled: bool,
    /// Whether it is in the same world as the player.
    pub is_in_this_world: bool,
}

/// Somebody hostile whom the player notices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enemy {
    /// Where they are.
    pub target: Target,
    /// Whether the player has marked them with a scope for recon. Then the marker also floats.
    pub is_recon: bool,
}

/// What is around the player in one frame.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings<'a> {
    /// The player.
    pub viewer: Viewer,
    /// What the quests want.
    pub quests: &'a [QuestTarget],
    /// Whether the player builds a settlement. Then places and enemies are not shown.
    pub is_building: bool,
    /// Whether the player is inside, where there are no places.
    pub is_inside: bool,
    /// Whether the game is at its hardest.
    pub is_survival: bool,
    /// All places on the map, always in the same order.
    pub places: &'a [Landmark],
    /// Enemies within [reach](Showing::reach_for_enemies).
    pub enemies: &'a [Enemy],
    /// What a homing weapon of the player aims at.
    pub homing: Option<Target>,
    /// Where the player put a marker on the map, or the door on the way there.
    pub player_marker: Option<Target>,
    /// The power armor that the player used last, or the door on the way there.
    pub power_armor: Option<Target>,
}

/// Finds what the compass shows, anew in each frame.
#[derive(Clone, Debug, Default)]
pub struct Nearby {
    markers: Vec<Marker>,
    /// The numbers of the places that were near in the last frame.
    places: Vec<usize>,
    /// Which place is looked at next, as there are too many for all of them in each frame.
    next_place: usize,
}

impl Nearby {
    /// How many markers there can be.
    pub const MOST: usize = 48;

    /// What there is to show.
    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    /// Looks around.
    pub fn update(&mut self, around: &Surroundings<'_>, showing: &Showing, settings: &markers::Settings) {
        self.markers.clear();
        let Surroundings { viewer, .. } = *around;
        let mut adding = Adding { markers: &mut self.markers, viewer, settings };
        if showing.quests {
            add_quests(around.quests, &mut adding);
        }
        if !around.is_building {
            if !around.is_inside {
                let reach = if around.is_survival { showing.survival_places_reach } else { showing.places_reach };
                find_places(&mut self.places, &mut self.next_place, around.places, viewer.position, reach);
                add_places(&self.places, around.places, &mut adding);
            }
            for Enemy { target, is_recon } in around.enemies {
                let icon = if *is_recon { Icon::Recon } else { Icon::Enemy };
                adding.add(Some(*target), icon, *is_recon, true);
            }
            adding.add(around.homing, Icon::EnemyTargeted, true, true);
        }
        adding.add(around.player_marker, Icon::PlayerSet, false, false);
        if showing.power_armor {
            adding.add(around.power_armor, Icon::PowerArmor, false, false);
        }
    }
}

/// Adds markers as long as there is room.
struct Adding<'a> {
    markers: &'a mut Vec<Marker>,
    viewer: Viewer,
    settings: &'a markers::Settings,
}

impl Adding<'_> {
    fn add(&mut self, target: Option<Target>, icon: Icon, floats: bool, is_hostile: bool) {
        if self.markers.len() < Nearby::MOST
            && let Some(target) = target
        {
            let marker = Marker::new(&target, icon, &self.viewer, self.settings);
            self.markers.push(Marker { floats, is_hostile, ..marker });
        }
    }
}

fn add_quests(quests: &[QuestTarget], adding: &mut Adding<'_>) {
    /// From so many on, no other target gets its markers. The last one can have more.
    const MOST: usize = 16;

    for quest in quests {
        if adding.markers.len() >= MOST {
            return;
        }
        if !quest.is_followed {
            continue;
        }
        // If one of several is hostile, so are those that come after it.
        let mut is_hostile = quest.is_hostile;
        for place in &quest.places {
            let icon = if place.is_behind_door {
                Icon::QuestDoor
            } else {
                is_hostile |= place.fights_player;
                place.place.map_or(Icon::Quest, |place| Icon::Place(Some(place)))
            };
            if !place.is_hidden {
                adding.add(place.target, icon, true, is_hostile);
            }
        }
    }
}

/// Brings the list of near places up to date: forgets those that are far away now, looks at a few others, and puts the
/// nearest first.
fn find_places(near: &mut Vec<usize>, next: &mut usize, all: &[Landmark], player: Vec3, reach: f32) {
    /// So many are looked at in a frame.
    const AT_ONCE: usize = 10;

    let distance = |landmark: &Landmark| (landmark.target.position - player).length_squared();
    let is_near = |landmark: &Landmark| landmark.is_in_this_world && distance(landmark) <= reach * reach;
    near.retain(|index| all.get(*index).is_some_and(is_near));
    if all.is_empty() {
        return;
    }
    for _ in 0..AT_ONCE {
        *next %= all.len();
        let landmark = &all[*next];
        let can_be_shown = landmark.place.is_some() && !landmark.is_hidden && !landmark.is_disabled;
        if can_be_shown && is_near(landmark) && !near.contains(next) {
            near.push(*next);
        }
        *next += 1;
    }
    near.sort_by(|one, other| distance(&all[*one]).total_cmp(&distance(&all[*other])));
}

fn add_places(near: &[usize], all: &[Landmark], adding: &mut Adding<'_>) {
    /// So many of the nearest are shown.
    const MOST: usize = 15;

    for landmark in near.iter().take(MOST).filter_map(|index| all.get(*index)) {
        if !landmark.is_disabled && landmark.place.is_some() {
            adding.add(Some(landmark.target), Icon::Place(landmark.place), false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_world::ReferenceKey;
    use glam::Vec3;

    use super::{Landmark, Nearby, QuestPlace, QuestTarget, Showing, Surroundings};
    use crate::hud::markers::{self, Icon, Place, Target, Viewer};

    fn target(x: f32) -> Target {
        let position = Vec3::X * x;
        Target { reference: ReferenceKey::default(), position, shown_at: position, is_passage: false }
    }

    const NOTHING: Surroundings<'_> = Surroundings {
        viewer: Viewer { position: Vec3::ZERO, north: 0.0 },
        quests: &[],
        is_building: false,
        is_inside: false,
        is_survival: false,
        places: &[],
        enemies: &[],
        homing: None,
        player_marker: None,
        power_armor: None,
    };

    fn update(nearby: &mut Nearby, around: &Surroundings<'_>) {
        nearby.update(around, &Showing::default(), &markers::Settings::default());
    }

    #[test]
    fn places_are_found_ten_at_a_time() {
        let place = |x| Landmark {
            target: target(x),
            place: Some(Place { kind: None, is_discovered: true }),
            is_hidden: false,
            is_disabled: false,
            is_in_this_world: true,
        };
        // The last ones are the nearest. 8,000 is just near enough.
        let places: Vec<_> = (0..25_u8).rev().map(|number| place(f32::from(number) * 100.0 + 5_700.0)).collect();
        let (mut nearby, around) = (Nearby::default(), Surroundings { places: &places, ..NOTHING });
        let count = |nearby: &mut Nearby| {
            update(nearby, &around);
            nearby.markers().len()
        };
        assert_eq!([(); 4].map(|()| count(&mut nearby)), [9, 15, 15, 15]);
        assert_eq!(nearby.markers()[0].distance, 57.0);
        // Somebody who goes inside sees none of them.
        update(&mut nearby, &Surroundings { is_inside: true, ..around });
        assert!(nearby.markers().is_empty());
    }

    #[test]
    fn quests_take_only_a_part_of_the_room() {
        let place = QuestPlace {
            target: Some(target(5.0)),
            is_behind_door: false,
            is_hidden: false,
            place: None,
            fights_player: false,
        };
        let quest = QuestTarget { is_followed: true, is_hostile: false, places: vec![place; 10] };
        let (mut nearby, quests) = (Nearby::default(), vec![quest; 3]);
        update(&mut nearby, &Surroundings { quests: &quests, player_marker: Some(target(7.0)), ..NOTHING });
        assert_eq!(nearby.markers().len(), 21);
        assert!(nearby.markers()[19].floats && !nearby.markers()[20].floats);
        assert_eq!(nearby.markers()[20].icon, Icon::PlayerSet);
    }
}
