//! What both sides have: the records of the owner, and a made-up world around them.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    fs, ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    answer::Answer,
    condition::{Condition, Conditions},
    dialogue::Topic,
    global::Global,
    load_order::{Found, LoadOrder, Plugin},
    quest::Quest,
};
use f4_gameplay::dialogue::{Circumstances, Date, Memory, Talk};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

/// The last record of each form.
pub struct Raw {
    pub tag: Tag,
    pub flags: u32,
    pub version: u16,
    pub data: Vec<u8>,
}

/// The dialogue of all plugins of the owner.
pub struct Plugins {
    pub forms: Forms,
    pub records: HashMap<FormId, Raw>,
}

/// Reads the groups of the owner's plugins that dialogue needs, which takes much less time than reading all.
pub fn plugins() -> Plugins {
    read_plugins(|_| {})
}

/// The same with other flags, and with topics that are in no branch. The owner's plugins do not have all of these.
pub fn changed_plugins() -> Plugins {
    read_plugins(change_group)
}

/// How long the header of a record or group is.
const HEADER: usize = 24;

/// The size at the start of a record or group.
fn size_of(data: &[u8]) -> usize {
    u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize
}

/// Where a field is in a plugin.
pub struct Place {
    pub tag: [u8; 4],
    /// The flags and the number of its record, as the plugin has them.
    pub flags: u32,
    pub id: u32,
    /// The last field that began a phase or an action of a scene.
    pub part: [u8; 4],
    pub field: [u8; 4],
    /// Where it begins in the record.
    pub at: usize,
}

/// Lets somebody change the fields of topics, answers and scenes in a group.
pub fn change_fields(group: &mut [u8], change: &mut impl FnMut(&Place, &mut [u8])) {
    const IS_PACKED: u32 = 0x4_0000;

    let mut at = HEADER;
    while at < group.len() {
        let size = size_of(&group[at..]);
        let tag: [u8; 4] = group[at..at + 4].try_into().unwrap();
        if tag == *b"GRUP" {
            change_fields(&mut group[at..at + size], change);
            at += size;
            continue;
        }
        let [flags, id] = [8, 12].map(|place| u32::from_le_bytes(group[at + place..][..4].try_into().unwrap()));
        let fields = &mut group[at + HEADER..at + HEADER + size];
        at += HEADER + size;
        if flags & IS_PACKED != 0 || !matches!(&tag, b"DIAL" | b"INFO" | b"SCEN") {
            continue;
        }
        let mut place = Place { tag, flags, id, part: [0; 4], field: [0; 4], at: 0 };
        while place.at < fields.len() {
            let size = usize::from(u16::from_le_bytes([fields[place.at + 4], fields[place.at + 5]]));
            let (name, value) = fields[place.at..place.at + 6 + size].split_at_mut(6);
            place.field.copy_from_slice(&name[..4]);
            if tag == *b"SCEN" && matches!(&place.field, b"HNAM" | b"ANAM") {
                place.part = place.field;
            }
            change(&place, value);
            place.at += 6 + size;
        }
    }
}

