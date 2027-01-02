//! Whole things: the same tree, with the same meshes at the same places, and the same materials.

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_forms::{
    FormId,
    instance::{Additions, Assembly, Buildable, MadeArmor, MadeWeapon},
    keyword::call::ModelCall,
};
use f4_oracle::{game::Game, scenes::SceneObject};
use f4_scene::{
    mesh::extra,
    parts::{Files, Order, Paint, Thing, Viewer, Whole, put_together},
};

use super::{
    Address, original, read,
    things::{FORMS, Owned, change_parts, contents, is_seen, sample, usual_parts},
};

/// Fields of a node: its children, and how many places for some it has.
const CHILDREN: usize = 0x128;
const PLACES: usize = 0x132;

/// Goes through both trees, and gives each pair of objects that are at the same place, from top to bottom.
fn pairs<'a>(
    mesh: &Nif,
    ours: usize,
    theirs: SceneObject<'a>,
    found: &mut Vec<(usize, SceneObject<'a>)>,
) -> Result<(), String> {
    let about =
        || format!("{:?} {} {}", mesh.blocks[ours].placed().map(|placed| placed.object.name), ours, theirs.name());
    if !mesh.blocks[ours].placed().unwrap().object.name.eq_ignore_ascii_case(&theirs.name()) {
        return Err(format!("names: {}", about()));
    }
    found.push((ours, theirs));
    let Some(node) = mesh.blocks[ours].node() else {
        return if theirs.is("NiNode") { Err(format!("no node: {}", about())) } else { Ok(()) };
    };
    let places = usize::from(read::<u16>(theirs.address(), PLACES));
    let children: Address = read(theirs.address(), CHILDREN);
    let addresses: Vec<Address> = (0..places).map(|place| read(children, place * 8)).collect();
    let is_there = |child: &Option<usize>| child.is_some_and(|child| is_seen(&mesh.blocks[child]));
    let mine: Vec<Option<usize>> =
        node.children.iter().map(|child| child.0.filter(|&child| is_there(&Some(child)))).collect();
    let trimmed = |list: Vec<bool>| list.iter().rposition(|&is_there| is_there).map_or(0, |last| last + 1);
    let count = trimmed(mine.iter().map(Option::is_some).collect());
    if count != trimmed(addresses.iter().map(|&address| address != 0).collect()) {
        let names = |mine: &[Option<usize>]| {
            mine.iter()
                .map(|child| child.map(|child| mesh.blocks[child].placed().unwrap().object.name))
                .collect::<Vec<_>>()
        };
        return Err(format!("children of {}: {:?}, and {} in the game", about(), names(&mine), addresses.len()));
    }
    for (&mine, &address) in mine.iter().zip(&addresses) {
        match mine {
            None if address == 0 => {}
            Some(child) if address != 0 => {
                // SAFETY: a node has the addresses of objects as its children.
                let theirs = unsafe { theirs_at(theirs, address) };
                pairs(mesh, child, theirs, found)?;
            }
            _ => return Err(format!("another place is free: {}", about())),
        }
    }
    Ok(())
}

