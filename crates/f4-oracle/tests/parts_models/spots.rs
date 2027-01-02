//! Where a weapon with its parts shoots, throws out casings, and is held.

use f4_core::{maths::Transform, random::Random};
use f4_forms::instance::MadeWeapon;
use f4_oracle::game::Game;
use f4_scene::parts::{Files, Order, Thing, Viewer, casing_exit, grip, muzzle, put_together};
use glam::{Mat3, Vec3};

use super::{
    Address, call, original, read,
    things::{FORMS, Owned, change_parts, contents, sample, usual_parts},
    whole::{Found, compare, moved_nodes},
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

fn is_near(one: Vec3, other: Vec3) -> bool {
    one.abs_diff_eq(other, 2e-5 * one.length().max(1.0))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_shoot_and_are_held_at_the_same_places() {
    const HAND: &[u8] = b"P-HandLeft\0";
    let game = original::ready();
    let mut random = Random::new(3);
    let weapons: Vec<_> = FORMS.weapons.iter().collect();
    let [mut muzzles, mut exits, mut grips] = [0; 3];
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

            let names = ["P-Foregrip", "P-Grip"];
            let found = names.iter().find_map(|name| their_grip(&game, theirs.address(), name, HAND));
            let held = grip(&ours.mesh, "P-HandLeft");
            assert_eq!(held.is_some(), found.is_some(), "{}", about());
            if let Some((held, (holder, place))) = held.zip(found) {
                let (_, holder) = pairs.iter().find(|(_, object)| object.address() == holder).unwrap();
                let [x, y, z]: [f32; 3] = read(place, 0x28);
                let world: Transform = original::world(*holder);
                assert!(is_near(held.translation, world.point(Vec3::new(x, y, z))), "{}", about());
                grips += 1;
            }
        }
    }
    println!("{muzzles} muzzles, {exits} exits, {grips} grips");
    assert!(muzzles > 100 && exits > 20, "{muzzles} {exits} {grips}");
}
