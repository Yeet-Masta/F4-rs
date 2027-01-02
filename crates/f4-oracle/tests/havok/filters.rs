//! What collides with what, against the game's own filter.

use std::{collections::HashMap, fs, sync::Arc, time::SystemTime};

use f4_core::{maths::Transform, random::Random};
use f4_formats::plugin;
use f4_forms::{
    Forms,
    form::Link,
    landscape::GroundTexture,
    load_order::{Found, LoadOrder},
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Body, Filter, Layers, Motion, Pose, Shape, Sought, System, World, body};
use f4_scene::collision;
use glam::Vec3;

use super::original;

/// A filter with few groups and the layers that are special, so that each case comes up.
fn any_filter(random: &mut Random) -> Filter {
    const SPECIAL: [u8; 6] = [Layers::BIPED, 12, Layers::CHARACTER, Layers::DEAD_BIPED, Layers::BIPED_ALONE, 63];
    let layer = if random.below(4) == 0 { random.below(64) as u8 } else { SPECIAL[random.below(6) as usize] };
    Filter {
        layer,
        part: random.below(32) as u8,
        group: [0, 1, 1, 2, 2, u16::MAX][random.below(6) as usize],
        is_linked: random.below(3) == 0,
        is_off: random.below(20) == 0,
    }
}

fn any_bits(random: &mut Random) -> u64 {
    u64::from(random.number()) << 32 | u64::from(random.number())
}

#[test]
#[ignore = "needs the game's executable"]
fn filters_decide_as_in_the_game() {
    let game = game();
    game.havok();
    let mut random = Random::new(1);
    let mut collided = 0;
    for _ in 0..50 {
        let layers = Layers {
            // Three of four bits are set, so that other rules decide often enough.
            collides: std::array::from_fn(|_| any_bits(&mut random) | any_bits(&mut random)),
            triggers: 1 << 12 | 1 << random.below(64),
        };
        original::set_layers(&game, &layers);
        for _ in 0..4000 {
            let [one, other] = [(); 2].map(|()| any_filter(&mut random));
            let theirs = original::collide(&game, one, other);
            assert_eq!(layers.collide(one, other), theirs, "{one:?} and {other:?}");
            assert_eq!(layers.finds(Sought { filter: one, layers: None }, other), theirs);
            collided += u32::from(theirs);
            let named = any_bits(&mut random);
            let ours = layers.finds(Sought { filter: one, layers: Some(named) }, other);
            assert_eq!(ours, original::finds(&game, one, named, other), "{one:?} finds {other:?} in {named:#x}");
        }
    }
    assert!((50_000..150_000).contains(&collided), "{collided} of 200000 collide");
}

/// All pairs of limbs that are in the same body.
#[test]
#[ignore = "needs the game's executable"]
fn limbs_collide_as_in_the_game() {
    let game = game();
    game.havok();
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    original::set_layers(&game, &layers);
    let limb = |part| Filter { layer: Layers::BIPED, part, group: 3, ..Filter::default() };
    for one in 0..32 {
        for other in 0..32 {
            let theirs = original::collide(&game, limb(one), limb(other));
            assert_eq!(layers.collide(limb(one), limb(other)), theirs, "parts {one} and {other}");
        }
    }
}

/// The forms of all plugins.
fn forms() -> Forms {
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    order.plugins().iter().for_each(|plugin| forms.load(plugin, &contents[&plugin.name], None).unwrap());
    forms
}

/// The layers that we and the game make of these forms.
fn both_layers(game: &Game, forms: &Forms) -> [Layers; 2] {
    original::reset_layers(game);
    let places: HashMap<_, _> = forms.collision_layers.iter().zip(0..).map(|(form, place)| (form.id, place)).collect();
    let records = forms.collision_layers.iter().map(|form| {
        let others = form.data.collides_with.iter().flatten().filter_map(|other| places.get(&other.id).copied());
        (form.data.index, form.data.flags, others.collect())
    });
    let records: Vec<_> = records.collect();
    [collision::layers(forms), original::take_layers(game, &records)]
}

/// The forms of a plugin with these collision layers: the number, the flags, and the places of others in this list.
fn forms_of(layers: &[(u32, u32, Vec<u32>)]) -> Forms {
    const FIRST: u32 = 0x800;
    let record = |tag: &str, id: u32, fields: &[(&str, &[u8])]| {
        let length = |contents: &[u8]| (contents.len() as u16).to_le_bytes();
        let fields: Vec<_> =
            fields.iter().map(|(tag, contents)| [tag.as_bytes(), &length(contents), contents].concat()).collect();
        let data = fields.concat();
        let head = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
        [tag.as_bytes(), head.as_flattened(), &data].concat()
    };
    let mut contents = record("TES4", 0, &[("HEDR", &[0; 12])]);
    for ((index, flags, others), id) in layers.iter().zip(FIRST..) {
        let others: Vec<u8> = others.iter().flat_map(|other| (FIRST + other).to_le_bytes()).collect();
        let fields: [(&str, &[u8]); 3] =
            [("BNAM", &index.to_le_bytes()), ("GNAM", &flags.to_le_bytes()), ("CNAM", &others)];
        contents.extend(record("COLL", id, &fields));
    }
    let (header, _) = plugin::read(&contents).unwrap();
    let found = Found { name: "Fallout4.esm".into(), written: SystemTime::UNIX_EPOCH, header };
    let order = LoadOrder::new(vec![found], &[], "").unwrap();
    let mut forms = Forms::default();
    forms.load(&order.plugins()[0], &contents, None).unwrap();
    forms
}

