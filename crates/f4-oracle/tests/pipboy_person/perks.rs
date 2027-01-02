//! The list of perks: made-up perks, whose ranks follow each other in all ways that the game leaves, and made-up ranks of
//! the player.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

use f4_core::random::Random;
use f4_formats::plugin;
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    condition::Condition,
    load_order::{Found, LoadOrder},
    perk::Perk,
};
use f4_gameplay::progress::{Chain, Player};
use f4_oracle::game::Game;
use f4_ui::pipboy::{
    data::{Group, Source, Tree},
    perks::{Perks, PerksPage},
    person::{News, Ranks},
};

use super::{
    Address, call,
    loaded::Loaded,
    locked,
    news::Movies,
    person::{Ours, describe, is_training, suits, with_all, with_person},
    player::dress,
    trees::Theirs,
    write, zeros,
};

const FIRST: u32 = 0x4000;
/// The sound of a perk has the number of the perk and this.
const SOUNDS: u32 = 0x8000;
const VERSION: u16 = 131;
/// Where the game has the object with all forms.
const ALL_FORMS: usize = 0x1_458c_f080;

/// A record of a perk, and the place of the next one.
struct Made {
    flags: u32,
    description: String,
    fields: Vec<u8>,
    next: Option<u32>,
}

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
}

fn text(tag: &[u8; 4], words: &str) -> Vec<u8> {
    field(tag, &[words.as_bytes(), &[0]].concat())
}

/// Perks in circles, which is how the ranks of a perk are linked, and perks alone.
fn made_up(random: &mut Random) -> Vec<Made> {
    const IS_DELETED: u32 = 1 << 5;
    let mut all = Vec::new();
    for _ in 0..220 {
        let (start, length) = (all.len() as u32, 1 + random.below(5));
        let is_linked = length > 1 || random.below(2) == 0;
        // Ranks need higher and higher levels, or all the same one, or any.
        let way = random.below(3);
        for place in 0..length {
            let next = is_linked.then_some(start + (place + 1) % length);
            let number = all.len() as u32;
            let level = [place * 10 + 1, 0, random.below(200)][way as usize] as u8;
            let data = [0, level, random.below(4) as u8, 1, u8::from(random.below(9) == 0)];
            let description = ["", "More damage.", "Zweihänder"][random.below(3) as usize];
            let description = if description.is_empty() { String::new() } else { format!("{description} {number}") };
            let fields = [
                if random.below(6) == 0 { Vec::new() } else { text(b"FULL", &format!("Perk {start}")) },
                text(b"DESC", &description),
                field(b"DATA", &data),
                next.map(|next| field(b"NNAM", &(FIRST + next).to_le_bytes())).unwrap_or_default(),
                if random.below(3) == 0 { field(b"SNAM", &(SOUNDS + number).to_le_bytes()) } else { Vec::new() },
                if random.below(2) == 0 { text(b"FNAM", &format!("Components/Perk{number}.swf")) } else { Vec::new() },
            ];
            let flags = if length == 1 && random.below(8) == 0 { IS_DELETED } else { 0 };
            all.push(Made { flags, description, fields: fields.concat(), next });
        }
    }
    all
}

fn numbers(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// The perks as a plugin, for our side.
fn read_plugin(perks: &[Made]) -> Forms {
    let record = |tag: &[u8; 4], flags: u32, id: u32, data: &[u8]| {
        [&tag[..], &numbers(&[data.len() as u32, flags, id, 0, VERSION.into()]), data].concat()
    };
    let head = record(b"TES4", 1, 0, &field(b"HEDR", &[&1.0_f32.to_le_bytes()[..], &numbers(&[0, 0x800])].concat()));
    let records: Vec<u8> =
        (FIRST..).zip(perks).flat_map(|(id, perk)| record(b"PERK", perk.flags, id, &perk.fields)).collect();
    let group = [b"GRUP", &numbers(&[records.len() as u32 + 24])[..], b"PERK", &[0; 12], &records].concat();
    let contents = [head, group].concat();

    let header = plugin::read(&contents).unwrap().0;
    let found = Found { name: "MadeUp.esm".to_owned(), written: SystemTime::UNIX_EPOCH, header };
    let order = LoadOrder::new(vec![found], &[], "*MadeUp.esm\n").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &contents, None).unwrap();
    forms
}

