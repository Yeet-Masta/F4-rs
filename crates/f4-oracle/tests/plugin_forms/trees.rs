//! Trees of camera paths and idles, and the shots of paths.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Forms, Link,
    camera::CameraPath,
    idle::Idle,
    store::extra::{Branch, Standing},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{list, load, record};

/// Where forms of a type have their place in a tree, and the game's functions for that.
struct Places {
    children: usize,
    parent: usize,
    previous: usize,
    make_children: usize,
    insert: usize,
    contains: usize,
    detach: usize,
}

const PATHS: Places = Places {
    children: 0x40,
    parent: 0x48,
    previous: 0x50,
    make_children: 0x1_404a_0280,
    insert: 0x1_404a_0750,
    contains: 0x1_404a_0a10,
    detach: 0x1_404a_0ae0,
};
const IDLES: Places = Places {
    children: 0x30,
    parent: 0x38,
    previous: 0x40,
    make_children: 0x1_405a_9ce0,
    insert: 0x1_405a_9540,
    contains: 0x1_405a_9780,
    detach: 0x1_405a_9820,
};

/// The items of a `NiFormArray`, without gaps.
fn items(address: usize) -> Vec<usize> {
    if address == 0 {
        return Vec::new();
    }
    let array = GameForm { address };
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        let items = GameForm { address: array.get(8) };
        (0..array.get::<u32>(0x14) as usize).map(|place| items.get(place * 8)).filter(|&item| item != 0).collect()
    }
}

/// Takes the gaps out of a `NiFormArray`. The original only does it before it uses one again, and counts places with
/// them in between.
fn close_gaps(game: &Game, array: usize) {
    // SAFETY: the signature of `NiTLargeArray<TESForm *>::Compact`.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_401e_2210)(array) };
}

thread_local! {
    /// The list of those without a parent, or of loose ones.
    static OTHERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How often the first one of a tree was taken out.
    static FIRST_ONES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

extern "win64" fn others(_: usize) -> usize {
    OTHERS.get()
}

extern "win64" fn remove_first(_: usize, _: usize) {
    FIRST_ONES.set(FIRST_ONES.get() + 1);
}

/// Changes a tree at random, for the port and in the game.
fn trees_change_the_same<T: Branch>(places: &Places, flags: impl Fn(&mut Random) -> u8, flags_of: fn(&T) -> u8) {
    const COUNT: u32 = 7;
    /// Where idles have their flags.
    const FLAGS: usize = 0x2a;
    let game = game();
    let mut random = Random::new(1);
    let is_idle = T::TAG == Idle::TAG;
    let mut counts = [0; 3];
    for _ in 0..1500 {
        let theirs: Vec<_> = (0..COUNT).map(|_| game.create_form(T::TAG).unwrap().address).collect();
        let first: Vec<_> = (0..COUNT).map(|_| flags(&mut random)).collect();
        let of_idle = |flags: u8| if is_idle { [0, 0, flags, 0, 0, 0] } else { [flags, 0, 0, 0, 0, 0] };
        let records: Vec<_> = (0x800..)
            .zip(&first)
            .map(|(id, &flags)| record(T::TAG, id, &[(b"DATA", of_idle(flags).to_vec())]))
            .collect();
        let mut forms: Forms = load(&records);
        let links: Vec<Link<T>> = (0x800..0x800 + COUNT).map(|id| Link::new(FormId(id))).collect();
        let place_of = |address: usize| links[theirs.iter().position(|&other| other == address).unwrap()];
        let mut children: Vec<Vec<Link<T>>> = vec![Vec::new(); COUNT as usize];
        // Loose ones are in a list of their own, and so are camera paths without a parent.
        let list = game.create_form(T::TAG).unwrap();
        // SAFETY: the signature of the original's function that makes a list for a form.
        let list =
            unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(places.make_children)(list.address) };
        OTHERS.set(list);
        let mut others = Vec::new();
        for (index, &address) in theirs.iter().enumerate() {
            let form = &forms.get(links[index]).unwrap().data;
            if is_idle {
                // SAFETY: an idle has its flags here.
                unsafe { ((address + FLAGS) as *mut u8).write(flags_of(form)) };
            }
            if !is_idle || form.standing(&forms) == Standing::Loose {
                others.push(links[index]);
                // SAFETY: the signature of `NiFormArray::InsertFormAt`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, u32, usize)>(0x1_401e_1fd0)(
                        list,
                        others.len() as u32 - 1,
                        address,
                    );
                }
            }
        }
        for _ in 0..12 {
            let [one, other] = [random.below(COUNT), random.below(COUNT)].map(|index| index as usize);
            let (parent, form) = (links[one], links[other]);
            let has_parent = |forms: &Forms| forms.get(form).unwrap().data.parent().is_some();
            if random.below(3) != 0
                && !has_parent(&forms)
                && !forms.is_in_branch(form, parent)
                && !others.contains(&form)
            {
                let count = children[one].len() as u32;
                let place = [u32::MAX, random.below(count + 1), random.below(count + 1)][random.below(3) as usize];
                forms.insert_below(parent, &mut children[one], (place != u32::MAX).then_some(place as usize), form);
                // SAFETY: the signature of `InsertChildAtIndex`.
                unsafe {
                    let insert: unsafe extern "win64" fn(usize, u32, usize) = game.function(places.insert);
                    insert(theirs[one], place, theirs[other]);
                    close_gaps(&game, GameForm { address: theirs[one] }.get(places.children));
                }
            } else if random.below(2) == 0 {
                let standing = forms.get(form).unwrap().data.standing(&forms);
                counts[standing as usize] += 1;
                let parent = forms.get(form).unwrap().data.parent();
                let of_parent = parent.and_then(|parent| links.iter().position(|&link| link == parent));
                let siblings = match (standing, of_parent) {
                    (Standing::Listed, Some(parent)) => &mut children[parent],
                    _ => &mut others,
                };
                forms.detach(siblings, form);
                // SAFETY: the signature of `DetachFromParent`.
                unsafe { game.function::<unsafe extern "win64" fn(usize)>(places.detach)(theirs[other]) };
            }
            // SAFETY: the signature of `ContainsChild`.
            let contains = unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(places.contains)(
                    theirs[one],
                    theirs[other],
                )
            };
            assert_eq!(forms.is_in_branch(parent, form), contains);
            assert_eq!(others, items(list).into_iter().map(place_of).collect::<Vec<_>>());
            for (index, &address) in theirs.iter().enumerate() {
                // SAFETY: the places and types are those of the original's classes.
                let (below, parent, previous) = unsafe {
                    let form = GameForm { address };
                    (form.get(places.children), form.get::<usize>(places.parent), form.get::<usize>(places.previous))
                };
                assert_eq!(children[index], items(below).into_iter().map(place_of).collect::<Vec<_>>());
                let link = |address: usize| (address != 0).then(|| place_of(address));
                let mut ours = forms.get(links[index]).unwrap().data.clone();
                assert_eq!((ours.parent(), *ours.previous_mut()), (link(parent), link(previous)));
                if is_idle {
                    // SAFETY: an idle has its flags here.
                    assert_eq!(flags_of(&ours), unsafe { GameForm { address }.get::<u8>(FLAGS) });
                }
            }
        }
    }
    println!("{counts:?} taken out of a list, as the first one, and as loose ones");
    assert!(counts[0] > 500 && (!is_idle || counts.iter().all(|&count| count > 500)));
}

