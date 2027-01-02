//! For which faction somebody sells, and who opens the menu for trade.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, atomic::Ordering::Relaxed},
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    faction::Faction,
    load_order::{Plugin, Slot},
};
use f4_gameplay::{
    factions::vendors::{self, Selling},
    inventory::trade::opening::{self, Counter},
};
use f4_world::{ActorKey, Message, MessageKind, Payload, Reference, References};

use super::{
    Address, call, locked,
    player::{IS_AT_POWER_ARMOR, mixed},
    read, rounds,
    world::{MERCHANT, TOLD, World, with_world},
    write, zeros,
};

/// The factions of whoever sells.
static FACTIONS: Mutex<Vec<Address>> = Mutex::new(Vec::new());
/// Whether they are at a place.
static IS_THERE: Mutex<Option<HashMap<Address, bool>>> = Mutex::new(None);
static HAS_MESSAGE: Mutex<bool> = Mutex::new(false);

/// What puts the factions of a person's base into an array with room for 128 of them.
extern "win64" fn give_factions(array: Address, _: Address) {
    const COUNT: usize = 0x408;
    let factions = locked(&FACTIONS).clone();
    for (place, faction) in factions.iter().enumerate() {
        write(array, 8 + place * 8, *faction);
    }
    write(array, COUNT, factions.len() as u32);
}

/// `PackageLocation::IsAtLocation`, which a test of places compares.
extern "win64" fn is_there(place: Address, _: Address, radius: u32) -> bool {
    assert_eq!(radius, RADIUS);
    locked(&IS_THERE).as_ref().unwrap()[&place]
}

/// `UIMessageQueue::HasMessage`
extern "win64" fn has_message() -> bool {
    *locked(&HAS_MESSAGE)
}

/// `UIMessageQueue::AddMessage`, with the merchant.
extern "win64" fn send(_: Address, _: Address, kind: u32, _: Address) {
    assert_eq!(kind, 1);
    locked(&TOLD).push("show".to_owned());
}

extern "win64" fn nothing() -> usize {
    0
}

/// How far from their place people may be.
const RADIUS: u32 = 300;

/// The functions of the game that only these tests replace.
pub fn replacements() -> [(usize, *const c_void); 5] {
    [
        (0x1_4014_8010, give_factions as *const c_void),
        (0x1_4072_83a0, is_there as *const c_void),
        (0x1_4204_cc90, has_message as *const c_void),
        (0x1_40af_f9d0, send as *const c_void),
        // `Script::ParseParameters`
        (0x1_404e_37d0, nothing as *const c_void),
    ]
}

/// Forms of four factions that sell at some hours, some of them at a place, and what their records say.
fn some_factions(random: &mut Random) -> (Forms, Vec<FormId>) {
    let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    let ids: Vec<_> = (0x800..0x804).map(FormId).collect();
    for id in &ids {
        let flags = if random.below(5) == 0 { 0 } else { Faction::VENDOR };
        let hours = [random.below(12) as u16, 10 + random.below(15) as u16];
        let values =
            [&hours.map(u16::to_le_bytes).concat()[..], &RADIUS.to_le_bytes(), &[1, random.below(2) as u8, 1, 0]]
                .concat();
        let mut data = [field(b"DATA", &flags.to_le_bytes()), field(b"VENV", &values)].concat();
        if random.below(2) == 0 {
            const AT_THEMSELVES: u32 = 12;
            data.extend(field(b"PLVD", &[AT_THEMSELVES, 0, 0, 0].map(u32::to_le_bytes).concat()));
        }
        contents.extend(b"FACT");
        contents.extend([data.len() as u32, 0, id.0, 0, 131].map(u32::to_le_bytes).concat());
        contents.extend(data);
    }
    let (header, slot) = (Header::default(), Slot::Normal(0));
    let plugin = Plugin { name: "made up.esm".to_owned(), header, slot, masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &contents, None).unwrap();
    (forms, ids)
}

