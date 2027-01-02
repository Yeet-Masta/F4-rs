//! Categories of sounds, each with a volume: music, voices, effects and many more.

use std::{collections::HashMap, time::Duration};

use f4_forms::{Link, acoustics::SoundSnapshot, sound::SoundCategory};

use crate::{
    fade::{AttenuationFade, between},
    loudness::MAX_ATTENUATION,
};

/// How much quieter a category is that nobody is to hear, in hundredths of a decibel.
pub const MUTED: u16 = 4000;

/// Why a category is quieter. Each reason has a fade of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// Something wants it to be, such as a conversation.
    Quiet,
    /// It stands still, or is about to.
    Paused,
    /// Nobody is to hear it.
    Muted,
}

/// Whether something is for a category alone, or for all that are a part of it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Only the sounds that have this very category.
    Alone,
    /// Those of its parts as well.
    WithParts,
}

/// All categories, and what the settings, scripts and menus did with them.
#[derive(Clone, Debug, Default)]
pub struct Categories {
    all: HashMap<Link<SoundCategory>, Category>,
    snapshot: Option<Change>,
}

/// The way from one snapshot to another.
#[derive(Clone, Copy, Debug)]
struct Change {
    duration: Duration,
    elapsed: Duration,
}

#[derive(Clone, Debug)]
struct Category {
    parent: Option<Link<SoundCategory>>,
    slider: Option<Link<SoundCategory>>,
    volume: f32,
    /// What the settings say.
    menu_volume: f32,
    /// What a snapshot says, and what it said before and will say.
    snapshot_volume: f32,
    snapshot_way: [f32; 2],
    compressed_volume: f32,
    compression: f32,
    speed: f32,
    least_speed: f32,
    keeps_speed: bool,
    /// By [`Scope`] and then by [`Reason`].
    fades: [[Fade; 3]; 2],
}

/// What a reason does to a category.
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    attenuation: u16,
    way: Option<AttenuationFade>,
    /// Whether it is paused or muted. That begins when the fade is over.
    is_on: bool,
}

