//! The files that idles can be, for everything that records call them.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    ffi::{CString, c_char, c_void},
    fs,
};

use f4_animation::library::Idles;
use f4_core::random::Random;
use f4_gameplay::graphs::files::{Doer, Shelf, files_of};
use f4_oracle::{
    data,
    game::{game, text},
    shading::Memory,
};

use super::{
    Replaced,
    original::{Address, Path, Scrap, Text, functions},
    world::graph_files,
};

thread_local! {
    /// What the game could choose from last.
    static CHOICE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Whether there is an animation. About half are there, which depends on nothing but the name.
fn is_there(path: &str) -> bool {
    path.bytes().fold(0_u32, |sum, letter| sum.wrapping_mul(31).wrapping_add(letter.to_ascii_lowercase().into())) % 7
        < 3
}

unsafe extern "win64" fn exists(path: *const u8) -> bool {
    // SAFETY: the game gives a text that ends with a zero.
    is_there(&unsafe { text(path) })
}

/// Stands for `GetRandomFileName`: remembers what there is, and takes a file with the name `?`.
unsafe extern "win64" fn choose(_: Address, names: *const Scrap<Address>, path: *mut u8) -> bool {
    /// Where a `BSStaticStringT<260>` has the address of its letters, and then their number.
    const LETTERS: usize = 264;
    // SAFETY: the game gives a list of names and a place for a path, which has room for more letters.
    unsafe {
        let names = (*names).items();
        if names.is_empty() {
            return false;
        }
        let letters = path.byte_add(LETTERS).cast::<*mut [u8; 2]>();
        letters.read().write(*b"?\0");
        letters.add(1).cast::<u16>().write(1);
        // The names go when this is over. The letters of one are found by the game's own function.
        let letters: unsafe extern "win64" fn(*const Address) -> *const u8 =
            std::mem::transmute::<Address, _>(0x1_41b4_1fe0);
        CHOICE.set(names.iter().map(|name| text(letters(name))).collect());
    }
    true
}

/// The name of a label, which it has an address of here.
unsafe extern "win64" fn name_of_label(label: *const Memory) -> *const c_char {
    // SAFETY: the game gives one of our labels.
    unsafe { (*label).get(0x100) }
}

/// All names of idles with a part that is replaced, in the plugins of the owner. They have no other part than this one. The
/// game never ends for a `$` in front of something else, which other data in plugins has.
fn names() -> Vec<String> {
    let mut names = BTreeSet::new();
    for plugin in ["Fallout4.esm", "DLCRobot.esm", "DLCCoast.esm", "DLCNukaWorld.esm"] {
        let data = fs::read(data::folder().join(plugin)).unwrap();
        let is_letter = |byte: &u8| (b' '..=b'~').contains(byte);
        for (place, _) in data.iter().enumerate().filter(|(_, byte)| **byte == b'$') {
            // What is before a text is a header with its length.
            let start = data[..place].iter().rposition(|byte| !is_letter(byte)).map_or(0, |index| index + 1);
            let length = data[place..].iter().take_while(|byte| is_letter(byte)).count();
            let text = &data[start..place + length];
            if !data[place..].starts_with(b"$(Subgraph)") {
                continue;
            }
            let name = String::from_utf8_lossy(text).into_owned();
            if name.contains('\\') && name.matches('$').count() == 1 {
                names.insert(name);
            }
        }
    }
    names.into_iter().collect()
}

/// Names in small letters and in order. One that is there twice stays so, as it is chosen twice as often.
fn lower(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<_> = names.into_iter().map(|name| name.to_ascii_lowercase()).collect();
    names.sort_unstable();
    names
}

/// Changes how a name ends, or what stands in it, as most names of the game have the same.
fn with_other_end(mut name: String, pick: &mut impl FnMut(usize) -> usize) -> String {
    const OTHERS: [&str; 5] = [
        r"$(Subgraph)\$(Archetype)\$(Flavor)\*.hkx",
        r"$(Subgraph)\$(Archetype)\PoseA_*.hkx",
        r"$(Subgraph)\PoseA_*.hkx",
        r"A\$(Flavor).hkx",
        r"Plain\Idle.hkx",
    ];
    match pick(8) {
        0 => name.truncate(name.rfind('\\').unwrap() + pick(2)),
        1 => name = format!(r"{}\*.hkx", name.rsplit_once('\\').unwrap().0),
        2 => name = name.replace(r"\", "/"),
        3 => name = format!(r"$(Subgraph)\Idle\..\{}", name.rsplit_once('\\').unwrap().1),
        4 => name = name.replace("$(Subgraph)", r"$(Subgraph)\$(Archetype)"),
        5 => OTHERS[pick(OTHERS.len())].clone_into(&mut name),
        _ => {}
    }
    name
}

#[test]
#[ignore = "needs the game and its files"]
fn idles_can_be_the_same_files() {
    type Search = unsafe extern "win64" fn(
        *const Text,
        Address,
        *mut Path,
        *const Memory,
        *const Memory,
        bool,
        *mut Scrap<Text>,
        i32,
        bool,
        Address,
        bool,
    ) -> bool;
    const REPLACED: [(Address, *const c_void); 2] =
        [(0x1_4003_7840, choose as *const c_void), (0x1_4080_3620, exists as *const c_void)];
    let mut game = game();
    let behaviors = game.behaviors();
    let mut idles = Idles::default();
    for path in graph_files(behaviors, "DynamicIdleData").values() {
        idles.add(&behaviors.file(path).unwrap());
    }
    // SAFETY: the signatures of both functions.
    let _replaced = unsafe { Replaced::new(&mut game, &REPLACED) };
    let game = &*game;
    let names = names();
    assert!(names.len() > 150, "{}", names.len());
    let folders = [
        r"Actors\Character\Animations",
        r"Actors\Character\Animations\MT",
        r"Actors\Character\Animations\MT\Neutral",
        r"Actors\Character\Animations\Furniture\Bartending",
        r"Actors\Character\Animations\Furniture\Chair",
        r"Actors\Character\Animations\Furniture\Chair\Elderly",
        r"Actors\Character\Animations\Weapon\Pistol",
        r"Actors\Character\Animations\Nowhere",
        r"Actors\SuperMutant\Animations",
    ];
    let archetypes = [None, Some("AnimArchetypeNervous"), Some("AnimArchetypeFriendly"), Some("AnimArchetypeNobody")];
    let flavors = [None, Some("AnimFlavorCigarette"), Some("AnimFlavorNobody")];
    let label_functions = functions(&[(0x1d0, name_of_label as *const c_void)]);
    let random = &mut Random::new(9);
    let (mut several, mut replaced, mut usual, mut ways_out, mut others) = (0, 0, 0, 0, 0);
    for round in 0..6000 {
        let mut pick = |count: usize| random.below(count as u32) as usize;
        let name = with_other_end(names[pick(names.len())].clone(), &mut pick);
        let mut own: Vec<String> = Vec::new();
        for _ in 0..pick(4) {
            own.push(folders[pick(folders.len())].to_owned());
        }
        let (archetype, flavor) = (archetypes[pick(archetypes.len())], flavors[pick(flavors.len())]);
        let doer = Doer { folders: &own, archetype, flavor };
        let ours = files_of(&name, &doer, &Shelf { idles: &idles, exists: &is_there });

        let label = |name: Option<&str>| {
            let text = CString::new(name?).unwrap();
            let mut label = Memory::new();
            label.set(0x0, label_functions.as_ptr());
            label.set(0x100, text.as_ptr());
            Some((label, text))
        };
        let labels = [label(archetype), label(flavor)];
        let [archetype, flavor] = labels
            .each_ref()
            .map(|label| label.as_ref().map_or(std::ptr::null(), |(label, _)| std::ptr::from_ref(&**label)));
        let mut paths: Vec<_> = own.iter().map(|folder| Text::new(game, folder)).collect();
        let mut list = Scrap::empty();
        let mut path = Path::new(&CString::new(name.as_str()).unwrap());
        CHOICE.set(Vec::new());
        // SAFETY: the signature of `GetDynamicIdleFullFilePath`, which looks at nobody if it has the folders already.
        unsafe {
            list.point_to(&mut paths);
            let name = Text::new(game, &name);
            game.function::<Search>(0x1_40f9_3fb0)(
                &name,
                0,
                &raw mut *path,
                archetype,
                flavor,
                false,
                &raw mut list,
                0,
                false,
                0,
                false,
            );
        }
        let chosen = path.read();
        let about = format!("round {round}: {name}, {doer:?}");
        // A folder's files have no extension until one of them is chosen.
        let extended = |file: String| if file.ends_with(".hkx") { file } else { format!("{file}.hkx") };
        let theirs =
            if chosen.starts_with('?') { lower(CHOICE.take().into_iter().map(extended)) } else { lower([chosen]) };
        several += usize::from(theirs.len() > 1);
        replaced += usize::from(!theirs.contains(&name.to_ascii_lowercase()));
        let is_usual = name.contains("$(Archetype)") && theirs.iter().any(|file| file.contains(r"\neutral\"));
        usual += usize::from(is_usual);
        ways_out += usize::from(is_usual && doer.archetype.is_some());
        others += usize::from(theirs.iter().any(|file| file.contains(r"\alt_")));
        assert_eq!(lower(ours), theirs, "{about}");
    }
    assert!(several > 300 && replaced > 3000 && usual > 100, "{several}, {replaced}, {usual}");
    assert!(ways_out > 30 && others > 30, "{ways_out}, {others}");
}