#[test]
#[ignore = "needs the game's executable"]
fn camera_paths_move_in_their_tree_the_same() {
    // SAFETY: the signature of `GetRootPathArray`, which no other test here needs.
    unsafe { game().replace(0x1_404a_21e0, others as *const c_void) };
    trees_change_the_same::<CameraPath>(&PATHS, |_| 0, |_| 0);
}

#[test]
#[ignore = "needs the game's executable"]
fn idles_move_in_their_tree_the_same() {
    // SAFETY: the signatures of `GetLooseIdleArray` and `RemoveAsActionRoot`, which no other test here needs.
    unsafe {
        let mut game = game();
        game.replace(0x1_405a_af80, others as *const c_void);
        game.replace(0x1_405a_afb0, remove_first as *const c_void);
    }
    FIRST_ONES.set(0);
    trees_change_the_same::<Idle>(&IDLES, |random| random.below(4) as u8, |idle| idle.flags);
    assert!(FIRST_ONES.get() > 500);
}

#[test]
#[ignore = "needs the game's executable"]
fn shots_are_inserted_the_same() {
    /// Where paths have their shots, as a `BSSimpleList`.
    const SHOTS: usize = 0x28;
    let game = game();
    let mut random = Random::new(3);
    for _ in 0..2000 {
        let path = game.create_form(Tag(*b"CPTH")).unwrap();
        let mut ours = CameraPath::default();
        for shot in 0x900..0x908_u32 {
            let behind = [0, 0x900 + random.below(8)][random.below(2) as usize];
            ours.insert_shot(Link::new(FormId(shot)), FormId(behind).link());
            // SAFETY: the signature of `InsertShotAfter`, which only compares the addresses of shots.
            unsafe {
                let insert: unsafe extern "win64" fn(usize, usize, usize) = game.function(0x1_404a_0ba0);
                insert(path.address, shot as usize, behind as usize);
            }
            let theirs: Vec<_> = list(path.address + SHOTS).into_iter().map(|shot| shot as u32).collect();
            assert_eq!(ours.shots.iter().map(|shot| shot.id.0).collect::<Vec<_>>(), theirs);
        }
    }
}
