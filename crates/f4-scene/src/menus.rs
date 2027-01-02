//! Things that menus show: which mesh a form has there, how it is turned, and how large it is.

mod extent;
pub mod lights;
mod looks;

pub use self::{
    extent::{extent, scabbard},
    looks::{Exhibit, exhibit, first_person_path, stand_in},
};