/// Somebody with several factions sells for the same one, while hours go by, conditions change and they walk around.
#[test]
#[ignore = "needs the game's files"]
fn the_same_faction_is_found() {
    /// Where the game has the hour and the seconds of play.
    const HOUR: usize = 0x1_45ac_73e4;
    const SECONDS: usize = 0x1_45ac_7a08;
    /// Where an actor has the seconds when all were asked, and what it is before that.
    const ASKED: usize = 0x3a4;
    const NEVER: f32 = f32::MIN;
    const SELLS_FOR: usize = 0x330;
    /// Where a faction has its flags, and all about trade.
    const FLAGS: usize = 0x58;
    const HOURS: usize = 0xa8;
    const TRADES_ALL_BUT: usize = 0xb1;
    const PLACE: usize = 0xb8;
    const CONDITIONS: usize = 0xc0;
    /// Where a condition has its function.
    const FUNCTION: usize = 0x18;

    let (mut found, mut changed, mut offers) = (0, 0, 0);
    with_world(|world: &World<'_>| {
        for round in 0..rounds(300) {
            let random = &mut Random::new(round);
            let (forms, ids) = some_factions(random);
            let merchant = world.reference(MERCHANT, zeros(0x200), true);
            write(merchant, ASKED, NEVER);
            let there: Vec<_> = ids
                .iter()
                .map(|&id| {
                    let (theirs, ours) = (zeros(0x200), forms.factions.get(id).unwrap());
                    write(theirs, 0x14, id.0);
                    write(theirs, FLAGS, ours.data.flags);
                    write(theirs, HOURS, ours.data.vendor.hours);
                    write(theirs, HOURS + 4, ours.data.vendor.radius);
                    write(theirs, TRADES_ALL_BUT, ours.data.vendor.list_is_exceptions);
                    write(theirs, PLACE, if ours.data.vendor.location.is_some() { zeros(0x40) } else { 0 });
                    let condition = zeros(0x40);
                    write(condition, 0, zeros(0x40));
                    write(theirs, CONDITIONS, condition);
                    theirs
                })
                .collect();
            locked(&FACTIONS).clone_from(&there);
            let factions: Vec<_> = ids.iter().map(|&id| Link::<Faction>::new(id)).collect();

            let mut selling = Selling::default();
            let (mut now, mut hour) = (random.below(50) as f32, random.below(24) as f32);
            for step in 0..20 {
                now += [0.0, 5.0, 19.5, 20.0, 40.0][random.below(5) as usize];
                hour = [hour, (hour + 1.5) % 24.0][random.below(2) as usize];
                let (mut is_there, mut holds) = (HashMap::new(), HashMap::new());
                for (&id, &faction) in ids.iter().zip(&there) {
                    // Whether a condition holds depends on its function for the stand-in of `player`.
                    let function = random.below(40) as u16;
                    write(read::<Address>(read(faction, CONDITIONS), 0), FUNCTION, function);
                    holds.insert(id, !mixed(&[function.into()]).is_multiple_of(3));
                    is_there.insert(read::<Address>(faction, PLACE), random.below(3) > 0);
                }
                // SAFETY: the game has numbers there.
                unsafe { (*world.game.global(HOUR), *world.game.global(SECONDS)) = (hour, now) };
                let place_of: HashMap<_, _> = ids.iter().zip(&there).map(|(&id, &it)| (id, read(it, PLACE))).collect();
                *locked(&IS_THERE) = Some(is_there.clone());

                let before = selling.faction();
                let offers_there = call!(world.game, 0x1_40d9_6f20, fn(Address) -> bool, merchant);
                let ours = selling.update(now, &factions, &forms, |faction| {
                    vendors::sells_now(
                        &faction.data,
                        hour,
                        |_| holds[&faction.id],
                        |_, radius| {
                            assert_eq!(radius, RADIUS);
                            is_there[&place_of[&faction.id]]
                        },
                    )
                });
                let theirs: Address = read(merchant, SELLS_FOR);
                let theirs = (theirs != 0).then(|| FormId(read(theirs, 0x14)));
                assert_eq!(ours.map(|faction| faction.id), theirs, "round {round}, step {step}: {now} {hour}");
                let is_offering = ours.is_some_and(|faction| vendors::offers_services(&faction.data.vendor));
                assert_eq!(is_offering, offers_there, "round {round}, step {step}");
                offers += u32::from(is_offering);
                found += u32::from(ours.is_some());
                changed += u32::from(before != selling.faction());
            }
        }
    });
    println!("found {found} times, and {changed} times another one than before");
    assert!(found > 500 && changed > 500 && offers > 500 && offers < found);
}

