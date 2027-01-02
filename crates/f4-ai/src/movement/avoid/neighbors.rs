//! The others who walk around, as somebody sees them who does not want to run into them.

use f4_core::settings::settings;
use f4_forms::FormId;
use f4_navigation::walk::speed::SLOWEST;
use f4_world::ActorKey;
use glam::Vec3;

settings! {
    /// How people keep away from others.
    pub struct NeighborSettings {
        /// How many times wider somebody counts who talks, so that nobody walks between the two.
        talking_width: f32 = Ini("fActorAvoidanceDialogRadiusMult:Pathing", 2.0),
    }
}

/// Who of two goes around the other: the one with the lower priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Priority {
    /// How important it is. For those who walk, this is their height.
    pub rank: u32,
    /// What decides if the rank is the same. For those who walk, this is the number of their form.
    pub tie: u32,
}

impl Priority {
    /// Nobody goes around them.
    pub const LOWEST: Self = Self { rank: 0, tie: 0 };
    /// They go around nobody, as they do not walk at the moment.
    pub const STANDING: Self = Self { rank: u32::MAX - 1, tie: u32::MAX - 1 };
    /// They go around nobody, as the AI does not move them.
    pub const NOT_DRIVEN: Self = Self { rank: u32::MAX, tie: u32::MAX };

    /// What counts for a number that belongs to no actor.
    pub const NOBODY: Self = Self::STANDING;

    /// The priority of somebody of a height who walks at a speed.
    pub fn of(form: FormId, conduct: Conduct, height: f32, speed: f32) -> Self {
        match conduct {
            Conduct::Ignored => Self::LOWEST,
            Conduct::NotDriven => Self::NOT_DRIVEN,
            Conduct::Walks if speed >= SLOWEST => Self { rank: whole(height), tie: form.0 },
            Conduct::Walks | Conduct::Animated => Self::STANDING,
        }
    }
}

/// What the original makes of a height or radius.
fn whole(size: f32) -> u32 {
    /// What a processor gives for everything from here on.
    const TOO_LARGE: f32 = 9_223_372_036_854_775_808.0;
    let whole = if size.abs() < TOO_LARGE { size as i64 } else { i64::MIN };
    whole as u32
}

/// How somebody behaves toward others who walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Conduct {
    /// They are dead, or others do not have to care about them.
    Ignored,
    /// They move, but not by the AI, as the player does.
    NotDriven,
    /// The AI moves them, and they can go where they want.
    Walks,
    /// The AI moves them, but an animation says where they go.
    Animated,
}

/// Whom somebody talks to, as far as others have to go around both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Talk {
    /// Somebody talks to the player, who is at this position.
    ToPlayer(Vec3),
    /// This is the player, who talks and looks in this direction. It can have any length.
    OfPlayer(Vec3),
}

/// Somebody who is near enough that the AI cares, before others have looked at them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person {
    /// Who it is.
    pub actor: ActorKey,
    /// The number of their form.
    pub form: FormId,
    /// Where they are.
    pub position: Vec3,
    /// In which direction they move in the world, with the length 1.
    pub direction: Vec3,
    /// How fast they move.
    pub speed: f32,
    /// Half of their width.
    pub radius: f32,
    /// How tall they are.
    pub height: f32,
    /// For those who are longer than wide, such as a brahmin: the middle of their box, and half of its longer side. Both
    /// take the place of the position and the radius.
    pub long_body: Option<(Vec3, f32)>,
    /// How they behave.
    pub conduct: Conduct,
    /// Whom they talk to.
    pub talk: Option<Talk>,
}

/// Somebody to keep away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbor {
    /// Who it is.
    pub actor: ActorKey,
    /// Where they are. For those who talk, it is somewhere between the two.
    pub position: Vec3,
    /// In which direction they move in the world.
    pub direction: Vec3,
    /// How fast they move.
    pub speed: f32,
    /// How much room they take.
    pub radius: f32,
    /// Whether others go around them.
    pub priority: Priority,
}