/// The perks of both sides. The game reads the same records.
pub fn perks(game: &Game) -> &'static Loaded {
    const ID: usize = 0x14;
    const FLAGS: usize = 0x10;
    const NEXT: usize = 0x80;
    const SOUND: usize = 0x88;
    static PERKS_OF_BOTH: OnceLock<Loaded> = OnceLock::new();
    PERKS_OF_BOTH.get_or_init(|| {
        // SAFETY: the game has a pointer there.
        let all_forms = unsafe { *game.global::<Address>(ALL_FORMS) };
        let made = made_up(&mut Random::new(21));
        let forms = read_plugin(&made);
        let theirs: Vec<Address> = (FIRST..)
            .zip(&made)
            .map(|(id, perk)| {
                let form = game.load_form_with(Perk::TAG, 0, VERSION, &perk.fields).address;
                write(form, ID, id);
                write(form, FLAGS, perk.flags);
                describe(form, &perk.description);
                form
            })
            .collect();
        // Reading a form takes the object with all forms away.
        // SAFETY: as above.
        unsafe { *game.global::<Address>(ALL_FORMS) = all_forms };
        for (number, (perk, form)) in made.iter().zip(&theirs).enumerate() {
            // What a form refers to is a number until the game links it.
            write(*form, NEXT, perk.next.map_or(0, |next| theirs[next as usize]));
            let sound = forms.perks.get(FormId(FIRST + number as u32)).and_then(|perk| perk.data.sound);
            let descriptor = zeros(0x40);
            write(descriptor, ID, SOUNDS + number as u32);
            write(*form, SOUND, if sound.is_some() { descriptor } else { 0 });
        }
        Loaded { forms, addresses: (FIRST..).zip(theirs).collect() }
    })
}

/// The rank that the player has of each perk.
static HELD: Mutex<Option<HashMap<FormId, u8>>> = Mutex::new(None);

fn held(perk: FormId) -> u8 {
    locked(&HELD).as_ref().and_then(|held| held.get(&perk).copied()).unwrap_or(0)
}

fn id_of(form: Address) -> FormId {
    FormId(super::read(form, 0x14))
}

/// `Actor::GetPerkRank`.
extern "win64" fn rank(_: Address, perk: Address) -> u8 {
    held(id_of(perk))
}

/// `BGSPerk::IsPerkAttainable`.
extern "win64" fn is_attainable(perk: Address, _: Address) -> bool {
    suits(id_of(perk))
}

/// `BGSPerk::GetSPECIALForPerk`. What is no training needs some of an attribute, or none of another actor value.
extern "win64" fn attribute(perk: Address, value: &mut Address, least: &mut u32) {
    let id = id_of(perk);
    (*value, *least) = match (is_training(id), id.0 % 2) {
        (true, _) => (1, 0),
        (false, 0) => (1, 3),
        (false, _) => (0, 0),
    };
}

/// `UIUtils::GetSPECIALIndex`.
extern "win64" fn place_of_attribute(value: Address) -> i32 {
    if value == 0 { -1 } else { 4 }
}

/// The player, for the ranks of perks as `f4_gameplay` has them.
struct Ranked;

impl Player for Ranked {
    fn rank(&self, perk: Link<Perk>) -> u8 {
        held(perk.id)
    }

    fn base_value(&self, _: Link<ActorValue>) -> f32 {
        unreachable!("only ranks matter")
    }

    fn permanent_value(&self, _: Link<ActorValue>) -> f32 {
        unreachable!("only ranks matter")
    }

    fn is_female(&self) -> bool {
        unreachable!("only ranks matter")
    }

