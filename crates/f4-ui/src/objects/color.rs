//! Colors of the HUD and of menus, and the dark areas behind them.
//!
//! Movies are drawn in white. The game multiplies what they show with a color that the player can set. It also says
//! which [areas of the screen](Area) have such a color or are darkened, as its renderer draws those parts again.

use super::Clip;
use crate::movie::{
    Movie, Object, Value,
    screen::{Rect, View},
};

/// Red, green and blue, from 0 to 1.
pub type Color = [f32; 3];

/// The colors that the player and the game have set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameColors {
    /// The HUD while one plays.
    pub hud: Color,
    /// What the player chose in the settings, also while something else colors the HUD.
    pub chosen: Color,
    /// The HUD in power armor.
    pub power_armor: Color,
    /// What the player should look at, such as an enemy.
    pub warning: Color,
    /// The other color for warnings.
    pub other_warning: Color,
    /// Behind the HUD.
    pub hud_background: Color,
    /// Behind what has the color that the player chose.
    pub chosen_background: Color,
    /// Behind the HUD in power armor.
    pub power_armor_background: Color,
}

/// Which color something has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    /// As the movie has it.
    White,
    /// [`GameColors::hud`]
    Hud,
    /// [`GameColors::chosen`]
    Chosen,
    /// [`GameColors::power_armor`]
    PowerArmor,
    /// [`GameColors::warning`]
    Warning,
    /// [`GameColors::other_warning`]
    OtherWarning,
    /// One of its own, which stays when the player changes the others.
    Own(Color),
}

/// Which color is behind something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backdrop {
    /// [`GameColors::hud_background`]
    Hud,
    /// [`GameColors::chosen_background`]
    Chosen,
    /// [`GameColors::power_armor_background`]
    PowerArmor,
    /// One of its own, which stays when the player changes the others.
    Own(Color),
}

impl GameColors {
    /// The color for a tint.
    pub fn tint(&self, tint: Tint) -> Color {
        match tint {
            Tint::White => [1.0; 3],
            Tint::Hud => self.hud,
            Tint::Chosen => self.chosen,
            Tint::PowerArmor => self.power_armor,
            Tint::Warning => self.warning,
            Tint::OtherWarning => self.other_warning,
            Tint::Own(color) => color,
        }
    }

    /// The color for a backdrop.
    pub fn backdrop(&self, backdrop: Backdrop) -> Color {
        match backdrop {
            Backdrop::Hud => self.hud_background,
            Backdrop::Chosen => self.chosen_background,
            Backdrop::PowerArmor => self.power_armor_background,
            Backdrop::Own(color) => color,
        }
    }
}

/// A color from three bytes.
pub fn from_bytes(bytes: [u8; 3]) -> Color {
    bytes.map(|byte| f32::from(byte) * (1.0 / 255.0))
}

/// Something in a movie that the game colors, with the parts of it that have colors of their own.
#[derive(Clone, Debug)]
pub struct Colored {
    /// What it is in the movie.
    pub clip: Clip,
    /// Parts of it that are colored by themselves. Their areas count only if this has no color.
    pub parts: Vec<Self>,
    tint: Option<Paint>,
    shade: Option<Shade>,
    /// See [`Self::set_shaded`].
    is_shaded: bool,
    /// Whether the backdrop fades out to the top and the bottom.
    pub fades_vertically: bool,
    /// Whether the shadow behind letters is as transparent as the letters.
    pub shadow_has_alpha: bool,
}

/// How something is colored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// Which color it is.
    pub tint: Tint,
    /// The color itself.
    pub color: Color,
    /// What the color is multiplied with.
    pub brightness: f32,
}

/// What is behind something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    /// Which color it is.
    pub backdrop: Backdrop,
    /// The color itself.
    pub color: Color,
    /// The part of the area that it fills, as shares of width and height.
    pub part: Rect,
}

