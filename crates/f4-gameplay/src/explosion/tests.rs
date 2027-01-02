//! Explosions in a room that is easy to work with by hand.

use f4_ai::perks::Place;
use f4_forms::{FormId, explosion::Throw, projectile::Projectile};
use slotmap::KeyData;

use super::*;

const PLAYER: u64 = 1;
const PERSON: u64 = 2;
const BOX: u64 = 3;

fn key(number: u64) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | number).into()
}

fn body(number: u64) -> BodyKey {
    KeyData::from_ffi(1 << 32 | number).into()
}

/// A room with somebody and a box, and the player far away.
struct Room {
    /// Whether there is a wall before everybody.
    has_wall: bool,
    touched: Vec<Touched>,
    /// Who was hurt, with the damage and the power.
    hurt: Vec<(ReferenceKey, f32, f32)>,
    people: Vec<Candidate>,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            has_wall: false,
            touched: vec![touched(PERSON, 50.0, true), touched(BOX, 150.0, false)],
            hurt: Vec::new(),
            people: Vec::new(),
        }
    }
}

/// A body that is so far away along the x axis.
fn touched(number: u64, distance: f32, is_person: bool) -> Touched {
    let thing = if is_person { Thing::Person(key(number)) } else { Thing::Object(key(number)) };
    Touched {
        place: Vec3::X * distance,
        normal: Vec3::NEG_X,
        body: body(number),
        layer: if is_person { layer::LIMBS } else { 4 },
        is_trigger: false,
        is_movable: true,
        is_ground: false,
        size: 10.0,
        thing,
    }
}

impl Surroundings for Room {
    fn ask_player_perks(&mut self, _: Place, number: f32) -> f32 {
        number
    }

    fn vats_camera(&self) -> Option<Vec3> {
        None
    }

    fn player(&self) -> (ReferenceKey, Vec3) {
        (key(PLAYER), Vec3::X * 5_000.0)
    }

    fn model(&mut self, _: &Explosion) -> Model {
        Model::Ready { blast_radius: None, seconds: None, reaches_at: 0.0 }
    }

    fn play(&mut self, _: &Explosion, _: Link<Any>) -> bool {
        true
    }

    fn seconds_of_sounds(&self, _: &Explosion) -> Option<f32> {
        Some(0.0)
    }

    fn sounds_under_water(&self) -> [Option<Link<Any>>; 2] {
        [None; 2]
    }

    fn water_level(&self, _: Vec3) -> Option<f32> {
        None
    }

    fn water_objects(&self, _: Vec3) -> Vec<Vec3> {
        Vec::new()
    }

    fn touch(&mut self, _: Vec3, radius: f32) -> Vec<Touched> {
        self.touched.iter().copied().filter(|touched| touched.place.x < radius).collect()
    }

    fn touch_limbs(&mut self, _: ReferenceKey, _: Vec3, _: f32) -> Vec<TouchedLimb> {
        let limb = |limb: u8, condition: u32, distance: f32| TouchedLimb {
            layer: layer::LIMBS,
            is_off: false,
            limb: Some(limb),
            condition: Some(Link::new(FormId(condition))),
            distance,
        };
        // Both legs have one condition here.
        vec![limb(1, 0x10, 60.0), limb(2, 0x11, 55.0), limb(3, 0x12, 50.0), limb(4, 0x12, 45.0)]
    }

    fn is_spared(&self, _: ReferenceKey, _: Option<ReferenceKey>) -> bool {
        false
    }

    fn is_gone(&self, _: ReferenceKey) -> bool {
        false
    }

    fn place(&self, _: ReferenceKey) -> Vec3 {
        Vec3::ZERO
    }

    fn middle(&self, _: ReferenceKey) -> Option<Vec3> {
        Some(Vec3::X * 100.0)
    }

    fn on_way(&self, _: [Vec3; 2], _: ReferenceKey) -> Vec<(f32, Option<ReferenceKey>)> {
        if self.has_wall { vec![(0.5, None)] } else { Vec::new() }
    }