/// Changes flags of topics, answers and scenes in a group, as chance has it.
fn change_group(group: &mut [u8]) {
    /// Random, said once, for the player's activation, a refusal, the last random one, and for groups: whether they
    /// count as said with their members, and whether they repeat freely.
    const FLAGS: [u16; 7] = [0x2, 0x4, 0x8, 0x10, 0x20, 0x100, 0x800];
    const IS_GROUP: u32 = 0x40;

    change_fields(group, &mut |place, value| {
        let dice = chance(place.id, if place.tag == *b"SCEN" { place.at as u32 } else { 1 });
        match (&place.tag, &place.field) {
            // What disturbances do to an actor.
            (b"SCEN", b"DNAM") if place.part == *b"HNAM" => value[0] ^= dice as u8,
            // That others inherit it for walking away.
            (b"SCEN", b"FNAM") if place.part == *b"HNAM" => value[0] ^= [0, 0x5][dice as usize % 2],
            // That it repeats, is with the player, and holds the player.
            (b"SCEN", b"FNAM") if place.part == [0; 4] => value[0] ^= dice as u8 & 0x68,
            // For lines that all quests are asked. For others also at an early end, only alone, and that the phase
            // does not wait.
            (b"SCEN", b"FNAM") if place.part == *b"ANAM" => {
                value[0] ^= (dice >> 8) as u8 & 0x80;
                value[1] ^= (dice >> 16) as u8 & 0xb;
                value[3] ^= (dice >> 24) as u8 & 0x78;
                value[1] ^= [0, 0x10, 0x40, 0x50][dice as usize % 4];
                value[2] ^= [0, 0, 0, 0x8][dice as usize / 4 % 4];
            }
            (b"DIAL", b"DATA") if dice % 2 == 0 => value[0] |= 1,
            (b"DIAL", b"BNAM") if dice % 8 == 0 => value.fill(0),
            (b"INFO", b"ENAM") if dice % 2 == 0 => {
                let most = if place.flags & IS_GROUP == 0 { 5 } else { 7 };
                let flag = FLAGS[dice as usize / 2 % most].to_le_bytes();
                value[0] ^= flag[0];
                value[1] ^= flag[1];
            }
            _ => {}
        }
    });
}

/// Reads the plugins after somebody has changed their groups.
pub fn read_plugins(change: impl Fn(&mut [u8])) -> Plugins {
    const WANTED: [[u8; 4]; 6] = [*b"QUST", *b"DIAL", *b"DLBR", *b"SCEN", *b"GLOB", *b"KYWD"];

    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let mut at = HEADER + size_of(&data);
        let mut kept = data[..at].to_vec();
        while at < data.len() {
            let end = at + size_of(&data[at..]);
            if WANTED.iter().any(|tag| *tag == data[at + 8..at + 12]) {
                let start = kept.len();
                kept.extend(&data[at..end]);
                change(&mut kept[start..]);
            }
            at = end;
        }
        let (header, _) = plugin::read(&kept).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), kept);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut plugins = Plugins { forms: Forms::default(), records: HashMap::new() };
    for plugin in order.plugins() {
        let contents = &contents[&plugin.name];
        plugins.forms.load(plugin, contents, None).unwrap();
        plugins.read(plugin::read(contents).unwrap().1, plugin);
    }
    plugins
}

impl Plugins {
    fn read(&mut self, items: Items<'_>, plugin: &Plugin) {
        /// The flag of a record that only changes a part of a form. None of these changes what matters here.
        const PARTIAL: u32 = 0x4000;

        for item in items {
            match item.unwrap() {
                Item::Group(group) => self.read(group.items, plugin),
                Item::Record(record) if record.flags & PARTIAL != 0 => {}
                Item::Record(record) => {
                    // Scripts need a machine to run them.
                    let data = record.data().unwrap();
                    let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
                    let data = fields.flat_map(|part| field(part.tag, part.data)).collect();
                    let raw = Raw { tag: record.tag, flags: record.flags, version: record.version, data };
                    self.records.insert(plugin.form_id(record.id), raw);
                }
            }
        }
    }
}

/// A field of a record.
pub fn field(tag: Tag, value: &[u8]) -> Vec<u8> {
    let Ok(size) = u16::try_from(value.len()) else {
        // Another field in front has the size.
        return [b"XXXX\x04\0", &(value.len() as u32).to_le_bytes()[..], &tag.0, &[0; 2], value].concat();
    };
    [&tag.0, &size.to_le_bytes()[..], value].concat()
}

/// Writes into an object of the game.
///
/// # Safety
///
/// There must be a `T` at this offset.
pub unsafe fn put<T>(form: &GameForm, offset: usize, value: T) {
    // SAFETY: the caller vouches for it, and the game never frees these objects.
    unsafe { ((form.address + offset) as *mut T).write_unaligned(value) };
}

