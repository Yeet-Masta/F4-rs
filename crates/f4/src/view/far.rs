//! What is around the loaded cells to the horizon, and the grass in them.

mod loader;

use std::{
    array,
    collections::{BTreeMap, BTreeSet, HashSet, btree_map::Entry},
    mem::replace,
    ops::Range,
    rc::Rc,
    thread::Scope,
};

use f4_core::maths::Transform;
use f4_formats::{nif::shape::SegmentedTriShape, terrain::DistantTerrain};
use f4_forms::{
    cell::{Cell, CellKind, LandCell},
    form::{Form, FormId},
    water::Water,
    world::{FromParent, World},
};
use f4_render::{
    View,
    distant::{Shine, Surroundings},
    geometry_pass::{GeometryPass, Grass, Kept, Material, Object, Shape, Technique},
    grass::{Breeze, Patch, Walker, Wind},
    mesh::{Mesh, Pose},
    surface::Look,
};
use f4_scene::{
    distant::{self, Block, Crossfade, Distances, Distant, FileState, LoadedCells, ShownBlock, Sight, left_triangles},
    grass::Visibility,
    water,
};
use glam::Vec3;
use wgpu::{Device, Queue, TextureView};

use self::loader::{Done, Dress, Grown, Loader, Part};
use super::{card::Card, library::Library, load::Game, scene, waters::WaterThing};

/// What is far away, and grass.
pub struct Far<'a> {
    game: &'a Game,
    world: &'a Form<World>,
    far_world: &'a Form<World>,
    loader: Loader,
    device: Device,
    queue: Queue,
    /// The blocks that there should be, if the world has any.
    distant: Option<Distant>,
    blocks: BTreeMap<Block, State<'a>>,
    grass: BTreeMap<(FormId, [i32; 2]), Sort<'a>>,
    visibility: Visibility,
    loaded: LoadedCells,
    /// The cells whose real land and things are there.
    real: HashSet<[i32; 2]>,
    /// Things that are not there from the start.
    missing: HashSet<FormId>,
    /// The water far away with the textures of its waves, if one sees it.
    water: Option<(&'a Water, [TextureView; 3])>,
    /// How many cells still get their grass.
    growing: usize,
    /// For how long the wind had blown in the last picture.
    seconds: f32,
}

/// What became of a block.
enum State<'a> {
    Waiting,
    Ready(ReadyBlock<'a>),
}

/// A block that can be drawn.
struct ReadyBlock<'a> {
    solid: Vec<Solid>,
    waters: Vec<WaterThing<'a>>,
}

/// Land or buildings that can be drawn.
struct Solid {
    mesh: Mesh,
    place: Transform,
    dress: Dress,
    /// What is drawn if it does not fade.
    whole: Kept,
}

/// A sort of grass around one origin.
struct Sort<'a> {
    grass: Grass<'a>,
    patches: Vec<Patch>,
}

/// What there is to draw in a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Parts of blocks that are in view.
    pub blocks: usize,
    /// Sorts of grass.
    pub sorts: usize,
    /// Patches of grass, each of which is a draw of its own.
    pub patches: usize,
    /// All plants in these.
    pub plants: u64,
}

