//! The parts of the movie for news: quests and places with their Vault Boy, objectives, and help.

use super::{Host, is_gone};
use crate::{
    hud::{
        Scene, Widget,
        modes::Part,
        panel::Panel,
        values::{Fact, Watch},
    },
    names::{GameMenu, Named},
    objects::{self, Clip, color::Colored},
};

use super::{Headline, Objective, Picture};

/// A part that fades as fast as news of quests do.
fn quest_panel<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Panel {
    let fade_speed = scene.reach.engine.told().settings.timing.fade_speed;
    let mut panel = scene.panel(clip, Part::QuestUpdates);
    panel.fade_speed = fade_speed;
    panel
}

/// Shows the Vault Boy of a quest.
#[derive(Debug)]
pub struct QuestBoy {
    panel: Panel,
    watch: Watch<Picture>,
    /// Whether the movie lets the picture go when one does not see it any more.
    is_leaving: bool,
}

impl QuestBoy {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        Self { panel: quest_panel(scene, clip), watch: Watch::default(), is_leaving: false }
    }
}

impl<E: Host> Widget<E> for QuestBoy {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(picture) = news(&mut self.watch, scene, |told| &told.notifications.picture) {
            self.is_leaving = picture.is_none();
            self.panel.set_shown(picture.is_some());
            if let Some(Picture(file)) = picture {
                scene.with_movie(|movie, game| {
                    movie.invoke(self.panel.clip().object(), "SWFLoad", &[file.into()], game);
                });
            }
        }
        if self.is_leaving && is_gone(&self.panel, scene) {
            self.is_leaving = false;
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "SWFUnload", &[], game));
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Shows objectives, one below the other.
#[derive(Debug)]
pub struct Objectives {
    panel: Panel,
    objective: Watch<Objective>,
    is_counting: Watch<bool>,
    /// Whether the movie forgets all objectives when one does not see them any more.
    is_leaving: bool,
}

impl Objectives {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let mut panel = quest_panel(scene, clip);
        // The movie has a few lines, which it uses again and again.
        let lines = scene.reach.movie.member(panel.clip().object(), "ObjectiveItemPoolV");
        let lines = lines.object().map(|lines| objects::items(scene.reach.movie, lines)).unwrap_or_default();
        for line in lines.iter().filter_map(|line| line.object()) {
            let line = Clip::new(scene.reach.movie, line.clone());
            panel.colored.parts.push(Colored::new(scene.reach.movie, line, &scene.colors));
        }
        let notifications = &mut scene.reach.engine.told().notifications;
        (notifications.has_room, notifications.hides_experience) = (false, false);
        Self { panel, objective: Watch::default(), is_counting: Watch::default(), is_leaving: false }
    }

    fn add<E: Host>(&self, objective: Objective, scene: &mut Scene<'_, '_, E>) {
        let Objective { text, is_over, is_alternative } = objective;
        let movie = &mut *scene.reach.movie;
        if let Some(list) = movie.member(self.panel.clip().object(), "ObjectiveDataV").object() {
            let arguments = [text.into(), is_over.into(), is_alternative.into()];
            let item = movie.construct("HUDObjectiveItemData", &arguments);
            objects::push(movie, list, item);
        }
    }
}

impl<E: Host> Widget<E> for Objectives {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(is_counting) = news(&mut self.is_counting, scene, |told| &told.notifications.is_counting) {
            let is_counting = is_counting.unwrap_or_default();
            scene.reach.movie.set_member(self.panel.clip().object(), "isShowingXP", is_counting.into());
        }
        if let Some(objective) = news(&mut self.objective, scene, |told| &told.notifications.objective) {
            self.is_leaving = objective.is_none();
            self.panel.set_shown(objective.is_some());
            if let Some(objective) = objective {
                self.add(objective, scene);
            }
        }
        if self.is_leaving && is_gone(&self.panel, scene) {
            self.is_leaving = false;
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "ClearObjectives", &[], game));
        }
        if self.panel.can_be_seen(&scene.now) && !scene.reach.is_open(GameMenu::Console.name()) {
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "Update", &[], game));
        }

        let clip = self.panel.clip();
        let mut says = |name| scene.reach.movie.member(clip.object(), name).is_true();
        let (shows_experience, can_add) = (says("CanShowXP"), says("CanAddMessage"));
        let hides_experience = !shows_experience && clip.is_seen(scene.reach.movie);
        let notifications = &mut scene.reach.engine.told().notifications;
        notifications.hides_experience = hides_experience;
        notifications.has_room = can_add && !self.is_leaving;
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Shows the name of a quest or place, and what happened to it.
#[derive(Debug)]
pub struct Headlines {
    panel: Panel,
    watch: Watch<Headline>,
    heading: Option<Clip>,
    name: Option<Clip>,
}

impl Headlines {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let panel = quest_panel(scene, clip);
        let [heading, name] = ["UpdateType_tf", "QuestName_tf"].map(|name| {
            let text = panel.clip().part(scene.reach.movie, name)?;
            scene.reach.movie.set_member(text.object(), "autoSize", "left".into());
            text.show_text(scene.reach.movie, "");
            Some(text)
        });
        Self { panel, watch: Watch::default(), heading, name }
    }
}

impl<E: Host> Widget<E> for Headlines {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(headline) = news(&mut self.watch, scene, |told| &told.notifications.headline) {
            self.panel.set_shown(headline.is_some());
            if let Some(Headline { heading, name }) = headline {
                if let Some(place) = &self.heading {
                    place.show_text(scene.reach.movie, &heading);
                }
                if let Some(place) = &self.name {
                    let (is_html, is_upper_case) = (false, true);
                    let arguments = [name.into(), is_html.into(), is_upper_case.into()];
                    scene.with_movie(|movie, game| movie.invoke(place.object(), "SetText", &arguments, game));
                }
            }
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// Shows help about what the player does for the first time.
#[derive(Debug)]
pub struct HelpText {
    panel: Panel,
    watch: Watch<super::Help>,
}

impl HelpText {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        Self { panel: scene.panel(clip, Part::TutorialText), watch: Watch::default() }
    }
}

impl<E: Host> Widget<E> for HelpText {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(help) = news(&mut self.watch, scene, |told| &told.notifications.help) {
            self.panel.set_shown(help.is_some());
            if let Some(super::Help(text)) = help {
                scene.with_movie(|movie, game| {
                    movie.invoke(self.panel.clip().object(), "SetText", &[text.into()], game);
                });
            }
        }
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

/// What is new about something that is [told](super::Told), as [`Watch::news`].
fn news<E: Host, T: Clone>(
    watch: &mut Watch<T>,
    scene: &mut Scene<'_, '_, E>,
    fact: impl FnOnce(&super::Told) -> &Fact<T>,
) -> Option<Option<T>> {
    watch.news(fact(scene.reach.engine.told())).map(Option::<&T>::cloned)
}
