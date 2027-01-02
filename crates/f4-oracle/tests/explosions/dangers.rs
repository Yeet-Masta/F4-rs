//! The owner's hazards in a made-up room, over many frames, in ours and in the game, and what saves have of them.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::plugin::Header;
use f4_forms::{
    Any, FormId, Forms, Link,
    explosion::Hazard as Record,
    load_order::{Plugin, Slot},
};
use f4_gameplay::hazard::{
    Cast, DualCast, Event, FromSpell, Hazard, HazardKey, Hazards, Presence, Rules, Spawn, State, Surroundings,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Address, Changes, blasting,
    blasting::{TO_GAME, at, vector, write_vector},
    call,
    impacts::Both,
    mixed, one_of,
    people::{self, key},
    read,
    room::{self, PEOPLE, PLAYER, address_of, id, number_of, object},
    rounds, write, zeros,
};

/// Where a hazard has its fields.
mod field {
    pub const OWNER: usize = 0x118;
    pub const AGE: usize = 0x11c;
    pub const LIFETIME: usize = 0x120;
    pub const TIMER: usize = 0x124;
    pub const RADIUS: usize = 0x128;
    pub const MAGNITUDE: usize = 0x12c;
    pub const RECORD: usize = 0x130;
    pub const LIGHT: usize = 0x138;
    pub const STATE: usize = 0x148;
}

const FIRST_HAZARD: u32 = 1_000;
/// How strong the light of a hazard is.
const LIGHT: f32 = 0.7;
const NO_ONE: u32 = 0;

/// What the game asks about the room, and what it did.
#[derive(Default)]
struct Scene {
    seed: u32,
    frame: u32,
    now: f32,
    places: HashMap<u32, Vec3>,
    /// The game's hazards, by number.
    hazards: HashMap<u32, Address>,
    /// What the game's other thread has to do.
    queue: Vec<(bool, Address)>,
    log: Vec<(u32, Event)>,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
    static STOPPING: Cell<u32> = const { Cell::new(0) };
}

fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(action)
}

impl Scene {
    fn is(&self, question: u32, who: u32, one_in: u32) -> bool {
        mixed(&[self.seed, question, who]).is_multiple_of(one_in)
    }

    /// How a hazard is there. It changes now and then.
    fn presence(&self, number: u32) -> Presence {
        let since = self.frame / 16;
        Presence {
            is_loading: self.is(1, number * 10 + since.min(1), 5),
            has_model: !self.is(2, number, 9),
            is_cell_loaded: !self.is(3, since, 7),
            is_cell_ready: !self.is(4, since, 7),
        }
    }

    fn stops_slowly(&self, number: u32) -> bool {
        self.is(5, number, 2)
    }

    fn ground(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let part = mixed(&[self.seed, from.x.to_bits()]) % 1_000;
        (part > 300).then(|| from.lerp(to, part as f32 / 1_000.0))
    }

    fn is_enemy(&self, who: u32, owner: u32) -> bool {
        !self.is(6, who * 100 + owner, 4)
    }

    fn goes_on(&self, spell: u32) -> bool {
        self.is(7, spell, 2)
    }

    fn is_target(&self, who: u32, spell: u32) -> bool {
        self.is(8, who * 1_000 + spell % 1_000, 3)
    }

    fn event(&mut self, hazard: u32, event: Event) {
        self.log.push((hazard, event));
    }
}

/// Ours asks here. Its hazards have the numbers of those of the game.
struct Ours<'a> {
    numbers: &'a HashMap<HazardKey, u32>,
}

impl Surroundings for Ours<'_> {
    fn presence(&mut self, key: HazardKey, _: &Hazard) -> Presence {
        scene(|scene| scene.presence(self.numbers[&key]))
    }

    fn stops_slowly(&mut self, key: HazardKey, _: &Hazard) -> bool {
        scene(|scene| scene.stops_slowly(self.numbers[&key]))
    }

    fn ground(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        scene(|scene| scene.ground(from, to))
    }

    fn people(&self) -> Vec<(ReferenceKey, Vec3)> {
        scene(|scene| PEOPLE.skip(1).map(|who| (key(who), scene.places[&who])).collect())
    }

    fn player(&self) -> Option<(ReferenceKey, Vec3)> {
        scene(|scene| Some((key(PLAYER), scene.places[&PLAYER])))
    }

    fn is_enemy(&self, who: ReferenceKey, owner: ReferenceKey) -> bool {
        scene(|scene| scene.is_enemy(number_of(who), number_of(owner)))
    }

    fn is_affected(&self, who: ReferenceKey, spell: Link<Any>) -> bool {
        scene(|scene| !scene.goes_on(spell.id.0) && scene.is_target(number_of(who), spell.id.0))
    }
}

/// The functions that answer the game.
mod answers {
    use super::*;

    /// The concentration of a spell, which has to go on for its effect.
    const GOES_ON: u32 = 2;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn yes() -> bool {
        true
    }

