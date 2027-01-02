//! The stages of the game's own menus.
//!
//! Each function gives one as the menu sets it up, and one does not see it yet, unless the menu shows it at once.

mod settings;

use f4_core::name::Name;
use glam::{Vec2, Vec3};

pub use self::settings::{BookLight, Glass, ItemLights, LoadingLights, LockLight, Monitor, Places, WorkshopLook};
use super::{
    showcase::Spot,
    stage::{Background, Effect, Front, ImageSize, Light, LightShape, Stage, Sun, Triangles},
    view::{CameraSettings, View},
};
use crate::menu::Depth;
use f4_core::maths::rotation::{AngleOrder, from_angles};

/// The material of the flat glass on which most menus are.
const FLAT_GLASS: &str = r"Materials\Interface\HUDGlassFlat.BGEM";
/// The material of the glass of older menus.
const OLD_GLASS: &str = r"Materials\Interface\HUDGlass.BGEM";
/// The material of shadows behind a menu.
const SHADOW: &str = r"Materials\Interface\ModMenuShadow.BGEM";
/// The shape of the shadow of the flat glass.
const FLAT_SHADOW: &str = "HUDShadowFlat";

/// What it is called that shows the item of a container, of trade, or of a workbench.
pub const CONTAINER: &str = "Container3D";
/// The same for a workbench.
pub const WORKBENCH: &str = "WorkbenchItem3D";

/// Whether a picture is 16 to 10, for which some models have another shape.
fn is_16_to_10(size: [u32; 2]) -> bool {
    const TOLERANCE: f32 = 1e-4;
    (1.6 - size[0] as f32 / size[1] as f32).abs() <= TOLERANCE
}

/// The flat glass for a picture of this size.
fn flat_glass(size: [u32; 2], glass: &Glass) -> Front {
    let path = if is_16_to_10(size) {
        "Interface/Objects/HUDGlassFlat16x10.nif"
    } else {
        "Interface/Objects/HUDGlassFlat.nif"
    };
    Front::Model { path: Some(path), place: Vec3::new(glass.right, glass.away, glass.up), scale: 1.0 }
}

/// A stage with a usual camera.
fn stage(name: &str, depth: Depth, camera: &CameraSettings) -> Stage {
    Stage::new(Name::new(name), depth, View::new(None, false, camera))
}

/// The glass with the HUD. `opacity` is the player's setting `fHUDOpacity`.
pub fn hud(size: [u32; 2], opacity: f32, glass: &Glass, camera: &CameraSettings) -> Stage {
    Stage { opacity, background: Background::World, ..flat("HUDScreenModel", size, glass, camera) }
}

/// The glass with the menus that are not on a model of their own.
pub fn menus(size: [u32; 2], glass: &Glass, camera: &CameraSettings) -> Stage {
    flat("FlatScreenModel", size, glass, camera)
}

/// The depth is above all menus, so that what is on the glass lies over what others show.
fn flat(name: &str, size: [u32; 2], glass: &Glass, camera: &CameraSettings) -> Stage {
    Stage {
        front: flat_glass(size, glass),
        screen: Triangles::of_material(FLAT_GLASS),
        shadow: Triangles { shape: Some(FLAT_SHADOW), material: Some(SHADOW) },
        effect: Effect::Glass,
        is_sharp: true,
        is_always_drawn: true,
        has_multiplied_colors: true,
        ..stage(name, Depth::ButtonBar, camera)
    }
}

/// The view through a scope.
pub fn scope(size: [u32; 2], glass: &Glass, camera: &CameraSettings) -> Stage {
    Stage {
        is_on: true,
        front: flat_glass(size, glass),
        screen: Triangles::of_material(FLAT_GLASS),
        is_sharp: true,
        ..stage("ScopeMenu", Depth::Scope, camera)
    }
}

/// The room behind the main menu, the menu for pause, and the loading screen. Behind the menu for pause one still sees
/// the world.
pub fn backdrop(shows_world: bool, camera: &CameraSettings) -> Stage {
    const AWAY: f32 = 475.0;
    let path = if shows_world {
        "Interface/Objects/LoadScreen/LoadScreenTranslucent.nif"
    } else {
        "Interface/Objects/LoadScreen/LoadScreen02.nif"
    };
    Stage {
        front: Front::Model { path: Some(path), place: Vec3::new(0.0, AWAY, 0.0), scale: 1.0 },
        screen: Triangles::of_material(OLD_GLASS),
        shadow: Triangles {
            shape: Some("LoadScreenShadow"),
            material: Some(r"Materials\Interface\LoadScreenShadow.BGEM"),
        },
        effect: Effect::Glass,
        is_always_drawn: true,
        has_multiplied_colors: true,
        ..stage("BackgroundScreenModel", Depth::LoadingModel, camera)
    }
}

