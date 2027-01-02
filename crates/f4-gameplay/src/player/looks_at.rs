//! What the player looks at: what they can use, whom they aim at, and what they could pull to them with their mind.
//!
//! - [`Viewer::look`] finds it. A ball goes from the camera to where the player can still reach something. What it meets
//!   first counts, unless something else is closer to the middle of the picture and can be seen.
//! - [`Viewer::can_use`] is whether the player can use a [`Thing`] that is in reach.
//! - [`LookedAt::changes`] compares it with what they looked at before.
//! - [`Choices`] are what perks add to using it.
//! - [`Rays`] is what physics answers, with [`InWorld`] on top of a world of `f4-physics`, and [`Around`] is the rest.
//!
//! What using something does, and what the prompt says, is in [`activate`](crate::activate).

mod choices;
mod rays;
mod things;
mod watch;

use f4_core::settings::settings;
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::{
    choices::{Choice, Choices, last_line},
    rays::{InWorld, Met, Rays},
    things::{Kind, Person, Seat, Thing, Upright},
    watch::{Changes, Lock, Seen},
};

settings! {
    /// How far the player reaches, and how exactly they have to look at something.
    pub struct ReachSettings {
        /// How far away something to use can be.
        length: f32 = Ini("fActivatePickLength:Interface", 180.0),
        /// The same for very large creatures.
        length_to_large: f32 = Ini("fLargeActivatePickLength_G:Interface", 500.0),
        /// The same while a companion waits for a command, and for companions.
        length_of_commands: f32 = Game("fCommandRequestPickDistance", 2000.0),
        /// The radius of the ball that looks for things.
        radius: f32 = Ini("fActivatePickRadius:Interface", 16.0),
        /// The same while a companion waits for a command.
        radius_of_commands: f32 = Ini("fCommandActivatePickRadius:Interface", 32.0),
        /// Whether what is closer to the middle of the picture can win against what is met first.
        prefers_middle: bool = Ini("bUseFuzzyPicking:Interface", true),
        /// How many things are looked at exactly in a frame, of those that the ball met.
        most_rays: i32 = Ini("iMaxViewCasterPicksHavok:Interface", 10),
        /// How many of them are tried for being closer to the middle.
        most_sights: i32 = Ini("iMaxViewCasterPicksFuzzy:Interface", 5),
        /// How far to the side something to use can be, in radians.
        aside: f32 = Ini("fMaxActivateHeadingDiff:Interface", std::f32::consts::PI),
        /// How directly one has to stand in front of a terminal: the cosine of the angle.
        before_terminal: f32 = Ini("fMinTerminalActivateDotProduct:Gameplay", 0.5),
        /// How far to the side or up and down a companion can be, in degrees.
        cone_of_companions: f32 = Ini("fTeammateCommandMenuDegrees:Combat", 16.0),
        /// Added to the reach in the view from behind.
        reach_from_behind: f32 = Ini("f3rdPersonCameraPickBoost:Interface", 20.0),
        /// How much it counts if an animation moves the camera above the eyes.
        height_from_behind: f32 = Ini("f3rdPersonCameraBoneHeightMult:Interface", 3.0),
        /// How close the camera can be behind the player.
        closest_camera: f32 = Ini("fVanityModeMinDist:Camera", 0.0),
        /// How far away it can be.
        farthest_camera: f32 = Ini("fVanityModeMaxDist:Camera", 150.0),
        /// Whether animations move the camera.
        is_camera_animated: bool = Ini("bApplyCameraNodeAnimations:Camera", true),
    }
}

/// The camera behind the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Behind {
    /// How far it is zoomed out, from 0 to 1.
    pub zoom: f32,
    /// Which part of its way walls leave it.
    pub part: f32,
    /// Where the bone for the camera is, from the player's feet, if there is one.
    pub bone: Option<Vec3>,
    /// How high the player's eyes are above their feet.
    pub eyes: f32,
}

impl Behind {
    /// How far the player's reach begins before the camera.
    fn distance(&self, settings: &ReachSettings) -> f32 {
        let moved = self.bone.map_or(0.0, |bone| {
            let height = bone.z - self.eyes;
            let factor = if height > 0.0 { settings.height_from_behind } else { 1.0 };
            factor * height + (bone.x - bone.y) + settings.reach_from_behind
        });
        let zoomed = (settings.farthest_camera - settings.closest_camera) * self.zoom + settings.closest_camera;
        let moved = if settings.is_camera_animated { moved } else { 0.0 };
        (zoomed + moved) * self.part
    }
}

