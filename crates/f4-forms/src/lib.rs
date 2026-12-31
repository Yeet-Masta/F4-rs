//! Forms: everything that plugins define, such as weapons, people and places.

#![forbid(unsafe_code)]

pub mod activator;
pub mod actor_value;
pub mod camera;
pub mod class;
pub mod color;
pub mod combat;
pub mod component;
pub mod condition;
pub mod destructible;
pub mod dialogue;
pub mod effect;
pub mod equipment;
pub mod explosion;
pub mod faction;
pub mod footstep;
pub mod form;
pub mod furnishing;
pub mod global;
pub mod image;
pub mod impact;
pub mod item;
pub mod keyword;
pub mod leveled;
pub mod light;
pub mod list;
pub mod load_order;
pub mod location;
pub mod magic;
pub mod material;
pub mod model;
pub mod movement;
pub mod navmesh;
pub mod part;
pub mod perk;
pub mod person;
pub mod physics;
pub mod projectile;
pub mod race;
pub mod record;
pub mod relationship;
pub mod script;
pub mod setting;
pub mod shader;
pub mod sound;
pub mod store;
pub mod template;
pub mod transform;
pub mod voice;
pub mod zone;

pub use form::{Any, Form, FormId, FormType, Link};
pub use store::Forms;
