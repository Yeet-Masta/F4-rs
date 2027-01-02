//! Who is inside of what notices them: areas that start something when somebody comes in, and traps that touch people.

use std::{collections::BTreeSet, time::Duration};

use f4_core::settings::settings;
use f4_physics::{BodyKey, Engine, Event, Layers, Near, Physics, Sought};
use glam::Vec3;

use crate::ReferenceKey;

settings! {
    /// How often areas tell who is in them.
    pub struct VisitSettings {
        /// How much time has to pass, in milliseconds, until it is told again that somebody is still there.
        pause: f32 = Ini("fTriggerEventDelayMS:Havok", 500.0),
    }
}

/// What has to be known of the things that come into areas.
pub trait Visitors {
    /// What a body belongs to, unless that is gone or its model is.
    fn thing_of(&self, body: BodyKey) -> Option<ReferenceKey>;

    /// The bodies of the model of a thing: of somebody, those of the limbs, and not what they stand with.
    fn bodies_of(&self, thing: ReferenceKey) -> Vec<BodyKey>;

    /// Who or what comes in.
    fn kind_of(&self, thing: ReferenceKey) -> VisitorKind;

    /// Whether an area has something to do with a thing. Only activators choose.
    fn can_interact(&self, thing: ReferenceKey, area: ReferenceKey) -> bool;
}

/// Who or what comes into an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VisitorKind {
    /// A thing.
    Thing,
    /// Somebody, whether alive or not.
    Somebody {
        /// Whether they are dead. Then their limbs count, and not only where they stand.
        is_dead: bool,
        /// Whether they are unconscious, which is the same for areas.
        is_unconscious: bool,
        /// Whether they have gone limp, or are about to.
        is_limp: bool,
    },
}

/// Something that the game has to be told of an area.
///
/// If somebody [came in](Self::Entered), the game also looks whether that stops the player, and whether the area breaks
/// under somebody large.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// Somebody or something came in.
    Entered {
        /// The area.
        area: ReferenceKey,
        /// Who.
        who: ReferenceKey,
    },
    /// Another part of them came in while they are there for a while.
    Stays {
        /// The area.
        area: ReferenceKey,
        /// Who.
        who: ReferenceKey,
    },
    /// They are out of it.
    Left {
        /// The area.
        area: ReferenceKey,
        /// Who.
        who: ReferenceKey,
    },
}

/// Who is in which area. The game has one list for all worlds.
#[derive(Clone, Debug, Default)]
pub struct Visits {
    visits: Vec<Visit>,
    /// Somebody whose model is being replaced. They do not leave when their old bodies are gone.
    pub rebuilt: Option<ReferenceKey>,
}

/// Somebody in an area.
#[derive(Clone, Debug)]
struct Visit {
    area: ReferenceKey,
    who: ReferenceKey,
    /// Which of their bodies are in it.
    bodies: Vec<BodyKey>,
    /// When it was last told that they are there.
    told: Duration,
}

impl Visits {
    /// Hears of what happened in a step. What bodies do in areas changes who is in them, and that is added to `notices`.
    ///
    /// `now` is the time since the game was started.
    pub fn hear(
        &mut self,
        event: &Event,
        engine: &Engine,
        visitors: &impl Visitors,
        settings: &VisitSettings,
        now: Duration,
        notices: &mut Vec<Notice>,
    ) {
        let (Event::Entered { trigger, body } | Event::Left { trigger, body }) = *event else { return };
        if !notices_visitors(engine, trigger) || engine.details(body).is_none() {
            return;
        }
        let Some(area) = visitors.thing_of(trigger) else { return };
        if matches!(event, Event::Entered { .. }) {
            let layer = engine.world().filter(body).unwrap_or_default().layer;
            notices.extend(self.enter(area, body, layer, visitors, settings, now));
        } else {
            notices.extend(self.leave(area, body, engine, visitors));
        }
    }

    /// A body in some layer comes into an area.
    pub fn enter(
        &mut self,
        area: ReferenceKey,
        body: BodyKey,
        layer: u8,
        visitors: &impl Visitors,
        settings: &VisitSettings,
        now: Duration,
    ) -> Option<Notice> {
        let who = visitors.thing_of(body)?;
        if !visitors.can_interact(who, area) {
            return None;
        }
        // The limbs of those who walk go through everything.
        if let VisitorKind::Somebody { is_dead: false, is_unconscious: false, .. } = visitors.kind_of(who)
            && layer != Layers::CHARACTER
        {
            return None;
        }
        let Some(visit) = self.visits.iter_mut().find(|visit| (visit.area, visit.who) == (area, who)) else {
            self.visits.push(Visit { area, who, bodies: vec![body], told: now });
            return Some(Notice::Entered { area, who });
        };
        if !visit.bodies.contains(&body) {
            visit.bodies.push(body);
        }
        let passed = now.saturating_sub(visit.told).as_secs_f32() * 1000.0;
        (passed > settings.pause).then(|| {
            visit.told = now;
            Notice::Stays { area, who }
        })
    }