    fn person(&self, _: ReferenceKey) -> Person {
        Person { health: 100.0, full_health: 100.0, ..Person::default() }
    }

    fn is_breakable(&self, _: ReferenceKey) -> bool {
        true
    }

    fn hurt(&mut self, _: &Explosion, who: ReferenceKey, blast: &hit::Blast<'static>) -> f32 {
        self.hurt.push((who, blast.damage, blast.power));
        blast.damage * blast.power
    }

    fn movable(&self, body: BodyKey) -> Option<Movable> {
        let touched = self.touched.iter().find(|touched| touched.body == body)?;
        Some(Movable { middle: touched.place, mass: 10.0 })
    }

    fn look(&self, _: Vec3, _: Vec3, _: f32) -> Vec<Seen> {
        Vec::new()
    }

    fn skill(&self, _: Owner, _: Origin) -> Option<f32> {
        None
    }

    fn people_near(&self, _: Vec3, _: f32, _: Owner) -> Vec<Candidate> {
        self.people.clone()
    }

    fn is_open(&self, _: Vec3, _: ReferenceKey) -> bool {
        true
    }

    fn stands(&self, _: ReferenceKey) -> Option<(Vec3, f32)> {
        Some((Vec3::ZERO, 100.0))
    }

    fn aim(&self, _: Link<Projectile>, _: Vec3, _: ReferenceKey) -> [f32; 2] {
        [0.0; 2]
    }
}

/// An explosion that hurts by 80 up to 100 units away, and then less up to 200.
fn design(flags: u32) -> Design {
    Design {
        flags,
        force: 10.0,
        damage: 80.0,
        inner_radius: 100.0,
        outer_radius: 200.0,
        ..Design::new(Link::new(FormId(1)), &Record::default())
    }
}

fn owner() -> Owner {
    Owner { key: key(9), is_person: true, is_player: false }
}

/// What an explosion with a known owner does in some frames of a tenth of a second.
fn explode(design: Design, room: &mut Room, frames: u32) -> Vec<Event> {
    let (forms, rules, random) = (Forms::default(), Rules::default(), &mut Random::new(1));
    let mut explosions = Explosions::default();
    let mut events = Vec::new();
    let spawn = Spawn { owner: Some(owner()), ..Spawn::default() };
    let mut moment =
        Moment { seconds: 0.0, forms: &forms, rules: &rules, surroundings: room, random, events: &mut events };
    explosions.explode(design, &spawn, &mut moment);
    for _ in 0..frames {
        let mut frame = Frame { seconds: 0.1, forms: &forms, rules: &rules, random: &mut *random };
        explosions.update(&mut frame, room, |_, _, event| events.push(event));
    }
    events
}

#[test]
fn the_near_ones_are_hurt_most() {
    let mut room = Room::default();
    let events = explode(design(0), &mut room, 1);
    assert_eq!(room.hurt, [(key(PERSON), 80.0, 1.0)]);
    // Half the way to the end, a quarter of the power is gone.
    assert!(events.contains(&Event::Damaged { what: key(BOX), damage: 60.0 }), "{events:?}");
}

#[test]
fn walls_protect_from_most_explosions() {
    for (flags, is_hurt) in [(0, false), (Record::THROUGH_WALLS, true)] {
        let mut room = Room { has_wall: true, ..Room::default() };
        explode(design(flags), &mut room, 1);
        assert_eq!(!room.hurt.is_empty(), is_hurt, "{flags:#x}");
    }
}

#[test]
fn things_are_pushed_one_frame_later() {
    let pushes = |frames| {
        let events = explode(design(0), &mut Room::default(), frames);
        events.into_iter().filter(|event| matches!(event, Event::Pushed(_))).collect::<Vec<_>>()
    };
    assert!(pushes(1).is_empty());
    let pushes = pushes(5);
    let [Event::Pushed(person), Event::Pushed(thing)] = pushes[..] else { panic!("{pushes:?}") };
    // 150 for everything, times the force. Limbs have a fifth of it and go up as well.
    assert!(thing.impulse.distance(Vec3::X * 1_500.0) < 0.01, "{thing:?}");
    assert!(person.impulse.distance(Vec3::new(300.0, 0.0, 150.0)) < 0.01, "{person:?}");
}

