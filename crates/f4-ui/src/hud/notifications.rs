//! News of quests, objectives and places, experience, help, and the Vault Boy for perks.
//!
//! All that the HUD tells the player waits in [`Told`], which lives as long as the game does. So nothing is lost while the
//! HUD is closed. In each frame [`Told::update`] decides what is shown now, and then the parts of the movie show it. They
//! tell [`Told`] in turn whether they have room for more.

mod experience;
mod notice;
mod parts;
mod perks;

use std::{collections::VecDeque, sync::Arc};

use f4_core::{formulas::experience::Levels, name::Name, settings::settings};
use f4_forms::FormId;

pub use self::{
    experience::{Counted, Counter, Counting, Gain},
    notice::{Headline, Notice, Objective, Progress, Quest, Texts},
    parts::{Headlines, HelpText, Objectives, QuestBoy},
    perks::{Animation, Pausing, PerkBoy, Perks},
};
use super::{
    Make, Place, Scene,
    messages::{self, Corner, MessageList},
    modes::{Mode, Part},
    panel::{Moment, Panel},
    subtitles::{self, SubtitleText, Subtitles},
    values::Fact,
};
use crate::names::{News, Pauses};

settings! {
    /// For how long news are shown. All times are in milliseconds.
    pub struct Timing {
        /// How long one sees the last objective, if nothing else waits.
        objective: u32 = Ini("uObjectiveVignetteDisplayTime_Min:Interface", 4000),
        /// The same if something else waits.
        objective_before_others: u32 = Ini("uObjectiveVignetteDisplayTime_Max:Interface", 8000),
        /// How long one sees that a quest is over, if nothing else waits.
        quest: u32 = Ini("uQuestVignetteDisplayTime_Min:Interface", 6000),
        /// The same if something else waits.
        quest_before_others: u32 = Ini("uQuestVignetteDisplayTime_Max:Interface", 10_000),
        /// How long one sees that a quest began, or that a place was found.
        place: u32 = Ini("uLocationTextDisplayTime:Interface", 4000),
        /// Time between two news.
        pause: u32 = Ini("uNotificationPostDisplayCooldown:Interface", 2000),
        /// Time before the objectives of a new quest come, and before experience is counted.
        before_more: u32 = Ini("uNotificationSyncedXPStartDelayMS:Interface", 1000),
        /// Time from the last objective until one reads that the quest is over.
        after_objectives: u32 = Ini("uDelayBetweenLastObjectiveAndQuestCompleteOrFailed:Interface", 1000),
        /// By how many percent news get less transparent in a second.
        fade_speed: f32 = Ini("fQuestFadePerSecond:Interface", 150.0),
    }
}

/// The settings of all that the HUD tells.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// Which messages are shown.
    pub messages: messages::Showing,
    /// For how long news are shown.
    pub timing: Timing,
    /// How long news wait before they can be shown.
    pub pauses: Pauses,
    /// How experience is counted.
    pub counting: Counting,
    /// When the Vault Boy comes again.
    pub perks: Pausing,
    /// How subtitles fit into the picture.
    pub subtitles: subtitles::Fitting,
}

/// What the HUD needs of the game to tell something.
pub trait Host: super::Host {
    /// What the HUD tells.
    fn told(&mut self) -> &mut Told;

    /// Plays the sound of a record as sounds of menus are played.
    fn play_form(&mut self, sound: FormId);
}

/// The seven parts of the movie that show what is told, for [`hud::kind`](super::kind).
pub fn parts<E: Host>() -> [(Place, Make<E>); 7] {
    [
        (Place::QuestVaultBoy, |scene, clip| Box::new(QuestBoy::new(scene, clip))),
        (Place::ObjectiveUpdates, |scene, clip| Box::new(Objectives::new(scene, clip))),
        (Place::QuestUpdates, |scene, clip| Box::new(Headlines::new(scene, clip))),
        (Place::TutorialText, |scene, clip| Box::new(HelpText::new(scene, clip))),
        (Place::Messages, |scene, clip| Box::new(MessageList::new(scene, clip))),
        (Place::Subtitles, |scene, clip| Box::new(SubtitleText::new(scene, clip))),
        (Place::PerkVaultBoy, |scene, clip| Box::new(PerkBoy::new(scene, clip))),
    ]
}