    /// A body goes out of an area.
    pub fn leave(
        &mut self,
        area: ReferenceKey,
        body: BodyKey,
        engine: &Engine,
        visitors: &impl Visitors,
    ) -> Option<Notice> {
        let Some(who) = visitors.thing_of(body) else {
            self.lose(area, body);
            return None;
        };
        let place = self.visits.iter().position(|visit| (visit.area, visit.who) == (area, who))?;
        let bodies = &mut self.visits[place].bodies;
        if let Some(index) = bodies.iter().position(|other| *other == body) {
            let stood = engine.world().filter(body).is_some_and(|filter| filter.layer == Layers::CHARACTER);
            if bodies.len() == 1
                && stood
                && let VisitorKind::Somebody { is_dead, is_limp: true, .. } = visitors.kind_of(who)
            {
                // Where they stood is gone, but they lie there now.
                bodies.extend(limb_in(area, who, is_dead, engine, visitors));
            }
            bodies.swap_remove(index);
        }
        bodies.is_empty().then(|| {
            self.visits.remove(place);
            Notice::Left { area, who }
        })
    }

    /// Forgets a body in an area that nobody knows any more. The game is not told if that was the last one.
    fn lose(&mut self, area: ReferenceKey, body: BodyKey) {
        let rebuilt = self.rebuilt;
        self.visits.retain_mut(|visit| {
            let index = visit.bodies.iter().position(|other| *other == body).filter(|_| visit.area == area);
            let Some(index) = index else { return true };
            visit.bodies.swap_remove(index);
            !visit.bodies.is_empty() || rebuilt == Some(visit.who)
        });
    }

    /// A body is taken out of its world. It leaves all areas that it is in.
    pub fn body_gone(&mut self, body: BodyKey, engine: &Engine, visitors: &impl Visitors, notices: &mut Vec<Notice>) {
        let is_in = |visit: &&Visit| visit.bodies.contains(&body);
        let areas: BTreeSet<_> = self.visits.iter().filter(is_in).map(|visit| visit.area).collect();
        notices.extend(areas.into_iter().filter_map(|area| self.leave(area, body, engine, visitors)));
    }

    /// An area goes away, and everybody is out of it.
    pub fn close(&mut self, area: ReferenceKey, notices: &mut Vec<Notice>) {
        let gone = self.visits.extract_if(.., |visit| visit.area == area);
        notices.extend(gone.map(|Visit { area, who, .. }| Notice::Left { area, who }));
    }

    /// Forgets those of whom nothing is left. The game does this after each frame of physics.
    pub fn tidy(&mut self) {
        self.visits.retain(|visit| !visit.bodies.is_empty());
    }

    /// Forgets everybody, before another game is loaded.
    pub fn clear(&mut self) {
        self.visits.clear();
    }

    /// Whether somebody is in an area.
    pub fn is_in(&self, who: ReferenceKey, area: ReferenceKey) -> bool {
        self.visits.iter().any(|visit| (visit.area, visit.who) == (area, who))
    }

    /// How many are in an area.
    pub fn count(&self, area: ReferenceKey) -> usize {
        self.visits.iter().filter(|visit| visit.area == area).count()
    }
}

/// Whether the game listens to what comes into a body: only to those in the layers of triggers.
fn notices_visitors(engine: &Engine, trigger: BodyKey) -> bool {
    let layer = engine.world().filter(trigger).unwrap_or_default().layer;
    engine.triggers().contains(&trigger) && engine.world().layers().triggers >> (layer & 63) & 1 != 0
}

