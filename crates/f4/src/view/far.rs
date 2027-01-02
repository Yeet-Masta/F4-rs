//! What is around the loaded cells to the horizon, and the grass in them.

mod loader;

use std::{
    array,
    collections::{BTreeMap, BTreeSet, HashSet, btree_map::Entry},
    mem::replace,
    ops::Range,
    sync::Arc,
    thread::Scope,
};

use f4_core::maths::Transform;
use f4_formats::{nif::shape::SegmentedTriShape, terrain::DistantTerrain};
use f4_forms::{
    cell::{Cell, CellHeights, CellKind, LandCell},
    form::{Form, FormId},
    water::Water,
    world::{FromParent, World},
};
use f4_game::source_world;
use f4_render::{
    View,
    distant::{Shine, Surroundings},
    geometry_pass::{GeometryPass, Grass, Kept, Material, Object, Shape, Technique},
    grass::{Breeze, Patch, Walker, Wind},
    mesh::{Mesh, Pose},
    surface::Look,
};
use f4_scene::{
    distant::{
        self, Block, Crossfade, Distances, Distant, FileState, LoadedCells, ShownBlock, Sight, Square, left_triangles,
    },
    grass::Visibility,
    water,
};
use glam::Vec3;
use wgpu::{Device, Queue, TextureView};

use self::loader::{Done, Dress, Grown, Loader, Part};
use super::{card::Card, library::Library, load::Game, waters::WaterThing};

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
    /// The square of cells where distant land is hidden. There is none before the first.
    loaded: Option<LoadedCells>,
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
    waters: Vec<FarWater<'a>>,
}

/// The water of a block.
struct FarWater<'a> {
    all: All,
    place: Transform,
    /// What of it is not in loaded cells.
    left: WaterThing<'a>,
}

/// All triangles of something in a block, with a group of them for each cell if there is one.
struct All {
    mesh: Mesh,
    groups: Option<Box<SegmentedTriShape>>,
}

impl All {
    /// The triangles that are still to be seen beside the real things of some cells.
    fn left(&self, device: &Device, square: Square, real: &HashSet<[i32; 2]>) -> Mesh {
        match &self.groups {
            Some(shape) => {
                self.mesh.with_triangles(device, &left_triangles(shape, square, |cell| real.contains(&cell)))
            }
            None => self.mesh.clone(),
        }
    }
}

/// Land or buildings that can be drawn.
struct Solid {
    all: All,
    /// What of it is not in loaded cells.
    mesh: Mesh,
    place: Transform,
    dress: Box<Dress>,
    /// What is drawn if it does not fade.
    whole: Kept,
}