/// The three cones that light the thing in front of the [`backdrop`] while the game loads.
pub fn loading_lights(lights: &LoadingLights) -> Vec<Light> {
    let cone = |place: [f32; 3], color: [f32; 3], brightness, width| Light {
        place: place.into(),
        color: color.into(),
        radius: lights.radius,
        brightness,
        shape: LightShape::Cone { width, has_shadows: true },
    };
    let LoadingLights {
        x,
        y,
        z,
        red,
        green,
        blue,
        brightness,
        width,
        x_2,
        y_2,
        z_2,
        red_2,
        green_2,
        blue_2,
        brightness_2,
        width_2,
        x_3,
        y_3,
        z_3,
        red_3,
        green_3,
        blue_3,
        brightness_3,
        width_3,
        ..
    } = *lights;
    vec![
        cone([x, y, z], [red, green, blue], brightness, width),
        cone([x_2, y_2, z_2], [red_2, green_2, blue_2], brightness_2, width_2),
        cone([x_3, y_3, z_3], [red_3, green_3, blue_3], brightness_3, width_3),
    ]
}

/// The three lamps that light the item of a [`Showcase`](super::Showcase).
pub fn item_lights(lights: &ItemLights) -> Vec<Light> {
    let lamp = |place: [f32; 3], color: [f32; 3], radius, brightness| Light {
        place: place.into(),
        color: color.into(),
        radius,
        brightness,
        shape: LightShape::Ball,
    };
    let ItemLights {
        x,
        y,
        z,
        red,
        green,
        blue,
        radius,
        brightness,
        x_2,
        y_2,
        z_2,
        red_2,
        green_2,
        blue_2,
        radius_2,
        brightness_2,
        x_3,
        y_3,
        z_3,
        red_3,
        green_3,
        blue_3,
        radius_3,
        brightness_3,
    } = *lights;
    vec![
        lamp([x, y, z], [red, green, blue], radius, brightness),
        lamp([x_2, y_2, z_2], [red_2, green_2, blue_2], radius_2, brightness_2),
        lamp([x_3, y_3, z_3], [red_3, green_3, blue_3], radius_3, brightness_3),
    ]
}

/// The glass of containers and of trade, with the chosen item.
pub fn container(glass: &Glass, camera: &CameraSettings) -> Stage {
    Stage {
        is_on: true,
        // It is the same for all shapes of the picture here.
        front: Front::Model {
            path: Some("Interface/Objects/HUDGlassFlat.nif"),
            place: Vec3::new(glass.container_right, glass.container_away, glass.container_up),
            scale: 1.0,
        },
        screen: Triangles::of_material(FLAT_GLASS),
        shadow: Triangles::of_shape("HUDShadow"),
        effect: Effect::Glass,
        is_always_drawn: false,
        ..stage(CONTAINER, Depth::StandardModel, camera)
    }
}

/// How the thing at a workbench is lit up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchLook {
    /// For weapons and armor: the part that is changed shines.
    Part,
    /// For cooking: all of it shines.
    Whole,
    /// Nothing shines.
    Plain,
}

/// The thing at a workbench.
pub fn workbench(look: BenchLook, camera: &CameraSettings) -> Stage {
    const PLACE: Vec3 = Vec3::new(0.0, 375.0, 0.0);
    Stage {
        front: Front::Model { path: Some("Interface/GunModMenu/ModMenuRenderMesh.nif"), place: PLACE, scale: 1.0 },
        screen: Triangles::of_shape("ModMenuRenderMesh"),
        effect: match look {
            BenchLook::Part => Effect::Chosen,
            BenchLook::Whole => Effect::Whole,
            BenchLook::Plain => Effect::None,
        },
        has_multiplied_colors: true,
        ..stage(WORKBENCH, Depth::StandardModel, camera)
    }
}

/// The Pip-Boy on the arm of the player, or on a screen in front of the eyes in power armor.
pub fn pip_boy(is_in_power_armor: bool, monitor: &Monitor, camera: &CameraSettings) -> Stage {
    const PLACE: Vec3 = Vec3::new(-0.5, 325.0, -37.0);
    let on_arm = Stage {
        is_on: true,
        front: Front::InWorld,
        size: ImageSize::Monitor,
        effect: Effect::Monitor,
        brightness: [monitor.reflected, monitor.own],
        ..stage("PipboyMenu", Depth::Standard, camera)
    };
    if !is_in_power_armor {
        return on_arm;
    }
    Stage {
        front: Front::Model { path: Some("Interface/Objects/PADashPipboyScreen.nif"), place: PLACE, scale: 1.0 },
        screen: Triangles::of_shape("Screen"),
        brightness: [monitor.reflected_in_power_armor, monitor.own_in_power_armor],
        has_multiplied_colors: true,
        ..on_arm
    }
}