/// Forms that the game has read, by their numbers.
#[derive(Default)]
pub struct GameForms(HashMap<FormId, usize>);

impl GameForms {
    /// Lets the game read a record, and gives the form the number that it has in the load order.
    pub fn load(&mut self, game: &Game, raw: &Raw, id: FormId, data: &[u8]) -> GameForm {
        /// Where forms have their numbers.
        const ID: usize = 0x14;

        let form = game.load_form_with(raw.tag, raw.flags, raw.version, data);
        // SAFETY: all forms have their number there.
        unsafe { put(&form, ID, id.0) };
        self.0.insert(id, form.address);
        form
    }

    pub fn get<T>(&self, link: Option<Link<T>>) -> Option<GameForm> {
        self.0.get(&link?.id).map(|&address| GameForm { address })
    }

    /// The address of a form, or 0 for none. Forms that were not read are made, without contents.
    pub fn address<T: FormType>(&mut self, game: &Game, link: Option<Link<T>>) -> usize {
        let Some(link) = link else { return 0 };
        *self.0.entry(link.id).or_insert_with(|| game.create_form(T::TAG).unwrap().address)
    }
}

/// What the game's stand-ins know. Only the thread that has the game uses it.
#[derive(Default)]
struct Known {
    seed: u32,
    /// The numbers of conditions, by their addresses in the game.
    conditions: HashMap<usize, u32>,
    asked: Vec<u32>,
    forms: HashMap<u32, usize>,
    /// The speaker and the listener.
    talkers: [usize; 2],
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
}

/// Whether a condition is true in the world with this seed. The seed also decides how many are.
fn is_true(seed: u32, condition: u32) -> bool {
    let of_eight = [3, 6, 7, 8][seed as usize % 4];
    chance(seed, condition) % 8 < of_eight
}

