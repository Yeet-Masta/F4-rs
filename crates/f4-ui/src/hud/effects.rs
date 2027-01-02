//! Pictures for effects that work on the player, such as food, drugs, hunger and diseases.

use f4_core::settings::settings;
use f4_forms::magic::MagicEffect;

use super::{
    Make, Place, Scene, Widget,
    modes::{Part, shows_cockpit},
    panel::Panel,
    values::{Knows, Watch},
};
use crate::{
    movie::Movie,
    objects::{
        Clip,
        color::{Color, Colored, GameColors, Tint, from_bytes},
    },
};

/// How urgent a picture is, which one sees by its color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    /// The color of the HUD.
    #[default]
    None,
    /// Yellow.
    Low,
    /// Orange.
    Medium,
    /// The color for warnings.
    High,
}

/// What an effect comes from, as far as the color of its picture needs it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    /// Food, drink or a drug, which can have keywords for a color. If it has several, the most urgent one counts.
    Ingestible(Urgency),
    /// An addiction.
    Addiction,
    /// Anything else, or nothing.
    #[default]
    Other,
}

impl Cause {
    /// The color of the picture.
    pub fn urgency(self) -> Urgency {
        match self {
            Self::Ingestible(urgency) => urgency,
            Self::Addiction => Urgency::High,
            Self::Other => Urgency::None,
        }
    }
}

/// An effect that the player has and that the Pip-Boy shows now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShownEffect {
    /// The number of the picture for what it comes from.
    pub icon: u32,
    /// What it comes from.
    pub cause: Cause,
    /// Whether it is bad for who has it.
    pub is_detrimental: bool,
}

/// For how many seconds somebody notices an effect with this duration: until it has faded out, if it does.
pub fn full_duration(duration: i32, base: &MagicEffect) -> f32 {
    let fades = base.flags & (MagicEffect::HAS_NO_DURATION | MagicEffect::HAS_NO_MAGNITUDE) == 0;
    duration as f32 + if fades { base.taper_seconds } else { 0.0 }
}

settings! {
    /// Which effects have a picture in the HUD.
    pub struct Choice {
        /// 0 for none, 1 for those that are bad for the player, and 2 or more for all.
        shown: u32 = Preferences("uHUDActiveEffectWidget:Interface", 2),
    }
}

impl Choice {
    /// The highest choice: all effects.
    const ALL: u32 = 2;

    /// The choice as the page for settings shows it, which is at most 2.
    pub fn get(&self) -> u32 {
        self.shown.min(Self::ALL)
    }

    /// Chooses something else.
    pub fn set(&mut self, shown: u32) {
        self.shown = shown.min(Self::ALL);
    }

    fn has(&self, effect: &ShownEffect) -> bool {
        match self.get() {
            0 => false,
            1 => effect.is_detrimental,
            Self::ALL.. => true,
        }
    }
}

/// The pictures that are shown: for each [`Urgency`] a bit for each number of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectIcons([u64; 4]);

impl EffectIcons {
    /// The pictures of these effects. Each picture is there once.
    pub fn new(effects: impl IntoIterator<Item = ShownEffect>, choice: &Choice) -> Self {
        /// For what has no meaning in the HUD. It is not known what it is.
        const LEFT_OUT: u32 = 49;
        /// From here on, there are no pictures.
        const COUNT: u32 = 59;
        let mut icons = Self::default();
        for effect in effects {
            if effect.icon < COUNT && effect.icon != LEFT_OUT && choice.has(&effect) {
                icons.0[effect.cause.urgency() as usize] |= 1 << effect.icon;
            }
        }
        icons
    }

    /// The numbers of the pictures in their order, each with the most urgent color that it has.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (u32, Urgency)> {
        const ALL: [Urgency; 4] = [Urgency::None, Urgency::Low, Urgency::Medium, Urgency::High];
        (0..u64::BITS).filter_map(|icon| {
            let has = |urgency: &Urgency| self.0[*urgency as usize] & 1 << icon != 0;
            ALL.into_iter().rfind(has).map(|urgency| (icon, urgency))
        })
    }
}

settings! {
    /// Colors of pictures, which are those of easy and of harder answers in a conversation.
    pub struct Colors {
        /// Yellow.
        low_red: i32 = Ini("iDialogueSC_Easy_TintR:Interface", 240),
        /// Yellow.
        low_green: i32 = Ini("iDialogueSC_Easy_TintG:Interface", 255),
        /// Yellow.
        low_blue: i32 = Ini("iDialogueSC_Easy_TintB:Interface", 57),
        /// Orange.
        medium_red: i32 = Ini("iDialogueSC_Med_TintR:Interface", 240),
        /// Orange.
        medium_green: i32 = Ini("iDialogueSC_Med_TintG:Interface", 164),
        /// Orange.
        medium_blue: i32 = Ini("iDialogueSC_Med_TintB:Interface", 22),
    }
}

impl Colors {
    fn tint(&self, urgency: Urgency) -> Tint {
        match urgency {
            Urgency::None => Tint::Hud,
            Urgency::Low => Tint::Own(color([self.low_red, self.low_green, self.low_blue])),
            Urgency::Medium => Tint::Own(color([self.medium_red, self.medium_green, self.medium_blue])),
            Urgency::High => Tint::Warning,
        }
    }
}