impl Categories {
    /// Takes over the categories of the plugins. One whose parents lead back to it counts as having none.
    pub fn new<'a>(categories: impl IntoIterator<Item = (Link<SoundCategory>, &'a SoundCategory)>) -> Self {
        /// As the original multiplies with it, a little more than this part.
        const WHOLE: f32 = 1.0 / 65_535.0;

        let share = |volume: u16| f32::from(volume) * WHOLE;
        let mut all: HashMap<_, _> = categories
            .into_iter()
            .map(|(link, record)| {
                let is_in_menu = record.flags & SoundCategory::IS_IN_MENU != 0;
                let category = Category {
                    parent: record.parent,
                    slider: record.slider,
                    volume: share(record.volume),
                    menu_volume: if is_in_menu { share(record.default_slider) } else { 1.0 },
                    snapshot_volume: 1.0,
                    snapshot_way: [1.0; 2],
                    compressed_volume: record.compressed_volume,
                    compression: 1.0,
                    speed: 1.0,
                    least_speed: record.least_speed,
                    keeps_speed: record.flags & SoundCategory::KEEPS_SPEED != 0,
                    fades: Default::default(),
                };
                (link, category)
            })
            .collect();
        let endless: Vec<_> = all.keys().copied().filter(|&link| leads_back(&all, link)).collect();
        for link in endless {
            if let Some(category) = all.get_mut(&link) {
                category.parent = None;
            }
        }
        Self { all, snapshot: None }
    }

    /// The category itself and all that it is a part of.
    fn with_parents(&self, category: Link<SoundCategory>) -> impl Iterator<Item = &Category> {
        let first = self.all.get(&category);
        std::iter::successors(first, |category| category.parent.and_then(|parent| self.all.get(&parent)))
    }

    /// The factor for the volume of its sounds: from its record and those of its parents, from settings and snapshots,
    /// and for room that it makes for others.
    pub fn volume(&self, category: Link<SoundCategory>) -> f32 {
        let Some(own) = self.all.get(&category) else { return 1.0 };
        let volumes = self.with_parents(category).map(|category| category.volume * category.snapshot_volume);
        let all: f32 = volumes.reduce(|all, volume| all * volume).unwrap_or(1.0);
        let slider = own.slider.and_then(|slider| self.all.get(&slider)).unwrap_or(own);
        slider.menu_volume * own.compression * all
    }

    /// Changes the volume that the settings say, from 0 to 1. Categories whose control this one is change too.
    pub fn set_volume(&mut self, category: Link<SoundCategory>, volume: f32) {
        if let Some(category) = self.all.get_mut(&category) {
            category.menu_volume = volume;
        }
    }

    /// How much quieter its sounds are because of fades, in hundredths of a decibel.
    pub fn attenuation(&self, category: Link<SoundCategory>) -> u16 {
        let mut all = 0;
        for (index, category) in self.with_parents(category).enumerate() {
            let scopes = if index == 0 { &category.fades[..] } else { &category.fades[1..] };
            let fades = scopes.iter().flatten();
            if fades.clone().any(|fade| fade.is_on) {
                return MUTED;
            }
            all += fades.map(|fade| u32::from(fade.attenuation)).sum::<u32>();
            if all >= MUTED.into() {
                break;
            }
        }
        all.min(MAX_ATTENUATION.into()) as u16
    }

    /// Whether its sounds stand still.
    pub fn is_paused(&self, category: Link<SoundCategory>) -> bool {
        self.with_parents(category).enumerate().any(|(index, category)| {
            let scopes = if index == 0 { &category.fades[..] } else { &category.fades[1..] };
            scopes.iter().any(|fades| fades[Reason::Paused as usize].is_on)
        })
    }

    /// Makes it quieter by an attenuation in hundredths of a decibel, slowly. 0 brings it back.
    pub fn fade_to(&mut self, category: Link<SoundCategory>, scope: Scope, attenuation: u16, duration: Duration) {
        self.fade(category, scope, Reason::Quiet, attenuation, duration);
    }

    /// Lets its sounds fade out and then stand still.
    pub fn pause(&mut self, category: Link<SoundCategory>, scope: Scope, duration: Duration) {
        self.fade(category, scope, Reason::Paused, MUTED, duration);
    }

    /// Lets its sounds go on and fade in.
    pub fn resume(&mut self, category: Link<SoundCategory>, scope: Scope, duration: Duration) {
        self.fade(category, scope, Reason::Paused, 0, duration);
    }

    /// Lets its sounds fade out. They go on without being heard.
    pub fn mute(&mut self, category: Link<SoundCategory>, scope: Scope, duration: Duration) {
        self.fade(category, scope, Reason::Muted, MUTED, duration);
    }

    /// Lets its sounds fade in again.
    pub fn unmute(&mut self, category: Link<SoundCategory>, scope: Scope, duration: Duration) {
        self.fade(category, scope, Reason::Muted, 0, duration);
    }

    fn fade(
        &mut self,
        category: Link<SoundCategory>,
        scope: Scope,
        reason: Reason,
        attenuation: u16,
        duration: Duration,
    ) {
        let Some(category) = self.all.get_mut(&category) else { return };
        let fade = &mut category.fades[scope as usize][reason as usize];
        // What comes back is heard from the start of the fade on.
        if attenuation == 0 {
            fade.is_on = false;
        }
        fade.way = Some(AttenuationFade::new(fade.attenuation, attenuation, duration));
        fade.advance(Duration::ZERO, reason);
    }

    /// How fast its sounds are: the product of its own speed and that of its parents, but not slower than the greatest
    /// of their limits.
    pub fn speed(&self, category: Link<SoundCategory>) -> f32 {
        let speed = self.with_parents(category).map(|category| category.speed).product::<f32>();
        speed.max(self.with_parents(category).map(|category| category.least_speed).fold(0.0, f32::max))
    }

    /// Changes how fast its sounds are, as for slow motion.
    pub fn set_speed(&mut self, category: Link<SoundCategory>, speed: f32) {
        if let Some(category) = self.all.get_mut(&category) {
            category.speed = speed;
        }
    }

    /// Whether a sound that has begun keeps its speed.
    pub fn keeps_speed(&self, category: Link<SoundCategory>) -> bool {
        self.all.get(&category).is_some_and(|category| category.keeps_speed)
    }

    /// Makes room for other sounds: with 0 all categories have their volume, with 1 the one for when they are to be as
    /// quiet as they can.
    pub fn compress(&mut self, strength: f32) {
        for category in self.all.values_mut() {
            category.compression = between(1.0, category.compressed_volume, strength);
        }
    }

    /// Goes over to the volumes of a snapshot, or back to none. Categories that it does not name get their usual volume.
    pub fn snap_to(&mut self, snapshot: Option<&SoundSnapshot>, duration: Duration) {
        for (link, category) in &mut self.all {
            let wanted = snapshot.and_then(|snapshot| {
                snapshot.volumes.iter().find(|(category, _)| *category == Some(*link)).map(|(_, volume)| *volume)
            });
            category.snapshot_way = [category.snapshot_volume, wanted.unwrap_or(1.0)];
        }
        self.snapshot = Some(Change { duration, elapsed: Duration::ZERO });
        self.advance(Duration::ZERO);
    }

    /// Lets time go by.
    pub fn advance(&mut self, time: Duration) {
        if let Some(change) = &mut self.snapshot {
            change.elapsed += time;
            let is_over = change.elapsed >= change.duration;
            let share = if is_over { 1.0 } else { change.elapsed.as_secs_f32() / change.duration.as_secs_f32() };
            for category in self.all.values_mut() {
                let [from, to] = category.snapshot_way;
                category.snapshot_volume = if is_over { to } else { between(from, to, share) };
            }
            if is_over {
                self.snapshot = None;
            }
        }
        for category in self.all.values_mut() {
            for fades in &mut category.fades {
                for (fade, reason) in fades.iter_mut().zip([Reason::Quiet, Reason::Paused, Reason::Muted]) {
                    fade.advance(time, reason);
                }
            }
        }
    }
}

