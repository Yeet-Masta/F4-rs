//! Where a weapon with its parts shoots, throws out casings, and is held.

use f4_core::random::Random;
use f4_formats::nif::Nif;
use f4_forms::instance::{Assembly, Attached, MadeWeapon};
use f4_oracle::{game::Game, scenes::SceneObject};
use f4_scene::parts::{Files, Order, Paint, Thing, Viewer, Whole, casing_exit, grip, muzzle, node_at, put_together};
use glam::{Mat3, Vec3};

use super::{
    Address, call,
    made_up::{mesh, some_parts},
    original, read,
    things::{FORMS, Owned, change_parts, contents, forget_made_up, make_up, sample, usual_parts},
    whole::{Found, compare, moved_nodes, same_tree},
    write, zeros,
};

/// Where the game throws out casings.
fn their_exit(game: &Game, weapon: Address) -> Option<(Vec3, Mat3)> {
    const NAME: usize = 0x1_458e_3f18;
    write(NAME, 0, original::name(game, "P-Casing"));
    let (is_found, place, turn) = (zeros(0x10), zeros(0x10), zeros(0x30));
    let visitor = zeros(0x20);
    for (offset, address) in [is_found, place, turn].into_iter().enumerate() {
        write(visitor, offset * 8, address);
    }
    call!(game, 0x1_4035_7c70, fn(Address, Address) -> u32, weapon, visitor);
    let rows: [[f32; 4]; 3] = read(turn, 0);
    let turn = Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]));
    read::<bool>(is_found, 0).then(|| (Vec3::from_array(read(place, 0)), turn))
}

/// Where the game has the place for a hand in the world.
fn their_grip(game: &Game, weapon: Address, grip: &str, hand: &[u8]) -> Option<(Address, Address)> {
    let found = [zeros(0x10), zeros(0x10)];
    let name = zeros(0x10);
    write(name, 0, original::name(game, grip));
    // It gives the address of the first thing on the grip, and that of the place.
    call!(
        game,
        0x1_4083_3c90,
        fn(Address, Address, *const u8, Address, Address),
        weapon,
        name,
        hand.as_ptr(),
        found[0],
        found[1]
    );
    let [object, place] = found.map(|found| read::<Address>(found, 0));
    (place != 0).then_some((object, place))
}

/// Compares where a hand holds something, and gives how many places there are: one or none.
fn compare_grip(game: &Game, ours: &Whole, theirs: SceneObject<'_>) -> u32 {
    let names = ["P-Foregrip", "P-Grip"];
    let found = names.iter().find_map(|name| their_grip(game, theirs.address(), name, b"P-HandLeft\0"));
    let held = grip(&ours.mesh, "P-HandLeft");
    assert_eq!(held.is_some(), found.is_some(), "{held:?}");
    let Some((held, (holder, place))) = held.zip(found) else { return 0 };
    let holder = theirs.all().into_iter().find(|object| object.address() == holder).unwrap();
    let [x, y, z]: [f32; 3] = read(place, 0x28);
    let point = original::world(holder).point(Vec3::new(x, y, z));
    assert!(is_near(held.translation, point), "{held:?} {point}");
    1
}

#[test]
#[ignore = "needs the game's executable and files"]
fn hands_find_the_same_places_on_grips() {
    let game = original::ready();
    let mut random = Random::new(4);
    let part = some_parts()[0];
    let path = FORMS.get(part).unwrap().data.model.model.path.as_deref().unwrap();
    let mut grips = 0;
    for _ in 0..3000 {
        let base = mesh(&mut random, &["Grip", "Foregrip"], [true, false, false]);
        make_up(path, mesh(&mut random, &["Grip", "Foregrip", "HandLeft", "HandLeft"], [true, true, true]));
        let attached = Attached { part, index: 0, rank: 1, is_disabled: false };
        let assembly = Assembly { parts: vec![attached], ..Assembly::default() };
        let paint = Paint::default();
        let thing =
            Thing { assembly: &assembly, paint, additions: None, viewer: Viewer::Anybody, order: Order::ThingLast };
        let ours = put_together(Nif::read(&base).unwrap(), &thing, &FORMS, &Owned).unwrap();
        let (theirs, _) = original::put_together(&game, &base, &thing, &[]);
        compare(&ours, theirs).unwrap();
        theirs.update(None);
        grips += compare_grip(&game, &ours, theirs);
    }
    forget_made_up();
    println!("{grips} grips");
    assert!(grips > 50, "{grips}");
}