/// A number that looks like chance and is always the same.
pub fn chance(seed: u32, number: u32) -> u32 {
    let mixed = (u64::from(seed) << 32 | u64::from(number)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mixed = (mixed ^ mixed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (mixed >> 33) as u32
}

/// The number of the question whether the speaker was activated by the player, and that for quests.
const ACTIVATED: u32 = u32::MAX;
const RUNNING: u32 = 0x8000_0000;

/// Whether a quest runs in the world with this seed. Most do.
pub fn is_running(seed: u32, quest: FormId) -> bool {
    chance(seed, quest.0 ^ RUNNING) % 16 != 0
}

/// The world as the port sees it.
pub struct World {
    pub seed: u32,
    pub player: ReferenceKey,
    pub talk: Talk,
    /// Whether the speaker is an actor.
    pub speaker_is_actor: bool,
    numbers: HashMap<*const Condition, u32>,
    pub asked: Vec<u32>,
}

impl World {
    pub fn new() -> Self {
        let mut keys: SlotMap<ReferenceKey, ()> = SlotMap::with_key();
        let [speaker, listener, player] = [(); 3].map(|()| keys.insert(()));
        Self {
            seed: 0,
            player,
            talk: Talk { speaker: Some(speaker), listener: Some(listener) },
            speaker_is_actor: true,
            numbers: HashMap::new(),
            asked: Vec::new(),
        }
    }

    /// Gives the same numbers to conditions here and in the game, whose list begins at this address.
    pub fn number(&mut self, ours: &Conditions, list: usize) {
        // SAFETY: the callers know that there is a list, which has the next item first.
        let next = |address| Some(unsafe { GameForm { address }.get::<usize>(0) }).filter(|&item| item != 0);
        let theirs: Vec<_> = std::iter::successors(next(list), |&item| next(item)).collect();
        assert_eq!(ours.0.len(), theirs.len());
        KNOWN.with_borrow_mut(|known| {
            for (ours, theirs) in ours.0.iter().zip(theirs) {
                // The game can use the same ones in two places.
                let next = known.conditions.len() as u32;
                let number = *known.conditions.entry(theirs).or_insert(next);
                self.numbers.insert(ptr::from_ref(ours), number);
            }
        });
    }

    /// Goes to another world, and tells the game's stand-ins.
    pub fn begin(&mut self, seed: u32) {
        self.seed = seed;
        self.asked.clear();
        KNOWN.with_borrow_mut(|known| {
            known.seed = seed;
            known.asked.clear();
        });
    }

    /// Both must have asked for the same things in the same order.
    pub fn check_asked(&self) {
        KNOWN.with_borrow(|known| assert_eq!(self.asked, known.asked));
    }
}

impl World {
    /// Whether the game has a condition, too.
    pub fn knows(&self, condition: &Condition) -> bool {
        self.numbers.contains_key(&ptr::from_ref(condition))
    }

    /// Notes that a condition was asked for, and answers it.
    pub fn ask(&mut self, condition: &Condition) -> bool {
        let number = self.numbers[&ptr::from_ref(condition)];
        self.asked.push(number);
        is_true(self.seed, number)
    }
}

impl Circumstances for World {
    fn is_true(&mut self, condition: &Condition, talk: Talk, _: Option<Link<Quest>>) -> bool {
        assert_eq!(talk, self.talk);
        self.ask(condition)
    }

    fn is_running(&self, quest: Link<Quest>) -> bool {
        is_running(self.seed, quest.id)
    }

    fn player(&self) -> Option<ReferenceKey> {
        Some(self.player)
    }

    fn is_activated(&self, _: ReferenceKey) -> bool {
        !self.speaker_is_actor || is_true(self.seed, ACTIVATED)
    }
}

/// The value of a global, which the test does not change.
pub fn value_of(forms: &Forms, global: Link<Global>) -> f32 {
    forms.get(global).map_or(0.0, |global| global.data.value)
}

/// The game, with stand-ins for what it would ask about the world.
pub struct Stage {
    pub game: MutexGuard<'static, Game>,
    pub game_forms: GameForms,
    /// The references that talk: somebody, something that is no actor, and another somebody.
    pub references: [GameForm; 3],
    /// The object of the player.
    pub player: GameForm,
    /// What the first of the references does.
    pub process: GameForm,
    /// A cell, which is loaded or not.
    pub cell: GameForm,
    /// What the game has for menus, and for talking to the player.
    menus: GameForm,
    conversation: GameForm,
}

/// Where the game has the player, and the player as a reference.
const PLAYER: usize = 0x1_45aa_4388;
const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
/// Where the player has the map of answers that wait, and where that has what stands for its end.
const RESTING: usize = 0x828;
const END_OF_MAP: usize = 0x10;

/// Where references count how often they are used. Those of the tests are never given up.
const USES: usize = 0x28;

/// Where the game has what it knows of menus and of talking to the player.
const MENUS: usize = 0x1_458d_0898;
const CONVERSATION: usize = 0x1_458c_eb30;

/// An object of the game without anything in it. It is never freed.
fn empty(size: usize) -> GameForm {
    GameForm { address: vec![0_u64; size / 8].leak().as_ptr().expose_provenance() }
}

/// Only one test at a time has a stage.
static STAGE: Mutex<()> = Mutex::new(());

/// Does something on a stage.
pub fn with_stage(action: impl FnOnce(&mut Stage)) {
    /// Another map of the game of the same kind.
    const OTHER_MAP: usize = 0x1_4371_7a70;
    /// Where an actor has what it does.
    const PROCESS: usize = 0x418;
    const SIZE_OF_PLAYER: usize = 0x1000;
    const SIZE_OF_OTHERS: usize = 0x800;

    extern "win64" fn something() -> usize {
        0x10
    }

    let _turn = STAGE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut game = game();
    replace_questions(&mut game);
    let references = [*b"ACHR", *b"REFR", *b"ACHR"].map(|tag| {
        let form = game.create_form(Tag(tag)).unwrap();
        // SAFETY: references have this.
        unsafe { put(&form, USES, 0x100_u32) };
        form
    });
    let player = empty(SIZE_OF_PLAYER);
    // SAFETY: the places and types are those of the original. An empty map has zeros, and something for its end.
    unsafe {
        let end = GameForm { address: OTHER_MAP }.get::<usize>(END_OF_MAP);
        put(&player, RESTING + END_OF_MAP, end);
        put(&player, USES, 0x100_u32);
        *game.global::<usize>(PLAYER) = player.address;
        *game.global::<usize>(PLAYER_REFERENCE) = player.address;
    }
    let [process, cell, menus, conversation] = [(); 4].map(|()| empty(SIZE_OF_OTHERS));
    // SAFETY: the game has pointers there. The player has a table with functions, all of which say that there is
    // something: what scene the player is in does not matter here.
    unsafe {
        put(&references[0], PROCESS, process.address);
        *game.global::<usize>(MENUS) = menus.address;
        *game.global::<usize>(CONVERSATION) = conversation.address;
        let functions = vec![something as *const c_void as usize; 0x200].leak();
        put(&player, 0, functions.as_ptr().expose_provenance());
    }
    let mut stage =
        Stage { game, game_forms: GameForms::default(), references, player, process, cell, menus, conversation };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| action(&mut stage)));
    KNOWN.take();
    // SAFETY: as above. Other tests do not know of this player.
    unsafe {
        *stage.game.global::<usize>(PLAYER) = 0;
        *stage.game.global::<usize>(PLAYER_REFERENCE) = 0;
        *stage.game.global::<usize>(MENUS) = 0;
        *stage.game.global::<usize>(CONVERSATION) = 0;
    }
    if let Err(reason) = result {
        std::panic::resume_unwind(reason);
    }
}