/// The player, as far as it matters for what they look at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewer {
    /// Which reference they are.
    pub key: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// Where their eyes are.
    pub eyes: Vec3,
    /// Where the camera is.
    pub lens: Vec3,
    /// Where the player looks: how far down. And where the camera looks, as a heading.
    pub camera: [f32; 2],
    /// The camera behind them, if there is one.
    pub behind: Option<Behind>,
    /// The group of their body in physics, which they do not see.
    pub group: u16,
    /// How far they can pull things with their mind. It is 0 for who cannot.
    pub pull: f32,
    /// Whether a companion waits for a command.
    pub commands: bool,
    /// Whether they follow a command themselves.
    pub is_commanded: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether V.A.T.S. is on.
    pub is_in_vats: bool,
    /// Whether they are in a building, where no water is looked for.
    pub is_inside: bool,
    /// Whether they aim over the sights of a gun.
    pub is_aiming: bool,
    /// Whom a gamepad helps to aim at.
    pub aimed_at: Option<ReferenceKey>,
    /// Whom a dialogue is with.
    pub speaker: Option<ReferenceKey>,
    /// What they ride.
    pub mount: Option<ReferenceKey>,
    /// Set while they build: what the workshop picks instead.
    pub building: Option<Option<ReferenceKey>>,
}

/// What belongs to a body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// The thing. Ground has none.
    pub thing: Option<ReferenceKey>,
    /// Whether it is hidden, or something that it hangs on up to the thing. Without a thing, that does not count.
    pub is_hidden: bool,
}

/// Water at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Water {
    /// How high it is.
    pub height: f32,
    /// The thing to drink from.
    pub thing: Option<ReferenceKey>,
}

/// What is around the player, apart from physics.
pub trait Around {
    /// What a body belongs to. A body without an object in the scene has nothing.
    fn part(&self, body: BodyKey) -> Option<Part>;

    /// What a thing is like.
    fn thing(&self, thing: ReferenceKey) -> Option<Thing>;

    /// The water of the cell at a place.
    fn water(&self, place: Vec3) -> Option<Water>;
}

/// What the player looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LookedAt {
    /// What they can use.
    pub thing: Option<ReferenceKey>,
    /// Who or what is in the middle, for help with aiming.
    pub target: Option<ReferenceKey>,
    /// What they can pull with their mind.
    pub pulled: Option<ReferenceKey>,
    /// Whom the dialogue is with, if they look at them.
    pub speaker: Option<ReferenceKey>,
    /// The body that was met, from which something is carried. One without an object in the scene does not count.
    pub body: Option<BodyKey>,
    /// The body of the thing, if it was found by being closer to the middle.
    pub middle: Option<BodyKey>,
    /// Where it is, if something is there. The original has a place beyond everything then.
    pub place: Option<Vec3>,
}

/// What a ball on its way has found so far.
#[derive(Clone, Copy, Debug)]
struct Search {
    /// A companion at whom the camera does not really look.
    ignored: Option<ReferenceKey>,
    target: Option<ReferenceKey>,
    nearest: Option<Nearest>,
    /// What is closest to the middle and can be seen.
    middle: Option<Middle>,
    /// The bodies of the last one of these two that was found.
    bodies: [Option<BodyKey>; 2],
    /// Something that nobody can use was the nearest at some point, such as a wall.
    is_blocked: bool,
    /// Glass was the nearest at some point.
    has_glass: bool,
    /// Something behind it then was.
    is_behind_glass: bool,
}

/// What is the nearest along the middle of the way.
#[derive(Clone, Copy, Debug)]
struct Nearest {
    thing: Option<ReferenceKey>,
    layer: u8,
    /// Where it is, as part of the way.
    part: f32,
}

#[derive(Clone, Copy, Debug)]
struct Middle {
    thing: Option<ReferenceKey>,
    /// How far it is from the camera.
    distance: f32,
    /// How far it is from the middle.
    aside: f32,
}