fn is_near(one: Vec3, other: Vec3) -> bool {
    one.abs_diff_eq(other, 2e-5 * one.length().max(1.0))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_shoot_from_the_same_places() {
    let game = original::ready();
    let mut random = Random::new(3);
    let weapons: Vec<_> = FORMS.weapons.iter().collect();
    let [mut muzzles, mut exits] = [0; 2];
    for form in sample(weapons, 1) {
        let Some(path) = form.data.model.model.path.as_deref() else { continue };
        let (Some(file), Some(mut assembly)) = (contents(path), usual_parts(form.id, &mut random)) else { continue };
        for is_changed in [false, true] {
            if is_changed {
                change_parts(form.id, &mut assembly, &mut random);
            }
            let made = MadeWeapon::new(form, &assembly, &FORMS);
            let thing = Thing {
                assembly: &assembly,
                paint: (&form.data.model).into(),
                additions: Some(&made.additions),
                viewer: Viewer::Anybody,
                order: Order::ThingLast,
            };
            let ours = put_together(Owned.mesh(path).unwrap(), &thing, &FORMS, &Owned).unwrap();
            let (theirs, _) = original::put_together(&game, &file, &thing, &moved_nodes(Some(&made.additions)));
            let Found { pairs, .. } = compare(&ours, theirs).unwrap();
            theirs.place(&ours.mesh.get(ours.mesh.roots[0]).unwrap().placed().unwrap().transform);
            theirs.update(None);
            let about = || format!("{} {path}", form.id);
            let object = |block: Option<usize>| {
                block.map_or(0, |block| pairs.iter().find(|(other, _)| *other == block).unwrap().1.address())
            };

            let node = call!(
                game,
                0x1_4034_cf40,
                fn(Address, Address, Address, bool) -> Address,
                zeros(0x300),
                theirs.address(),
                0,
                true
            );
            assert_eq!(object(muzzle(&ours.mesh)), node, "{}", about());
            muzzles += u32::from(node != 0);

            let (ours_out, theirs_out) = (casing_exit(&ours.mesh), their_exit(&game, theirs.address()));
            assert_eq!(ours_out.is_some(), theirs_out.is_some(), "{}", about());
            if let Some((ours, (place, turn))) = ours_out.zip(theirs_out) {
                assert!(is_near(ours.translation, place), "{}: {ours:?} {place}", about());
                assert!(ours.rotation.abs_diff_eq(turn, 1e-5), "{}: {ours:?} {turn}", about());
                exits += 1;
            }

            assert_eq!(compare_grip(&game, &ours, theirs), 0, "{}: the owner has no such grip", about());
        }
    }
    println!("{muzzles} muzzles, {exits} exits");
    assert!(muzzles > 100 && exits > 20, "{muzzles} {exits}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn places_get_the_same_nodes() {
    const KINDS: [&str; 5] = ["AttachLight", "Arm|0", "Arm|1", "Arm", "Barrel"];
    let game = original::ready();
    let mut random = Random::new(5);
    let (mut new, mut old) = (0, 0);
    for round in 0..2000 {
        let file = mesh(&mut random, &KINDS, [true, false, false]);
        let mut ours = Nif::read(&file).unwrap();
        let before = ours.blocks.len();
        let theirs = original::load(&game, &file);
        theirs.update(None);
        let kind = KINDS[random.below(KINDS.len() as u32) as usize];
        let number = (random.below(2) == 0).then(|| random.below(4) as u8);
        let text = number.map(|number| format!("{number}\0").into_bytes());
        // `BSConnectPoint::FindOrCreateNode`.
        let node = call!(
            game,
            0x1_41d6_7e20,
            fn(Address, &Address, *const u8, Address, Address) -> Address,
            theirs.address(),
            &original::name(&game, &format!("C-{kind}")),
            text.as_ref().map_or(std::ptr::null(), |text| text.as_ptr()),
            0,
            0
        );
        let found = node_at(&mut ours, &format!("C-{kind}"), number);
        assert_eq!(found.is_some(), node != 0, "round {round}: {kind} {number:?}");
        // The tree is the same too, with the new node in it.
        let pairs = same_tree(&ours, theirs).unwrap_or_else(|problem| panic!("round {round}: {problem}"));
        let Some(found) = found else { continue };
        let (_, object) = pairs.iter().find(|(block, _)| *block == found).unwrap();
        assert_eq!(object.address(), node, "round {round}: {kind} {number:?}");
        *if found < before { &mut old } else { &mut new } += 1;
    }
    println!("{new} new nodes, {old} that were there");
    assert!(new > 200 && old > 10, "{new} {old}");
}
