//! Reads what is far away, and lets grass grow, while the picture goes on.

use std::{
    collections::HashMap,
    hash::Hash,
    ptr,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::Scope,
};

use anyhow::{Context, Result, bail};
use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    material::{Surface, Tiling},
    nif::{self, Nif, material::LightingShader, shape::SegmentedTriShape},
};
use f4_forms::{
    cell::Cell,
    form::{Form, FormId, Link},
    landscape::{Grass, GroundTexture},
    world::{FromParent, World},
};
use f4_platform::files::in_folder;
use f4_render::{
    Features,
    distant::{self, Shine},
    geometry_pass::{Shape, Slot, Technique},
    grass::Patch,
    mesh::Mesh,
    surface::Look,
    texture::upload,
};
use f4_scene::{
    cell,
    distant::{Block, Kind, needed_reference},
    grass::{self, Plant, Planting, Site},
    mesh,
};
use glam::Vec2;
use wgpu::{Device, Queue, TextureView};

use super::super::{card::Card, library::MATERIALS, load::Game, scene};

/// What someone else does in the meantime.
enum Job {
    Block(Block),
    /// The grass of the cell at a place.
    Grass([i16; 2]),
}

/// What is done.
pub enum Done {
    /// A block and what it shows, or why it cannot be shown.
    Block(Block, Result<Vec<Part>>),
    /// The grass of a cell.
    Grass(Result<Vec<Grown>>),
}

/// How something looks, with its textures.
pub struct Dress {
    pub look: Look,
    pub textures: Vec<(Slot, TextureView)>,
    pub tiling: Tiling,
    pub two_sided: bool,
    pub has_alpha_test: bool,
}

/// A part of a block.
pub enum Part {
    /// Land, or buildings.
    Solid {
        mesh: Mesh,
        place: Transform,
        dress: Dress,
        /// Its triangles, if it has a group of them for each cell.
        groups: Option<Box<SegmentedTriShape>>,
        /// The thing that has to be there, or else this is not there either.
        needs: Option<FormId>,
    },
    /// Water, with its triangles if it has a group of them for each cell.
    Water { mesh: Mesh, place: Transform, groups: Option<Box<SegmentedTriShape>> },
}

/// A sort of grass that grows in a cell.
pub struct Grown {
    pub id: FormId,
    pub origin: Vec2,
    pub wave_period: f32,
    pub model: Arc<GrassModel>,
    pub patches: Vec<Patch>,
}

/// What a sort of grass looks like.
pub struct GrassModel {
    pub mesh: Mesh,
    pub dress: Dress,
    pub technique: Technique,
}

/// A value that the first one who needs it makes, while others wait.
type Shared<T> = Arc<OnceLock<Option<T>>>;

/// What is known about things that several jobs need.
struct Cache<K, T>(Mutex<HashMap<K, Shared<T>>>);

impl<K: Eq + Hash, T: Clone> Cache<K, T> {
    fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    fn get(&self, key: K, make: impl FnOnce() -> Option<T>) -> Option<T> {
        let place = self.0.lock().unwrap_or_else(PoisonError::into_inner).entry(key).or_default().clone();
        place.get_or_init(make).clone()
    }
}

/// Everything that a job needs.
struct Workshop<'a> {
    game: &'a Game,
    world: &'a Form<World>,
    /// The world whose distant land is shown.
    far_world: &'a Form<World>,
    device: Device,
    queue: Queue,
    planting: Planting,
    shine: Shine,
    /// Textures that many things have, with whether they have colors.
    textures: Cache<(String, bool), TextureView>,
    models: Cache<FormId, Arc<GrassModel>>,
}

/// Others who read files while the picture goes on.
pub struct Loader {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Loader {
    /// Lets others begin to wait for jobs. They go away with the loader, or with the last job that was left.
    pub fn start<'scope, 'a: 'scope>(
        scope: &'scope Scope<'scope, '_>,
        game: &'a Game,
        card: &Card,
        [world, far_world]: [&'a Form<World>; 2],
    ) -> Self {
        /// More would take time from the picture, as files have to be unpacked.
        const WORKERS: usize = 2;
        let (jobs, to_do) = mpsc::channel();
        let (results, done) = mpsc::channel();
        let to_do = Arc::new(Mutex::new(to_do));
        let workshop = Arc::new(Workshop {
            game,
            world,
            far_world,
            device: card.device.clone(),
            queue: card.queue.clone(),
            planting: Planting::default(),
            shine: Shine::default(),
            textures: Cache::new(),
            models: Cache::new(),
        });
        for _ in 0..WORKERS {
            let (to_do, results, workshop) = (to_do.clone(), results.clone(), workshop.clone());
            scope.spawn(move || {
                let next = || to_do.lock().unwrap_or_else(PoisonError::into_inner).recv();
                while let Ok(job) = next() {
                    // Nobody wants the result any more once the window is closed.
                    if results.send(workshop.work(job)).is_err() {
                        break;
                    }
                }
            });
        }
        Self { jobs, done }
    }