/// The line that the player looks along.
#[derive(Clone, Copy, Debug)]
struct Line {
    from: Vec3,
    to: Vec3,
}

/// The layers of physics that matter here.
mod layers {
    use f4_physics::Layers;

    const STATIC: u8 = 1;
    const TRANSPARENT: u8 = 26;
    const TRANSPARENT_SMALL: u8 = 27;
    const INVISIBLE_WALL: u8 = 28;
    const SMALL_TREES: u8 = 18;

    pub(super) fn is_ground(layer: u8) -> bool {
        matches!(layer, STATIC | Layers::GROUND)
    }

    pub(super) fn is_glass(layer: u8) -> bool {
        matches!(layer, TRANSPARENT | TRANSPARENT_SMALL | INVISIBLE_WALL)
    }

    pub(super) fn is_body(layer: u8) -> bool {
        matches!(layer, Layers::BIPED | Layers::CHARACTER)
    }

    /// Whether something in this layer can be more than a wall.
    pub(super) fn can_be_used(layer: u8) -> bool {
        !is_ground(layer) && !is_glass(layer) && !matches!(layer, Layers::TERRAIN | SMALL_TREES)
    }
}

impl Viewer {
    /// What the player looks at from `origin` in a `direction`, which are those of the camera.
    pub fn look(
        &self,
        origin: Vec3,
        direction: Vec3,
        settings: &ReachSettings,
        rays: &impl Rays,
        around: &impl Around,
    ) -> LookedAt {
        let behind = self.behind.filter(|_| !self.commands).map_or(0.0, |behind| behind.distance(settings));
        let (radius, length) = if self.commands {
            (settings.radius_of_commands, settings.length_of_commands)
        } else {
            (settings.radius, settings.length.max(self.pull) + behind)
        };
        let line = Line { from: origin, to: origin + direction * length };
        let search = self.search(line, radius, settings, rays, around);

        let mut looked = LookedAt { target: search.target, ..LookedAt::default() };
        let choice = self.choose(&search, length, settings, around);
        looked.body = choice.is_something.then_some(search.bodies[0]).flatten();
        looked.middle = choice.is_something.then_some(search.bodies[1]).flatten();

        let aimed_at = self.aimed_at.filter(|&person| {
            let Some(thing) = around.thing(person) else { return false };
            self.can_use(&thing, settings) && Some(person) != search.ignored && self.faces(&thing, settings)
        });
        let mut found = choice.thing;
        if choice.is_something {
            let thing = found.and_then(|found| around.thing(found));
            let distance = choice.distance.map_or(f32::MAX, |distance| distance - behind);
            if search.is_behind_glass && !self.sees_through_glass(thing.as_ref()) {
                found = None;
            } else if thing.as_ref().is_some_and(|thing| thing.can_be_pulled && thing.person.is_none())
                && distance <= self.pull
            {
                looked.pulled = found;
            } else if found.is_some() && self.speaker == found {
                looked.speaker = found;
            }
            if !self.reaches(thing.as_ref(), distance, settings) {
                found = None;
            }
        } else {
            found = aimed_at.filter(|&person| {
                around
                    .thing(person)
                    .and_then(|thing| thing.person)
                    .is_some_and(|person| self.can_use_from_afar(&person))
            });
        }
        if looked.speaker.is_none() && aimed_at.is_some() && self.speaker == aimed_at {
            looked.speaker = aimed_at;
        }
        if let Some(picked) = self.building {
            found = picked.filter(|&picked| around.thing(picked).is_some_and(|thing| thing.is_for_building));
        }

        let is_target = |thing: &Thing| !thing.kind.is_bad_target();
        if found.is_some() {
            if found.and_then(|found| around.thing(found)).as_ref().is_some_and(is_target) {
                looked.target = found;
            }
        } else if search.is_blocked || choice.is_useless {
            looked.target = None;
        }
        looked.place = choice.distance.map(|distance| origin + direction * distance);
        looked.thing = found;
        if found.is_none() && !self.is_inside && !self.commands && !self.is_commanded {
            looked.thing = self.water(looked.place.unwrap_or(line.to), settings, around);
        }
        if looked.target.is_some() && looked.target == self.mount {
            looked.target = None;
        }
        looked
    }