/// # Safety
///
/// There must be an object.
unsafe fn theirs_at(other: SceneObject<'_>, address: Address) -> SceneObject<'_> {
    let holder = [address];
    let offset = holder.as_ptr().expose_provenance().wrapping_sub(other.address());
    // SAFETY: this reads the address from the list above.
    unsafe { other.at(offset) }
}

/// Where the game has an object, relative to what it hangs on.
pub fn place(object: SceneObject<'_>) -> Transform {
    original::place_at(object.address() + 0x30)
}

/// Whether two places are the same but for rounding.
pub fn is_same_place(ours: &Transform, theirs: &Transform) -> bool {
    ours.rotation.abs_diff_eq(theirs.rotation, 1e-6)
        && ours.translation.abs_diff_eq(theirs.translation, 1e-5 * ours.translation.length().max(1.0))
        && (ours.scale - theirs.scale).abs() < 1e-6
}

/// Whether the game could hang a part on something that hangs on it already, and then never come to an end. That needs
/// one that came before it and is below it, and that it finds no place on the thing itself.
pub fn may_hang_on_itself(whole: &Whole) -> bool {
    let root = whole.mesh.roots[0].0.unwrap();
    let on_thing = extra::below(&whole.mesh, root);
    let first_others = whole.pieces.iter().map(|piece| piece.blocks.start).min().unwrap_or(0);
    (0..whole.pieces.len()).any(|number| {
        let part = whole.pieces[number].blocks.start;
        let below = extra::below(&whole.mesh, part);
        let parent =
            whole.mesh.blocks.iter().position(|block| {
                block.node().is_some_and(|node| node.children.iter().any(|child| child.0 == Some(part)))
            });
        let belongs_to_thing = on_thing.contains(&part) && parent.is_some_and(|parent| parent < first_others);
        !(belongs_to_thing && whole.pieces[number].is_attached)
            && whole.pieces[..number].iter().any(|other| below.contains(&other.blocks.start))
    })
}

/// What was compared.
pub struct Found<'a> {
    /// The blocks, each with its object in the game.
    pub pairs: Vec<(usize, SceneObject<'a>)>,
    /// How many shapes have bones, another material, and another color.
    pub shapes: [usize; 3],
}

/// Compares the objects of a mesh with those of the game: what hangs on what, and where.
pub fn same_tree<'a>(mesh: &Nif, theirs: SceneObject<'a>) -> Result<Vec<(usize, SceneObject<'a>)>, String> {
    let mut found = Vec::new();
    pairs(mesh, mesh.roots[0].0.unwrap(), theirs, &mut found)?;
    for &(block, object) in &found {
        let placed = mesh.blocks[block].placed().unwrap();
        let name = placed.object.name;
        if !is_same_place(&placed.transform, &place(object)) {
            return Err(format!("place of {name}: {:?} {:?}", placed.transform, place(object)));
        }
        if placed.flags & 1 != u32::from(read::<u8>(object.address(), 0x108) & 1) {
            return Err(format!("{name} is hidden in one of them"));
        }
    }
    Ok(found)
}

/// Compares a thing with that of the game, and says what differs first.
pub fn compare<'a>(ours: &Whole, theirs: SceneObject<'a>) -> Result<Found<'a>, String> {
    /// Fields of a shape and of its skin.
    const SKIN: usize = 0x140;
    const BONES: usize = 0x10;
    const BONE_COUNT: usize = 0x20;
    const SKELETON: usize = 0x48;
    let mesh = &ours.mesh;
    let mut shapes = [0; 3];
    let found = same_tree(mesh, theirs)?;
    let address_of = |block: Option<usize>| {
        block.map_or(Some(0), |block| {
            found.iter().find(|(other, _)| *other == block).map(|(_, object)| object.address())
        })
    };
    for &(block, object) in &found {
        let name = mesh.blocks[block].placed().unwrap().object.name;
        let Some(shape) = mesh.blocks[block].shape() else { continue };
        let skin: Address = read(object.address(), SKIN);
        if let Some(Block::BSSkinInstance(own)) = mesh.get(shape.geometry.skin) {
            let bones: Address = read(skin, BONES);
            let count: u32 = read(skin, BONE_COUNT);
            let bones: Vec<Address> = (0..count as usize).map(|bone| read(bones, bone * 8)).collect();
            let mine: Vec<_> = own.bones.iter().map(|bone| address_of(bone.0)).collect();
            if !mine.iter().copied().eq(bones.iter().copied().map(Some)) {
                return Err(format!("bones of {name}: {mine:x?} {bones:x?}"));
            }
            if address_of(own.skeleton.0) != Some(read(skin, SKELETON)) {
                return Err(format!("the skeleton of {name}"));
            }
            shapes[0] += 1;
        } else if skin != 0 {
            return Err(format!("{name} has bones in the game"));
        }
        let material = match mesh.get(shape.geometry.shader) {
            Some(Block::BSLightingShaderProperty(shader)) => shader.surface.shader.object.name,
            Some(Block::BSEffectShaderProperty(shader)) => shader.shader.object.name,
            _ => continue,
        };
        let (new, color) = original::look(object);
        shapes[1] += usize::from(new.is_some());
        shapes[2] += usize::from(color.is_some());
        if let Some(new) = new
            && !material.to_ascii_lowercase().ends_with(&new)
        {
            return Err(format!("material of {name}: {material} {new}"));
        }
        if ours.colors.get(&block).copied() != color {
            return Err(format!("color of {name}: {:?} {color:?}", ours.colors.get(&block)));
        }
    }
    Ok(Found { pairs: found, shapes })
}