    /// Stands in for a cast to another class of the same object.
    pub extern "win64" fn this(object: Address) -> Address {
        object
    }

    pub extern "win64" fn now() -> f32 {
        scene(|scene| scene.now)
    }

    pub extern "win64" fn room_for(size: usize) -> Address {
        zeros(size)
    }

    pub extern "win64" fn number(place: Address, hazard: Address) -> Address {
        if id(hazard) == 0 && hazard != 0 {
            let number = scene(|scene| {
                let number = FIRST_HAZARD + scene.hazards.len() as u32;
                scene.hazards.insert(number, hazard);
                number
            });
            write(hazard, at::ID, number);
            write(hazard, at::COUNT, 0x200_u32);
        }
        write(place, 0, id(hazard));
        place
    }

    pub extern "win64" fn hazard_of(handle: &u32, place: &mut Address) -> Address {
        *place = scene(|scene| scene.hazards.get(handle).copied().unwrap_or(0));
        if *place != 0 {
            write(*place, at::COUNT, read::<u32>(*place, at::COUNT) + 1);
        }
        *place
    }

    pub extern "win64" fn person_of(handle: &u32, place: &mut Address) -> Address {
        *place = address_of(*handle);
        if *place != 0 {
            write(*place, at::COUNT, read::<u32>(*place, at::COUNT) + 1);
        }
        *place
    }

    /// The model, and what it is loaded from.
    pub extern "win64" fn model(hazard: Address) -> Address {
        thread_local!(static MODEL: Address = object(0x200, &[]));
        let presence = scene(|scene| scene.presence(id(hazard)));
        if presence.has_model && !presence.is_loading { MODEL.with(|&model| model) } else { 0 }
    }

    pub extern "win64" fn is_cell_loaded() -> bool {
        scene(|scene| scene.presence(0).is_cell_loaded)
    }

    pub extern "win64" fn queue_appearing(_: Address, hazard: Address) {
        scene(|scene| scene.queue.push((false, hazard)));
    }

    pub extern "win64" fn queue_end(_: Address, hazard: Address) {
        scene(|scene| scene.queue.push((true, hazard)));
    }

    /// Lets the game update the light at once, and notes what that does.
    pub extern "win64" fn update_light(_: Address, hazard: Address, seconds: f32) {
        const UPDATE: usize = 0x1_40fb_bf90;
        let light: Address = read(hazard, field::LIGHT);
        // SAFETY: the game is where it was built for, as it calls this.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address, f32)>(UPDATE)(hazard, seconds) };
        if light != 0 && read::<u32>(hazard, field::STATE) & 1 != 0 {
            scene(|scene| scene.event(id(hazard), Event::Faded(seconds)));
        }
    }

    pub extern "win64" fn flicker(_: Address, _: Address, hazard: Address, seconds: f32) {
        scene(|scene| scene.event(id(hazard), Event::Flickered(seconds)));
    }

    pub extern "win64" fn queue_darkness(_: Address, hazard: Address) {
        const DETACH: usize = 0x1_40fb_c000;
        // SAFETY: the game is where it was built for, as it calls this.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address)>(DETACH)(hazard) };
    }

    pub extern "win64" fn queue_light(_: Address, hazard: Address) {
        const ATTACH: usize = 0x1_40fb_bef0;
        // SAFETY: the game is where it was built for, as it calls this.
        unsafe { std::mem::transmute::<usize, extern "win64" fn(Address)>(ATTACH)(hazard) };
    }

    pub extern "win64" fn light(light: Address, hazard: Address) -> Address {
        scene(|scene| scene.event(id(hazard), Event::Lit(Link::new(FormId(id(light))))));
        let made = object(0x200, &[]);
        write(made, 8, 1_000_u32);
        write(made, 0x144, LIGHT);
        made
    }

    pub extern "win64" fn attach(_: Address, hazard: Address) {
        scene(|scene| scene.event(id(hazard), Event::Appeared(vector(hazard, at::PLACE))));
    }

    /// Notes that a sound stops, but for the one before each new one.
    pub extern "win64" fn silence(_: Address) -> bool {
        let hazard = STOPPING.get();
        if hazard != 0 {
            scene(|scene| scene.event(hazard, Event::Silenced));
        }
        true
    }

    pub extern "win64" fn sound(_: Address, handle: Address, sound: Address) -> bool {
        const HANDLE: usize = 0x140;
        const NUMBER: usize = 0x20;
        let event = Event::Sounded(Link::new(FormId(id(sound - NUMBER))));
        scene(|scene| scene.event(id(handle - HANDLE), event));
        true
    }

    pub extern "win64" fn distance() -> f32 {
        10.0
    }

    /// Whether the model of a hazard knows how to stop.
    pub extern "win64" fn stop_animation(_: Address) -> bool {
        scene(|scene| scene.stops_slowly(STOPPING.get()))
    }

    pub extern "win64" fn take_away(hazard: Address, _: bool) {
        write(hazard, at::FLAGS, read::<u32>(hazard, at::FLAGS) | 1 << 5);
        scene(|scene| scene.event(id(hazard), Event::Ended));
    }

