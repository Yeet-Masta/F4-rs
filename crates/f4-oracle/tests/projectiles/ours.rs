//! What our projectiles find around them in the tests, and what they do in the words of the [stage](crate::stage).

use f4_core::{maths::Transform, random::Random};
use f4_forms::{FormId, FormType, Link, explosion::Explosion, physics::MaterialType, projectile::Projectile as Record};
use f4_gameplay::projectile::{
    Charge, Contact, Design, Event, Impact, Moment, Muzzle, OnHit, Passerby, Person, Projectile, Rules, Shooter, Shot,
    Stance, State, Struck, Surroundings, Target,
    contact::{Material, Ricochet},
};
use f4_oracle::game::Game;
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use crate::stage::{self, Owner, Seen, Traits, Wall, at, get};

/// The record that the game has read, as far as it says how something flies.
pub fn record_of(form: usize) -> Record {
    Record {
        flags: get(form, 0xc0),
        gravity: get(form, 0xc4),
        speed: get(form, 0xc8),
        range: get(form, 0xcc),
        explosion_distance: get(form, 0xe0),
        explosion_time: get(form, 0xe4),
        fade_time: get(form, 0xfc),
        force: get(form, 0x100),
        spread: get(form, 0x120),
        radius: get(form, 0x124),
        lifetime: get(form, 0x128),
        tracer_interval: get(form, 0x148),
        ..Record::default()
    }
}

/// The same table as the original has, for ours.
#[derive(Debug)]
pub struct Around {
    pub walls: Vec<Wall>,
    pub has_lost_limb: bool,
    /// An explosion of the game.
    pub explosion: usize,
    pub muzzle: Option<Muzzle>,
    /// Whether it is known where people stand.
    pub has_heights: bool,
    /// What makes everybody throw shots back.
    pub ricochet: Option<Ricochet>,
    /// How many percent of arrows a shield lets fall down.
    pub shield_chance: f32,
    /// What the weapon says happens to its shots, and how wide their marks are.
    pub of_weapon: Option<(OnHit, [f32; 2])>,
    pub water: Option<f32>,
    pub ground: Option<f32>,
    /// How many percent of mines notice the player, who is the last of the references.
    pub player_chance: f32,
    pub traits: Vec<Traits>,
    pub is_outside: bool,
    /// The lowest and highest corner of what is loaded.
    pub area: Option<[Vec3; 2]>,
    /// Where the things are that can be hit. What has no place counts as gone.
    pub holder: Option<Transform>,
    /// Whether somebody fired, and not a trap or nobody.
    pub has_person_as_shooter: bool,
    pub references: Vec<usize>,
    pub is_person: Vec<bool>,
    pub keys: Vec<ReferenceKey>,
    pub bodies: Vec<BodyKey>,
}

impl Around {
    pub fn new(game: &Game, is_person: &[bool], references: Vec<usize>) -> Self {
        const MOST_BODIES: usize = 16;
        let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
        let mut bodies = SlotMap::<BodyKey, ()>::with_key();
        Self {
            walls: Vec::new(),
            has_lost_limb: false,
            explosion: game.create_form(Explosion::TAG).unwrap().address,
            muzzle: None,
            player_chance: 100.0,
            has_heights: false,
            ricochet: None,
            shield_chance: 0.0,
            of_weapon: None,
            water: None,
            ground: None,
            traits: vec![Traits::default(); references.len()],
            is_outside: false,
            area: None,
            holder: None,
            keys: references.iter().map(|_| keys.insert(())).collect(),
            has_person_as_shooter: false,
            references,
            is_person: is_person.to_vec(),
            bodies: (0..MOST_BODIES).map(|_| bodies.insert(())).collect(),
        }
    }

