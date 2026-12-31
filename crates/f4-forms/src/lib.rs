//! Forms: everything that plugins define, such as weapons, people and places.

#![forbid(unsafe_code)]

pub mod form;
pub mod global;
pub mod keyword;
pub mod list;
pub mod load_order;
pub mod record;
pub mod relationship;
pub mod setting;
pub mod store;
pub mod transform;
pub mod voice;

pub use form::{Any, Form, FormId, FormType, Link};
pub use store::Forms;
