//! How a movie is opened, and where on the screen it is.
//!
//! The order matters, as movies arrange themselves while it happens:
//!
//! 1. The first of [`files`] that is there is opened, and its first frame runs.
//! 2. [`begin`]
//! 3. The movie gets the functions of the game, and is told what the player plays with.
//! 4. [`Stage::set_view`] with [`Screen::view`]. Then the movie is told about the [safe part](View::safe).

use f4_core::settings::settings;

use super::{Calls, Movie, Value};

/// A rectangle. Downwards is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The left edge.
    pub left: f32,
    /// The upper edge.
    pub top: f32,
    /// The right edge.
    pub right: f32,
    /// The lower edge.
    pub bottom: f32,
}

impl Rect {
    /// Moves it, and then multiplies all its places.
    #[must_use]
    pub fn moved_and_scaled(self, by: [f32; 2], scale: [f32; 2]) -> Self {
        Self {
            left: (self.left + by[0]) * scale[0],
            top: (self.top + by[1]) * scale[1],
            right: (self.right + by[0]) * scale[0],
            bottom: (self.bottom + by[1]) * scale[1],
        }
    }
}

/// How a movie fits the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fit {
    /// As large as it was made.
    AsMade,
    /// As large as fits, with all of it seen.
    ShowAll,
    /// Stretched to the screen.
    Stretch,
    /// As large as the screen, with a part of it cut off.
    Fill,
}

/// What a movie is shown on. Every player of movies has one for each movie.
pub trait Stage: Movie {
    /// Says how the movie fits what it is shown on.
    fn set_fit(&mut self, fit: Fit);

    /// How much its background hides, from 0 to 1.
    fn set_background_alpha(&mut self, alpha: f32);

    /// Says where the movie is shown.
    fn set_view(&mut self, view: &View);

    /// The part of the movie that can be seen now, in its own pixels.
    fn visible_frame(&mut self) -> Rect;
}

/// Where a movie is shown, in pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// How far below the upper edge of the screen it begins.
    pub top: u32,
    /// Width and height.
    pub size: [u32; 2],
    /// The part that is seen on every television, from the corner of the view.
    pub safe: Rect,
}

settings! {
    /// How many pixels at the edges menus leave free, as old televisions do not show them.
    pub struct SafeZone {
        /// Left and right, on a screen of 4:3 or narrower.
        x: f32 = Ini("fSafeZoneX:Interface", 15.0),
        /// At the top and the bottom, on a screen of 4:3 or narrower.
        y: f32 = Ini("fSafeZoneY:Interface", 15.0),
        /// Left and right, on a wider screen.
        wide_x: f32 = Ini("fSafeZoneXWide:Interface", 64.0),
        /// At the top and the bottom, on a wider screen.
        wide_y: f32 = Ini("fSafeZoneYWide:Interface", 36.0),
        /// Left and right, on a screen of 16:10.
        x_16_to_10: f32 = Ini("fSafeZoneXWide16x10:Interface", 64.0),
        /// At the top and the bottom, on a screen of 16:10.
        y_16_to_10: f32 = Ini("fSafeZoneYWide16x10:Interface", 36.0),
    }
}

/// What the game draws on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Width and height in pixels.
    pub size: [u32; 2],
    /// The share of width and height that is drawn now, which is less than 1 if the game draws fewer pixels to be faster.
    pub drawn: [f32; 2],
    /// The share of the height that is left between black bars, if there are any.
    pub letterbox: Option<f32>,
}

impl Screen {
    /// Where menus are.
    pub fn view(&self, zone: &SafeZone) -> View {
        let size = self.size.map(|pixels| pixels as f32);
        // Casts cut off and never go below zero, and no screen is so large that it matters what they do beyond.
        let width = (size[0] * self.drawn[0]) as u32;
        let drawn_height = (size[1] * self.drawn[1]) as u32;
        let height = self.letterbox.map_or(drawn_height, |share| (share * drawn_height as f32) as u32);
        let top = self.letterbox.map_or(0, |_| self.size[1].saturating_sub(height) / 2);
        let [x, y] = zone.edges(size[0] / size[1]);
        let safe = Rect { left: x, top: y, right: width as f32 - x, bottom: height as f32 - y };
        View { top, size: [width, height], safe }
    }
}

impl SafeZone {
    /// The free pixels left and right, and at the top and the bottom, for a screen with so many times its height as width.
    fn edges(&self, aspect: f32) -> [f32; 2] {
        /// How far a screen may be from 16:10.
        const TOLERANCE: f32 = 1e-4;

        if aspect > 4.0 / 3.0 {
            if (16.0 / 10.0 - aspect).abs() <= TOLERANCE {
                [self.x_16_to_10, self.y_16_to_10]
            } else {
                [self.wide_x, self.wide_y]
            }
        } else {
            [self.x, self.y]
        }
    }
}

/// Where the movie of a menu can be, in the order in which the game looks. Programs on holotapes have their ending in
/// their name already.
pub fn files(movie: &str) -> [String; 3] {
    [format!("Interface/{movie}.swf"), format!("Programs/{movie}"), format!("Interface/Exported/{movie}.gfx")]
}

/// Prepares a movie that was just opened, and lets it run what is due at once.
///
/// The movie can say itself how much its background hides, by a variable `BackgroundAlpha`.
pub fn begin<M: Stage>(movie: &mut M, fit: Fit, background_alpha: f32, game: &mut dyn Calls) {
    movie.set_fit(fit);
    let alpha = match movie.variable("BackgroundAlpha") {
        Value::Undefined => background_alpha,
        alpha if alpha.number() > 0.0 => alpha.number().min(1.0),
        // This is also for what is no number.
        _ => 0.0,
    };
    movie.set_background_alpha(alpha);
    movie.advance(0.0, game);
}

#[cfg(test)]
mod tests {
    use super::{Rect, SafeZone, Screen, View, files};

    fn view(size: [u32; 2], drawn: [f32; 2], letterbox: Option<f32>) -> View {
        Screen { size, drawn, letterbox }.view(&SafeZone { x_16_to_10: 50.0, ..SafeZone::default() })
    }

    #[test]
    fn the_shape_of_the_screen_decides_what_is_safe() {
        for (size, x, y) in [([1024, 768], 15.0, 15.0), ([1920, 1080], 64.0, 36.0), ([1680, 1050], 50.0, 36.0)] {
            let [width, height] = size.map(|pixels| pixels as f32);
            let safe = Rect { left: x, top: y, right: width - x, bottom: height - y };
            assert_eq!(view(size, [1.0; 2], None), View { top: 0, size, safe });
        }
    }

    #[test]
    fn bars_are_as_high_above_as_below() {
        let view = view([1280, 720], [1.0; 2], Some(0.5));
        assert_eq!((view.top, view.size, view.safe.bottom), (180, [1280, 360], 324.0));
    }

    #[test]
    fn fewer_pixels_are_rounded_down() {
        assert_eq!(view([1001, 701], [0.5; 2], None).size, [500, 350]);
    }

    #[test]
    fn movies_are_in_three_places() {
        let expected = ["Interface/HUDMenu.swf", "Programs/HUDMenu", "Interface/Exported/HUDMenu.gfx"];
        assert_eq!(files("HUDMenu"), expected);
    }
}
