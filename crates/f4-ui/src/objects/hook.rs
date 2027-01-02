//! Functions of a movie that the game answers in the movie's place.

use crate::movie::{Movie, Object, Value};

/// A function of an object in a movie, for as long as a function of the game stands in its place.
#[derive(Debug)]
pub struct Hook {
    object: Object,
    name: Box<str>,
    original: Value,
}

impl Hook {
    /// Puts a function of the game in the place of `name`. When the movie calls it, [`Calls::call`] gets `function`.
    ///
    /// [`Calls::call`]: crate::movie::Calls::call
    pub fn install(movie: &mut dyn Movie, object: &Object, name: &str, function: &str) -> Self {
        let ours = movie.create_function(function);
        let original = movie.member(object, name);
        movie.set_member(object, name, ours);
        Self { object: object.clone(), name: name.into(), original }
    }

    /// Puts back what was there before.
    pub fn remove(self, movie: &mut dyn Movie) {
        movie.set_member(&self.object, &self.name, self.original);
    }
}