/// What the port does when somebody opens the menu.
struct Ours {
    somebody: ActorKey,
    /// A thing through which somebody talks.
    intercom: Option<FormId>,
    is_open: bool,
    done: Vec<String>,
}

impl Counter for Ours {
    fn actor(&self, who: FormId) -> Option<ActorKey> {
        (who == MERCHANT).then_some(self.somebody)
    }

    fn voice_of(&self, thing: FormId) -> Option<ActorKey> {
        (Some(thing) == self.intercom).then_some(self.somebody)
    }

    fn is_open(&self, menu: &Name) -> bool {
        assert_eq!(*menu, Name::new("BarterMenu"));
        self.is_open
    }

    fn stop_talking(&mut self, _: ActorKey) {
        self.done.push("stop".to_owned());
    }

    fn send(&mut self, message: Message) {
        assert_eq!((message.kind, message.payload), (MessageKind::Show, Payload::Reference(self.somebody.into())));
        self.done.push("show".to_owned());
    }
}

/// Scripts and the console open the menu with the same people, and only if it is not open.
#[test]
#[ignore = "needs the game's files"]
fn the_same_people_trade() {
    /// Where the game has the player.
    const PLAYER_HERE: usize = 0x1_45aa_4388;
    /// Where a thing through which somebody talks has them.
    const SPEAKER: usize = 0x148;
    const THING: FormId = FormId(0x0100_0055);
    let mut references = References::default();
    let key = references.add(Reference::actor(MERCHANT)).unwrap();
    let somebody = references.actor(key).unwrap();

    with_world(|world| {
        let merchant = world.reference(MERCHANT, zeros(0x200), true);
        let intercom = world.game.create_form(Tag(*b"TACT")).unwrap().address;
        write(intercom, SPEAKER, merchant);
        let silent = world.game.create_form(Tag(*b"TACT")).unwrap().address;
        let [intercom, silent] = [intercom, silent].map(|base| world.reference(THING, base, false));
        // SAFETY: the game has a pointer to the player there.
        let player = unsafe { *world.game.global::<Address>(PLAYER_HERE) };
        let chosen = [
            (0, None),
            (player, Some(f4_gameplay::inventory::moving::PLAYER)),
            (merchant, Some(MERCHANT)),
            (intercom, Some(THING)),
            (silent, Some(THING)),
        ];
        for (is_open, has_message) in [(false, false), (true, false), (false, true)] {
            IS_AT_POWER_ARMOR.store(is_open, Relaxed);
            *locked(&HAS_MESSAGE) = has_message;
            let mut ours = Ours { somebody, intercom: None, is_open: is_open || has_message, done: Vec::new() };
            for (theirs, chosen) in chosen {
                locked(&TOLD).clear();
                call!(
                    world.game,
                    0x1_4050_0490,
                    fn(Address, Address, Address, Address, Address, Address, Address, &mut u32) -> bool,
                    0,
                    0,
                    theirs,
                    0,
                    0,
                    0,
                    0,
                    &mut 0
                );
                ours.intercom = (theirs == intercom).then_some(THING);
                opening::open_by_command(&mut ours, chosen);
                assert_eq!(std::mem::take(&mut ours.done), *locked(&TOLD), "{chosen:?} {is_open} {has_message}");
            }
            locked(&TOLD).clear();
            call!(world.game, 0x1_4138_b680, fn(Address, Address, Address), 0, 0, merchant);
            opening::open(&mut ours, somebody);
            assert_eq!(ours.done, *locked(&TOLD));
            assert_eq!(ours.done.is_empty(), is_open || has_message);
        }
        IS_AT_POWER_ARMOR.store(false, Relaxed);
    });
}