/// Puts stand-ins in the place of what asks for more than there is here. This test program needs none of these.
fn replace_questions(game: &mut Game) {
    /// `TESConditionItem::IsTrue`.
    const IS_TRUE: usize = 0x1_4072_c530;
    /// `Actor::GetPlayerActivated`.
    const IS_ACTIVATED: usize = 0x1_40db_9040;
    /// `TESForm::GetFormByNumericID`.
    const FORM_OF_NUMBER: usize = 0x1_4015_2c90;
    /// `TESObjectREFR::GetHandle`, and the two functions that give the reference for a handle.
    const HANDLE: usize = 0x1_4041_1410;
    const REFERENCES: [usize; 2] = [0x1_4000_ab60, 0x1_4000_ac90];

    extern "win64" fn condition_is_true(condition: usize, _: *const c_void) -> bool {
        KNOWN.with_borrow_mut(|known| {
            let number = known.conditions[&condition];
            known.asked.push(number);
            is_true(known.seed, number)
        })
    }
    extern "win64" fn is_activated(_: usize) -> bool {
        KNOWN.with_borrow(|known| is_true(known.seed, ACTIVATED))
    }
    extern "win64" fn form_of_number(number: u32) -> usize {
        KNOWN.with_borrow(|known| known.forms.get(&number).copied().unwrap_or(0))
    }
    extern "win64" fn handle(reference: usize, out: &mut u32) -> &mut u32 {
        *out = KNOWN.with_borrow(|known| {
            known.talkers.iter().position(|&talker| talker == reference).map_or(0, |place| place as u32 + 1)
        });
        out
    }
    extern "win64" fn reference(handle: &u32, out: &mut usize) -> bool {
        *out = KNOWN.with_borrow(|known| match *handle {
            0 => 0,
            handle => known.talkers[handle as usize - 1],
        });
        if *out != 0 {
            // SAFETY: references have this.
            unsafe { *((*out + USES) as *mut u32) += 1 };
        }
        *out != 0
    }
    let stand_ins = [
        (IS_TRUE, condition_is_true as *const c_void),
        (IS_ACTIVATED, is_activated as *const c_void),
        (FORM_OF_NUMBER, form_of_number as *const c_void),
        (HANDLE, handle as *const c_void),
        (REFERENCES[0], reference as *const c_void),
        (REFERENCES[1], reference as *const c_void),
    ];
    for (address, stand_in) in stand_ins {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, stand_in) };
    }
}

