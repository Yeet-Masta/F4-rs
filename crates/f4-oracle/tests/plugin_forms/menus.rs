//! What plugins ask of menus.

use std::{cell::Cell, ffi::c_void};

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Link,
    equipment::{Ammo, Weapon},
    item::MiscItem,
    keyword::Keywords,
    magic::Ingestible,
};
use f4_oracle::game::game;
use f4_ui::{
    items::{KnownForms, Object, Thing, Worn},
    pipboy::extra::{Camera, Sight},
};
use f4_world::item::Item;

thread_local! {
    /// What the game gives to its camera: left, right, top, bottom, near, far.
    static SEEN: Cell<[f32; 6]> = const { Cell::new([0.0; 6]) };
}

/// Stands in for `NiCamera::SetViewFrustum`.
unsafe extern "win64" fn see(_: usize, frustum: *const [f32; 6]) {
    // SAFETY: the game gives the address of a `NiFrustum`.
    SEEN.set(unsafe { *frustum });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_camera_sees_the_same() {
    let mut game = game();
    // SAFETY: the signature is that of the original.
    unsafe { game.replace(0x1_41ba_c520, see as *const c_void) };
    let camera = [0_usize; 0x40];
    let manager = [0, 0, 0, camera.as_ptr().expose_provenance()];
    let mut random = Random::new(4);
    for round in 0..2000 {
        let mut settings = Camera::default();
        if round > 0 {
            settings = Camera {
                angle: 40.0 + random.unit() * 80.0,
                near: 1.0 + random.unit() * 20.0,
                far: 1000.0 + random.unit() * 20_000.0,
                width: 1 + random.below(4000),
                height: 1 + random.below(4000),
            };
            // SAFETY: these are the values of the settings, and nobody else reads them now.
            unsafe {
                *game.global::<f32>(0x1_438c_7bd8) = settings.angle;
                *game.global::<f32>(0x1_4377_c708) = settings.near;
                *game.global::<f32>(0x1_4377_c720) = settings.far;
                *game.global::<u32>(0x1_438c_a508) = settings.width;
                *game.global::<u32>(0x1_438c_a520) = settings.height;
            }
        }
        // SAFETY: of the manager, the game uses only the camera, and of that only what the test has.
        unsafe { game.function::<unsafe extern "win64" fn(*const usize)>(0x1_412b_7070)(manager.as_ptr()) };
        let Sight { right, top, near, far } = settings.sight();
        assert_eq!([-right, right, top, -top, near, far], SEEN.get(), "{settings:?}");
    }
}

/// Where the forms of ammunition, things that are eaten, and junk have their labels.
const LABELS: [(u8, usize); 3] = [(0x2c, 0x138), (0x30, 0x80), (0x23, 0x130)];

/// Stands in for `BGSKeywordForm::HasKeyword`, with a form that has one label or none.
unsafe extern "win64" fn has_label(labels: *const usize, label: usize, _: usize) -> bool {
    // SAFETY: the test has put the label behind the table.
    unsafe { *labels.add(1) == label }
}

/// Stands in for `PowerArmor::GetBatteryKeyword`.
unsafe extern "win64" fn battery() -> usize {
    BATTERY
}

const BATTERY: usize = 0x900;

thread_local! {
    static FOUND: Cell<Vec<(u32, u32)>> = const { Cell::new(Vec::new()) };
}

/// Stands in for what adds an entry to the list of the menu.
unsafe extern "win64" fn add(_: usize, count: u32, _: usize, stack: u32) {
    let mut found = FOUND.take();
    found.push((stack, count));
    FOUND.set(found);
}

#[test]
#[ignore = "needs the game's executable"]
fn fusion_cores_are_found_the_same() {
    let mut game = game();
    // SAFETY: the signatures are those of the original.
    unsafe {
        game.replace(0x1_401e_29b0, battery as *const c_void);
        game.replace(0x1_4126_7ed0, add as *const c_void);
    }
    let known = KnownForms { battery: Some(Link::new(FormId(BATTERY as u32))), ..KnownForms::default() };
    let functions = [0, has_label as *const () as usize];
    let item = Item::default();
    let mut random = Random::new(8);
    for kind in 0..4 {
        for label in [0, BATTERY, 0x901] {
            let labels = Keywords((label > 0).then(|| Link::new(FormId(label as u32))).into_iter().collect());
            let mut ammo = Form::<Ammo>::default();
            let mut food = Form::<Ingestible>::default();
            let mut junk = Form::<MiscItem>::default();
            let mut weapon = Form::<Weapon>::default();
            ammo.data.item.keywords.clone_from(&labels);
            food.data.magic.keywords.clone_from(&labels);
            junk.data.item.keywords.clone_from(&labels);
            weapon.data.equipment.keywords = labels;
            let object =
                [Object::Ammo(&ammo), Object::Ingestible(&food), Object::Misc(&junk), Object::Weapon(&weapon)][kind];

            let mut form = [0_usize; 0x200 / 8];
            // A weapon has its labels elsewhere, where nobody looks.
            let (number, place) = LABELS.get(kind).copied().unwrap_or((0x2b, 0x1a0));
            // SAFETY: it is in the form.
            unsafe { *form.as_mut_ptr().cast::<u8>().add(0x1a) = number };
            form[place / 8] = functions.as_ptr().expose_provenance();
            form[place / 8 + 1] = label;

            let counts: Vec<u32> = (0..random.below(4)).map(|_| 1 + random.below(50)).collect();
            let thing = |(stack, &count): (usize, &u32)| Thing {
                object,
                stack: stack as u16,
                count,
                item: &item,
                assembly: None,
                worn: Worn::empty(),
                is_worn_again: false,
                is_temporary: false,
                is_needed_by_quest: false,
                is_safe_from_thieves: false,
                has_reference: false,
                is_loose_part: false,
                name: "".into(),
                weight: 1.0,
                load: 1.0,
                price: 1,
            };
            let things: Vec<_> = counts.iter().enumerate().map(thing).collect();
            let ours: Vec<_> = known.batteries(&things).map(|thing| (u32::from(thing.stack), thing.count)).collect();

            // The stacks of an item of the original, each with the address of the next one.
            let mut stacks = vec![[0_usize; 5]; counts.len()];
            for place in (0..stacks.len()).rev() {
                let next = stacks.get(place + 1).map_or(0, |stack| stack.as_ptr().expose_provenance());
                stacks[place][2] = next;
                stacks[place][4] = counts[place] as usize;
            }
            let first = stacks.first().map_or(0, |stack| stack.as_ptr().expose_provenance());
            let entry = [form.as_ptr().expose_provenance(), first];
            let mut collector = [0_usize; 8];
            // SAFETY: the objects have all that the game uses of them.
            unsafe {
                type Collect = unsafe extern "win64" fn(*mut usize, *const usize) -> u32;
                game.function::<Collect>(0x1_4126_9190)(collector.as_mut_ptr(), entry.as_ptr());
            }
            assert_eq!(ours, FOUND.take(), "{kind} {label:x}");
            assert_eq!(ours.len(), if kind < 3 && label == BATTERY { counts.len() } else { 0 });
        }
    }
}
