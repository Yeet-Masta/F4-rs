//! The text of a subtitle in the movie, which gets smaller and wider until all of it can be read.

use f4_core::settings::settings;

use super::{Subtitle, Subtitles};
use crate::{
    hud::{
        Scene, Widget,
        modes::Part,
        notifications::{Host, fits_mode},
        panel::Panel,
        values::Watch,
    },
    movie::{Movie, Nobody, Object, Value},
    objects::{
        Clip,
        color::{Colored, Tint, from_bytes},
    },
};

settings! {
    /// How subtitles fit into the picture.
    pub struct Fitting {
        /// The smallest letters before a subtitle gets wider.
        middle_size: u32 = Ini("uMidSubtitleFontSize:Interface", 21),
        /// The smallest letters.
        smallest_size: u32 = Ini("uMinSubtitleFontSize:Interface", 12),
        /// How wide a subtitle can get, in pixels of the movie.
        widest: f32 = Ini("fMaxSubtitleWidth:Interface", 1000.0),
        /// The color of the text, from 0 to 255.
        red: u32 = Ini("uSubtitleR:Interface", 187),
        /// See [`Self::red`].
        green: u32 = Ini("uSubtitleG:Interface", 187),
        /// See [`Self::red`].
        blue: u32 = Ini("uSubtitleB:Interface", 187),
    }
}

/// The text as the movie has it at the beginning.
#[derive(Clone, Copy, Debug)]
struct Original {
    letters: u32,
    x: f32,
    width: f32,
    height: f32,
}

/// Shows the subtitle.
#[derive(Debug)]
pub struct SubtitleText {
    panel: Panel,
    speaker: Option<Clip>,
    /// What is said, with how it was at the beginning.
    text: Option<(Clip, Original)>,
    watch: Watch<Subtitle>,
    is_long: bool,
    is_wide: bool,
}

impl SubtitleText {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let Subtitles { is_long, is_wide, .. } = &mut scene.reach.engine.told().subtitles;
        (*is_long, *is_wide) = (false, false);
        let Fitting { red, green, blue, .. } = scene.reach.engine.told().settings.subtitles;
        // Of a higher number, the original also takes the lowest eight bits.
        let color = from_bytes([red, green, blue].map(|share| share.to_le_bytes()[0]));

        let mut panel = scene.panel(clip, Part::Subtitles);
        let colors = scene.colors;
        let mut part = |name, tint| {
            let text = panel.clip().part(scene.reach.movie, name)?;
            text.show_text(scene.reach.movie, "");
            let mut colored = Colored::new(scene.reach.movie, text.clone(), &colors);
            colored.shadow_has_alpha = true;
            colored.paint(scene.reach.movie, tint, 1.0, &colors);
            panel.colored.parts.push(colored);
            Some(text)
        };
        let speaker = part("SpeakerName_tf", Tint::Hud);
        let text = part("SubtitleText_tf", Tint::Own(color));
        let text = text.map(|text| {
            let original = Original::of(scene.reach.movie, text.object());
            (text, original)
        });
        Self { panel, speaker, text, watch: Watch::default(), is_long: false, is_wide: false }
    }

    /// Takes the color of the HUD away again, which only the name of the speaker has.
    fn keep_own_colors<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        if self.panel.colored.tint().is_some() {
            self.panel.colored.paint(scene.reach.movie, Tint::White, 1.0, &scene.colors);
            let parts = std::mem::take(&mut self.panel.colored.parts);
            self.panel.colored = Colored::new(scene.reach.movie, self.panel.clip().clone(), &scene.colors);
            self.panel.colored.parts = parts;
        }
    }

    fn show(&mut self, subtitle: &Subtitle, fitting: &Fitting, movie: &mut dyn Movie) {
        /// How the movie places the text: by its upper edge, or not at all while its size changes.
        const PLACING: &str = "VerticalAutoSize";
        movie.set_member(self.panel.clip().object(), PLACING, "none".into());
        if let Some(speaker) = &self.speaker {
            speaker.show_text(movie, &subtitle.speaker);
        }
        if let Some((text, original)) = &self.text {
            text.show_text(movie, &subtitle.text);
            let width = original.fit(fitting, text.object(), movie);
            self.is_long = movie.member(text.object(), "numLines").integer() > 2;
            self.is_wide = width > original.width;
        }
        movie.set_member(self.panel.clip().object(), PLACING, "top".into());
    }
}

impl Original {
    fn of(movie: &mut dyn Movie, text: &Object) -> Self {
        let letters = match movie.member(text, "defaultTextFormat") {
            Value::Object(format) => movie.member(&format, "size").unsigned(),
            _ => 0,
        };
        let [x, width, height] = ["x", "width", "height"].map(|name| movie.member(text, name).number());
        Self { letters, x, width, height }
    }

    /// Makes the letters smaller, then the text wider, and then the letters smaller again, until there is nothing to
    /// scroll. Gives the width.
    fn fit(&self, fitting: &Fitting, text: &Object, movie: &mut dyn Movie) -> f32 {
        /// How much wider it gets at once, in pixels.
        const STEP: f32 = 100.0;
        let is_too_long = |movie: &mut dyn Movie| movie.member(text, "maxScrollV").integer() > 1;

        // What did not fit before the text had its size back counts here, as in the original.
        let mut has_more = is_too_long(movie);
        let Value::Object(format) = movie.invoke(text, "getTextFormat", &[], &mut Nobody) else { return self.width };
        let set_letters = |movie: &mut dyn Movie, size: u32| {
            movie.set_member(&format, "size", size.into());
            movie.invoke(text, "setTextFormat", &[format.clone().into()], &mut Nobody);
        };
        set_letters(movie, self.letters);
        for (name, size) in [("width", self.width), ("height", self.height), ("x", self.x)] {
            movie.set_member(text, name, size.into());
        }

        let (mut letters, mut width, mut x) = (self.letters, self.width, self.x);
        while has_more && letters > fitting.middle_size {
            letters -= 1;
            set_letters(movie, letters);
            has_more = is_too_long(movie);
        }
        while has_more && width < fitting.widest {
            let added = (fitting.widest - width).min(STEP);
            width += added;
            x -= added * 0.5;
            movie.set_member(text, "width", width.into());
            movie.set_member(text, "x", x.into());
            has_more = is_too_long(movie);
        }
        while has_more && letters > fitting.smallest_size {
            letters -= 1;
            set_letters(movie, letters);
            has_more = is_too_long(movie);
        }
        width
    }
}

impl<E: Host> Widget<E> for SubtitleText {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        self.keep_own_colors(scene);
        let told = scene.reach.engine.told();
        let fitting = told.settings.subtitles;
        if let Some(subtitle) = self.watch.news(told.subtitles.shown()).map(Option::<&Subtitle>::cloned) {
            (self.is_long, self.is_wide) = (false, false);
            self.panel.set_shown(subtitle.is_some());
            if let Some(subtitle) = subtitle {
                self.show(&subtitle, &fitting, scene.reach.movie);
            }
        }
        let fits = fits_mode(scene, Part::Subtitles);
        let subtitles = &mut scene.reach.engine.told().subtitles;
        (subtitles.is_long, subtitles.is_wide) = (self.is_long && fits, self.is_wide && fits);
        self.panel.update(scene.reach.movie, &scene.now);
    }
}