    thread_local!(static LINE: Cell<[Vec3; 2]> = const { Cell::new([Vec3::ZERO; 2]) });

    pub extern "win64" fn line(pick: Address, _: u32, from: Address, to: Address) -> Address {
        write(pick, 0, [0_u128; 14]);
        LINE.set([from, to].map(|place| vector(place, 0)));
        pick
    }

    pub extern "win64" fn look(_: Address, pick: Address) -> Address {
        let [from, to] = LINE.get();
        if let Some(ground) = scene(|scene| scene.ground(from, to)) {
            let in_game: f32 = read(TO_GAME, 0);
            write_vector(pick, 0x60, ground / in_game);
            write(pick, 0xbc, 1_u32);
        }
        0
    }

    pub extern "win64" fn is_enemy(who: Address, owner: Address) -> bool {
        scene(|scene| scene.is_enemy(id(who), id(owner)))
    }

    pub extern "win64" fn casting(spell: Address) -> u32 {
        if scene(|scene| scene.goes_on(id(spell))) { GOES_ON } else { 1 }
    }

    /// The part of somebody that magic works on.
    pub extern "win64" fn is_target(part: Address, spell: Address) -> bool {
        scene(|scene| scene.is_target(id(part - 0x110), id(spell)))
    }

    /// What somebody casts with has their number.
    pub extern "win64" fn caster(who: Address) -> Address {
        let caster = object(0x40, &[(0x10, cast_by as *const c_void)]);
        write(caster, at::ID, id(who));
        caster
    }

    extern "win64" fn cast_by(
        caster: Address,
        spell: Address,
        _: u32,
        who: Address,
        part: f32,
        _: bool,
        magnitude: f32,
    ) {
        note_cast(Some(key(id(caster))), spell, who, part, magnitude);
    }

    pub extern "win64" fn cast(_: Address, spell: Address, _: u32, who: Address, part: f32, _: bool, magnitude: f32) {
        note_cast(None, spell, who, part, magnitude);
    }

    fn note_cast(caster: Option<ReferenceKey>, spell: Address, who: Address, effectiveness: f32, magnitude: f32) {
        let spell = Link::new(FormId(id(spell)));
        let cast = Cast { spell, who: key(id(who)), caster, effectiveness, magnitude };
        // The game does not say which hazard it is.
        scene(|scene| scene.event(NO_ONE, Event::Cast(cast)));
    }

    pub extern "win64" fn longest_duration(spell: Address) -> i32 {
        read(spell, 0x30)
    }

    pub extern "win64" fn largest_area(spell: Address) -> i32 {
        read(spell, 0x34)
    }

    /// Writes the number of a form into a save, here as a whole number.
    pub extern "win64" fn save_number(buffer: Address, form: Address) {
        let (data, position): (Address, u32) = (read(buffer, 8), read(buffer, 0x14));
        write(data, position as usize, id(form));
        write(buffer, 0x14, position + 4);
    }
}

/// What only hazards ask.
fn prepare(game: &mut Game, changes: &mut Changes) {
    /// What casts without somebody, and the functions of a hazard.
    const NOBODYS_CASTER: Address = 0x1_42c5_2b88;
    // SAFETY: each has as many arguments as it looks at, in the places of the original's.
    unsafe {
        changes.replace(
            game,
            &[
                (0x1_40f0_93c0, answers::now as *const c_void),
                (0x1_4012_5080, answers::room_for as *const c_void),
                (0x1_4047_f710, answers::nothing as *const c_void), // who is to blame, apart from the owner
                (0x1_40c5_ee30, answers::number as *const c_void),
                (0x1_4000_a8a0, answers::number as *const c_void),
                (0x1_4002_3740, answers::person_of as *const c_void),
                (0x1_4002_3870, answers::person_of as *const c_void),
                (0x1_40c5_f0e0, answers::hazard_of as *const c_void),
                (0x1_400f_73a0, answers::is_cell_loaded as *const c_void),
                (0x1_40d5_ca80, answers::queue_appearing as *const c_void),
                (0x1_40d5_c990, answers::queue_end as *const c_void),
                (0x1_40d5_cc60, answers::update_light as *const c_void),
                (0x1_40d5_cb70, answers::queue_light as *const c_void),
                (0x1_40d5_cd70, answers::queue_darkness as *const c_void),
                (0x1_4032_16b0, answers::flicker as *const c_void),
                (0x1_4032_0a60, answers::light as *const c_void),
                (0x1_4280_fd90, answers::nothing as *const c_void), // takes the light out of the scene
                (0x1_400f_aac0, answers::attach as *const c_void),
                (0x1_41ac_8110, answers::silence as *const c_void),
                (0x1_41ac_9a70, answers::nothing as *const c_void), // all sounds
                (0x1_41ac_cf10, answers::distance as *const c_void),
                (0x1_41ac_a5d0, answers::sound as *const c_void),
                (0x1_41ac_8720, answers::nothing as *const c_void),
                (0x1_41ac_8040, answers::nothing as *const c_void),
                (0x1_4010_5f20, answers::line as *const c_void),
                (0x1_400f_be70, answers::look as *const c_void),
                (0x1_40d9_1080, answers::is_enemy as *const c_void),
                (0x1_40c6_b9b0, answers::is_target as *const c_void),
                (0x1_40c7_7350, answers::nothing as *const c_void), // the end of what casts for nobody
                (0x1_4015_3cc0, answers::nothing as *const c_void), // whether the game made it, to delete it
                (0x1_4011_b060, answers::yes as *const c_void),     // whether it made it, to end it
                (0x1_4007_91e0, answers::longest_duration as *const c_void),
                (0x1_4007_9270, answers::largest_area as *const c_void),
                (0x1_403e_f430, answers::nothing as *const c_void), // what saves have of every reference
                (0x1_40d0_9aa0, answers::save_number as *const c_void),
            ],
        );
    }
    changes.set(NOBODYS_CASTER + 0x10, (answers::cast as *const c_void).expose_provenance());
}