impl<'a> Far<'a> {
    /// Begins to load what is around the cells that are there.
    pub fn new<'scope>(
        scope: &'scope Scope<'scope, '_>,
        game: &'a Game,
        surroundings: &scene::Surroundings<'a>,
        card: &Card,
        library: &mut Library<'_>,
    ) -> Self
    where
        'a: 'scope,
    {
        let &scene::Surroundings { world, loaded, ref missing } = surroundings;
        let far_world = scene::from(game, world, FromParent::FarView);
        let name = far_world.name.as_deref().unwrap_or_default();
        let terrain = game.files.read(&format!(r"LODSettings\{name}.LOD"));
        let terrain = terrain.ok().and_then(|data| DistantTerrain::read(&data).ok());
        let distant = terrain.and_then(|terrain| Distant::new(&terrain, Distances::default(), Crossfade::default()));
        let real: HashSet<_> = world
            .data
            .cells
            .keys()
            .map(|cell| cell.map(i32::from))
            .filter(|cell| {
                let inside =
                    cell.iter().zip(loaded.first).all(|(cell, first)| (first..first + loaded.size).contains(cell));
                inside && world.data.flags & World::HAS_NO_LAND == 0
            })
            .collect();
        let visibility = Visibility::default();
        let loader = Loader::start(scope, game, card, [world, far_world]);
        let growing = if visibility.shows_grass() { &real } else { &HashSet::new() };
        for cell in growing {
            // They come from these numbers.
            loader.ask_for_grass(cell.map(|place| place as i16));
        }
        let growing = growing.len();
        Self {
            water: far_water(game, &far_world.data, library),
            device: card.device.clone(),
            queue: card.queue.clone(),
            blocks: BTreeMap::new(),
            grass: BTreeMap::new(),
            seconds: 0.0,
            game,
            world,
            far_world,
            loader,
            distant,
            visibility,
            loaded,
            real,
            missing: missing.clone(),
            growing,
        }
    }

    /// Goes on by a picture: takes some of what was loaded meanwhile, and asks for what is needed now.
    pub fn go_on(&mut self, pass: &mut GeometryPass<'a>, library: &mut Library<'_>, view: &View, passed: f32) {
        /// Making more ready at once would make a picture late.
        const MOST: usize = 4;
        for _ in 0..MOST {
            let Some(done) = self.loader.take() else { break };
            self.keep(pass, library, done);
        }
        self.choose(view, passed);
    }

    /// Waits until all is there that one should see, and nothing fades.
    pub fn settle(&mut self, pass: &mut GeometryPass<'a>, library: &mut Library<'_>, view: &View) {
        /// Longer than it takes to fade.
        const SECONDS: f32 = 10.0;
        /// Each time, larger blocks can make room for smaller ones.
        const TIMES: usize = 100;
        for _ in 0..TIMES {
            self.choose(view, SECONDS);
            while self.is_waiting()
                && let Some(done) = self.loader.wait()
            {
                self.keep(pass, library, done);
            }
        }
    }

    fn is_waiting(&self) -> bool {
        self.growing > 0 || self.blocks.values().any(|state| matches!(state, State::Waiting))
    }

    /// Keeps something that was loaded, if it is still wanted.
    fn keep(&mut self, pass: &mut GeometryPass<'a>, library: &mut Library<'_>, done: Done) {
        match done {
            Done::Block(block, parts) => {
                let Entry::Occupied(mut place) = self.blocks.entry(block) else { return };
                let parts = library.noted("a distant block", parts).unwrap_or_default();
                let mut ready = ReadyBlock { solid: Vec::new(), waters: Vec::new() };
                for part in parts {
                    let left = |mesh: Mesh, groups: Option<&SegmentedTriShape>| match groups {
                        Some(shape) => {
                            let left = left_triangles(shape, block.square, |cell| self.real.contains(&cell));
                            mesh.with_triangles(&self.device, &left)
                        }
                        None => mesh,
                    };
                    match part {
                        Part::Solid { needs: Some(needs), .. } if self.missing.contains(&needs) => {}
                        Part::Solid { mesh, place, dress, groups, .. } => {
                            let mesh = left(mesh, groups.as_deref());
                            let object = prepare(pass, &mesh, &place, &dress, &dress.look);
                            let whole = library.drawn(object).map(Kept::from);
                            ready.solid.extend(whole.map(|whole| Solid { mesh, place, dress, whole }));
                        }
                        Part::Water { mesh, place, groups } => {
                            let mesh = Rc::new(left(mesh, groups.as_deref()));
                            let of_water = self.water.as_ref();
                            ready
                                .waters
                                .extend(of_water.map(|(water, waves)| WaterThing::far(mesh, place, water, waves)));
                        }
                    }
                }
                place.insert(State::Ready(ready));
                if let Some(distant) = &mut self.distant {
                    distant.hurry(block);
                }
            }
            Done::Grass(grown) => {
                self.growing -= 1;
                for grown in library.noted("grass", grown).unwrap_or_default() {
                    self.keep_grass(pass, library, grown);
                }
            }
        }
    }

    fn keep_grass(&mut self, pass: &mut GeometryPass<'a>, library: &mut Library<'_>, grown: Grown) {
        let Grown { id, origin, wave_period, model, patches } = grown;
        match self.grass.entry((id, origin.to_array().map(|place| place as i32))) {
            Entry::Occupied(mut sort) => sort.get_mut().patches.extend(patches),
            Entry::Vacant(place) => {
                let Dress { look, tiling, two_sided, .. } = &model.dress;
                let textures = &model.dress.textures();
                let (tiling, two_sided) = (*tiling, *two_sided);
                let material = Material { technique: model.technique, look, textures, tiling, two_sided };
                let grass = pass.prepare_grass(&model.mesh, &material, origin, wave_period);
                if let Some(grass) = library.drawn(grass) {
                    place.insert(Sort { grass, patches });
                }
            }
        }
    }

    /// Chooses the blocks for a camera, and asks for the files of those that will be needed.
    fn choose(&mut self, view: &View, passed: f32) {
        let Some(distant) = &mut self.distant else { return };
        let (files, name) = (&self.game.files, self.far_world.name.as_deref().unwrap_or_default());
        let blocks = &self.blocks;
        let state = |block: Block| match blocks.get(&block) {
            Some(State::Ready(_)) => FileState::Ready,
            None if !files.exists(&block.path(name)) => FileState::Missing,
            Some(State::Waiting) | None => FileState::Waiting,
        };
        let (sight, distance_change) = sight(self.game, self.world, view.position);
        let from = distant::View {
            position: view.position.truncate(),
            loaded: Some(self.loaded),
            sight,
            distance_change: self.far_world.data.distance_change * distance_change,
        };
        distant.update(&from, passed, state);
        let wanted: BTreeSet<_> = distant.wanted().collect();
        self.blocks.retain(|block, _| wanted.contains(block));
        for block in wanted {
            if let Entry::Vacant(place) = self.blocks.entry(block) {
                place.insert(State::Waiting);
                self.loader.ask_for_block(block);
            }
        }
    }

    /// The blocks that are in view and ready.
    fn shown(&self) -> impl Iterator<Item = (ShownBlock, &ReadyBlock<'a>)> {
        let shown = self.distant.iter().flat_map(Distant::blocks).filter(|shown| shown.is_seen && shown.amount > 0.0);
        shown.filter_map(|shown| match self.blocks.get(&shown.block)? {
            State::Ready(ready) => Some((shown, ready)),
            State::Waiting => None,
        })
    }

    /// What is solid in a picture after so many seconds of wind, then the water, and how much there is.
    pub fn objects(
        &mut self,
        pass: &mut GeometryPass<'a>,
        library: &mut Library<'_>,
        view: &View,
        (wind, seconds): (Wind, f32),
    ) -> (Vec<Object<'_>>, Vec<&WaterThing<'a>>, Count) {
        let before = replace(&mut self.seconds, seconds);
        let loaded = Some(self.loaded.bounds());
        let camera = view.position;
        pass.set_surroundings(&self.queue, &Surroundings { loaded, camera, shine: Shine::default() });
        let (mut objects, mut count) = (Vec::new(), Count::default());
        for (ShownBlock { amount, is_appearing, .. }, ready) in self.shown() {
            for Solid { mesh, place, dress, whole } in ready.solid.iter().filter(|solid| !solid.mesh.is_empty()) {
                if !f4_render::is_seen(view, mesh, place.into()) {
                    continue;
                }
                count.blocks += 1;
                if amount < 1.0 {
                    let look = dress.faded(amount, is_appearing);
                    objects.extend(library.drawn(prepare(pass, mesh, place, dress, &look)));
                } else {
                    objects.push(whole.object());
                }
            }
        }
        let fade: Range<f32> = self.visibility.fade();
        let end = fade.end;
        let breeze = Breeze { wind, seconds: [before, seconds], fade, walkers: [Walker::NOBODY; 4] };
        for Sort { grass, patches } in self.grass.values() {
            let Some(object) = grass.object(&*patches, view, end) else { continue };
            grass.set_breeze(&self.queue, &breeze, camera);
            objects.push(object);
            count.sorts += 1;
            let seen = patches.iter().filter(|patch| patch.is_seen(view, end));
            for patch in seen {
                count.patches += 1;
                count.plants += u64::from(patch.count());
            }
        }
        let waters = self.shown().flat_map(|(_, ready)| &ready.waters).collect();
        (objects, waters, count)
    }
}