/// The nodes that labels move, and where to.
pub fn moved_nodes(additions: Option<&Additions<'_>>) -> Vec<(Name, Name)> {
    let labels = additions.into_iter().flat_map(|additions| additions.keywords.as_slice());
    let calls = labels.filter_map(|&label| ModelCall::of(FORMS.get(label)?));
    calls.map(|ModelCall::MoveNode { node, to }| (node, to)).collect()
}

/// A thing of the owner to put together.
struct Case {
    id: FormId,
    path: String,
    paint: Paint,
    assembly: Assembly,
    viewer: Viewer,
    order: Order,
}

impl Case {
    /// Puts it together in both, and compares. Gives how many parts have found their place.
    fn check(&self, game: &Game, additions: Option<&Additions<'_>>) -> Result<[usize; 4], String> {
        let Self { id, path, paint, assembly, viewer, order } = self;
        let Some(contents) = contents(path) else { return Ok([0; 4]) };
        let base = Owned.mesh(path).unwrap();
        let thing = Thing { assembly, paint: *paint, additions, viewer: *viewer, order: *order };
        let ours = put_together(base, &thing, &FORMS, &Owned).unwrap();
        // Random parts can do that, and those that the owner's forms usually have never do.
        if may_hang_on_itself(&ours) {
            return Ok([0; 4]);
        }
        let (theirs, attached) = original::put_together(game, &contents, &thing, &moved_nodes(additions));
        let parts = || {
            let names = assembly.parts.iter().filter_map(|part| FORMS.get(part.part)?.data.model.model.path.clone());
            names.collect::<Vec<_>>()
        };
        let Found { shapes: [bones, materials, colors], .. } =
            compare(&ours, theirs).map_err(|problem| format!("{id} {path} {viewer:?} {:?}: {problem}", parts()))?;
        let found = ours.pieces.iter().filter(|piece| piece.is_attached).count();
        if found != attached as usize {
            return Err(format!("{id} {path}: {found} and {attached} parts have found a place"));
        }
        Ok([found, bones, materials, colors])
    }
}