impl Stage {
    /// Does something while the game calls other functions than its own.
    ///
    /// The signatures have to be those of the originals.
    pub fn with_all_replaced(&mut self, all: &[(usize, *const c_void)], action: impl FnOnce(&mut Self)) {
        /// How many bytes at most change at the start of a function.
        const CHANGED: usize = 16;

        /// Puts the starts of the functions back, also after a panic.
        struct Originals(Vec<(usize, [u8; CHANGED])>);
        impl Drop for Originals {
            fn drop(&mut self) {
                for (address, start) in self.0.iter().rev() {
                    // SAFETY: this is what was there. The stage has the game.
                    unsafe { (*address as *mut [u8; CHANGED]).write(*start) };
                }
            }
        }

        let mut originals = Originals(Vec::new());
        for &(address, function) in all {
            // SAFETY: the code of the game can be read and written, and the callers vouch for the signatures.
            unsafe {
                originals.0.push((address, (address as *const [u8; CHANGED]).read()));
                self.game.replace(address, function);
            }
        }
        action(self);
    }

    /// Says whether the menu for talking to the player is open.
    pub fn set_menu(&self, is_open: bool) {
        // SAFETY: the place and type are those of `MenuTopicManager`.
        unsafe { put(&self.conversation, 0x4c, is_open) };
    }

    /// Says how many menus are open that stop the game.
    pub fn set_menu_count(&self, count: u32) {
        // SAFETY: the place and type are those of `UI`.
        unsafe { put(&self.menus, 0x1e0, count) };
    }

    /// Says whether the cell of all references is out of reach.
    pub fn set_cell(&self, is_out_of_reach: bool) {
        // SAFETY: the place and type are those of `TESObjectCELL`. 8 stands for one where things happen.
        unsafe { put(&self.cell, 0x44, if is_out_of_reach { 0_u8 } else { 8 }) };
    }

    /// Lets the game find a form by its number.
    pub fn know_form(&self, id: FormId, form: &GameForm) {
        KNOWN.with_borrow_mut(|known| known.forms.insert(id.0, form.address));
    }

    /// Lets the game find these answers by their numbers.
    pub fn know_forms_of(&self, answers: &[Link<Answer>]) {
        let forms = answers.iter().map(|answer| (answer.id.0, self.game_forms.0[&answer.id]));
        KNOWN.with_borrow_mut(|known| known.forms.extend(forms));
    }