/// Everything that stays the same in all rooms.
struct Theater {
    both: &'static Both,
    things: Vec<(u32, Address)>,
    cell: Address,
    _changes: Changes,
}

impl Theater {
    fn new(game: &mut Game) -> Self {
        const LISTS: Address = 0x1_458c_ee98;
        let both = Both::get(game);
        let (stage, mut changes) = blasting::prepare(game);
        prepare(game, &mut changes);
        let things = blasting::things();
        people::set_player(game, things[0].1);
        // SAFETY: a number of the game.
        unsafe { *game.global(people::PLAYER_HANDLE) = PLAYER };
        let lists = zeros(0x80);
        let list = zeros(0x40);
        for (index, who) in PEOPLE.skip(1).enumerate() {
            write(list, index * 4, who);
        }
        write(lists, 0x40, list);
        write(lists, 0x50, PEOPLE.skip(1).count() as u32);
        changes.set(LISTS, lists);
        for &(number, thing) in things.iter().filter(|(number, _)| PEOPLE.contains(number)) {
            let functions: Address = read(thing, 0);
            write(functions, 0x3e0, answers::caster as *const c_void);
            assert_eq!(id(thing), number);
        }
        Self { both, things, cell: stage.cell, _changes: changes }
    }

    fn forms(&self) -> &'static Forms {
        &self.both.ours
    }
}

/// Chance for the situations.
struct Dice(Random);

impl Dice {
    fn is(&mut self, one_in: u32) -> bool {
        self.0.below(one_in) == 0
    }

    fn of<T: Copy>(&mut self, things: &[T]) -> T {
        one_of(self.0.number(), things)
    }

    fn vector(&mut self, most: f32) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.0.between(-most, most)))
    }
}

/// The record of a hazard as the game has it.
fn write_record(record: &Record, number: FormId) -> Address {
    let form = object(0x200, &[]);
    for part in [0x58, 0x60, 0x68, 0x70, 0x78, 0x80] {
        write(form, part, read::<Address>(object(8, &[]), 0));
    }
    write(form, at::ID, number.0);
    let data = call_data(form);
    let link = |place: usize, id: Option<FormId>| {
        let thing = id.map_or(0, |id| {
            let thing = object(0x200, &[(0x348, answers::casting as *const c_void)]);
            write(thing, at::ID, id.0);
            thing
        });
        write(data, place, thing);
    };
    write(data, 0, record.limit);
    write(data, 0x4, [record.radius, record.lifetime, record.image_radius, record.interval]);
    write(data, 0x14, record.flags);
    link(0x18, record.spell.map(|link| link.id));
    link(0x20, record.light.map(|link| link.id));
    link(0x30, record.sound.map(|link| link.id));
    write(data, 0x38, [record.full_radius, record.taper_weight, record.taper_curve]);
    form
}

/// The forms of a plugin with these hazards.
fn forms_of(hazards: &[(FormId, Record)]) -> Forms {
    let bytes = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
        const VERSION: u32 = 131;
        [&tag[..], &bytes(&[data.len() as u32, 0, id, 0, VERSION]), data].concat()
    };
    let hazards = hazards.iter().map(|(id, hazard)| {
        let link = |id: Option<FormId>| id.map_or(0, |id| id.0);
        let numbers = bytes(&[
            hazard.limit,
            hazard.radius.to_bits(),
            hazard.lifetime.to_bits(),
            hazard.image_radius.to_bits(),
            hazard.interval.to_bits(),
            hazard.flags,
            link(hazard.spell.map(|link| link.id)),
            link(hazard.light.map(|link| link.id)),
            link(hazard.impacts.map(|link| link.id)),
            link(hazard.sound.map(|link| link.id)),
            hazard.full_radius.to_bits(),
            hazard.taper_weight.to_bits(),
            hazard.taper_curve.to_bits(),
        ]);
        record(b"HAZD", id.0, &[&b"DNAM"[..], &(numbers.len() as u16).to_le_bytes(), &numbers].concat())
    });
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(b"TES4", 0, &[]), hazards.collect::<Vec<_>>().concat()].concat(), None).unwrap();
    forms
}

