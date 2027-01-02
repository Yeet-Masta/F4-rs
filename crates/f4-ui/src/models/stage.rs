//! What is drawn in front of the picture, and how.

use f4_core::{maths::Sphere, name::Name};
use glam::{Mat3, Vec3};

use super::view::View;
use crate::menu::Depth;

/// A model in front of the picture, the menu that is drawn on it, and a thing that one sees through or beside it.
///
/// The renderer first draws [`thing`](Self::thing), lit by [`thing_lights`](Self::thing_lights), and the menus of this
/// stage over it into an image of their own, changes that by the [`effect`](Self::effect), and then draws the
/// [`front`](Self::front) with the image on its [`screen`](Self::screen).
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// What it is called. Menus that are drawn here have this name as their [`Surface`](crate::menu::Surface).
    pub name: Name,
    /// Stages with a higher one are in front of it.
    pub depth: Depth,
    /// Whether one sees it.
    pub is_on: bool,
    /// What one sees behind it.
    pub background: Background,
    /// How large the image with the menus is.
    pub size: ImageSize,
    /// What happens to the image with the menus.
    pub effect: Effect,
    /// The model with the screen.
    pub front: Front,
    /// The triangles of the model on which one sees the image.
    pub screen: Triangles,
    /// The triangles of the model that darken what is behind the menus.
    pub shadow: Triangles,
    /// The camera.
    pub view: View,
    /// What lights the model in front.
    pub front_lights: Vec<Light>,
    /// What lights the thing.
    pub thing_lights: Vec<Light>,
    /// Light on the thing that comes from everywhere on one side.
    pub sun: Option<Sun>,
    /// How much of what is behind it the front hides, from 0 to 1.
    pub opacity: f32,
    /// How bright the image is on the model: that of light on it, and that of its own.
    pub brightness: [f32; 2],
    /// Whether it is drawn after edges were made smooth, and stays sharp.
    pub is_sharp: bool,
    /// Whether the model is drawn even while there is nothing on its screen.
    pub is_always_drawn: bool,
    /// Whether it starts with an empty image, and does not draw over the one of the last frame.
    pub starts_empty: bool,
    /// Whether things behind it that are nearer are forgotten first. Otherwise they hide parts of it.
    pub starts_in_front: bool,
    /// Whether the colors of effects on it are multiplied already with how much they hide.
    pub has_multiplied_colors: bool,
    /// Whether the thing is drawn.
    pub shows_thing: bool,
}

/// What one sees behind a [`Stage`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    /// The world, which goes on.
    #[default]
    World,
    /// The picture of the world from when the menu opened.
    Still,
    /// One color.
    Color,
}

/// How large the image of a [`Stage`] is on which menus are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageSize {
    /// As the screen of a Pip-Boy, see [`MonitorSize`](super::view::MonitorSize).
    Monitor,
    /// As the picture.
    #[default]
    Picture,
    /// As the picture, for text on paper.
    Paper,
}

/// What happens to the image of a [`Stage`] before it is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effect {
    /// Nothing.
    #[default]
    None,
    /// It has lines and flickers, as on an old monitor.
    Monitor,
    /// It glows, and throws a shadow.
    Glass,
    /// As [`Self::Glass`], and the thing is as at a workbench.
    GlassOverThing,
    /// The part of the thing that is chosen shines.
    Chosen,
    /// All of the thing shines.
    Whole,
    /// As [`Self::Whole`], without lines and without getting brighter and darker.
    WholeStill,
}

/// The model of a [`Stage`] with the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Front {
    /// None. One sees the image as it is, or not at all.
    #[default]
    None,
    /// Something in the world, which somebody else draws, such as a terminal.
    InWorld,
    /// A model before the camera.
    Model {
        /// The file, in the folder `Meshes`. Without one, the menu chooses what is there, such as a book.
        path: Option<&'static str>,
        /// Where it is.
        place: Vec3,
        /// How much larger it is than in its file.
        scale: f32,
    },
}

/// Chooses triangles of a model. Without a name, nothing is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Triangles {
    /// What the name of their shape begins with. Capital letters count.
    pub shape: Option<&'static str>,
    /// Their material.
    pub material: Option<&'static str>,
}

impl Triangles {
    /// Those of shapes whose name begins with this.
    pub const fn of_shape(name: &'static str) -> Self {
        Self { shape: Some(name), material: None }
    }

    /// Those with a material.
    pub const fn of_material(path: &'static str) -> Self {
        Self { shape: None, material: Some(path) }
    }

    /// Whether a shape of the model belongs to them.
    pub fn have(&self, shape: &str, material: &str) -> bool {
        let is_named = self.shape.is_none_or(|start| shape.starts_with(start));
        let is_made_of =
            self.material.is_none_or(|wanted| !material.is_empty() && material.eq_ignore_ascii_case(wanted));
        *self != Self::default() && is_named && is_made_of
    }
}

/// A light on a [`Stage`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Where it is.
    pub place: Vec3,
    /// Its color.
    pub color: Vec3,
    /// How far it reaches. A cone reaches as far as what it is aimed at, see [`Light::cone`].
    pub radius: f32,
    /// How bright it is.
    pub brightness: f32,
    /// Where it shines.
    pub shape: LightShape,
}

/// Where a [`Light`] shines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightShape {
    /// To all sides.
    Ball,
    /// In a cone, to the thing that is shown.
    Cone {
        /// How wide it is, in degrees.
        width: f32,
        /// Whether things throw shadows in it.
        has_shadows: bool,
    },
}

/// Where a cone of light is, once one knows what it shines on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// How it is turned. It shines along x.
    pub rotation: Mat3,
    /// How far it reaches.
    pub radius: f32,
    /// Where its shadows begin.
    pub near: f32,
}