    /// Both must remember the same about answers.
    pub fn check_memory(&self, memory: &Memory, answers: &[Link<Answer>]) {
        for &answer in answers {
            let theirs = self.game_forms.get(Some(answer)).unwrap();
            // SAFETY: the place and type are those of `TESTopicInfo`, and the signature is that of
            // `PlayerCharacter::HasSaidTopicInfo`.
            let (is_said, is_resting) = unsafe {
                let is_resting = self.game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_40eb_81b0);
                (theirs.get::<u8>(0x43) != 0, is_resting(self.player.address, theirs.address))
            };
            assert_eq!((memory.is_said(answer), memory.is_resting(answer)), (is_said, is_resting), "{answer:?}");
        }
    }

    /// Says who talks. Without a place in `references`, it is the player.
    pub fn set_talkers(&mut self, world: &mut World, speaker: Option<usize>) {
        let speaker_of_game = speaker.map_or(self.player.address, |place| self.references[place].address);
        KNOWN.with_borrow_mut(|known| known.talkers = [speaker_of_game, self.references[2].address]);
        world.speaker_is_actor = speaker == Some(0);
        let key = if speaker.is_none() { world.player } else { somebody() };
        world.talk.speaker = Some(key);
    }

    /// Says which two references have a handle, which is their place and one more.
    pub fn set_pair(&self, pair: [usize; 2]) {
        KNOWN.with_borrow_mut(|known| known.talkers = pair);
    }

    /// Lets the player remember a rumor.
    pub fn add_rumor(&self, answer: usize) {
        // SAFETY: the signature is that of `PlayerCharacter::AddRumorInfo`.
        unsafe {
            let add = self.game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40eb_89a0);
            add(self.player.address, answer);
        }
    }

    /// Says which topic the next answers go to that the game reads.
    pub fn set_waiting_room(&self, topic: &GameForm) {
        /// Where the game has the topic that the next answers belong to.
        const LAST_TOPIC: usize = 0x1_459d_b480;
        // SAFETY: the place and type are those of the original, which never frees topics.
        unsafe { self.game.global::<usize>(LAST_TOPIC).write(topic.address) };
    }

    /// Takes all answers out of a topic, which would only become long.
    pub fn forget_waiting(&self, topic: &GameForm) {
        // SAFETY: the number of answers in `TESTopic`.
        unsafe { put(topic, 0x60, 0_u32) };
    }

    /// The addresses of who talks.
    pub fn talkers(&self) -> [usize; 2] {
        KNOWN.with_borrow(|known| known.talkers)
    }

    /// Seeds the dice of the game.
    pub fn seed(&self, seed: u32) {
        // SAFETY: the signature is that of `BSRandom::Init`.
        unsafe { self.game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
    }

    /// Both must have thrown the same number of dice.
    pub fn check_dice(&self, ours: &mut Random) {
        // SAFETY: the signature is that of `BSRandom::UnsignedInt`.
        let theirs = unsafe { self.game.function::<unsafe extern "win64" fn() -> u32>(0x1_41b1_2cf0)() };
        assert_eq!(ours.number(), theirs);
    }

    /// Sets the calendar of the game.
    pub fn set_date(&self, date: Date) {
        // SAFETY: the places and types are those of the original.
        unsafe {
            *self.game.global::<u8>(0x1_45ac_73e1) = date.day as u8;
            *self.game.global::<f32>(0x1_45ac_73e4) = date.hour;
            *self.game.global::<u32>(0x1_45ac_73e8) = date.month;
            *self.game.global::<u32>(0x1_45ac_73ec) = date.year;
        }
    }

    /// Lets the game read a quest, as far as dialogue needs it.
    pub fn load_quest(&mut self, plugins: &Plugins, world: &mut World, quest: &Form<Quest>) -> GameForm {
        /// Where the quest has the conditions for its dialogue.
        const CONDITIONS: usize = 0x190;

        let raw = &plugins.records[&quest.id];
        let fields = Fields::new(&raw.data).map(Result::unwrap);
        // Behind this field, conditions are for something else.
        let fields = fields.take_while(|field| field.tag != Tag(*b"NEXT"));
        let wanted = [*b"DNAM", *b"CTDA", *b"CIS1", *b"CIS2"];
        let mut data: Vec<u8> =
            fields.filter(|part| wanted.contains(&part.tag.0)).flat_map(|part| field(part.tag, part.data)).collect();
        // The game only keeps the conditions when it gets there.
        data.extend(field(Tag(*b"NEXT"), &[]));
        let form = self.game_forms.load(&self.game, raw, quest.id, &data);
        world.number(&quest.data.conditions, form.address + CONDITIONS);
        form
    }

    /// Lets the game read a topic with its answers, and links them.
    pub fn load_topic(&mut self, plugins: &Plugins, world: &mut World, topic: &Form<Topic>) -> GameForm {
        /// Places of a topic.
        const BRANCH: usize = 0x38;
        const QUEST: usize = 0x40;
        const LABEL: usize = 0x48;
        /// Places of an answer.
        const GLOBAL: usize = 0x28;
        const PLACE: usize = 0x40;
        const CONDITIONS: usize = 0x38;
        type WithForm = unsafe extern "win64" fn(usize, usize);

        let game = &self.game;
        let raw = &plugins.records[&topic.id];
        let form = self.game_forms.load(game, raw, topic.id, &raw.data);
        let label = topic.data.occasion_label.filter(|_| topic.data.occasion == Topic::CUSTOM);
        // SAFETY: the places and types are those of `TESTopic`, and the signature that of `TESQuest::AddTopic`.
        unsafe {
            put(&form, BRANCH, self.game_forms.address(game, topic.data.branch));
            put(&form, QUEST, 0_usize);
            put(&form, LABEL, self.game_forms.address(game, label));
            if let Some(quest) = self.game_forms.get(topic.data.quest) {
                game.function::<WithForm>(0x1_405d_f8a0)(quest.address, form.address);
            }
        }
        let waiting_room = game.create_form(Topic::TAG).unwrap();
        self.set_waiting_room(&waiting_room);
        for &answer in &topic.data.answers {
            let raw = &plugins.records[&answer.id];
            let ours = plugins.forms.get(answer).unwrap();
            let answer_form = self.game_forms.load(game, raw, answer.id, &raw.data);
            self.forget_waiting(&waiting_room);
            world.number(&ours.data.conditions, answer_form.address + CONDITIONS);
            // SAFETY: the places and types are those of `TESTopic` and `TESTopicInfo`, and the signature that of
            // `TESTopic::InsertInfo`.
            unsafe {
                put(&answer_form, PLACE, u16::MAX);
                let global = self.game_forms.address(game, ours.data.reset_global);
                if let Some(link) = ours.data.reset_global {
                    put(&GameForm { address: global }, 0x30, value_of(&plugins.forms, link));
                }
                put(&answer_form, GLOBAL, global);
                let insert = game.function::<unsafe extern "win64" fn(usize, usize, u32) -> bool>(0x1_4061_9920);
                insert(form.address, answer_form.address, u32::MAX);
            }
        }
        // SAFETY: the signatures are those of `TESTopicInfo::SetParentInfoGroup` and `TESTopic::InitInfoTree`.
        unsafe {
            for &answer in &topic.data.answers {
                let group = plugins.forms.get(answer).unwrap().data.group;
                let answer = self.game_forms.get(Some(answer)).unwrap();
                let group = self.game_forms.get(group).map_or(0, |group| group.address);
                game.function::<WithForm>(0x1_4062_14a0)(answer.address, group);
            }
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4061_c3f0)(form.address);
        }
        form
    }
}

/// The same somebody each time, who is not the player.
pub fn somebody() -> ReferenceKey {
    World::new().talk.speaker.unwrap()
}

/// Another date, some hours later.
pub fn later(date: Date, hours: f32) -> Date {
    const DAYS: u32 = 30;

    let mut date = Date { hour: date.hour + hours, ..date };
    while date.hour >= 24.0 {
        date.hour -= 24.0;
        date.day += 1;
    }
    if date.day > DAYS {
        (date.day, date.month) = (date.day - DAYS, date.month + 1);
    }
    if date.month > 11 {
        (date.month, date.year) = (0, date.year + 1);
    }
    date
}

/// The link to an answer that the game gave.
pub fn link_of(address: usize) -> Option<Link<Answer>> {
    // SAFETY: the callers have the address of a form, which has its number there.
    (address != 0).then(|| Link::new(FormId(unsafe { GameForm { address }.get(0x14) })))
}