/// All that the HUD tells the player.
#[derive(Debug, Default)]
pub struct Told {
    /// The settings.
    pub settings: Settings,
    /// Messages in the corner.
    pub corner: Corner,
    /// Quests, places, experience and help.
    pub notifications: Notifications,
    /// The Vault Boy for perks.
    pub perks: Perks,
    /// What people say.
    pub subtitles: Subtitles,
    /// Whether a workbench shows the Vault Boy of a thing that is special, where messages and help would be. Only that
    /// menu changes this.
    pub is_item_featured: bool,
}

/// What the rest of the game does in a frame, as far as it matters for news.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    /// What time it is.
    pub now: Moment,
    /// What the player does, of which the last one counts: [`super::Host::modes`].
    pub modes: &'a [Mode],
    /// Whether the console is open. Messages wait for it.
    pub is_console_open: bool,
    /// Whether one hears the music of a fight. Then no other music is heard for a place that was found.
    pub has_battle_music: bool,
}

/// What the game has to do for news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Plays the sound or the music with this editor ID.
    Play(Name),
    /// Lets the time go by after which the player is reminded that they can choose a perk. It only does so while nothing
    /// else is told.
    RemindOfLevel,
}

impl Told {
    /// Decides what is shown in this frame.
    ///
    /// `next_help` is only asked if there is room for help, as the time that one sees it goes by with each call.
    pub fn update(&mut self, around: &Around<'_>, next_help: impl FnOnce() -> Option<Arc<str>>) -> Vec<Effect> {
        let fits = |part: Part| part.shown().is_shown(around.modes);
        if !self.covers_messages() && fits(Part::Messages) && !around.is_console_open {
            self.corner.update(around.now.seconds);
        }
        self.perks.update(&around.now, &self.settings.perks);

        let has_messages = self.corner.is_showing() && fits(Part::Messages);
        let has_room_for_help = fits(Part::TutorialText) && !self.is_item_featured && !has_messages;
        let (notifications, settings) = (&mut self.notifications, &self.settings);
        let mut effects = notifications.update(around, settings, has_room_for_help, next_help);
        if notifications.is_silent() && !self.corner.is_showing() && fits(Part::Messages) {
            effects.push(Effect::RemindOfLevel);
        }
        effects
    }

    /// Whether something else is where messages are.
    pub(super) fn covers_messages(&self) -> bool {
        self.notifications.picture.get().is_some() || self.is_item_featured
    }
}

/// A time that goes by in the frames in which it counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Countdown {
    /// In seconds, as what follows.
    whole: f32,
    left: f32,
}

impl Countdown {
    pub(super) fn new(milliseconds: u32) -> Self {
        let whole = milliseconds as f32 * 0.001;
        Self { whole, left: whole }
    }

    pub(super) fn go_on(&mut self, seconds: f32) {
        self.left = (self.left - seconds).max(0.0);
    }

    pub(super) fn is_over(&self) -> bool {
        self.left == 0.0
    }

    /// How many whole milliseconds are over.
    fn elapsed(&self) -> u32 {
        ((self.whole - self.left) * 1000.0) as u32
    }
}

/// The file of the Vault Boy for a quest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture(pub Arc<str>);

/// A text that helps the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Help(pub Arc<str>);

/// News that wait, and what is shown of them.
///
/// Only the first one is shown. It goes when one could read it, when all its objectives were shown, and when its experience
/// was counted.
#[derive(Debug, Default)]
pub struct Notifications {
    /// Each with the time from which it can be shown, in milliseconds.
    waiting: VecDeque<(Notice, u64)>,
    headline: Fact<Headline>,
    picture: Fact<Picture>,
    objective: Fact<Objective>,
    help: Fact<Help>,
    experience: Counter,
    /// Whether [experience](Counter::is_busy) is counted.
    is_counting: Fact<bool>,
    /// For how long one still sees the first one.
    stays: Option<Countdown>,
    /// For how long the next one waits.
    pause: Option<Countdown>,
    /// For how long the next part of the first one waits.
    delay: Option<Countdown>,
    /// Whether the movie has room for another objective.
    has_room: bool,
    hides_experience: bool,
}

impl Notifications {
    /// Takes news. An objective comes with other news of its quest that are still there.
    pub fn add(&mut self, notice: Notice, now: &Moment, pauses: &Pauses) {
        if notice.news == News::Objective
            && let Some((other, _)) = self.waiting.iter_mut().rev().find(|(other, _)| other.has_quest_of(&notice))
        {
            other.objectives.extend(notice.objectives);
            return;
        }
        let ready = now.milliseconds.saturating_add_signed(notice.news.pause(pauses).into());
        self.waiting.push_back((notice, ready));
    }