/// Where a record of a hazard has its numbers.
fn call_data(form: Address) -> Address {
    form + 0xc0
}

/// A show in one room.
struct Show<'a> {
    theater: &'a Theater,
    game: &'a Game,
    rules: Rules,
    forms: Forms,
    records: HashMap<FormId, Address>,
    ours: Hazards,
    numbers: HashMap<HazardKey, u32>,
    manager: Address,
    /// How much is left of the light of each of ours.
    lights: HashMap<u32, f32>,
}

/// Where the game has all hazards, and when it made the last one.
const MANAGER: Address = 0x1_45a6_bd90;
const LAST_SPAWN: Address = 0x1_45ad_6db0;

impl<'a> Show<'a> {
    fn new(theater: &'a Theater, game: &'a Game, dice: &mut Dice) -> Self {
        let seed = dice.0.number();
        let mut places: HashMap<u32, Vec3> = PEOPLE.map(|who| (who, dice.vector(400.0))).collect();
        places.insert(NO_ONE, Vec3::ZERO);
        room::ROOM.set(room::Room { addresses: theater.things.iter().copied().collect(), ..room::Room::default() });
        for who in PEOPLE {
            write_vector(address_of(who), at::PLACE, places[&who]);
        }
        SCENE.set(Scene { seed, places, ..Scene::default() });
        let manager = zeros(0x40);
        write(MANAGER, 0, manager);
        write(LAST_SPAWN, 0, 0.0_f32);
        // A few kinds in each room, some with other numbers than the owner's.
        let all: Vec<_> = theater.forms().hazards.iter().collect();
        let records = [(); 4].map(|()| {
            let form = dice.of(&all);
            let mut record = form.data.clone();
            if dice.is(2) {
                record.flags ^= dice.0.number() & 0x3f;
                record.limit = dice.0.below(4);
                record.lifetime = dice.of(&[0.0, 0.3, 2.0, 5.0]);
            }
            if dice.is(2) {
                let sound = dice.of(&[None, Some(0x801)]);
                let light = dice.of(&[None, Some(0x802)]);
                record.sound = sound.map(|sound| Link::new(FormId(sound)));
                record.light = light.map(|light| Link::new(FormId(light)));
            }
            if dice.is(2) {
                record.radius = dice.of(&[0.0, 5.0, 20.0, 40.0]);
                record.full_radius = dice.of(&[0.0, 2.0, 30.0]);
                record.taper_weight = dice.0.between(0.0, 2.0);
                record.taper_curve = dice.of(&[-1.0, 0.0, 0.5, 1.0, 2.0]);
            }
            (form.id, record)
        });
        let forms = forms_of(&records);
        let records = forms.hazards.iter().map(|form| (form.id, write_record(&form.data, form.id))).collect();
        let rules = game.settings(if dice.is(4) { 0 } else { dice.0.number() });
        Self {
            theater,
            game,
            rules,
            forms,
            records,
            ours: Hazards::default(),
            numbers: HashMap::new(),
            manager,
            lights: HashMap::new(),
        }
    }

    /// Lets both begin one.
    fn begin(&mut self, dice: &mut Dice) {
        let ids: Vec<_> = self.forms.hazards.iter().map(|form| form.id).collect();
        let owner = match dice.0.below(4) {
            0 => None,
            1 => Some(1 + dice.0.below(6)),
            _ => Some(PLAYER),
        };
        let mut spawn = Spawn {
            normal: if dice.is(3) { Vec3::ZERO } else { f4_core::maths::direction(dice.vector(1.0)) },
            forward: if dice.is(3) { Vec3::ZERO } else { dice.vector(1.0) },
            owner: owner.map(key),
            duration: dice.of(&[0.0, 0.0, 1.0, 4.0]),
            radius: dice.of(&[0.0, 0.0, 10.0, 30.0]),
            magnitude: dice.of(&[0.0, 5.0]),
            is_needed: dice.is(4),
            is_permanent: dice.is(8),
            ignores_others: dice.is(4),
            ..Spawn::new(Link::new(dice.of(&ids)), dice.vector(300.0))
        };
        let cause = owner.map_or(0, |owner| {
            let cause = zeros(0x20);
            write(cause, 0, owner);
            cause
        });
        let data = zeros(0x60);
        write(data, 0, self.records[&spawn.hazard.id]);
        write(data, 0x8, self.theater.cell);
        write(data, 0x10, spawn.place.to_array());
        write(data, 0x1c, spawn.normal.to_array());
        write(data, 0x28, spawn.forward.to_array());
        write(data, 0x38, cause);
        write(data, 0x40, [spawn.duration, spawn.radius, spawn.magnitude]);
        write(data, 0x4c, [spawn.is_needed, spawn.is_permanent, spawn.ignores_others]);
        if dice.is(3) {
            self.inherit(&mut spawn, data, dice);
        }
        let hazard = call!(self.game, 0x1_40fb_b520, fn(Address) -> Address, data);
        let now = scene(|scene| scene.now);
        let ours = self.ours.spawn(&spawn, now, Some(key(PLAYER)), &self.forms, &self.rules);
        assert_eq!(ours.is_some(), hazard != 0, "{spawn:?}");
        let Some(key) = ours else { return };
        give_functions(hazard);
        self.numbers.insert(key, id(hazard));
        let rotation =
            f4_core::maths::rotation::from_angles(f4_core::maths::AngleOrder::Xyz, vector(hazard, at::ANGLES));
        let ours = self.ours.get(key).unwrap().rotation;
        let is_same = (0..3).all(|axis| ours.col(axis).distance(rotation.col(axis)) < 2.0e-3);
        assert!(is_same, "{ours:?} here, {rotation:?} in the game, {spawn:?}");
    }