    /// Asks for a block.
    pub fn ask_for_block(&self, block: Block) {
        // Without anybody left to do it, it just never comes.
        _ = self.jobs.send(Job::Block(block));
    }

    /// Asks for the grass of a cell.
    pub fn ask_for_grass(&self, cell: [i16; 2]) {
        _ = self.jobs.send(Job::Grass(cell));
    }

    /// Something that is done, if there is any.
    pub fn take(&self) -> Option<Done> {
        match self.done.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    /// Waits until something is done. `None` if nobody works any more.
    pub fn wait(&self) -> Option<Done> {
        self.done.recv().ok()
    }
}

impl Workshop<'_> {
    fn work(&self, job: Job) -> Done {
        match job {
            Job::Block(block) => Done::Block(block, self.block(block)),
            Job::Grass(cell) => Done::Grass(self.grass(cell)),
        }
    }

    fn block(&self, block: Block) -> Result<Vec<Part>> {
        let world = self.far_world.name.as_deref().unwrap_or_default();
        let file = Nif::read(&self.game.files.read(&block.path(world))?)?;
        // Land has its corner at 0, buildings are in their place.
        let corner = match block.kind {
            Kind::Land => Vec2::new(block.square.west.into(), block.square.south.into()) * Cell::SIZE,
            Kind::Objects | Kind::Trees => Vec2::ZERO,
        };
        let corner = Transform { translation: corner.extend(0.0), ..Transform::IDENTITY };
        let mut parts = Vec::new();
        for mesh::Part { shape, place, .. } in mesh::parts(&file) {
            let (place, mesh) = (corner * place.in_mesh(), Mesh::new(&self.device, shape));
            let groups = file.blocks.iter().find_map(|block| match block {
                nif::Block::BSSubIndexTriShape(segmented) if ptr::eq(&segmented.shape, shape) => {
                    Some(segmented.clone())
                }
                _ => None,
            });
            parts.push(match file.get(shape.geometry.shader) {
                Some(nif::Block::BSLightingShaderProperty(shader)) => {
                    let alpha = match file.get(shape.geometry.alpha) {
                        Some(nif::Block::NiAlphaProperty(alpha)) => Some(&**alpha),
                        _ => None,
                    };
                    let look = distant::look(shader, alpha, &self.shine);
                    let (textures, tiling) =
                        (self.block_textures(&file, shader, block.kind), Tiling { u: false, v: false });
                    let dress = Dress { look, textures, tiling, two_sided: false, has_alpha_test: alpha.is_some() };
                    Part::Solid { mesh, place, dress, groups, needs: needed_reference(&file, shape).map(FormId) }
                }
                // Only water has none.
                _ => Part::Water { mesh, place, groups },
            });
        }
        Ok(parts)
    }

    fn block_textures(&self, file: &Nif, shader: &LightingShader, kind: Kind) -> Vec<(Slot, TextureView)> {
        const SHINE: usize = 7;
        let names = match file.get(shader.surface.textures) {
            Some(nif::Block::BSShaderTextureSet(set)) => &set.textures[..],
            _ => &[],
        };
        let name = |place: usize| names.get(place).map_or("", |name| &*name.0);
        let own = [(Slot::Diffuse, name(0)), (Slot::Normal, name(1)), (Slot::SmoothSpecular, name(SHINE))];
        let is_land = kind == Kind::Land;
        // Each block of land has its own textures, while all buildings of a world share theirs.
        let own = own
            .map(|(slot, name)| (slot, if is_land { self.read_texture(slot, name) } else { self.texture(slot, name) }));
        let of_all = [
            (Slot::DistantNoise, r"Textures\Terrain\Noise.dds"),
            (Slot::DistantDetail, r"Textures\Terrain\DetailNormals.dds"),
        ];
        let of_all = of_all.into_iter().filter(|_| is_land).map(|(slot, name)| (slot, self.texture(slot, name)));
        own.into_iter().chain(of_all).collect()
    }

    /// A texture that others need too.
    fn texture(&self, slot: Slot, name: &str) -> TextureView {
        let name = in_folder(name, TEXTURES).to_ascii_lowercase();
        let make = || Some(self.read_texture(slot, &name));
        // Without a file, each slot has another substitute.
        let key = if self.game.files.exists(&name) { name.clone() } else { format!("{slot:?}") };
        self.textures.get((key, slot.has_colors()), make).unwrap_or_else(|| self.read_texture(slot, ""))
    }

    fn read_texture(&self, slot: Slot, name: &str) -> TextureView {
        let texture = self.game.files.read_texture(&in_folder(name, TEXTURES));
        upload(&self.device, &self.queue, &texture.unwrap_or_else(|_| slot.substitute()), slot.has_colors())
    }