/// A part of the screen that the renderer draws with colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// Where it is, as shares of the view's width and height.
    pub place: Rect,
    /// How little transparent it is, from 0 to 1.
    pub alpha: f32,
    /// The color of what is there, if it has one.
    pub paint: Option<Paint>,
    /// What is behind it, if that is darkened.
    pub shade: Option<Shade>,
    /// See [`Colored::fades_vertically`].
    pub fades_vertically: bool,
    /// See [`Colored::shadow_has_alpha`].
    pub shadow_has_alpha: bool,
}

impl Colored {
    /// Something that is not colored yet. The movie can ask for a backdrop itself, by a variable `bUseShadedBackground`.
    pub fn new(movie: &mut dyn Movie, clip: Clip, colors: &GameColors) -> Self {
        let wants_shade = movie.member(clip.object(), "bUseShadedBackground").is_true();
        let mut colored = Self {
            clip,
            parts: Vec::new(),
            tint: None,
            shade: None,
            is_shaded: false,
            fades_vertically: false,
            shadow_has_alpha: false,
        };
        if wants_shade {
            colored.shade(Backdrop::Hud, 1.0, colors);
        }
        colored
    }

    /// Gives it a color, which is multiplied with `brightness`.
    pub fn paint(&mut self, movie: &mut dyn Movie, tint: Tint, brightness: f32, colors: &GameColors) {
        let paint = Paint { tint, color: colors.tint(tint), brightness };
        self.tint = Some(paint);
        apply(movie, self.clip.object(), &paint);
    }

    /// Puts a backdrop behind it that fills such a share of its area, in the middle of it.
    pub fn shade(&mut self, backdrop: Backdrop, share: f32, colors: &GameColors) {
        let edge = (1.0 - share) * 0.5;
        let part = Rect { left: edge, top: edge, right: 1.0 - edge, bottom: 1.0 - edge };
        self.shade = Some(Shade { backdrop, color: colors.backdrop(backdrop), part });
        self.is_shaded = true;
    }

    /// Switches the backdrop on or off. It has to have one.
    pub fn set_shaded(&mut self, is_shaded: bool) {
        self.is_shaded = is_shaded;
    }

    /// Takes over new colors of the game, also for its parts.
    pub fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        if let Some(Paint { tint, brightness, .. }) = self.tint
            && !matches!(tint, Tint::Own(_))
        {
            self.paint(movie, tint, brightness, colors);
        }
        if let Some(shade) = &mut self.shade {
            shade.color = colors.backdrop(shade.backdrop);
        }
        for part in &mut self.parts {
            part.recolor(movie, colors);
        }
    }

    /// How it is colored, if it is.
    pub fn tint(&self) -> Option<Paint> {
        self.tint
    }

    /// What is behind it, if that is switched on.
    pub fn backdrop(&self) -> Option<Shade> {
        self.shade.filter(|_| self.is_shaded)
    }

    /// The areas that have a color. If this has one, it is that of all its parts.
    pub fn colored_areas(&self, movie: &mut dyn Movie, screen: &Frame) -> Vec<Area> {
        if !self.clip.is_seen(movie) {
            Vec::new()
        } else if self.tint.is_some() {
            let mut smallest = Vec::new();
            self.collect_smallest(movie, &mut smallest);
            let area = |clip: &Clip| self.area(screen.place_of(movie, clip), clip.blended_alpha(movie));
            smallest.into_iter().map(area).collect()
        } else {
            self.parts.iter().flat_map(|part| part.colored_areas(movie, screen)).collect()
        }
    }

    /// The areas that have a backdrop.
    pub fn shaded_areas(&self, movie: &mut dyn Movie, screen: &Frame) -> Vec<Area> {
        if !self.clip.is_seen(movie) {
            Vec::new()
        } else if self.is_shaded {
            let alpha = movie.member(self.clip.object(), "alpha").number();
            vec![self.area(screen.place_of(movie, &self.clip), alpha)]
        } else {
            self.parts.iter().flat_map(|part| part.shaded_areas(movie, screen)).collect()
        }
    }

    /// What is seen here and has no parts of its own.
    fn collect_smallest<'a>(&'a self, movie: &mut dyn Movie, smallest: &mut Vec<&'a Clip>) {
        if !self.clip.is_seen(movie) {
            return;
        }
        if self.parts.is_empty() {
            smallest.push(&self.clip);
        }
        for part in &self.parts {
            part.collect_smallest(movie, smallest);
        }
    }

    fn area(&self, place: Rect, alpha: f32) -> Area {
        Area {
            place,
            alpha,
            paint: self.tint,
            shade: self.backdrop(),
            fades_vertically: self.fades_vertically,
            shadow_has_alpha: self.shadow_has_alpha,
        }
    }
}