    /// Lets a hazard take over what its spell has.
    fn inherit(&self, spawn: &mut Spawn, data: Address, dice: &mut Dice) {
        const IS_STRONGER: u32 = 1 << 21;
        const IS_LONGER: u32 = 1 << 22;
        let from = FromSpell {
            longest_duration: dice.0.below(6),
            largest_area: dice.0.below(40),
            dual_casting: dice.is(2).then(|| DualCast {
                factor: dice.of(&[1.5, 2.2]),
                is_longer: dice.is(2),
                is_stronger: dice.is(2),
            }),
        };
        let (spell, effect) = (zeros(0x40), zeros(0x200));
        write(spell, 0x30, [from.longest_duration, from.largest_area]);
        let both_hands = from.dual_casting;
        let flag = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
        let flags = both_hands.map_or(0, |cast| flag(cast.is_longer, IS_LONGER) | flag(cast.is_stronger, IS_STRONGER));
        write(effect, EFFECT_FLAGS, flags);
        spawn.inherit(&from, &self.forms);
        call!(
            self.game,
            0x1_40fb_aa60,
            fn(Address, Address, Address, bool, f32),
            data,
            spell,
            effect,
            both_hands.is_some(),
            both_hands.map_or(0.0, |cast| cast.factor)
        );
    }

    /// Lets a frame pass in both.
    fn frame(&mut self, seconds: f32) -> Vec<(u32, Event)> {
        let ready = scene(|scene| {
            scene.now += seconds;
            scene.presence(0).is_cell_ready
        });
        write(self.theater.cell, 0x44, if ready { 8_u8 } else { 5 });
        self.write_presences();
        call!(self.game, 0x1_40fb_ade0, fn(Address, f32), self.manager, seconds);
        while let Some((ends, hazard)) = scene(|scene| (!scene.queue.is_empty()).then(|| scene.queue.remove(0))) {
            STOPPING.set(if ends { id(hazard) } else { 0 });
            let what = if ends { 0x1_40fb_c680 } else { 0x1_40fb_c120 };
            call!(self.game, what, fn(Address), hazard);
            STOPPING.set(0);
        }
        let theirs = scene(|scene| std::mem::take(&mut scene.log));

        let (numbers, lights) = (&self.numbers, &mut self.lights);
        let mut surroundings = Ours { numbers };
        self.ours.update(seconds, &self.forms, &self.rules, &mut surroundings, |key, event| {
            let number = numbers[&key];
            match event {
                Event::Lit(_) => _ = lights.insert(number, LIGHT),
                // A light that has gone out does not fade any more.
                Event::Faded(amount) => match lights.get_mut(&number).filter(|left| **left > 0.0) {
                    Some(left) => *left -= amount,
                    None => return,
                },
                Event::Flickered(_) if !lights.contains_key(&number) => return,
                _ => {}
            }
            scene(|scene| scene.event(number, event));
        });
        let ours = scene(|scene| std::mem::take(&mut scene.log));
        compare(&ours, &theirs);
        self.compare_kept();
        scene(|scene| scene.frame += 1);
        ours
    }