    /// The grass of a cell.
    fn grass(&self, [x, y]: [i16; 2]) -> Result<Vec<Grown>> {
        let (game, forms) = (self.game, &self.game.forms);
        let Some(cell) = self.world.data.cells.get(&[x, y]).and_then(|&cell| forms.get(cell)) else {
            return Ok(Vec::new());
        };
        let source = scene::from(game, self.world, FromParent::Land);
        let land = source.data.cells.get(&[x, y]).map_or(cell.id, |cell| cell.id);
        let Some(land) = cell::land(game.plugins(), land)? else { return Ok(Vec::new()) };
        let Some(site) = Site::new(&cell.data, &land.data, &source.data) else { return Ok(Vec::new()) };
        let sorts = |ground: Link<GroundTexture>| {
            let links = forms.get(ground).map_or(&[][..], |ground| &ground.data.grasses);
            links.iter().filter_map(|&grass| forms.get(grass)).filter(|grass| grass.data.model.path.is_some())
        };
        // The same plants grow each time that one comes here.
        let [x, y] = [x, y].map(|place| u32::from(place.cast_unsigned()));
        let growths = grass::grow(&site, &self.planting, sorts, &mut Random::new(x << 16 | y));
        let origin = grass::origin(site.cell);
        let grown = growths.into_iter().filter_map(|growth| {
            let sort = growth.grass;
            let model = self.models.get(sort.id, || self.grass_model(sort).ok().map(Arc::new))?;
            let patches = growth.patches.iter().map(|patch| {
                let plants: Vec<_> = patch.plants.iter().map(Plant::numbers).collect();
                Patch::new(&self.device, &plants, patch.middle, patch.half_size)
            });
            let patches = patches.collect();
            Some(Grown { id: sort.id, origin, wave_period: sort.data.wave_period, model, patches })
        });
        Ok(grown.collect())
    }

    /// What a sort of grass looks like: the first shape of its mesh. Where that is in the mesh does not matter.
    fn grass_model(&self, sort: &Form<Grass>) -> Result<GrassModel> {
        let path = sort.data.model.path.as_deref().unwrap_or_default();
        let files = &self.game.files;
        let file = Nif::read(&files.read(&in_folder(path, r"Meshes\"))?)?;
        let root = file.roots.first().and_then(|&root| file.get(root)?.node()).context("grass without a mesh")?;
        let shape =
            root.children.first().and_then(|&child| file.get(child)?.shape()).context("grass without a shape")?;
        let Some(nif::Block::BSLightingShaderProperty(shader)) = file.get(shape.geometry.shader) else {
            bail!("grass without a look");
        };
        let shader = &shader.surface.shader;
        let surface = Surface::read(&files.read(&in_folder(&shader.object.name, MATERIALS))?)?;
        let parts = &surface.parts;
        let mut look = Look::new(Features::from_bits_retain(shader.flags), &surface);
        look.features -= Features::SKINNED;
        for (bit, feature) in [
            (Plant::VERTEX_LIGHTING, Features::GRASS_VERTEX_LIGHTING),
            (Plant::UNIFORM_SCALE, Features::GRASS_UNIFORM_SCALE),
            (Plant::FITS_SLOPE, Features::GRASS_FIT_SLOPE),
        ] {
            look.features.set(feature, sort.data.flags & bit != 0);
        }
        let reflection = parts.specular_color * parts.specular_scale;
        look.features = look.features.fit_to(shape.geometry.layout, false, reflection);
        let has_alpha_test = surface.common.alpha_test;
        let shape_kind = Shape { blend: look.blend, has_alpha_test, is_grass: true, ..Shape::default() };
        let technique = Technique::new(look.features, &shape_kind);
        let textures = [
            (Slot::Diffuse, &parts.diffuse_texture),
            (Slot::Normal, &parts.normal_texture),
            (Slot::SmoothSpecular, &parts.smooth_specular_texture),
            (Slot::Glow, &parts.glow_texture),
            (Slot::Palette, &parts.palette_texture),
        ];
        // It takes a place even if it is not used, which costs a pixel.
        let textures = textures.map(|(slot, name)| (slot, self.texture(slot, &name.0))).into();
        let common = &surface.common;
        let dress = Dress { look, textures, tiling: common.tiling, two_sided: common.two_sided, has_alpha_test };
        Ok(GrassModel { mesh: Mesh::new(&self.device, shape), dress, technique })
    }
}

const TEXTURES: &str = r"Textures\";

impl Dress {
    /// The same things with a fading look, where less than all is there.
    pub fn faded(&self, amount: f32, is_appearing: bool) -> Look {
        let mut look = Look { alpha: amount, ..self.look.clone() };
        look.features.set(Features::INVERTED_FADE, !is_appearing);
        look
    }

    /// Its textures as passes take them.
    pub fn textures(&self) -> Vec<(Slot, &TextureView)> {
        self.textures.iter().map(|(slot, texture)| (*slot, texture)).collect()
    }
}