/// A limb of somebody that touches an area.
fn limb_in(
    area: ReferenceKey,
    who: ReferenceKey,
    is_dead: bool,
    engine: &Engine,
    visitors: &impl Visitors,
) -> Option<BodyKey> {
    let limbs = visitors.bodies_of(who);
    let meets = |own: BodyKey, layer: u8| {
        let own = engine.world().filter(own).unwrap_or_default().layer;
        engine.world().layers().collides[usize::from(own & 63)] >> layer & 1 != 0
    };
    let areas = visitors.bodies_of(area).into_iter().filter(|&own| notices_visitors(engine, own));
    areas.filter(|&own| meets(own, Layers::BIPED) || is_dead && meets(own, Layers::DEAD_BIPED)).find_map(|own| {
        let (shape, _) = engine.world().shape(own)?;
        let filter = engine.world().filter(own)?;
        let pose = engine.body(own)?.pose;
        let mut hits = Vec::new();
        engine.closest(&Near { shape, pose, distance: 0.0, sought: Sought { filter, layers: None } }, &mut hits);
        hits.into_iter().map(|hit| hit.body).find(|body| limbs.contains(body))
    })
}

/// The traps that touch somebody, such as blades and gas. Each world has a list of its own.
#[derive(Clone, Debug, Default)]
pub struct Traps {
    /// The newest first.
    traps: Vec<Trap>,
}

/// A body of a trap that touches somebody.
#[derive(Clone, Debug)]
struct Trap {
    trap: ReferenceKey,
    body: BodyKey,
    /// The newest first.
    touched: Vec<Touched>,
}

/// Somebody whom a trap touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touched {
    /// Who.
    pub who: ReferenceKey,
    /// Their body that it touches.
    pub body: BodyKey,
    /// Where it touched them last.
    pub point: Vec3,
    /// How fast the trap was then. It is 0 for those that stop nobody.
    pub velocity: Vec3,
    /// The number of the [material](f4_physics::Material::surface) of what it touches, unless the trap stops nobody.
    pub material: Option<u32>,
    /// When the trap may hurt them again. What a trap does to somebody decides about it.
    pub timer: Duration,
}

impl Traps {
    /// The layers of traps: of those that are solid, and of clouds.
    pub const LAYERS: [u8; 2] = [14, 16];

    /// A body of a trap begins to touch somebody who walks. Returns whether the trap did not touch them before, which the
    /// game has to be told.
    pub fn touch(&mut self, trap: ReferenceKey, body: BodyKey, touched: Touched) -> bool {
        let index = self.traps.iter().position(|known| known.body == body).unwrap_or_else(|| {
            self.traps.insert(0, Trap { trap, body, touched: Vec::new() });
            0
        });
        let all = &mut self.traps[index].touched;
        match all.iter_mut().find(|known| known.who == touched.who) {
            Some(known) => {
                let Touched { point, velocity, material, .. } = touched;
                *known = Touched { point, velocity, material: material.or(known.material), ..*known };
                false
            }
            None => {
                all.insert(0, touched);
                true
            }
        }
    }

    /// A body of a trap does not touch somebody any more. Returns whether the game has to be told: as in the original, also
    /// if it touched only others.
    pub fn leave(&mut self, body: BodyKey, who: ReferenceKey) -> bool {
        let Some(index) = self.traps.iter().position(|trap| trap.body == body) else { return false };
        let touched = &mut self.traps[index].touched;
        touched.retain(|known| known.who != who);
        if touched.is_empty() {
            self.traps.remove(index);
        }
        true
    }

    /// Nobody touches somebody any more, as they are begun anew. The game is not told.
    pub fn forget(&mut self, who: ReferenceKey) {
        for trap in &mut self.traps {
            trap.touched.retain(|known| known.who != who);
        }
        self.traps.retain(|trap| !trap.touched.is_empty());
    }

    /// A trap goes away. The game is not told.
    pub fn close(&mut self, trap: ReferenceKey) {
        if let Some(index) = self.traps.iter().position(|known| known.trap == trap) {
            self.traps.remove(index);
        }
    }

    /// Everybody whom a trap touches now. In each frame of physics, the trap does to them what it does, and may change the
    /// [timer](Touched::timer).
    pub fn all(&mut self) -> impl Iterator<Item = (ReferenceKey, &mut Touched)> {
        self.traps.iter_mut().flat_map(|trap| trap.touched.iter_mut().map(|touched| (trap.trap, touched)))
    }
}

/// How the body of a trap touches somebody, as [`Traps::touch`] wants to know it.
pub fn touched(
    engine: &Engine,
    trap: BodyKey,
    who: ReferenceKey,
    body: BodyKey,
    point: Vec3,
    material: u32,
    now: Duration,
) -> Touched {
    let stops_nobody = engine.triggers().contains(&trap);
    let velocity = engine.body(trap).map_or(Vec3::ZERO, |state| state.velocity.linear);
    let (velocity, material) = if stops_nobody { (Vec3::ZERO, None) } else { (velocity, Some(material)) };
    Touched { who, body, point, velocity, material, timer: now }
}