/// The screen of a terminal in the world.
pub fn terminal(camera: &CameraSettings) -> Stage {
    Stage {
        is_on: true,
        front: Front::InWorld,
        screen: Triangles::of_shape("Screen:0"),
        size: ImageSize::Monitor,
        effect: Effect::Monitor,
        ..stage("TerminalMenu", Depth::Standard, camera)
    }
}

/// The lock that is picked. Its two models are at the places that [`LockSettings`](super::lock::LockSettings) gives.
pub fn lock(light: &LockLight, camera: &CameraSettings) -> Stage {
    Stage {
        is_on: true,
        background: Background::Still,
        front: Front::Model { path: None, place: Vec3::ZERO, scale: 1.0 },
        front_lights: vec![Light {
            place: Vec3::new(light.x, light.y, light.z),
            color: Vec3::new(light.red, light.green, light.blue),
            radius: light.radius,
            brightness: light.brightness,
            shape: LightShape::Ball,
        }],
        ..stage("LockpickingMenu3D", Depth::Standard, camera)
    }
}

/// A book or a note that is read.
pub fn book(light: &BookLight, camera: &CameraSettings) -> Stage {
    Stage {
        is_on: true,
        front: Front::Model { path: None, place: Vec3::ZERO, scale: 1.0 },
        size: ImageSize::Paper,
        screen: Triangles::of_shape("Base Page1"),
        front_lights: vec![Light {
            place: Vec3::new(light.x, light.y, light.z),
            color: Vec3::new(light.red, light.green, light.blue),
            radius: light.radius,
            brightness: light.brightness,
            shape: LightShape::Ball,
        }],
        ..stage("BookMenu", Depth::Book, camera)
    }
}

/// What one can build in a settlement, below the HUD.
pub fn workshop(size: [u32; 2], look: &WorkshopLook, camera: &CameraSettings) -> Stage {
    let path = if is_16_to_10(size) {
        "Interface/WorkshopMenu/WorkshopMenuGlass16x10.nif"
    } else {
        "Interface/WorkshopMenu/WorkshopMenuGlass.nif"
    };
    let turn = |axis: Vec3, degrees: f32| from_angles(AngleOrder::Xyz, axis * -degrees.to_radians());
    Stage {
        front: Front::Model { path: Some(path), place: Vec3::new(0.0, look.away, 0.0), scale: 1.0 },
        screen: Triangles::of_material(OLD_GLASS),
        shadow: Triangles::of_material(SHADOW),
        sun: Some(Sun {
            rotation: turn(Vec3::Z, look.sun_heading) * turn(Vec3::Y, look.sun_height),
            color: Vec3::new(look.sun_red, look.sun_green, look.sun_blue),
            brightness: look.sun_brightness,
        }),
        is_sharp: true,
        has_multiplied_colors: true,
        view: View::new(Some(look.width), true, camera),
        ..stage("WorkshopMenu3D", Depth::UnderHud, camera)
    }
}

/// Where a container shows its items.
pub fn container_spot(places: &Places) -> Spot {
    Spot { at: Vec2::new(places.container_right, places.container_down), distance: 1.0 }
}

/// Where a workbench shows a thing, and where it is while the player looks at it closely.
pub fn workbench_spot(is_inspected: bool, places: &Places) -> Spot {
    if is_inspected {
        let at = Vec2::new(places.inspected_right, places.inspected_down);
        Spot { at, distance: 1.0 / places.inspected_nearness }
    } else {
        Spot { at: Vec2::new(places.bench_right, places.bench_down), distance: 1.0 / places.bench_nearness }
    }
}

/// Where the Pip-Boy shows an item, and how large.
pub fn pip_boy_spot(is_in_power_armor: bool, places: &Places) -> (Spot, f32) {
    let (right, down, scale) = if is_in_power_armor {
        (places.cockpit_right, places.cockpit_down, places.cockpit_scale)
    } else {
        (places.arm_right, places.arm_down, places.arm_scale)
    };
    (Spot { at: Vec2::new(right, down), distance: 1.0 }, scale)
}