/// Lets each of these things be put together, with its usual parts and with random ones.
fn check_all(
    all: Vec<FormId>,
    rounds: usize,
    mut models: impl FnMut(FormId, &Assembly, &mut Random) -> Vec<(Case, Option<Additions<'static>>)>,
) -> [usize; 4] {
    let game = original::ready();
    let mut random = Random::new(7);
    let (mut count, mut attached, mut wrong) = (0, [0; 4], Vec::new());
    for id in all {
        let Some(usual) = usual_parts(id, &mut random) else { continue };
        let mut all = vec![usual];
        for _ in 0..rounds {
            let mut other = all[0].clone();
            change_parts(id, &mut other, &mut random);
            all.push(other);
        }
        for assembly in all {
            for (case, additions) in models(id, &assembly, &mut random) {
                count += 1;
                match case.check(&game, additions.as_ref()) {
                    Ok(counts) => attached.iter_mut().zip(counts).for_each(|(all, count)| *all += count),
                    Err(problem) => wrong.push(problem),
                }
            }
        }
    }
    println!("{count} things: parts at their places, shapes with bones, other materials, other colors: {attached:?}");
    assert!(wrong.is_empty(), "{} of {count}: {:#?}", wrong.len(), &wrong[..wrong.len().min(5)]);
    attached
}

#[test]
#[ignore = "needs the game's executable and files"]
fn weapons_are_the_same() {
    let all = FORMS.weapons.iter().map(|form| form.id).collect();
    let attached = check_all(sample(all, 1), 5, |id, assembly, random| {
        let form = FORMS.weapons.get(id).unwrap();
        let mut made = MadeWeapon::new(form, assembly, &FORMS);
        // Few parts change the color, and it has to count before that of any material.
        if random.below(4) == 0 {
            made.additions.color = Some(random.unit());
        }
        let far = Some(&form.data.model).zip(Some(Viewer::Anybody));
        let near = form.data.first_person_model.as_deref().zip(Some(Viewer::PlayersEyes));
        let cases = [far, near].into_iter().flatten().filter_map(|(model, viewer)| {
            let path = model.model.path.clone().filter(|path| !path.is_empty())?;
            let (paint, order) = (model.into(), Order::ThingLast);
            Some((Case { id, path, paint, assembly: assembly.clone(), viewer, order }, Some(made.additions.clone())))
        });
        cases.collect()
    });
    assert!(attached[0] > 500, "{attached:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn armor_is_the_same() {
    let all = FORMS.armor.iter().map(|form| form.id).collect();
    let attached = check_all(sample(all, 2), 3, |id, assembly, random| {
        let form = FORMS.armor.get(id).unwrap();
        let made = MadeArmor::new(form, assembly, &FORMS);
        let cases = form.data.models.iter().filter_map(|model| {
            let path = model.model.path.clone().filter(|path| !path.is_empty())?;
            let order = if random.below(2) == 0 { Order::ThingLast } else { Order::PartsLast };
            let viewer = if random.below(2) == 0 { Viewer::Anybody } else { Viewer::Player };
            let mut paint = Paint::from(model);
            if random.below(4) == 0 {
                paint.color = Some(random.unit());
            }
            let case = Case { id, path, paint, assembly: assembly.clone(), viewer, order };
            Some((case, Some(made.additions.clone())))
        });
        let mut cases: Vec<_> = cases.collect();
        // What one sees on somebody has parts too.
        let worn = form.data.worn.iter().filter_map(|worn| FORMS.get(worn.model?));
        let worn = worn.flat_map(|worn| &worn.data.models).filter_map(|model| {
            let path = model.model.path.clone().filter(|path| !path.is_empty())?;
            let (paint, order, viewer) = (model.into(), Order::PartsLast, Viewer::Anybody);
            Some((Case { id, path, paint, assembly: assembly.clone(), viewer, order }, Some(made.additions.clone())))
        });
        cases.extend(worn);
        cases
    });
    assert!(attached[0] > 50, "{attached:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn robots_are_the_same() {
    let robots = FORMS
        .people
        .iter()
        .filter(|form| Buildable::find(&FORMS, form.id).is_some_and(|form| !form.templates.is_empty()));
    let attached = check_all(sample(robots.map(|form| form.id).collect(), 1), 1, |id, assembly, _| {
        let skeleton = FORMS.people.get(id).and_then(|form| FORMS.get(form.data.race?));
        let path = skeleton.and_then(|race| race.data.skeletons[0].clone()).filter(|path| !path.is_empty());
        let case = path.map(|path| Case {
            id,
            path,
            paint: Paint::default(),
            assembly: assembly.clone(),
            viewer: Viewer::Anybody,
            order: Order::ThingLast,
        });
        case.into_iter().map(|case| (case, None)).collect()
    });
    assert!(attached[0] > 50, "{attached:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn frames_of_power_armor_are_the_same() {
    let all = FORMS.furniture.iter().map(|form| form.id).collect();
    let attached = check_all(all, 3, |id, assembly, _| {
        let model = &FORMS.furniture.get(id).unwrap().data.activator.model;
        let path = model.model.path.clone().filter(|path| !path.is_empty());
        let case = path.map(|path| Case {
            id,
            path,
            paint: model.into(),
            assembly: assembly.clone(),
            viewer: Viewer::Anybody,
            order: Order::ThingLast,
        });
        case.into_iter().map(|case| (case, None)).collect()
    });
    assert!(attached[0] > 10, "{attached:?}");
}