/// Only the lowest byte of each number counts.
fn color(numbers: [i32; 3]) -> Color {
    from_bytes(numbers.map(|number| number.to_le_bytes()[0]))
}

/// What the pictures need of the game.
pub trait Host: super::Host + Knows<EffectIcons> {
    /// Their colors.
    fn effect_colors(&self) -> Colors;
}

/// The part of the HUD that is here, for [`kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 1] {
    [(Place::ActiveEffects, |scene, clip| Box::new(EffectWidget::new(scene, clip)))]
}

/// Shows [`EffectIcons`] in a row.
#[derive(Debug)]
pub struct EffectWidget {
    panel: Panel,
    watch: Watch<EffectIcons>,
    /// From the right to the left. Each is also a part of the panel, at the same place of its list.
    clips: Vec<Clip>,
    /// Whether the movie was told that one sees the cockpit of power armor.
    shows_cockpit: bool,
}

impl EffectWidget {
    /// Makes it from what it is in the movie, which says how many pictures there can be.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        /// The HUD has no more room than this, whatever the movie says.
        const MOST: u32 = 1000;
        let movie = &mut *scene.reach.movie;
        let class = movie.member(clip.object(), "CLIP_FLASH_CLASS").text();
        let count = movie.member(clip.object(), "MAX_NUM_CLIPS").unsigned().min(MOST);
        let [height, space] = ["CLIP_HEIGHT", "CLIP_SPACER"].map(|name| movie.member(clip.object(), name).number());
        let holder = clip.part(movie, "ClipHolderInternal");
        let mut panel = scene.panel(clip, Part::ActiveEffects);
        let clips: Vec<_> = scene.with_movie(|movie, game| {
            let holder = holder.as_ref();
            (0..count).filter_map(|_| holder?.attach(movie, &class, "", game)).collect()
        });
        let (movie, mut x) = (&mut *scene.reach.movie, 0.0);
        for clip in &clips {
            x -= height;
            let scale = clip.scale_for_height(height);
            clip.place(movie, |placement| (placement.x, placement.scale) = (x, [scale; 2]));
            x -= space;
            panel.colored.parts.push(Colored::new(movie, clip.clone(), &scene.colors));
        }
        Self { panel, watch: Watch::default(), clips, shows_cockpit: false }
    }

    fn show<E: Host>(&mut self, icons: &EffectIcons, scene: &mut Scene<'_, '_, E>) {
        /// The movie shows nothing there.
        const EMPTY: u32 = 1;
        let (colors, movie) = (scene.reach.engine.effect_colors(), &mut *scene.reach.movie);
        self.panel.set_shown(*icons != EffectIcons::default());
        let mut icons = icons.iter().rev();
        for (clip, part) in self.clips.iter().zip(&mut self.panel.colored.parts) {
            let icon = icons.next();
            let frame = icon.map_or(EMPTY, |(icon, _)| icon);
            movie.set_member(clip.object(), "IconFrame", frame.into());
            if let Some((_, urgency)) = icon {
                part.paint(movie, colors.tint(urgency), 1.0, &scene.colors);
            }
        }
    }
}

impl<E: Host> Widget<E> for EffectWidget {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        // Only its parts have colors.
        self.panel.colored.recolor(movie, colors);
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        self.panel.update(scene.reach.movie, &scene.now);
        if let Some(icons) = scene.news(&mut self.watch) {
            self.show(&icons.unwrap_or_default(), scene);
        }
        let engine = &mut *scene.reach.engine;
        let shows_cockpit =
            engine.wears_power_armor() && engine.modes().get().is_some_and(|modes| shows_cockpit(modes));
        if shows_cockpit != self.shows_cockpit {
            self.shows_cockpit = shows_cockpit;
            scene.reach.movie.set_member(self.panel.clip().object(), "bInPowerArmorMode", shows_cockpit.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cause, Choice, EffectIcons, ShownEffect, Urgency};

    #[test]
    fn each_picture_is_there_once_with_its_most_urgent_color() {
        let effect = |icon, cause| ShownEffect { icon, cause, is_detrimental: false };
        let effects = [
            effect(5, Cause::Addiction),
            effect(5, Cause::Other),
            effect(0, Cause::Ingestible(Urgency::Low)),
            effect(58, Cause::Other),
            effect(49, Cause::Other),
            effect(59, Cause::Other),
        ];
        let icons = EffectIcons::new(effects, &Choice::default());
        let expected = [(0, Urgency::Low), (5, Urgency::High), (58, Urgency::None)];
        assert_eq!(icons.iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn the_player_chooses_which_effects_are_shown() {
        let bad = ShownEffect { icon: 3, cause: Cause::Other, is_detrimental: true };
        let good = ShownEffect { icon: 4, is_detrimental: false, ..bad };
        let count = |shown| EffectIcons::new([bad, good], &Choice { shown }).iter().count();
        assert_eq!([0, 1, 2, 3].map(count), [0, 1, 2, 2]);
    }
}