impl Neighbor {
    /// How others see somebody.
    pub fn new(person: &Person, settings: &NeighborSettings) -> Self {
        let &Person { actor, form, direction, speed, height, conduct, .. } = person;
        let (position, radius) = person.long_body.unwrap_or((person.position, person.radius));
        let priority = Priority::of(form, conduct, height, speed);
        let silent = Self { actor, position, direction, speed, radius, priority };
        let toward = match person.talk {
            None => return silent,
            Some(Talk::ToPlayer(player)) => player - person.position,
            Some(Talk::OfPlayer(gaze)) => gaze,
        };
        let wider = radius * settings.talking_width;
        Self {
            position: position + unit(toward) * (wider - radius),
            radius: wider,
            priority: Priority { rank: u32::MAX, tie: whole(height) },
            ..silent
        }
    }
}

/// The direction of a vector, which is 0 if that has none.
fn unit(vector: Vec3) -> Vec3 {
    let length = vector.length();
    if length == 0.0 { Vec3::ZERO } else { vector / length }
}

/// Everybody who is near enough that the AI cares, as they were at the start of the frame.
#[derive(Clone, Debug, Default)]
pub struct Crowd(pub Vec<Neighbor>);

impl Crowd {
    /// Up to `most` of those who reach into a ball, the closest first. They are as far away as their middle is.
    ///
    /// Of two who are as far away, the first of the list comes first. The original can swap them.
    pub fn closest(&self, position: Vec3, radius: f32, most: usize) -> Vec<&Neighbor> {
        let mut found: Vec<_> = self
            .0
            .iter()
            .map(|neighbor| (position.distance_squared(neighbor.position), neighbor))
            .filter(|(distance, neighbor)| {
                let reach = neighbor.radius + radius;
                *distance <= reach * reach
            })
            .collect();
        found.sort_by(|(first, _), (second, _)| first.total_cmp(second));
        found.into_iter().take(most).map(|(_, neighbor)| neighbor).collect()
    }
}

/// Whether somebody goes around the player. They do not if they have not noticed them, so that nobody is given away who
/// sneaks. Around others, people always go.
pub fn avoids_player(is_companion: bool, fights_beside_player: bool, sees_player: impl FnOnce() -> bool) -> bool {
    is_companion || fights_beside_player || sees_player()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody who walks to the north.
    fn person() -> Person {
        Person {
            actor: ActorKey::default(),
            form: FormId(0x14),
            position: Vec3::ZERO,
            direction: Vec3::Y,
            speed: 80.0,
            radius: 30.0,
            height: 128.9,
            long_body: None,
            conduct: Conduct::Walks,
            talk: None,
        }
    }

    fn seen(person: Person) -> Neighbor {
        Neighbor::new(&person, &NeighborSettings::default())
    }

    #[test]
    fn the_small_make_way_for_the_tall_and_all_for_those_who_stand() {
        let small = Person { height: 60.0, ..person() };
        let stands = Person { speed: 4.9, ..small };
        let hands = Person { conduct: Conduct::NotDriven, ..small };
        let dead = Person { conduct: Conduct::Ignored, ..person() };
        let priorities = [dead, small, person(), stands, hands].map(|person| seen(person).priority);
        assert!(priorities.is_sorted());
        assert_eq!(priorities[2], Priority { rank: 128, tie: 0x14 });
    }

    #[test]
    fn others_go_around_two_who_talk() {
        let talks = seen(Person { talk: Some(Talk::ToPlayer(Vec3::X * 100.0)), ..person() });
        assert_eq!((talks.position, talks.radius), (Vec3::X * 30.0, 60.0));
        let nowhere = seen(Person { talk: Some(Talk::OfPlayer(Vec3::ZERO)), ..person() });
        assert_eq!((nowhere.position, nowhere.radius), (Vec3::ZERO, 60.0));
    }

    #[test]
    fn the_closest_come_first() {
        let at = |x| seen(Person { position: Vec3::X * x, ..person() });
        let crowd = Crowd([50.0, -20.0, 80.0, 80.1].map(at).to_vec());
        let places = |most| crowd.closest(Vec3::ZERO, 50.0, most).iter().map(|one| one.position.x).collect::<Vec<_>>();
        assert_eq!(places(9), [-20.0, 50.0, 80.0]);
        assert_eq!(places(1), [-20.0]);
    }
}