#[test]
fn the_two_nearest_limbs_are_damaged() {
    let (forms, rules, random) = (Forms::default(), Rules::default(), &mut Random::new(1));
    let (mut room, mut events) = (Room::default(), Vec::new());
    let mut moment =
        Moment { seconds: 0.1, forms: &forms, rules: &rules, surroundings: &mut room, random, events: &mut events };
    let (mut explosion, _) = Explosion::new(design(0), &Spawn::default(), &mut moment);
    explosion.update(&mut moment);
    let limbs: Vec<_> = explosion.limbs_of(key(PERSON)).unwrap().iter().map(|limb| limb.limb).collect();
    assert_eq!(limbs, [4, 2]);
}

#[test]
fn explosions_end_with_their_model() {
    // The usual 3 seconds have 30 frames.
    let ends = |frames| explode(design(0), &mut Room::default(), frames).contains(&Event::Ended);
    assert!(!ends(29));
    assert!(ends(33));
}

#[test]
fn what_it_throws_stays_in_its_cone() {
    let (forms, rules, random) = (Forms::default(), Rules::default(), &mut Random::new(3));
    let throw = Throw { direction: [0.0, 1.0, 0.0], spread: 10.0, count: 50 };
    let design = Design { projectile: Some(Link::new(FormId(5))), throw, ..design(0) };
    let mut moment = Moment {
        seconds: 0.1,
        forms: &forms,
        rules: &rules,
        surroundings: &mut Room::default(),
        random,
        events: &mut Vec::new(),
    };
    let (_, thrown) = Explosion::new(design, &Spawn::default(), &mut moment);
    assert_eq!(thrown.len(), 50);
    for thrown in thrown {
        let forward = thrown.heading.cos() * thrown.pitch.cos();
        assert!(forward >= 9.99_f32.to_radians().cos() - 1e-3, "{thrown:?}");
    }
}

#[test]
fn chains_go_to_nobody_twice() {
    let person = |number: u64, distance: f32| Candidate {
        key: key(number),
        place: Vec3::X * distance,
        height: 100.0,
        is_out: false,
        is_with_player: false,
        is_enemy: true,
    };
    let mut room = Room { people: vec![person(5, 30.0), person(4, 10.0), person(6, 20.0)], ..Room::default() };
    let design = Design { projectile: Some(Link::new(FormId(5))), ..design(Record::CHAIN) };
    let events = explode(design, &mut room, 6);
    let sent = events.iter().filter_map(|event| match event {
        Event::Sent(sent) => Some(sent.to),
        _ => None,
    });
    assert_eq!(sent.collect::<Vec<_>>(), [key(4), key(6), key(5)]);
    assert_eq!(events.last(), Some(&Event::Ended));
}

#[test]
fn what_is_left_behind_fades_and_goes() {
    let mut explosions = Explosions::default();
    explosions.let_fade(key(7), 0.15);
    let mut steps = Vec::new();
    for look in [Fade::Shown, Fade::Shown, Fade::Shown, Fade::Invisible] {
        explosions.fade(0.1, |_| look, |_, step| steps.push(step));
    }
    assert_eq!(steps, [FadeStep::Begin, FadeStep::Remove]);
    assert!(explosions.fading().is_empty());
}

#[test]
fn saves_have_what_fades() {
    let mut explosions = Explosions::default();
    explosions.let_fade(key(7), 1.5);
    explosions.let_fade(key(8), 2.5);
    let saved = explosions.to_save(|key| FormId(if key == self::key(7) { 70 } else { 80 }));
    let mut others = Explosions::default();
    others.restore(&saved, |id| (id == FormId(80)).then(|| key(8)));
    assert_eq!(others.fading(), [Fading { object: key(8), seconds: 2.5 }]);
}