    /// What is on the way, and what of it is the nearest and the closest to the middle.
    fn search(
        &self,
        line: Line,
        radius: f32,
        settings: &ReachSettings,
        rays: &impl Rays,
        around: &impl Around,
    ) -> Search {
        let mut search = Search {
            ignored: None,
            target: None,
            nearest: None,
            middle: None,
            bodies: [None; 2],
            is_blocked: false,
            has_glass: false,
            is_behind_glass: false,
        };
        let (mut looked_at, mut tried) = (0, 0);
        let mut last_body = None;
        let mut current = None;
        for met in rays.sweep(line.from, line.to, radius, self.group) {
            let part = around.part(met.body);
            if let Some(part) = part {
                if part.thing == Some(self.key) || self.ignores(part.thing, &mut search, settings, around) {
                    continue;
                }
                // What has no object in the scene counts to what was met before it.
                current = part.thing;
            }
            let thing = current.and_then(|current| around.thing(current));
            if !counts(&met, thing.as_ref()) || part.is_some_and(|part| part.is_hidden && part.thing.is_some()) {
                continue;
            }
            if last_body != Some(met.body) {
                last_body = Some(met.body);
                if looked_at < settings.most_rays {
                    looked_at += 1;
                    if let Some(way) = rays.reach(met.body, line.from, line.to, self.group) {
                        search.take_nearest(&met, current, way, part.is_some());
                    }
                }
            }
            if thing.as_ref().is_some_and(|thing| thing.person.is_some()) {
                search.target = current;
            }
            if settings.prefers_middle && layers::can_be_used(met.layer) {
                let can_try = tried < settings.most_sights;
                tried += i32::from(can_try && search.try_middle(line, &met, current, self.group, rays, around));
            }
        }
        search
    }

    /// Whether what was met is a companion at whom the camera does not really look. The last one of them is remembered.
    fn ignores(
        &self,
        thing: Option<ReferenceKey>,
        search: &mut Search,
        settings: &ReachSettings,
        around: &impl Around,
    ) -> bool {
        if self.is_in_vats || thing.is_none() {
            return false;
        }
        if thing == search.ignored {
            return true;
        }
        let ignores = thing
            .and_then(|thing| around.thing(thing))
            .is_some_and(|thing| thing.person.is_some() && !self.faces(&thing, settings));
        if ignores {
            search.ignored = thing;
        }
        ignores
    }

    /// Chooses between the nearest thing and the one that is closest to the middle.
    fn choose(&self, search: &Search, length: f32, settings: &ReachSettings, around: &impl Around) -> Selection {
        let usable = |thing: Option<ReferenceKey>| {
            thing.and_then(|thing| around.thing(thing)).is_some_and(|thing| self.can_use(&thing, settings))
        };
        let nearest_distance = search.nearest.map(|nearest| nearest.part * length);
        let mut choice = Selection::default();
        if let Some(thing) = search.nearest.and_then(|nearest| nearest.thing) {
            if usable(Some(thing)) {
                (choice.thing, choice.distance) = (Some(thing), nearest_distance);
            } else {
                choice.is_useless = true;
            }
        }
        if let Some(middle) = search.middle.filter(|middle| middle.thing.is_some()) {
            let is_first = choice.thing.is_none() && !choice.is_useless;
            let is_closer =
                choice.thing == middle.thing && choice.distance.is_none_or(|distance| middle.distance < distance);
            let fits = |thing: Option<ReferenceKey>| {
                thing.and_then(|thing| around.thing(thing)).is_some_and(|thing| thing.fits_in_container)
            };
            if is_first || is_closer || (fits(middle.thing) && !fits(choice.thing)) {
                if usable(middle.thing) {
                    (choice.thing, choice.distance) = (middle.thing, Some(middle.distance));
                } else {
                    choice.is_useless = true;
                }
            }
        }
        choice.is_something = choice.thing.is_some() || search.is_blocked || choice.is_useless;
        if choice.thing.is_none() && choice.is_something {
            choice.distance = nearest_distance;
        }
        choice
    }

    /// Glass only lets one use somebody who is alive, and only while sneaking.
    fn sees_through_glass(&self, thing: Option<&Thing>) -> bool {
        thing.and_then(|thing| thing.person).is_some_and(|person| !person.is_dead) && !self.is_sneaking
    }