    /// What our projectiles get in the same frame.
    pub fn moment<'a>(
        &'a self,
        seconds: f32,
        rules: &'a Rules,
        random: &'a mut Random,
        events: &'a mut Vec<Event>,
    ) -> Moment<'a> {
        Moment { seconds, rules, surroundings: self, random, events }
    }

    pub fn index(&self, key: ReferenceKey) -> usize {
        self.keys.iter().position(|&known| known == key).unwrap()
    }

    pub fn target(&self, index: usize) -> Target {
        Target { key: self.keys[index], is_person: self.is_person[index], limb: None }
    }

    fn place_of(&self, index: usize) -> Vec3 {
        Vec3::from_array(get(self.references[index], at::PLACE))
    }

    pub fn shot(
        &self,
        origin: Vec3,
        [heading, pitch]: [f32; 2],
        shooter: Option<usize>,
        target: Option<usize>,
        damage: f32,
        state: State,
    ) -> Shot {
        let shooter = shooter.map(|index| Shooter {
            key: self.keys[index],
            is_person: self.is_person[index],
            stands_at: self.is_person[index].then(|| self.place_of(index)),
            seeks: None,
        });
        Shot {
            origin,
            heading,
            pitch,
            shooter,
            target: target.map(|index| self.target(index)),
            damage,
            state,
            tracer: f4_gameplay::projectile::Tracer::Hidden,
            ..Shot::default()
        }
    }

    pub fn design(&self, record: &Record, has_explosion: bool) -> Design {
        self.design_numbered(record, has_explosion, 1)
    }

    /// What the record with this number says.
    pub fn design_numbered(&self, record: &Record, has_explosion: bool, number: u32) -> Design {
        let mut design = Design::new(Link::new(FormId(number)), record, &f4_forms::Forms::default());
        design.explosion = has_explosion.then(|| Charge {
            explosion: Link::new(FormId(2)),
            is_chain: false,
            throws: false,
            hurts: false,
        });
        design
    }

    /// The contacts for the crossings of a way.
    fn contacts(&self, way: [Vec3; 2], is_line: bool, contacts: &mut Vec<Contact>) {
        contacts.extend(stage::crossings(&self.walls, way).into_iter().map(|crossing| Contact {
            part_of_way: crossing.part,
            is_inside: is_line && crossing.is_inside,
            ..self.contact(crossing.wall, crossing.point)
        }));
    }

    /// The contact with a wall at a place.
    pub fn contact(&self, index: usize, point: Vec3) -> Contact {
        let wall = &self.walls[index];
        let struck = match wall.owner {
            Owner::World => Struck::World,
            Owner::Object(index) => Struck::Object(self.keys[index]),
            Owner::Person(index) => Struck::Person(Person {
                key: self.keys[index],
                is_dead: self.traits[index].is_dead,
                holds_shots: !self.traits[index].is_child,
                is_ghost: self.traits[index].is_ghost,
                carries_shooter: self.traits[index].carries_shooter,
                is_weapon: wall.is_weapon,
                limb: None,
                shield_bounce: wall.is_shield.then_some(self.shield_chance),
                ricochet: self.ricochet,
            }),
        };
        Contact {
            point,
            normal: wall.normal,
            part_of_way: 1.0,
            layer: wall.layer,
            body: Some(self.bodies[index]),
            piece: wall.piece,
            is_inside: false,
            is_trigger: wall.is_trigger,
            is_movable: wall.is_movable,
            material: (wall.material > 0).then(|| Material {
                kind: Link::<MaterialType>::new(FormId(3)),
                holds_arrows: wall.material == 2,
                result: self.of_weapon.map(|(result, _)| result).filter(|&result| result != OnHit::Undecided),
                mark_widths: self.of_weapon.map(|(_, widths)| widths),
            }),
            struck,
        }
    }
}

impl Surroundings for Around {
    fn sweep(&self, _projectile: &Projectile, way: [Vec3; 2], contacts: &mut Vec<Contact>) {
        self.contacts(way, false, contacts);
    }

    fn line(&self, _projectile: &Projectile, way: [Vec3; 2], contacts: &mut Vec<Contact>) {
        self.contacts(way, true, contacts);
    }

    fn aim_point(&self, projectile: &Projectile) -> Option<Vec3> {
        projectile.target.map(|target| self.place_of(self.index(target.key)))
    }

    fn muzzle(&self, _projectile: &Projectile) -> Option<Muzzle> {
        self.muzzle
    }

    fn loaded_area(&self) -> Option<[Vec3; 2]> {
        self.area
    }

    fn passersby(&self, _mine: &Projectile, meet: &mut dyn FnMut(&Passerby) -> bool) {
        let people = (0..self.references.len()).filter(|&index| self.is_person[index]);
        let _ = people
            .map(|index| {
                let traits = self.traits[index];
                let is_player = index + 1 == self.references.len();
                Passerby {
                    key: self.keys[index],
                    position: self.place_of(index),
                    is_ignored: !is_player && (traits.is_child || traits.is_ghost),
                    is_dead: traits.is_dead,
                    is_of_owner: traits.is_of_owner && !self.has_person_as_shooter,
                    is_friend: (traits.is_friend || traits.is_commanded) && self.has_person_as_shooter,
                    player_chance: is_player.then_some(self.player_chance),
                }
            })
            .any(|passerby| meet(&passerby));
    }