    fn meets(&self, _: &Condition) -> bool {
        unreachable!("only ranks matter")
    }

    fn compared_with(&self, _: &Condition) -> f32 {
        unreachable!("only ranks matter")
    }
}

fn ranks_of(perk: &Form<Perk>, forms: &Forms) -> Ranks {
    let chain = Chain::of(perk, forms);
    let perks = chain.ranks().iter().map(|rank| Link::new(rank.id)).collect();
    Ranks { perks, count: chain.len(), held: chain.held(&Ranked) }
}

#[test]
#[ignore = "needs the game"]
fn perks_are_listed_the_same() {
    const PERKS: usize = 0x950;
    with_person(|loaded, game, player| {
        let perks = perks(game);
        let all: Vec<Address> = perks.forms.perks.iter().map(|perk| perks.address(perk.id)).collect();
        let list = [all.as_ptr().expose_provenance(), 0, all.len()];
        // SAFETY: the game has a pointer to the object with all forms there.
        write(unsafe { *game.global::<Address>(ALL_FORMS) }, PERKS, list);

        let random = &mut Random::new(31);
        let own = dress(player, random, loaded, game);
        let mut ours = Ours::new(perks, own);
        let (mut source, mut tree, theirs) = (Perks::default(), Tree::default(), Theirs::new(game));
        let refresh = |ours: &mut Ours| {
            let ranks = perks.forms.perks.iter().map(|perk| (perk.id, ranks_of(perk, &perks.forms)));
            ours.ranks = ranks.collect();
        };
        let compare = |tree: &Tree, when: &str| theirs.compare(tree, Group::Perks, when);
        let (mut shown, mut movies) = (0, Movies::new());
        let mut action = || {
            for series in 0..6 {
                let some = |random: &mut Random| [0, 0, 1, 2][random.below(4) as usize];
                *locked(&HELD) = Some(perks.forms.perks.iter().map(|perk| (perk.id, some(random))).collect());
                refresh(&mut ours);
                Source::<Ours>::clear(&mut source);
                tree.clear(tree.group(Group::Perks));
                source.fill(&mut tree, &ours, false);
                theirs.fill(&[Group::Perks]);
                compare(&tree, &format!("at the start of series {series}"));
                for step in 0..40 {
                    let perk = FormId(FIRST + random.below(all.len() as u32));
                    locked(&HELD).as_mut().unwrap().insert(perk, some(random));
                    refresh(&mut ours);
                    // The event has the owner behind something else, and then the perk.
                    theirs.tell(Group::Perks, 0x98, 0x1_40c3_36d0, &[0, perks.address(perk)]);
                    ours.news = vec![News::Rank(Link::new(perk))];
                    source.update(&mut tree, &ours);
                    compare(&tree, &format!("after the rank of {perk} in step {step} of series {series}"));
                    if step % 8 == 0 {
                        shown += movies.show_perks(game, &tree);
                        theirs.take_changes();
                        let _ = tree.take_changes();
                    }
                }
            }
        };
        let functions: [(usize, *const c_void); 4] = [
            (0x1_40da_6600, rank as *const c_void),
            (0x1_4057_0ef0, is_attainable as *const c_void),
            (0x1_4057_1690, attribute as *const c_void),
            (0x1_412c_1500, place_of_attribute as *const c_void),
        ];
        with_all(&functions, &mut action);
        assert!(shown > 1_000, "only {shown} perks were in the list of the movie");
        // The list goes now.
        // SAFETY: as above.
        write(unsafe { *game.global::<Address>(ALL_FORMS) }, PERKS, [0_usize; 3]);
    });
}

impl Movies {
    /// Hands the perks to the movies of both, and says how many are listed there.
    fn show_perks(&mut self, game: &Game, tree: &Tree) -> usize {
        PerksPage::write(tree, &self.info, &mut self.ours);
        call!(game, 0x1_40b9_87d0, fn(Address), self.menu);
        self.compare("for perks");
        self.count("PerksList")
    }
}