    /// Lets the cell of one be reset, or lets one go on as after a save was loaded.
    fn disturb(&mut self, dice: &mut Dice) {
        let keys: Vec<_> = self.ours.iter().map(|(key, _)| key).collect();
        if keys.is_empty() {
            return;
        }
        let key = dice.of(&keys);
        let number = self.numbers[&key];
        let hazard = scene(|scene| scene.hazards[&number]);
        self.write_presences();
        if dice.is(4) {
            // An animation says that it has ended, or something else.
            const LISTENS: usize = 0x38;
            const END: Address = 0x1_458d_5150;
            let (event, is_end) = (zeros(0x20), dice.is(2));
            write(event, 0x8, read::<Address>(END, 0) + usize::from(!is_end));
            call!(self.game, 0x1_40fb_bea0, fn(Address, Address) -> u32, hazard + LISTENS, event);
            if is_end {
                self.ours.finish(key);
            }
            return;
        }
        if dice.is(2) {
            call!(self.game, 0x1_40fb_c0c0, fn(Address), hazard);
            self.ours.expire(key);
            return;
        }
        call!(self.game, 0x1_40fb_bdd0, fn(Address), hazard);
        let theirs = scene(|scene| std::mem::take(&mut scene.log));
        let has_model = answers::model(hazard) != 0;
        self.ours.resume(key, &self.forms, |_, event| {
            // The light shines on the model.
            if has_model || !matches!(event, Event::Lit(_)) {
                scene(|scene| scene.event(number, event));
            }
            if let (true, Event::Lit(_)) = (has_model, event) {
                self.lights.insert(number, LIGHT);
            }
        });
        compare(&scene(|scene| std::mem::take(&mut scene.log)), &theirs);
    }

    /// Says for each of the game's hazards whether its model is loading.
    fn write_presences(&self) {
        const MODEL: usize = 0x110;
        const STATE: usize = 0xc;
        const IS_LOADED: u32 = 3 << 28;
        let hazards = scene(|scene| scene.hazards.clone());
        for (number, hazard) in hazards {
            let is_loading = scene(|scene| scene.presence(number).is_loading);
            let model = zeros(0x20);
            write(model, STATE, if is_loading { 0 } else { IS_LOADED });
            write(hazard, MODEL, model);
        }
    }

    fn compare_kept(&self) {
        let mut theirs = Vec::new();
        let list: Address = read(self.manager, 0x8);
        for index in 0..read::<u32>(self.manager, 0x18) as usize {
            theirs.push(read::<u32>(list, index * 4));
        }
        let ours: Vec<u32> = self.ours.iter().map(|(key, _)| self.numbers[&key]).collect();
        assert_eq!(ours, theirs, "which hazards there are");
        for (key, hazard) in self.ours.iter() {
            let address = scene(|scene| scene.hazards[&self.numbers[&key]]);
            let numbers = [hazard.age, hazard.lifetime, hazard.timer, hazard.radius, hazard.magnitude];
            let places = [field::AGE, field::LIFETIME, field::TIMER, field::RADIUS, field::MAGNITUDE];
            let their_numbers = places.map(|place| read::<f32>(address, place));
            let is_same = numbers.iter().zip(&their_numbers).all(|(&a, &b)| same(a, b));
            assert!(is_same, "{hazard:?}: {their_numbers:?} in the game");
            assert_eq!(hazard.state, State::from_bits_retain(read(address, field::STATE)));
            assert!(hazard.place.distance(vector(address, at::PLACE)) < 0.01);
            assert_eq!(hazard.owner.map_or(0, number_of), read::<u32>(address, field::OWNER));
            assert_eq!(hazard.record.id.0, id(read(address, field::RECORD)));
            assert_eq!(saved_by_game(self.game, address), saved_by_ours(hazard));
        }
    }
}

/// Where an effect of magic has its flags.
const EFFECT_FLAGS: usize = 0x70;

/// Lets the game ask here about one of its hazards.
fn give_functions(hazard: Address) {
    const SIZE: usize = 0xa00;
    const ANIMATION: usize = 0x48;
    let functions = zeros(SIZE);
    for place in (0..SIZE).step_by(8) {
        write(functions, place, read::<Address>(read(hazard, 0), place));
    }
    write(functions, 0x460, answers::model as *const c_void);
    write(functions, 0x430, answers::nothing as *const c_void);
    write(functions, 0x140, answers::take_away as *const c_void);
    write(hazard, 0, functions);
    let animation = object(8, &[(0x8, answers::stop_animation as *const c_void)]);
    write(hazard, ANIMATION, read::<Address>(animation, 0));
}

/// What the game writes into a save, apart from what all references have.
fn saved_by_game(game: &Game, hazard: Address) -> Vec<u8> {
    const SIZE: usize = 0x100;
    let (buffer, data) = (zeros(0x40), zeros(SIZE));
    write(buffer, 0x8, data);
    write(buffer, 0x10, SIZE as u32);
    call!(game, 0x1_40fb_bb30, fn(Address, Address), hazard, buffer);
    (0..read::<u32>(buffer, 0x14) as usize).map(|place| read(data, place)).collect()
}

/// The same of ours. Numbers of forms are not shortened here.
fn saved_by_ours(hazard: &Hazard) -> Vec<u8> {
    let saved = hazard.to_save(|who| FormId(number_of(who)));
    let times = [saved.age, saved.lifetime, saved.target_timer, saved.radius, saved.magnitude];
    let rest = [saved.flags, saved.hazard.0, saved.owner.0];
    times.iter().flat_map(|time| time.to_le_bytes()).chain(rest.iter().flat_map(|it| it.to_le_bytes())).collect()
}