impl Fade {
    fn advance(&mut self, time: Duration, reason: Reason) {
        let Some(way) = &mut self.way else { return };
        way.advance(time);
        self.attenuation = way.attenuation();
        if way.is_over() {
            self.is_on = reason != Reason::Quiet && self.attenuation > 0;
            self.way = None;
        }
    }
}

/// Whether the parents of a category lead back to one of them.
fn leads_back(all: &HashMap<Link<SoundCategory>, Category>, category: Link<SoundCategory>) -> bool {
    let parents = std::iter::successors(Some(category), |link| all.get(link)?.parent);
    parents.take(all.len() + 1).count() > all.len()
}

#[cfg(test)]
mod tests {
    use f4_forms::form::FormId;

    use super::*;

    /// The master category, the effects, and the steps, which are a part of them.
    fn links() -> [Link<SoundCategory>; 3] {
        [1, 2, 3].map(|id| Link::new(FormId(id)))
    }

    fn categories() -> Categories {
        let [master, effects, steps] = links();
        let half = u16::MAX / 2 + 1;
        let master_record = SoundCategory { volume: half, ..SoundCategory::default() };
        let effects_record = SoundCategory {
            parent: Some(master),
            flags: SoundCategory::IS_IN_MENU,
            default_slider: half,
            ..SoundCategory::default()
        };
        let steps_record = SoundCategory {
            parent: Some(effects),
            slider: Some(effects),
            compressed_volume: 0.5,
            least_speed: 0.3,
            ..SoundCategory::default()
        };
        Categories::new([(master, &master_record), (effects, &effects_record), (steps, &steps_record)])
    }