impl Cone {
    /// How far its shadows are moved away from what throws them, so that nothing shades itself.
    pub const SHADOW_OFFSET: f32 = 0.05;
}

impl Light {
    /// Aims a cone at something with this sphere around it. Without anything, it is aimed at the camera.
    pub fn cone(&self, target: Option<Sphere>) -> Cone {
        const REACH: f32 = 4.0;
        let target = target.unwrap_or(Sphere { center: Vec3::ZERO, radius: 1.0 });
        let offset = self.place - target.center;
        let distance = offset.length();
        let back = offset.normalize_or_zero();
        let up = Vec3::Y.cross(back).normalize_or_zero();
        let side = back.cross(up).normalize_or_zero();
        Cone {
            rotation: Mat3::from_cols(-back, side, up),
            radius: (distance + target.radius) * REACH,
            near: (distance - target.radius) * 0.5,
        }
    }
}

/// Light that comes from one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// How it is turned. It shines along x.
    pub rotation: Mat3,
    /// Its color.
    pub color: Vec3,
    /// How bright it is.
    pub brightness: f32,
}

impl Stage {
    /// A stage with nothing on it, which one does not see yet.
    pub fn new(name: Name, depth: Depth, view: View) -> Self {
        Self {
            name,
            depth,
            is_on: false,
            background: Background::World,
            size: ImageSize::Picture,
            effect: Effect::None,
            front: Front::None,
            screen: Triangles::default(),
            shadow: Triangles::default(),
            view,
            front_lights: Vec::new(),
            thing_lights: Vec::new(),
            sun: None,
            opacity: 1.0,
            brightness: [1.0; 2],
            is_sharp: false,
            is_always_drawn: false,
            starts_empty: true,
            starts_in_front: true,
            has_multiplied_colors: false,
            shows_thing: true,
        }
    }
}

/// All stages, each with a name of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stages {
    /// In the order in which they are drawn.
    stages: Vec<Stage>,
    /// Whether none is drawn at the moment, such as for the picture of a save.
    pub are_off: bool,
}

impl Stages {
    /// Adds a stage in front of those with the same depth, in the place of one with the same name.
    pub fn set(&mut self, stage: Stage) -> &mut Stage {
        self.remove(stage.name);
        let place = self.stages.partition_point(|other| other.depth <= stage.depth);
        self.stages.insert(place, stage);
        &mut self.stages[place]
    }

    /// Takes a stage away, and gives it back if it was there.
    pub fn remove(&mut self, name: Name) -> Option<Stage> {
        let place = self.stages.iter().position(|stage| stage.name == name)?;
        Some(self.stages.remove(place))
    }

    /// The stage with a name.
    pub fn get(&self, name: Name) -> Option<&Stage> {
        self.stages.iter().find(|stage| stage.name == name)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, name: Name) -> Option<&mut Stage> {
        self.stages.iter_mut().find(|stage| stage.name == name)
    }

    /// What is drawn before edges are made smooth, or after that, from the back to the front.
    pub fn drawn(&self, is_sharp: bool) -> impl Iterator<Item = &Stage> {
        self.stages.iter().filter(move |stage| !self.are_off && stage.is_on && stage.is_sharp == is_sharp)
    }

    /// Whether a menu shows a thing at the moment. `has_thing` says whether the model of one is on the stage with a name.
    pub fn show_something(&self, has_thing: impl Fn(Name) -> bool) -> bool {
        self.stages.iter().any(|stage| stage.is_on && stage.shows_thing && has_thing(stage.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::view::CameraSettings;

    fn stage(name: &str, depth: Depth) -> Stage {
        Stage { is_on: true, ..Stage::new(Name::new(name), depth, View::new(None, false, &CameraSettings::default())) }
    }

    #[test]
    fn stages_are_drawn_from_the_back_to_the_front() {
        let mut stages = Stages::default();
        for (name, depth) in [("Lock", Depth::Standard), ("Glass", Depth::ButtonBar), ("Book", Depth::Book)] {
            stages.set(stage(name, depth));
        }
        stages.set(stage("Second", Depth::Standard));
        stages.set(stage("Sharp", Depth::Hud)).is_sharp = true;
        stages.set(stage("Off", Depth::Hud)).is_on = false;
        let drawn = |stages: &Stages, is_sharp| stages.drawn(is_sharp).map(|stage| stage.name).collect::<Vec<_>>();
        assert_eq!(drawn(&stages, false), ["Book", "Lock", "Second", "Glass"].map(Name::new));
        assert_eq!(drawn(&stages, true), [Name::new("Sharp")]);

        // The same name again takes the place of the first one.
        stages.set(stage("Glass", Depth::UnderHud));
        assert_eq!(drawn(&stages, false), ["Glass", "Book", "Lock", "Second"].map(Name::new));
        assert!(stages.remove(Name::new("Lock")).is_some());
        assert!(stages.remove(Name::new("Lock")).is_none());
        stages.are_off = true;
        assert_eq!(drawn(&stages, false), []);
    }

    #[test]
    fn triangles_need_all_that_is_asked_for() {
        let both = Triangles { shape: Some("Glass"), material: Some(r"Materials\Glass.BGEM") };
        assert!(both.have("Glass:0", r"materials\glass.bgem"));
        assert!(!both.have("glass:0", r"materials\glass.bgem"));
        assert!(!both.have("Glass:0", ""));
        assert!(Triangles::of_shape("Glass").have("Glass:0", ""));
        assert!(!Triangles::default().have("Glass:0", "glass"));
    }
}