fn compare(ours: &[(u32, Event)], theirs: &[(u32, Event)]) {
    let is_same = |ours: &Event, theirs: &Event| match (ours, theirs) {
        // The place comes back from the units of physics.
        (Event::Appeared(a), Event::Appeared(b)) => a.distance(*b) < 0.01,
        (Event::Cast(a), Event::Cast(b)) => {
            let near = (a.effectiveness - b.effectiveness).abs() <= 1.0e-5 * a.effectiveness.abs();
            (near || same(a.effectiveness, b.effectiveness)) && Cast { effectiveness: b.effectiveness, ..*a } == *b
                || a.effectiveness.is_nan() && b.effectiveness.is_nan()
        }
        (ours, theirs) => ours == theirs,
    };
    for index in 0..ours.len().max(theirs.len()) {
        let (one, other) = (ours.get(index), theirs.get(index));
        // While it looks for people, the game does not say which hazard it is.
        let is_whose = |ours: &(u32, Event), theirs: &(u32, Event)| ours.0 == theirs.0 || theirs.0 == NO_ONE;
        let same = matches!((one, other), (Some(a), Some(b)) if is_whose(a, b) && is_same(&a.1, &b.1));
        assert!(same, "event {index}: ours {one:?}\ntheirs {other:?}\n{ours:?}\n{theirs:?}");
    }
}

/// Hazards of the owner that begin one after the other, over hundreds of frames in each room.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn hazards_do_the_same() {
    const FRAMES: u32 = 300;

    let mut game = game();
    let theater = Theater::new(&mut game);
    let mut dice = Dice(Random::new(8));
    let mut seen: HashMap<String, u32> = HashMap::new();
    for _ in 0..rounds(300) {
        let mut show = Show::new(&theater, &game, &mut dice);
        for _ in 0..FRAMES {
            if dice.is(6) {
                show.begin(&mut dice);
            }
            if dice.is(20) {
                show.disturb(&mut dice);
            }
            for (_, event) in show.frame(dice.of(&[0.016, 0.033, 0.05, 0.2])) {
                let text = format!("{event:?}");
                *seen.entry(text.split(['(', ' ']).next().unwrap().to_owned()).or_default() += 1;
            }
        }
    }
    println!("{seen:?}");
    for name in ["Appeared", "Lit", "Flickered", "Faded", "Sounded", "Silenced", "Cast", "Ended"] {
        assert!(seen.get(name).is_some_and(|&count| count > 20), "{name} is rare: {seen:?}");
    }
}

/// Hazards that somebody put at a place by hand.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn placed_hazards_stay() {
    const DYNAMIC_CAST: usize = 0x1_4293_6c62;

    let mut game = game();
    let theater = Theater::new(&mut game);
    let mut changes = Changes::default();
    // SAFETY: what references do when they begin does not count here.
    unsafe { changes.replace(&mut game, &[(0x1_403e_d0f0, answers::nothing as *const c_void)]) };
    SCENE.set(Scene::default());
    write(MANAGER, 0, zeros(0x40));
    for form in &theater.forms().hazards {
        let hazard = zeros(0x150);
        call!(game, 0x1_40fb_b230, fn(Address) -> Address, hazard);
        write(hazard, at::BASE, write_record(&form.data, form.id));
        // SAFETY: the first argument is the object, and nothing else counts.
        unsafe {
            game.with_replaced(DYNAMIC_CAST, answers::this as *const c_void, |game| {
                call!(game, 0x1_40fb_bac0, fn(Address) -> usize, hazard);
            });
        }
        let ours = Hazard::placed(Link::new(form.id), Vec3::ZERO, glam::Mat3::IDENTITY, theater.forms());
        assert_eq!(saved_by_ours(&ours), saved_by_game(&game, hazard), "{}", form.id);
    }
}

/// Every hazard in the owner's saves is the same after ours had it.
#[test]
#[ignore = "needs saves of the game"]
fn hazards_come_back_from_saves() {
    use f4_formats::save::Save;
    use f4_save::{ChangedForm, FormNumbers, Reader};

    let folder = std::env::var_os("F4_SAVES").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"),
        std::path::PathBuf::from,
    );
    let mut count = 0;
    for file in std::fs::read_dir(&folder).unwrap().map(|file| file.unwrap().path()) {
        if file.extension().is_none_or(|extension| extension != "fos") {
            continue;
        }
        let data = std::fs::read(&file).unwrap();
        let save = Save::read(&data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        for form in save.changed_forms.iter().filter(|form| form.kind.to_string() == "PHZD") {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let ChangedForm::Hazard(saved) = ChangedForm::read(form.kind, id, form.changes, reader).unwrap() else {
                panic!("{id} is no hazard");
            };
            let Some(danger) = saved.danger else { continue };
            let mut hazard =
                Hazard::placed(Link::new(danger.hazard), Vec3::ZERO, glam::Mat3::IDENTITY, &Forms::default());
            hazard.restore(&danger, Some(key(1)));
            assert_eq!(hazard.to_save(|_| danger.owner), danger, "{id}");
            count += 1;
        }
    }
    println!("{count} hazards");
}