    fn is_clear(&self, _projectile: &Projectile, [_, place]: [Vec3; 2], _besides: Option<ReferenceKey>) -> bool {
        stage::is_clear(place)
    }

    /// Nobody in the test has a height, so that cones see only where they met somebody.
    fn heights(&self, reference: ReferenceKey) -> Option<[Vec3; 3]> {
        self.has_heights.then(|| [self.place_of(self.index(reference)); 3])
    }

    fn stance(&self, shooter: ReferenceKey) -> Option<Stance> {
        let index = self.index(shooter);
        let [pitch, _, heading]: [f32; 3] = get(self.references[index], at::ANGLE);
        Some(Stance { position: self.place_of(index), heading, pitch })
    }

    fn water_level(&self, _place: Vec3) -> Option<f32> {
        self.water
    }

    fn is_limb_off(&self, _impact: &Impact) -> bool {
        self.has_lost_limb
    }

    fn holder(&self, _impact: &Impact) -> Option<Transform> {
        self.holder
    }

    fn is_outside(&self) -> bool {
        self.is_outside
    }

    fn ground(&self, _projectile: &Projectile, place: Vec3, depth: f32) -> Option<Contact> {
        self.ground.map(|part| Contact {
            point: place - Vec3::Z * (depth * part),
            normal: Vec3::Z,
            part_of_way: part,
            layer: 1,
            body: None,
            piece: 0,
            is_inside: false,
            is_trigger: false,
            is_movable: false,
            material: None,
            struck: Struck::World,
        })
    }
}

/// What our events say, in the words and the order of the original.
pub fn seen_by_ours(around: &Around, events: &[Event]) -> Vec<Seen> {
    let mut seen = Vec::new();
    for event in events {
        let index = |key: Option<ReferenceKey>| key.map(|key| around.index(key));
        match event {
            Event::Hit(hit) => {
                let contact = &hit.impact.contact;
                let owner = index(contact.struck.key());
                if let (true, Some(owner)) = (hit.hurts, owner)
                    && around.is_person[owner]
                {
                    seen.push(Seen::Hurt { owner, distance: hit.distance });
                }
                if hit.shows {
                    seen.push(Seen::Shown { owner, point: contact.point, normal: contact.normal });
                }
                if let Some(direction) = hit.push {
                    seen.push(Seen::Pushed { point: contact.point, direction });
                }
            }
            Event::Triggered(key) => seen.push(Seen::Triggered { owner: around.index(*key) }),
            Event::Splashed { place, size } => seen.push(Seen::Splashed { point: *place, size: *size }),
            Event::Exploded(blast) => seen.push(Seen::Exploded {
                place: blast.place,
                scale: blast.scale,
                struck: index(blast.struck),
                cause: index(blast.cause),
            }),
            Event::Blinked => seen.push(Seen::Blinked),
            Event::Dropped(_) => seen.push(Seen::Dropped),
            Event::Stuck { .. } => seen.push(Seen::Stuck),
            Event::Impales(_) => seen.push(Seen::Impaled),
            Event::Thrown(throw) => {
                seen.push(Seen::Thrown { velocity: throw.velocity });
                if throw.spin != Vec3::ZERO {
                    seen.push(Seen::Spun { spin: throw.spin });
                }
            }
            Event::Damped { linear, angular } => {
                seen.push(Seen::Damped([linear, angular].map(|damping| damping.unwrap_or(-1.0))));
            }
            Event::HitsThrower => seen.push(Seen::Parted),
            Event::Noticed(_) => seen.push(Seen::Noticed),
            Event::Ended => seen.push(Seen::Ended),
            Event::RaisedDust(ground) => {
                seen.push(Seen::Shown { owner: None, point: ground.point, normal: ground.normal });
            }
            Event::Stretched(part) => seen.push(Seen::Stretched(*part)),
            Event::Sprayed { place, size } => seen.push(Seen::Sprayed { point: *place, size: *size }),
            Event::Pushed(push) => {
                seen.push(Seen::Thrown { velocity: push.direction * push.force });
                seen.push(Seen::Spun { spin: push.spin * push.force });
            }
            // Only ours says these in this way. Where they matter, a test looks at them itself.
            Event::PassedBy { .. }
            | Event::ShowedTrail
            | Event::Cast { .. }
            | Event::Started(_)
            | Event::Sounded
            | Event::Silenced
            | Event::Left(_)
            | Event::Poisoned { .. }
            | Event::Fixed => {}
        }
    }
    seen
}
