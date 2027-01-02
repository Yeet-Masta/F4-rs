//! The same people here and in the game.

use std::{
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Field, Fields, Header, Item, Items, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    faction::Faction,
    leveled::LeveledCharacter,
    list::FormList,
    load_order::{Plugin, Slot},
    person::Person,
    placed::PlacedPerson,
    relationship::Relationship,
};
use f4_gameplay::factions::{
    Factions, Member,
    relationships::{Level, Relationships},
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_world::{
    actor::{Actor, CrimeFaction},
    ownership::Who,
};

/// An object of the game.
pub type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Writes into an object of the game.
pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// The types of records that these tests are about.
const TAGS: [Tag; 5] = [Faction::TAG, FormList::TAG, LeveledCharacter::TAG, Person::TAG, Relationship::TAG];

/// A record of the owner's `Fallout4.esm`, unpacked.
struct Original {
    tag: Tag,
    id: u32,
    version: u16,
    data: Vec<u8>,
}

fn originals() -> &'static [Original] {
    fn collect(items: Items<'_>, found: &mut Vec<Original>) {
        for item in items {
            match item.unwrap() {
                Item::Group(group) => collect(group.items, found),
                Item::Record(record) if TAGS.contains(&record.tag) => {
                    let Record { tag, id, version, .. } = record;
                    found.push(Original { tag, id, version, data: record.data().unwrap().into_owned() });
                }
                Item::Record(_) => {}
            }
        }
    }

    static ORIGINALS: LazyLock<Vec<Original>> = LazyLock::new(|| {
        let contents = fs::read(data::folder().join("Fallout4.esm")).unwrap();
        let mut found = Vec::new();
        collect(plugin::read(&contents).unwrap().1, &mut found);
        share_crimes(&mut found);
        fine_trespassers(&mut found);
        found
    });
    &ORIGINALS
}

/// Lets half of the factions that want fines for murder share the crimes against all of these, as no faction of the
/// owner that wants fines shares any.
fn share_crimes(records: &mut Vec<Original>) {
    const GROUP: u32 = 0xff_fff0;
    let wants_fines = |record: &&mut Original| {
        let mut fields = Fields::new(&record.data).map(Result::unwrap);
        // Two bytes say what guards do, and then there is the fine for murder.
        let is_fine = |field: Field<'_>| field.tag == Tag(*b"CRVA") && field.data[2..4] != [0; 2];
        record.tag == Faction::TAG && fields.any(is_fine)
    };
    let mut group = Vec::new();
    for (place, record) in records.iter_mut().filter(wants_fines).enumerate() {
        group.extend([&b"LNAM\x04\0"[..], &record.id.to_le_bytes()].concat());
        if place % 2 == 0 {
            record.data.extend([&b"CRGR\x04\0"[..], &GROUP.to_le_bytes()].concat());
        }
    }
    records.push(Original { tag: FormList::TAG, id: GROUP, version: 131, data: group });
}

/// Lets a third of the factions want a fine for trespassing, as no faction does whose people say that it hears of
/// crimes.
fn fine_trespassers(records: &mut [Original]) {
    const FINE: [u8; 2] = 15_u16.to_le_bytes();
    for record in records.iter_mut().filter(|record| record.tag == Faction::TAG).step_by(3) {
        let values = Fields::new(&record.data).map(Result::unwrap).find(|field| field.tag == Tag(*b"CRVA"));
        let Some(mut values) = values.map(|values| values.data.to_vec()) else { continue };
        values[6..8].copy_from_slice(&FINE);
        // The last one counts.
        record.data.extend([&b"CRVA"[..], &(values.len() as u16).to_le_bytes(), &values].concat());
    }
}

/// The factions, people and relationships of the owner's `Fallout4.esm`.
pub fn owners() -> &'static Forms {
    static FORMS: LazyLock<Forms> = LazyLock::new(|| {
        let mut contents = [&b"TES4"[..], &[0; 20]].concat();
        for Original { tag, id, version, data } in originals() {
            contents.extend(tag.0);
            let head = [data.len() as u32, 0, *id, 0, (*version).into()];
            contents.extend(head.iter().flat_map(|number| number.to_le_bytes()));
            contents.extend(data);
        }
        let plugin = Plugin {
            name: "Fallout4.esm".to_owned(),
            header: Header::default(),
            slot: Slot::Normal(0),
            masters: Vec::new(),
        };
        let mut forms = Forms::default();
        forms.load(&plugin, &contents, None).unwrap();
        forms
    });
    &FORMS
}