    fn reaches(&self, thing: Option<&Thing>, distance: f32, settings: &ReachSettings) -> bool {
        let person = thing.and_then(|thing| thing.person);
        let length = if self.commands || person.is_some_and(|person| person.does_favors) {
            settings.length_of_commands
        } else {
            settings.length
        };
        distance <= length
            || (person.is_some_and(|person| person.is_very_large) && distance <= settings.length_to_large)
    }

    fn water(&self, place: Vec3, settings: &ReachSettings, around: &impl Around) -> Option<ReferenceKey> {
        let water = around.water(place).filter(|water| water.height > place.z)?;
        let thing = around.thing(water.thing?)?;
        self.can_use(&thing, settings).then_some(water.thing?)
    }
}

/// What came out of [`Viewer::choose`].
#[derive(Clone, Copy, Debug, Default)]
struct Selection {
    thing: Option<ReferenceKey>,
    distance: Option<f32>,
    /// Something was met that the player cannot use.
    is_useless: bool,
    /// Anything was met that is not seen through.
    is_something: bool,
}

/// Whether the ball stops at something that it met.
fn counts(met: &Met, thing: Option<&Thing>) -> bool {
    /// The groups of bodies that stop it even if they belong to nothing.
    const WALLS: [u16; 2] = [1, 7];

    if !WALLS.contains(&met.group) && thing.is_none_or(|thing| thing.is_looked_through) {
        return false;
    }
    let is_seated = thing.and_then(|thing| thing.person).is_some_and(|person| person.seat.is_taken());
    let carries = thing.is_some_and(|thing| thing.carries_passengers);
    !(layers::is_body(met.layer) && is_seated) && !(met.layer == f4_physics::Layers::BIPED && carries)
}

impl Search {
    /// Takes over what a ray along the middle met, if it is nearer. Whatever is behind water or glass counts as nearer.
    fn take_nearest(&mut self, met: &Met, thing: Option<ReferenceKey>, part: f32, is_in_scene: bool) {
        let is_seen_through = self.nearest.is_some_and(|nearest| {
            (nearest.layer == f4_physics::Layers::WATER || layers::is_glass(nearest.layer))
                && !layers::is_ground(met.layer)
        });
        if !is_seen_through && self.nearest.is_some_and(|nearest| part >= nearest.part) {
            return;
        }
        self.nearest = Some(Nearest { thing, layer: met.layer, part });
        self.bodies[0] = is_in_scene.then_some(met.body);
        self.is_blocked |= thing.is_none();
        if layers::is_glass(met.layer) {
            self.has_glass = true;
        } else {
            self.is_behind_glass |= self.has_glass;
        }
    }

    /// Takes over something that is closer to the middle, if one can see it. Gives back whether that had to be tried.
    fn try_middle(
        &mut self,
        line: Line,
        met: &Met,
        thing: Option<ReferenceKey>,
        group: u16,
        rays: &impl Rays,
        around: &impl Around,
    ) -> bool {
        let way = (line.to - line.from).normalize_or_zero();
        let offset = met.place - line.from;
        let found = Middle { thing, distance: offset.length(), aside: (offset - way * way.dot(offset)).length() };
        if self.middle.is_some_and(|middle| found.aside >= middle.aside) {
            return false;
        }
        if thing.is_some() && self.middle.is_some_and(|middle| middle.thing == thing) {
            self.middle = Some(found);
            return false;
        }
        let Some(seen) = rays.sight(line.from, met.place, group) else { return true };
        let body = if seen.is_empty() {
            Some(met.body)
        } else {
            // The first one that is not looked through has to be the thing itself.
            seen.into_iter()
                .filter(|_| !layers::is_glass(met.layer))
                .filter_map(|body| Some((body, around.part(body)?.thing)))
                .find(|&(_, other)| other.is_none() || other != self.ignored)
                .filter(|&(_, other)| other.is_some() && other == thing)
                .map(|(body, _)| body)
        };
        if let Some(body) = body {
            self.middle = Some(found);
            self.bodies = [body, met.body].map(|body| around.part(body).is_some().then_some(body));
        }
        true
    }
}