    fn assert_close(one: f32, other: f32) {
        assert!((one - other).abs() < 1e-4, "{one}, not {other}");
    }

    const fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    #[test]
    fn volumes_multiply_from_the_parents_on() {
        let [master, effects, steps] = links();
        let mut categories = categories();
        assert_close(categories.volume(master), 0.5);
        assert_close(categories.volume(effects), 0.25);
        // Its control is that of the effects.
        assert_close(categories.volume(steps), 0.25);
        categories.set_volume(effects, 1.0);
        assert_close(categories.volume(steps), 0.5);
        categories.compress(0.5);
        assert_close(categories.volume(steps), 0.375);
        assert_close(categories.volume(Link::new(FormId(9))), 1.0);
    }

    #[test]
    fn a_snapshot_changes_volumes_slowly_and_goes_away_again() {
        let [master, effects, steps] = links();
        let mut categories = categories();
        categories.set_volume(effects, 1.0);
        let snapshot = SoundSnapshot { volumes: vec![(Some(effects), 0.0)], ..SoundSnapshot::default() };
        categories.snap_to(Some(&snapshot), ms(100));
        assert_close(categories.volume(steps), 0.5);
        categories.advance(ms(50));
        assert_close(categories.volume(steps), 0.25);
        categories.advance(ms(50));
        assert_eq!(categories.volume(steps), 0.0);
        assert_close(categories.volume(master), 0.5);
        categories.snap_to(None, ms(0));
        assert_close(categories.volume(steps), 0.5);
    }

    #[test]
    fn a_pause_begins_when_all_is_quiet_and_ends_at_once() {
        let [master, effects, steps] = links();
        let mut categories = categories();
        categories.pause(effects, Scope::WithParts, ms(100));
        categories.advance(ms(50));
        assert_eq!((categories.attenuation(steps), categories.is_paused(steps)), (MUTED / 2, false));
        categories.advance(ms(50));
        assert_eq!((categories.attenuation(steps), categories.is_paused(steps)), (MUTED, true));
        assert!(!categories.is_paused(master));
        categories.resume(effects, Scope::WithParts, ms(100));
        assert_eq!((categories.attenuation(steps), categories.is_paused(steps)), (MUTED, false));
        categories.advance(ms(100));
        assert_eq!(categories.attenuation(steps), 0);
    }

    #[test]
    fn what_is_for_one_category_alone_leaves_its_parts() {
        let [master, effects, steps] = links();
        let mut categories = categories();
        categories.mute(effects, Scope::Alone, ms(0));
        assert_eq!([effects, steps].map(|category| categories.attenuation(category)), [MUTED, 0]);
        categories.fade_to(master, Scope::WithParts, 600, ms(0));
        assert_eq!([effects, steps].map(|category| categories.attenuation(category)), [MUTED, 600]);
        categories.unmute(effects, Scope::Alone, ms(0));
        assert_eq!([effects, steps].map(|category| categories.attenuation(category)), [600, 600]);
    }

    #[test]
    fn speeds_multiply_down_to_the_greatest_limit() {
        let [master, _, steps] = links();
        let mut categories = categories();
        categories.set_speed(master, 0.5);
        categories.set_speed(steps, 0.8);
        assert_close(categories.speed(steps), 0.4);
        categories.set_speed(master, 0.1);
        assert_close(categories.speed(steps), 0.3);
        assert_close(categories.speed(master), 0.1);
    }

    #[test]
    fn categories_that_are_their_own_parents_end_nowhere() {
        let [master, effects, steps] = links();
        let around = |parent| SoundCategory { parent: Some(parent), ..SoundCategory::default() };
        let (one, two, three) = (around(effects), around(master), around(master));
        let categories = Categories::new([(master, &one), (effects, &two), (steps, &three)]);
        assert_close(categories.volume(steps), 1.0);
        assert!(!categories.is_paused(steps));
    }
}