/// The forms that the game finds by number.
static KNOWN: Mutex<Option<HashMap<u32, Object>>> = Mutex::new(None);

/// Stands in for what finds a form by its number.
pub extern "win64" fn find_form(id: u32) -> Object {
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.as_ref().and_then(|known| known.get(&id)).copied().unwrap_or(0)
}

/// Stands in for what notes that a form has to be saved.
extern "win64" fn add_change(_: Object, _: u32) -> bool {
    true
}

/// Stands in for what makes everybody forget what they thought of somebody.
extern "win64" fn forget_attitudes(_: Object, _: bool) {}

/// Stands in for what puts a form into the lists of all forms, or takes it out.
extern "win64" fn list_form(_: Object, _: Object) -> bool {
    true
}

/// Makes a table of the game empty: it has no entries, and makes new ones.
pub fn clear_table(table: Object) {
    const CAPACITY: usize = 0xc;
    const FREE: usize = 0x10;
    const ENTRIES: usize = 0x28;
    write(table, CAPACITY, 0_u32);
    write(table, FREE, 0_u32);
    write(table, ENTRIES, 0_usize);
}

/// Where the game keeps the lists of who is near, and of crimes.
pub const PROCESS_LISTS: usize = 0x1_458c_ee98;

/// Memory for an object of the game, full of zeros. Nobody frees it.
pub fn zeroed(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// The number of the player's base.
pub const PLAYER_BASE: FormId = FormId(7);

/// Where the game keeps the player, twice.
pub const PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];

fn start(game: &mut Game) {
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2950, add_change as *const c_void);
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_4010_e850, list_form as *const c_void);
        game.replace(0x1_4010_ec30, list_form as *const c_void);
        game.replace(0x1_40da_35a0, forget_attitudes as *const c_void);
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    call!(game, 0x1_40d4_d320, fn());
    // The lists of who is near, and of crimes.
    let lists = zeroed(0x220);
    call!(game, 0x1_40f0_2e70, fn(Object) -> Object, lists);
    // SAFETY: where the game has a pointer to them.
    unsafe { *game.global::<Object>(PROCESS_LISTS) = lists };
    let mut known = HashMap::new();
    for Original { tag, id, version, data } in originals() {
        if [Faction::TAG, FormList::TAG].contains(tag) {
            let form = game.load_form(*tag, *version, data).address;
            write(form, 0x14, *id);
            known.insert(*id, form);
        }
    }
    let forms: Vec<_> = known.iter().map(|(&id, &form)| (id, form)).collect();
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(known);
    for (id, form) in forms {
        /// Looks for the forms that it has links to.
        const FIND_LINKS: usize = 22;
        // SAFETY: all forms begin with a pointer to their functions.
        let function = unsafe { *(read::<usize>(form, 0) as *const usize).add(FIND_LINKS) };
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Object)>(function)(form) };
        if owners().type_of(FormId(id)) == Some(Faction::TAG) {
            const REACTIONS: usize = 0x30;
            call!(game, 0x1_4016_5490, fn(Object, Object), form + REACTIONS, form);
        }
    }
}

/// Somebody, here and in the game.
pub struct Somebody {
    /// What they are here.
    pub person: &'static Form<Person>,
    /// What is different about them here.
    pub actor: Actor,
    /// Where they are in the game.
    pub address: Object,
}

/// Some people, and what they know of each other.
pub struct Town {
    /// The game, which has the same people.
    pub game: MutexGuard<'static, Game>,
    /// All of them.
    pub people: Vec<Somebody>,
    /// The factions of those of whom there is only one.
    pub factions: Factions,
    /// What they are to each other.
    pub relationships: Relationships,
    /// Whom everything belongs to.
    pub owner: Option<Who>,
}