/// Multiplies all that something shows with a color. Its transparency stays, and its filters go.
fn apply(movie: &mut dyn Movie, object: &Object, paint: &Paint) {
    if let Value::Object(filters) = movie.member(object, "filters")
        && movie.member(&filters, "length").unsigned() > 0
    {
        let none = movie.create_array(&[]);
        movie.set_member(object, "filters", none);
    }
    let Value::Object(transform) = movie.member(object, "transform") else { return };
    let Value::Object(colors) = movie.member(&transform, "colorTransform") else { return };
    let [red, green, blue] = paint.color.map(|share| share * paint.brightness);
    let wanted = [
        ("redMultiplier", red),
        ("greenMultiplier", green),
        ("blueMultiplier", blue),
        ("redOffset", 0.0),
        ("greenOffset", 0.0),
        ("blueOffset", 0.0),
        ("alphaOffset", 0.0),
    ];
    if wanted.iter().any(|(name, share)| movie.member(&colors, name).number() != *share) {
        for (name, share) in wanted {
            movie.set_member(&colors, name, share.into());
        }
        movie.set_member(&transform, "colorTransform", colors.into());
    }
}

/// What a movie shows of itself, and where that is on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The part of the movie that can be seen, in its own pixels.
    pub visible: Rect,
    /// Where it is shown.
    pub view: View,
}

impl Frame {
    /// Where something is, as shares of the view's width and height.
    pub fn place_of(&self, movie: &mut dyn Movie, clip: &Clip) -> Rect {
        let Rect { left, top, right, bottom } = self.visible;
        let [width, height] = self.view.size.map(|pixels| pixels as f32);
        clip.bounds(movie, "root")
            .moved_and_scaled([-left, -top], [width / (right - left), height / (bottom - top)])
            .moved_and_scaled([0.0, self.view.top as f32], [1.0 / width, 1.0 / height])
    }
}

#[cfg(test)]
mod tests {
    use super::{Backdrop, GameColors, Tint, from_bytes};

    #[test]
    fn each_tint_has_its_color() {
        let color = |number: u8| [f32::from(number); 3];
        let colors = GameColors {
            hud: color(1),
            chosen: color(2),
            power_armor: color(3),
            warning: color(4),
            other_warning: color(5),
            hud_background: color(6),
            chosen_background: color(7),
            power_armor_background: color(8),
        };
        let tints = [Tint::Hud, Tint::Chosen, Tint::PowerArmor, Tint::Warning, Tint::OtherWarning];
        assert_eq!(tints.map(|tint| colors.tint(tint)), [1, 2, 3, 4, 5].map(color));
        assert_eq!(colors.tint(Tint::Own([0.1, 0.2, 0.3])), [0.1, 0.2, 0.3]);
        assert_eq!(colors.tint(Tint::White), [1.0; 3]);
        let backdrops = [Backdrop::Hud, Backdrop::Chosen, Backdrop::PowerArmor, Backdrop::Own(color(9))];
        assert_eq!(backdrops.map(|backdrop| colors.backdrop(backdrop)), [6, 7, 8, 9].map(color));
    }

    #[test]
    fn bytes_are_shares_of_255() {
        let [none, fifth, all] = from_bytes([0, 51, 255]);
        assert_eq!((none, all), (0.0, 1.0));
        assert!((fifth - 0.2).abs() < 1e-7);
    }
}