    /// Takes experience that the player got, to count it.
    pub fn gain(&mut self, gain: Gain, levels: &Levels) {
        self.experience.add(gain, levels);
    }

    /// The experience that is counted.
    pub fn experience(&self) -> &Counter {
        &self.experience
    }

    /// The quest or place that one reads about.
    pub fn headline(&self) -> &Fact<Headline> {
        &self.headline
    }

    /// The picture beside it.
    pub fn picture(&self) -> &Fact<Picture> {
        &self.picture
    }

    /// The objective that came last.
    pub fn objective(&self) -> &Fact<Objective> {
        &self.objective
    }

    /// The help that one reads.
    pub fn help(&self) -> &Fact<Help> {
        &self.help
    }

    /// Whether objectives are where the meter for experience would be.
    pub fn hides_experience(&self) -> bool {
        self.hides_experience
    }

    /// Whether it has nothing to say.
    fn is_silent(&self) -> bool {
        self.waiting.is_empty() && self.help.get().is_none() && !self.experience.is_busy()
    }

    fn update(
        &mut self,
        around: &Around<'_>,
        settings: &Settings,
        has_room_for_help: bool,
        next_help: impl FnOnce() -> Option<Arc<str>>,
    ) -> Vec<Effect> {
        let now = &around.now;
        let fits_quests = Part::QuestUpdates.shown().is_shown(around.modes);
        if fits_quests && let Some(pause) = &mut self.pause {
            pause.go_on(now.seconds);
            if pause.is_over() {
                self.pause = None;
            }
        }

        let has_room_for_help = has_room_for_help && !(fits_quests && self.picture.get().is_some());
        if has_room_for_help && let Some(text) = next_help() {
            self.help.update(Help(text));
        } else {
            self.help.forget();
        }

        let mut effects = Vec::new();
        let waits_for_help =
            self.help.get().is_some() && self.waiting.front().is_some_and(|(notice, _)| notice.is_about_quest());
        if self.pause.is_none() && fits_quests && !waits_for_help {
            self.show_first(around, &settings.timing, &mut effects);
        }
        if Part::ExperienceMeter.shown().is_shown(around.modes) && self.experience.update(now, &settings.counting) {
            effects.push(Effect::Play(Name::new("UIExperienceUp")));
        }
        self.is_counting.update(self.experience.is_busy());
        effects
    }

    /// Shows the first news, or what is next of them.
    fn show_first(&mut self, around: &Around<'_>, timing: &Timing, effects: &mut Vec<Effect>) {
        let Some((first, _)) = self.waiting.front().filter(|(_, ready)| around.now.milliseconds >= *ready) else {
            return;
        };
        match first.news {
            News::Objective => self.show_objectives(&around.now, timing),
            News::QuestStarted => self.show_start(&around.now, timing, effects),
            News::QuestCompleted(_) | News::QuestFailed => self.show_end(&around.now, timing, effects),
            News::PlaceFound(_) => self.show_place(around, timing, effects),
        }
    }

    /// Objectives alone: one after the other, and news about other objectives right behind them.
    fn show_objectives(&mut self, now: &Moment, timing: &Timing) {
        if self.show_next_objective() {
            self.stays = None;
        }
        if self.has_objectives() {
            return;
        }
        if self.waiting.get(1).is_some_and(|(next, _)| next.news == News::Objective) {
            self.waiting.pop_front();
        } else {
            self.let_go(now, timing.objective, timing.objective_before_others, timing);
        }
    }

    /// That a quest began, and then its objectives.
    fn show_start(&mut self, now: &Moment, timing: &Timing, effects: &mut Vec<Effect>) {
        if self.headline.get().is_none() {
            self.show_headline(effects);
            self.delay = Some(Countdown::new(timing.before_more));
        } else if let Some(delay) = &mut self.delay {
            if !delay.is_over() {
                delay.go_on(now.seconds);
            } else if self.has_objectives() {
                self.stays = None;
                self.show_next_objective();
            } else {
                self.let_go(now, timing.place, timing.place, timing);
            }
        }
    }