/// Made-up layers, of which many have the same number. No plugin of the game has such.
#[test]
#[ignore = "needs the game's executable"]
fn layers_with_the_same_number_are_the_same() {
    const COUNT: u32 = 60;
    let mut random = Random::new(3);
    let game = game();
    game.havok();
    for _ in 0..50 {
        let layers = (0..COUNT).map(|_| {
            let others = (0..random.below(12)).map(|_| random.below(COUNT)).collect();
            (random.below(64), random.below(4), others)
        });
        let layers: Vec<_> = layers.collect();
        let forms = forms_of(&layers);
        assert_eq!(forms.collision_layers.iter().len(), layers.len());
        let [ours, theirs] = both_layers(&game, &forms);
        // The game has answers of its own for layers without a record. The main plugin has one for each of those.
        for (index, _, _) in layers {
            let index = index as usize;
            assert_eq!(ours.collides[index], theirs.collides[index], "{index}");
        }
        assert_eq!(ours.triggers, theirs.triggers);
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn plugins_say_what_collides() {
    let forms = forms();
    let game = game();
    game.havok();
    assert!(forms.collision_layers.iter().len() > 50);
    let [ours, theirs] = both_layers(&game, &forms);
    for (layer, (ours, theirs)) in ours.collides.iter().zip(theirs.collides).enumerate() {
        assert_eq!(*ours, theirs, "{layer}: {ours:#x} {theirs:#x}");
    }
    assert_eq!(ours.triggers, theirs.triggers);
    assert!(ours.triggers != 0);

    // The numbers of materials, for which the ground has sorts of it.
    let mut count = 0;
    for ground in &forms.ground_textures {
        let Some(material) = ground.data.material.and_then(|material| forms.get(material)) else { continue };
        let name = std::ffi::CString::new(material.data.name.clone()).unwrap();
        let mut form = Memory::new();
        // SAFETY: the signatures of the constructor of `BSFixedString` and of `BGSMaterialType::CalcMaterialID`.
        unsafe {
            let make: unsafe extern "win64" fn(*mut u8, *const i8) = game.function(0x1_41b4_1d40);
            make((&raw mut *form).cast::<u8>().add(0x60), name.as_ptr());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_404b_36f0)(&raw mut *form);
        }
        assert_eq!(collision::surface(Some(Link::<GroundTexture>::new(ground.id)), &forms), form.get::<u32>(0x68));
        count += 1;
    }
    assert!(count > 50, "{count}");
}

#[test]
#[ignore = "needs the game's executable"]
fn things_get_the_same_groups() {
    /// So many that the numbers of groups begin again.
    const THINGS: u32 = 100_000;
    const SHARED: [u8; 3] = [Layers::TREES, Layers::WATER, Layers::TERRAIN];
    let mut game = game();
    game.havok();
    original::reset_layers(&game);
    let mut random = Random::new(7);
    let shape = Arc::new(Shape::Sphere { center: Vec3::ZERO, radius: 1.0 });
    let mut ours = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    for thing in 0..THINGS {
        let filters = (0..=random.below(3)).map(|_| {
            let layer = if random.below(8) == 0 { SHARED[random.below(3) as usize] } else { random.below(64) as u8 };
            let group = if random.below(20) == 0 { random.below(0x1_0000) as u16 } else { 0 };
            Filter { layer, group, part: random.below(32) as u8, ..Filter::default() }
        });
        let filters: Vec<_> = filters.collect();
        let body = |&filter: &Filter| Body {
            shape: Arc::clone(&shape),
            materials: Vec::new(),
            pose: Pose::default(),
            motion: Motion::Fixed,
            mass: body::Mass::default(),
            shape_mass: None,
            damping: body::Damping::default(),
            top_speed: body::TopSpeed::default(),
            filter,
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        };
        let system = System { bodies: filters.iter().map(body).collect(), joints: Vec::new() };
        let key = ours.add(&system, &Transform::IDENTITY);
        let given = ours.bodies(key).iter().map(|&body| original::bits(ours.filter(body).unwrap()));
        let given: Vec<_> = given.collect();
        ours.remove(key);
        let bits: Vec<_> = filters.into_iter().map(original::bits).collect();
        assert_eq!(given, original::add_thing(&mut game, &bits), "thing {thing}: {bits:x?}");
    }
}