/// The bases of people whom a test made something to each other. The game would remember it in the next test.
static RELATED: Mutex<Vec<[Object; 2]>> = Mutex::new(Vec::new());

/// A town without anybody.
pub fn town() -> Town {
    let mut game = game();
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| start(&mut game));
    for place in PLAYER {
        // SAFETY: a pointer of the game, which may be empty.
        unsafe { *game.global::<Object>(place) = 0 };
    }
    for bases in RELATED.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
        set_level(&game, bases, Level::default());
    }
    Town {
        game,
        people: Vec::new(),
        factions: Factions::default(),
        relationships: Relationships::default(),
        owner: None,
    }
}

impl Town {
    /// Where the game has a faction.
    pub fn game_faction(&self, faction: Link<Faction>) -> Object {
        find_form(faction.id.0)
    }

    /// Somebody, as far as factions go.
    pub fn member(&self, who: usize) -> Member<'_> {
        let Somebody { person, actor, .. } = &self.people[who];
        self.factions.member(person, Some(actor))
    }

    /// Lets somebody appear.
    pub fn add(&mut self, person: &'static Form<Person>) -> usize {
        let same = self.people.iter().find(|other| other.person.id == person.id);
        let base = same.map_or_else(|| self.make_base(person), |other| read(other.address, 0xe0));
        let address = self.game.create_form(PlacedPerson::TAG).unwrap().address;
        write(address, 0xe0, base);
        self.people.push(Somebody { person, actor: Actor::default(), address });
        self.people.len() - 1
    }

    /// Makes the base of somebody in the game.
    pub fn make_base(&self, person: &Form<Person>) -> Object {
        let base = self.game.create_form(Person::TAG).unwrap().address;
        write(base, 0x14, person.id.0);
        write(base, 0x70, person.data.stats.flags);
        write(base, 0x7e, person.data.stats.from_templates);
        let templates = &person.data.templates;
        let source = |source: Option<Link<Any>>| source.map_or(0, |source| self.list_or_person(source));
        write(base, 0x98, source(templates.base));
        if let Some(parts) = templates.parts {
            write(base, 0xa0, Box::leak(Box::new(parts.map(source))).as_ptr().expose_provenance());
        }
        for &(faction, rank) in &person.data.factions {
            let faction = self.game_faction(faction);
            call!(self.game, 0x1_4014_9ad0, fn(Object, Object, i8), base + 0x68, faction, rank);
        }
        let crime_faction = person.data.crime_faction.map_or(0, |faction| self.game_faction(faction));
        write(base, 0x2c8, crime_faction);
        base
    }

    /// The bases of all people of the owner of whom there is only one.
    pub fn unique_bases(&self) -> Vec<Object> {
        const IS_UNIQUE: u32 = 1 << 5;
        static BASES: OnceLock<Vec<(FormId, Object)>> = OnceLock::new();
        let bases = BASES.get_or_init(|| {
            let people = owners().people.iter().filter(|person| person.data.stats.flags & IS_UNIQUE != 0);
            people.map(|person| (person.id, self.make_base(person))).collect()
        });
        let own = |id: FormId| self.people.iter().find(|somebody| somebody.person.id == id);
        let base = |&(id, base): &(FormId, Object)| own(id).map_or(base, |own| read(own.address, 0xe0));
        bases.iter().map(base).collect()
    }

    /// Something in the game of the same type as what a person is put together from.
    fn list_or_person(&self, source: Link<Any>) -> Object {
        static LIST_AND_PERSON: OnceLock<[Object; 2]> = OnceLock::new();
        let [list, person] = LIST_AND_PERSON.get_or_init(|| {
            [LeveledCharacter::TAG, Person::TAG].map(|tag| self.game.create_form(tag).unwrap().address)
        });
        if owners().type_of(source.id) == Some(LeveledCharacter::TAG) { *list } else { *person }
    }

    /// Lets anybody of the owner's people appear who is in a faction, but for the player.
    pub fn anybody(&mut self, random: &mut Random) -> usize {
        static PEOPLE: LazyLock<Vec<&'static Form<Person>>> = LazyLock::new(|| {
            let people = owners().people.iter();
            people.filter(|person| !person.data.factions.is_empty() && person.id != PLAYER_BASE).collect()
        });
        self.add(PEOPLE[random.below(PEOPLE.len() as u32) as usize])
    }

    /// Two different people.
    pub fn pair(&mut self, random: &mut Random) -> [usize; 2] {
        let one = self.anybody(random);
        loop {
            let other = self.anybody(random);
            if self.people[one].person.id != self.people[other].person.id {
                return [one, other];
            }
        }
    }

    /// A faction that somebody is in, or any other one.
    pub fn any_faction_of(&self, who: usize, random: &mut Random) -> Link<Faction> {
        let own = self.member(who).factions();
        let changed = &self.people[who].actor.faction_ranks;
        match random.below(3) {
            0 if !own.is_empty() => own[random.below(own.len() as u32) as usize],
            1 if !changed.is_empty() => changed[random.below(changed.len() as u32) as usize].0,
            _ => any_faction(random),
        }
    }

    /// Changes something about somebody's factions.
    pub fn change_factions(&mut self, who: usize, random: &mut Random) {
        let faction = self.any_faction_of(who, random);
        let theirs = self.game_faction(faction);
        let rank = random.integer_between(-1, 5) as i8;
        let forms = owners();
        let Somebody { person, actor, address } = &mut self.people[who];
        let (game, address) = (&self.game, *address);
        match random.below(6) {
            0 => {
                self.factions.join(person, actor, faction, rank, forms);
                call!(game, 0x1_40da_4600, fn(Object, Object, i32), address, theirs, rank.into());
            }
            1 | 2 => {
                self.factions.set_rank(person, actor, faction, rank, forms);
                call!(game, 0x1_40da_3ac0, fn(Object, Object, i8), address, theirs, rank);
            }
            3 => {
                self.factions.change_rank(person, actor, faction, rank, forms);
                call!(game, 0x1_40da_3d60, fn(Object, Object, i8, bool), address, theirs, rank, false);
            }
            4 => {
                self.factions.leave(person, actor, faction, forms);
                call!(game, 0x1_40da_4780, fn(Object, Object), address, theirs);
            }
            _ => {
                // After somebody had no such faction, the original never goes back to that of their base, even if they
                // get another one and leave it. `CrimeFaction` cannot say that.
                let is_none = random.below(4) == 0 || actor.crime_faction == CrimeFaction::Nobody;
                actor.crime_faction = if is_none { CrimeFaction::Nobody } else { CrimeFaction::Other(faction) };
                let theirs = if is_none { 0 } else { theirs };
                call!(game, 0x1_4009_6dd0, fn(Object, Object), read(address, 0x100), theirs);
            }
        }
    }

    /// Lets somebody join a faction that hears of crimes against them.
    pub fn set_crime_faction(&mut self, who: usize, faction: Link<Faction>) {
        let theirs = self.game_faction(faction);
        let Somebody { person, actor, address } = &mut self.people[who];
        self.factions.join(person, actor, faction, 0, owners());
        actor.crime_faction = CrimeFaction::Other(faction);
        call!(self.game, 0x1_40da_4600, fn(Object, Object, i32), *address, theirs, 0);
        call!(self.game, 0x1_4009_6dd0, fn(Object, Object), read(*address, 0x100), theirs);
    }

    /// Makes two people something to each other.
    pub fn relate(&mut self, people: [usize; 2], level: Level) {
        let bases = people.map(|who| read::<Object>(self.people[who].address, 0xe0));
        self.relationships.set_level(people.map(|who| self.people[who].person.id), level);
        set_level(&self.game, bases, level);
        RELATED.lock().unwrap_or_else(PoisonError::into_inner).push(bases);
    }
}

fn set_level(game: &Game, bases: [Object; 2], level: Level) {
    call!(game, 0x1_4058_8910, fn(Object, Object, i32) -> Object, bases[0], bases[1], level as i32);
}

/// Any faction of the owner.
pub fn any_faction(random: &mut Random) -> Link<Faction> {
    let factions = &owners().factions;
    let place = random.below(factions.len() as u32) as usize;
    Link::new(factions.iter().nth(place).unwrap().id)
}