/// A sort of grass around one origin.
struct Sort<'a> {
    grass: Grass<'a>,
    /// Each with the cell that it is in.
    patches: Vec<([i32; 2], Patch)>,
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
    /// Begins to load what is around the cells that are there. `missing` are things that are not there.
    pub fn new<'scope>(
        scope: &'scope Scope<'scope, '_>,
        game: &'a Game,
        world: &'a Form<World>,
        missing: HashSet<FormId>,
        card: &Card,
        library: &Library<'_>,
    ) -> Self
    where
        'a: 'scope,
    {
        let far_world = source_world(&game.forms, world, FromParent::FarView);
        let name = far_world.name.as_deref().unwrap_or_default();
        let terrain = game.installed.files.read(&format!(r"LODSettings\{name}.LOD"));
        let terrain = terrain.ok().and_then(|data| DistantTerrain::read(&data).ok());
        let distant = terrain.and_then(|terrain| Distant::new(&terrain, Distances::default(), Crossfade::default()));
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
            loader: Loader::start(scope, game, card, [world, far_world]),
            distant,
            visibility: Visibility::default(),
            loaded: None,
            real: HashSet::new(),
            missing,
            growing: 0,
        }
    }

    /// The world that this surrounds.
    pub fn world(&self) -> &'a Form<World> {
        self.world
    }

    /// Makes room for the real land and things of other cells than before, and lets grass grow there.
    ///
    /// `loaded` is the square in which distant land is hidden, and `real` are the cells in it that one sees.
    pub fn make_room(
        &mut self,
        pass: &mut GeometryPass<'a>,
        library: &Library<'_>,
        view: &View,
        (loaded, real): (LoadedCells, HashSet<[i32; 2]>),
    ) {
        let real = if self.world.data.flags & World::HAS_NO_LAND == 0 { real } else { HashSet::new() };
        if self.loaded == Some(loaded) && self.real == real {
            return;
        }
        let before = replace(&mut self.real, real);
        self.loaded = Some(loaded);
        if self.visibility.shows_grass() {
            let mut new: Vec<_> = self.real.difference(&before).copied().collect();
            new.sort_unstable();
            self.growing += new.len();
            // They come from these numbers.
            new.into_iter().for_each(|cell| self.loader.ask_for_grass(cell.map(|place| place as i16)));
        }
        for sort in self.grass.values_mut() {
            sort.patches.retain(|(cell, _)| self.real.contains(cell));
        }
        self.grass.retain(|_, sort| !sort.patches.is_empty());
        let has_changed =
            |square: Square| square.cells().any(|cell| self.real.contains(&cell) != before.contains(&cell));
        for (block, state) in &mut self.blocks {
            let State::Ready(ready) = state else { continue };
            if !has_changed(block.square) {
                continue;
            }
            for solid in ready.solid.iter_mut().filter(|solid| solid.all.groups.is_some()) {
                solid.mesh = solid.all.left(&self.device, block.square, &self.real);
                let object = prepare(pass, &solid.mesh, &solid.place, &solid.dress, &solid.dress.look);
                if let Some(whole) = library.drawn(object).map(Kept::from) {
                    solid.whole = whole;
                }
            }
            for water in ready.waters.iter_mut().filter(|water| water.all.groups.is_some()) {
                if let Some((sort, waves)) = &self.water {
                    let mesh = Arc::new(water.all.left(&self.device, block.square, &self.real));
                    water.left = WaterThing::far(mesh, water.place, sort, waves);
                }
            }
        }
        self.choose_with(view, |distant, view, state| distant.cells_changed(view, state));
    }

    /// Goes on by a picture: takes some of what was loaded meanwhile, and asks for what is needed now.
    pub fn go_on(&mut self, pass: &mut GeometryPass<'a>, library: &Library<'_>, view: &View, passed: f32) {
        /// Making more ready at once would make a picture late.
        const MOST: usize = 4;
        for _ in 0..MOST {
            let Some(done) = self.loader.take() else { break };
            self.keep(pass, library, done);
        }
        self.choose(view, passed);
    }

    /// Waits until all is there that one should see, and nothing fades.
    pub fn settle(&mut self, pass: &mut GeometryPass<'a>, library: &Library<'_>, view: &View) {
        /// Longer than it takes to fade.
        const SECONDS: f32 = 10.0;
        /// Each time, one of the largest squares is looked at. The Commonwealth has 64.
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
    fn keep(&mut self, pass: &mut GeometryPass<'a>, library: &Library<'_>, done: Done) {
        match done {
            Done::Block(block, parts) => {
                let Entry::Occupied(mut place) = self.blocks.entry(block) else { return };
                let parts = library.noted("a distant block", parts).unwrap_or_default();
                let mut ready = ReadyBlock { solid: Vec::new(), waters: Vec::new() };
                for part in parts {
                    let left = |all: &All| all.left(&self.device, block.square, &self.real);
                    match part {
                        Part::Solid { needs: Some(needs), .. } if self.missing.contains(&needs) => {}
                        Part::Solid { mesh, place, dress, groups, .. } => {
                            let all = All { mesh, groups };
                            let mesh = left(&all);
                            let object = prepare(pass, &mesh, &place, &dress, &dress.look);
                            let whole = library.drawn(object).map(Kept::from);
                            ready.solid.extend(whole.map(|whole| Solid { all, mesh, place, dress, whole }));
                        }
                        Part::Water { mesh, place, groups } => {
                            let all = All { mesh, groups };
                            let mesh = Arc::new(left(&all));
                            ready.waters.extend(self.water.as_ref().map(|(water, waves)| {
                                let left = WaterThing::far(mesh, place, water, waves);
                                FarWater { all, place, left }
                            }));
                        }
                    }
                }
                place.insert(State::Ready(ready));
                if let Some(distant) = &mut self.distant {
                    distant.hurry(block);
                }
            }
            Done::Grass(cell, grown) => {
                self.growing -= 1;
                let cell = cell.map(i32::from);
                // One can be far away again by now, or have asked twice.
                let is_grown = self.grass.values().any(|sort| sort.patches.iter().any(|(of, _)| *of == cell));
                let is_wanted = self.real.contains(&cell) && !is_grown;
                let grown = library.noted("grass", grown).filter(|_| is_wanted);
                for grown in grown.unwrap_or_default() {
                    self.keep_grass(pass, library, cell, grown);
                }
            }
        }
    }

    fn keep_grass(&mut self, pass: &mut GeometryPass<'a>, library: &Library<'_>, cell: [i32; 2], grown: Grown) {
        let Grown { id, origin, wave_period, model, patches } = grown;
        let model = match model {
            Ok(model) => model,
            Err(error) => return library.note(format!("grass {id:?}: {error}")),
        };
        let patches = patches.into_iter().map(|patch| (cell, patch));
        match self.grass.entry((id, origin.to_array().map(|place| place as i32))) {
            Entry::Occupied(mut sort) => sort.get_mut().patches.extend(patches),
            Entry::Vacant(place) => {
                let Dress { look, tiling, two_sided, .. } = &model.dress;
                let textures = &model.dress.textures();
                let (tiling, two_sided) = (*tiling, *two_sided);
                let material = Material { technique: model.technique, look, textures, tiling, two_sided };
                let grass = pass.prepare_grass(&model.mesh, &material, origin, wave_period);
                if let Some(grass) = library.drawn(grass) {
                    place.insert(Sort { grass, patches: patches.collect() });
                }
            }
        }
    }

    /// Chooses the blocks for a camera, and asks for the files of those that will be needed.
    fn choose(&mut self, view: &View, passed: f32) {
        self.choose_with(view, |distant, view, state| distant.update(view, passed, state));
    }

    fn choose_with(
        &mut self,
        view: &View,
        choose: impl FnOnce(&mut Distant, &distant::View<'_>, &dyn Fn(Block) -> FileState),
    ) {
        let Some(distant) = &mut self.distant else { return };
        let (files, name) = (&self.game.installed.files, self.far_world.name.as_deref().unwrap_or_default());
        let blocks = &self.blocks;
        let state = |block: Block| match blocks.get(&block) {
            Some(State::Ready(_)) => FileState::Ready,
            None if !files.exists(&block.path(name)) => FileState::Missing,
            Some(State::Waiting) | None => FileState::Waiting,
        };
        let (game, world) = (self.game, self.world);
        let sight = sight(view.position, |place| match cell_at(game, world, place)?.kind.as_ref()? {
            CellKind::Land(land) => Some(land),
            CellKind::Room(_) => None,
        });
        let here = cell_at(game, world, cell_of(view.position));
        let distance_change = here.map_or(1.0, |cell| distance_change(game, cell));
        let from = distant::View {
            position: view.position.truncate(),
            loaded: self.loaded,
            sight,
            distance_change: self.far_world.data.distance_change * distance_change,
        };
        choose(distant, &from, &state);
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
        library: &Library<'_>,
        view: &View,
        (wind, seconds): (Wind, f32),
    ) -> (Vec<Object<'_>>, Vec<&WaterThing<'a>>, Count) {
        let before = replace(&mut self.seconds, seconds);
        let loaded = self.loaded.map(LoadedCells::bounds);
        let camera = view.position;
        pass.set_surroundings(&self.queue, &Surroundings { loaded, camera, shine: Shine::default() });
        let (mut objects, mut count) = (Vec::new(), Count::default());
        for (ShownBlock { amount, is_appearing, .. }, ready) in self.shown() {
            for Solid { mesh, place, dress, whole, .. } in ready.solid.iter().filter(|solid| !solid.mesh.is_empty()) {
                if !f4_render::is_seen(view, mesh, place.into()) {
                    continue;
                }
                count.blocks += 1;
                if amount < 1.0 {
                    let look = dress.look.faded(amount, is_appearing);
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
            let patches: Vec<&Patch> = patches.iter().map(|(_, patch)| patch).collect();
            let Some(object) = grass.object(patches.iter().copied(), view, end) else { continue };
            grass.set_breeze(&self.queue, &breeze, camera);
            objects.push(object);
            count.sorts += 1;
            let seen = patches.into_iter().filter(|patch| patch.is_seen(view, end));
            for patch in seen {
                count.patches += 1;
                count.plants += u64::from(patch.count());
            }
        }
        let waters = self.shown().flat_map(|(_, ready)| &ready.waters).map(|water| &water.left).collect();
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
fn far_water<'a>(game: &'a Game, world: &'a World, library: &Library<'_>) -> Option<(&'a Water, [TextureView; 3])> {
    if world.flags & World::HAS_NO_FAR_WATER != 0 {
        return None;
    }
    let own = world.far_water.or(world.water).and_then(|water| game.forms.get(water)).map(|form| &form.data);
    let water = own.or_else(|| water::usual(&game.forms))?;
    Some((water, WaterThing::waves(library, water)))
}

/// The cell at a place, in cells to the east and to the north.
fn cell_at<'a>(game: &'a Game, world: &'a Form<World>, place: [i32; 2]) -> Option<&'a Cell> {
    let [Ok(x), Ok(y)] = place.map(i16::try_from) else { return None };
    game.forms.get(*world.data.cells.get(&[x, y])?).map(|cell| &cell.data)
}

/// Which cell a place is in.
fn cell_of(place: Vec3) -> [i32; 2] {
    (place.truncate() / Cell::SIZE).floor().to_array().map(|place| place as i32)
}

/// How much farther away things are simple in the regions of a cell than usual.
fn distance_change(game: &Game, cell: &Cell) -> f32 {
    cell.regions.iter().filter_map(|&region| game.forms.get(region)).map(|region| region.data.distance_change).product()
}

/// Which blocks can be seen from a place.
fn sight<'a>(camera: Vec3, land: impl Fn([i32; 2]) -> Option<&'a LandCell>) -> Sight<'a> {
    /// `fCameraAboveMaxHeightThreshold`: this far above everything in its cell, one sees all.
    const ABOVE: f32 = 2048.0;
    let [x, y] = cell_of(camera);
    // The original looks only at how high things below the camera are.
    let highest = land([x, y]).and_then(|land| land.heights.as_ref()).map(CellHeights::highest);
    if highest.is_some_and(|highest| camera.z > highest + ABOVE) {
        return Sight::Everything;
    }
    let seen = |place| land(place).and_then(|land| land.visible_land.as_deref());
    let around = array::from_fn(|number| seen([x + number as i32 % 3 - 1, y + number as i32 / 3 - 1]));
    Sight::FromCells { here: seen([x, y]), around }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell two to the west and three to the north, whose highest thing is at 1000 + 5 * 128.
    fn land() -> [LandCell; 2] {
        let heights = Some(CellHeights { lowest: 1000.0, steps: vec![0, 5, 2] });
        let here = LandCell { position: [-2, 3], heights, visible_land: Some(vec![1]), ..LandCell::default() };
        let east = LandCell { position: [-1, 3], visible_land: Some(vec![2]), ..LandCell::default() };
        [here, east]
    }

    fn sight_from(land: &[LandCell], height: f32) -> Sight<'_> {
        let camera = Vec3::new(-1.5 * Cell::SIZE, 3.5 * Cell::SIZE, height);
        sight(camera, |place| land.iter().find(|land| land.position == place))
    }

    #[test]
    fn cells_know_what_can_be_seen_from_them() {
        let land = land();
        let Sight::FromCells { here, around } = sight_from(&land, 3687.0) else { panic!("one is not that high") };
        assert_eq!(here, Some(&[1][..]));
        // From the south west to the north east.
        let [_, _, _, _, middle, east, ..] = around;
        assert_eq!((middle, east), (Some(&[1][..]), Some(&[2][..])));
        assert_eq!(around.iter().flatten().count(), 2);
    }

    #[test]
    fn all_can_be_seen_from_high_above() {
        let mut land = land();
        assert!(matches!(sight_from(&land, 3689.0), Sight::Everything));
        land[0].heights = None;
        assert!(matches!(sight_from(&land, 3689.0), Sight::FromCells { .. }));
    }
}