    /// The last objectives of a quest, and then that it is over.
    fn show_end(&mut self, now: &Moment, timing: &Timing, effects: &mut Vec<Effect>) {
        if self.has_objectives() {
            self.stays = None;
            self.delay = None;
            self.show_next_objective();
            if !self.has_objectives() {
                self.delay = Some(Countdown::new(timing.after_objectives));
            }
            return;
        }
        let Some(delay) = &mut self.delay else {
            self.delay = Some(Countdown::new(0));
            return;
        };
        if !delay.is_over() {
            delay.go_on(now.seconds);
        } else if self.headline.get().is_some() {
            self.let_go(now, timing.quest, timing.quest_before_others, timing);
        } else if self.is_experience_ready() {
            self.show_headline(effects);
            self.announce_experience(timing);
        }
    }

    /// That a place was found.
    fn show_place(&mut self, around: &Around<'_>, timing: &Timing, effects: &mut Vec<Effect>) {
        if self.headline.get().is_some() {
            self.let_go(&around.now, timing.place, timing.place, timing);
        } else if self.is_experience_ready() {
            let mut sounds = Vec::new();
            self.show_headline(&mut sounds);
            if !around.has_battle_music {
                effects.append(&mut sounds);
            }
            effects.push(Effect::Play(Name::new("UIDiscoverLocation")));
            self.announce_experience(timing);
        }
    }

    fn has_objectives(&self) -> bool {
        self.waiting.front().is_some_and(|(first, _)| !first.objectives.is_empty())
    }

    /// Shows the next objective, if there is one and the movie has room for it.
    fn show_next_objective(&mut self) -> bool {
        let next =
            self.waiting.front_mut().filter(|_| self.has_room).and_then(|(first, _)| first.objectives.pop_front());
        let is_shown = next.is_some();
        if let Some(objective) = next {
            self.objective.tell(objective);
            // The movie says so again in each frame. While there is none, all others wait.
            self.has_room = false;
        }
        is_shown
    }

    fn show_headline(&mut self, effects: &mut Vec<Effect>) {
        let Some((first, _)) = self.waiting.front() else { return };
        self.headline.tell(first.headline.clone());
        if let Some((_, picture)) = &first.quest {
            self.picture.tell(Picture(Arc::clone(picture)));
        }
        effects.extend(first.news.sound().map(|sound| Effect::Play(Name::new(sound))));
    }

    /// Whether the experience of the first news can be counted now. If they have none, they need not wait.
    fn is_experience_ready(&self) -> bool {
        self.first_gain().is_none_or(|gain| self.experience.is_ready_for(&gain))
    }

    fn announce_experience(&mut self, timing: &Timing) {
        if let Some(gain) = self.first_gain() {
            self.experience.announce(gain, timing.before_more);
        }
    }

    fn first_gain(&self) -> Option<Gain> {
        self.waiting.front().and_then(|(first, _)| first.gain)
    }

    /// Lets the first news go after `time`, or after `before_others` if more news waited when this time began.
    fn let_go(&mut self, now: &Moment, time: u32, before_others: u32, timing: &Timing) {
        let has_others = self.waiting.len() > 1;
        let Some(stays) = &mut self.stays else {
            self.stays = Some(Countdown::new(if has_others { before_others } else { time }));
            return;
        };
        if !stays.is_over() {
            if !has_others && stays.elapsed() > time {
                stays.left = 0.0;
            } else {
                stays.go_on(now.seconds);
            }
            return;
        }
        let gain = self.first_gain();
        if gain.is_some_and(|gain| !self.experience.has_finished(&gain)) {
            return;
        }
        self.stays = None;
        self.objective.forget();
        self.headline.forget();
        self.picture.forget();
        self.pause = Some(Countdown::new(timing.pause));
        if gain.is_some() {
            self.experience.end_announced(timing.pause);
        }
        self.waiting.pop_front();
    }
}

/// Whether a part can be shown in the modes of now, also if nobody wants to see it.
pub(super) fn fits_mode<E: Host>(scene: &mut Scene<'_, '_, E>, part: Part) -> bool {
    let modes = scene.reach.engine.modes().get();
    part.shown().is_shown(modes.map_or(&[], Vec::as_slice))
}

/// Whether nobody wants to see a part any more, and nobody sees it.
fn is_gone<E: Host>(panel: &Panel, scene: &mut Scene<'_, '_, E>) -> bool {
    !panel.is_wanted(&scene.now) && panel.clip().placement(scene.reach.movie).alpha == 0.0
}