/// Prepares a part of a block with a look.
fn prepare<'mesh>(
    pass: &mut GeometryPass<'_>,
    mesh: &'mesh Mesh,
    place: &Transform,
    dress: &Dress,
    look: &Look,
) -> f4_render::shader::Result<Object<'mesh>> {
    let &Dress { tiling, two_sided, has_alpha_test, .. } = dress;
    let shape = Shape { has_alpha_test, is_see_through: look.alpha < 1.0, ..Shape::default() };
    let technique = Technique::new(look.features, &shape);
    let material = Material { technique, look, textures: &dress.textures(), tiling, two_sided };
    pass.prepare(mesh, &material, [Pose::from(place); 2])
}

/// The water far away with its waves, if the world has some.
fn far_water<'a>(game: &'a Game, world: &'a World, library: &mut Library<'_>) -> Option<(&'a Water, [TextureView; 3])> {
    if world.flags & World::HAS_NO_FAR_WATER != 0 {
        return None;
    }
    let own = world.far_water.or(world.water).and_then(|water| game.forms.get(water)).map(|form| &form.data);
    let water = own.or_else(|| water::usual(&game.forms))?;
    Some((water, WaterThing::waves(library, water)))
}

/// Which blocks can be seen from a place, and how much farther buildings are simple there than usual.
fn sight<'a>(game: &'a Game, world: &'a Form<World>, camera: Vec3) -> (Sight<'a>, f32) {
    /// `fCameraAboveMaxHeightThreshold`: this far above everything in its cell, one sees all.
    const ABOVE: f32 = 2048.0;
    let here = (camera.truncate() / Cell::SIZE).floor().to_array().map(|place| place as i32);
    let cell = |place: [i32; 2]| {
        let place = place.map(i16::try_from);
        let [Ok(x), Ok(y)] = place else { return None };
        game.forms.get(*world.data.cells.get(&[x, y])?).map(|cell| &cell.data)
    };
    let land = |place| match cell(place)?.kind.as_ref() {
        Some(CellKind::Land(land)) => Some(land),
        _ => None,
    };
    let regions = cell(here).into_iter().flat_map(|cell| &cell.regions);
    let change =
        regions.filter_map(|&region| game.forms.get(region)).map(|region| region.data.distance_change).product();
    let is_above = |land: &LandCell| highest(land).is_some_and(|height| camera.z > height + ABOVE);
    if land(here).is_some_and(is_above) {
        return (Sight::Everything, change);
    }
    let seen = |place| land(place).and_then(|land| land.visible_land.as_deref());
    let around = array::from_fn(|number| {
        let [x, y] = here;
        seen([x + number as i32 % 3 - 1, y + number as i32 / 3 - 1])
    });
    (Sight::FromCells { here: seen(here), around }, change)
}

/// How high the highest thing in a cell is, if it is known. The original looks only at what is below the camera.
fn highest(land: &LandCell) -> Option<f32> {
    const STEP: f32 = 128.0;
    let heights = land.heights.as_ref()?;
    Some(heights.lowest + f32::from(*heights.steps.iter().max()?) * STEP)
}
