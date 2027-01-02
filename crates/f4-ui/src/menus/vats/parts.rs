//! The parts of the target, as the movie shows them: a frame with a name, health and the chance to hit it.

use super::{Aim, Host, Part, VatsMenu};
use crate::{
    menu::Reach,
    movie::{Object, Value},
    objects::{
        self, Clip,
        color::{Backdrop, Colored, Tint},
    },
};

/// A part with what the movie shows of it.
#[derive(Debug)]
pub(super) struct ShownPart {
    /// Its kind, if it is a part of a body.
    pub kind: Option<u8>,
    /// Nothing if the player cannot aim at any part, or if the movie has no such thing.
    frame: Option<Colored>,
    /// The chance to hit it, from 0 to 1. Nothing if it was not worked out yet.
    chance: Option<f32>,
    is_measured: bool,
    bonus: f32,
    /// Whether the movie shows another chance.
    is_news: bool,
}

impl ShownPart {
    /// A part that is not shown.
    pub fn new(part: &Part) -> Self {
        Self { kind: part.kind, frame: None, chance: None, is_measured: false, bonus: 0.0, is_news: false }
    }

    /// Makes what the movie shows of a part, in the menu `root`. `owner` answers what the movie calls.
    pub fn show<E: Host>(&mut self, part: &Part, root: &Object, owner: &mut VatsMenu, reach: &mut Reach<'_, E>) {
        const CLASS: &str = "PartInfo";
        /// The kinds of the middle of a body and of both heads.
        const MIDDLES: [u8; 3] = [0, 1, 5];

        let (colors, share) = (reach.engine.colors(), reach.engine.settings().backdrop_share);
        let menu = Clip::new(reach.movie, root.clone());
        let Some(clip) = reach.with_movie(owner, |movie, game| menu.attach(movie, CLASS, "", game)) else { return };
        let object = clip.object().clone();
        let mut frame = Colored::new(reach.movie, clip, &colors);
        for (name, tint) in [("TintedContainer", Tint::Hud), ("TargetBracketsInstance", Tint::Warning)] {
            let path = format!("GraphicInstance.{name}");
            let Some(clip) = frame.clip.part(reach.movie, &path) else { continue };
            let mut inner = Colored::new(reach.movie, clip, &colors);
            inner.paint(reach.movie, tint, 1.0, &colors);
            if tint == Tint::Hud {
                inner.shade(Backdrop::Hud, share, &colors);
            }
            frame.parts.push(inner);
        }
        // Its name is beside a limb, and above all others.
        let is_beside = part.kind.is_some_and(|kind| !MIDDLES.contains(&kind));
        for (function, value) in [
            ("SetName", Value::Text(part.name.clone())),
            ("SetHealthPercent", part.health.into()),
            ("SetOffsetPosition", is_beside.into()),
        ] {
            reach.invoke(owner, &object, function, &[value]);
        }
        if let Value::Object(list) = reach.movie.member(root, LIST) {
            objects::push(reach.movie, &list, object.into());
        }
        self.frame = Some(frame);
    }

    /// Takes it out of the movie.
    pub fn remove<E: Host>(self, root: &Object, owner: &mut VatsMenu, reach: &mut Reach<'_, E>) {
        if let Some(frame) = self.frame {
            let menu = Clip::new(reach.movie, root.clone());
            reach.with_movie(owner, |movie, game| menu.detach(movie, &frame.clip, game));
        }
    }

    /// Its object in the movie.
    pub fn object(&self) -> Option<Object> {
        self.frame.as_ref().map(|frame| frame.clip.object().clone())
    }

    /// What has colors, for the renderer.
    pub fn colored(&self) -> Option<&Colored> {
        self.frame.as_ref()
    }

    /// Takes over new colors of the game.
    pub fn recolor<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(frame) = &mut self.frame {
            frame.recolor(reach.movie, &reach.engine.colors());
        }
    }

    /// Shows it, or hides it.
    pub fn set_shown<E: Host>(&self, is_shown: bool, reach: &mut Reach<'_, E>) {
        if let Some(frame) = &self.frame {
            frame.clip.place(reach.movie, |place| place.set_alpha(if is_shown { 100.0 } else { 0.0 }));
        }
    }

    /// The chance to hit it.
    pub fn chance(&self) -> f32 {
        self.chance.unwrap_or(0.0)
    }

    /// Takes over how well the player can hit it. Small changes wait until `is_time` says that it is time to show them.
    pub fn take(&mut self, aim: &Aim, is_time: bool) {
        if aim.chance.is_some() && aim.bonus != self.bonus {
            self.bonus = aim.bonus;
            self.is_news = true;
        }
        let could_hit = self.chance.map(|chance| chance > 0.0);
        let can_hit = aim.chance.is_some_and(|chance| chance > 0.0);
        self.is_news |= is_time && aim.chance.is_some()
            || !self.is_measured && aim.is_measured
            || could_hit.is_some_and(|could_hit| could_hit != can_hit);
        self.is_measured |= aim.is_measured;
        self.chance = Some(aim.chance.unwrap_or(0.0).clamp(0.0, 1.0));
    }

    /// The chance in percent, if the movie has to show another one.
    pub fn take_news(&mut self) -> Option<f32> {
        /// It never promises more.
        const MOST: f32 = 95.0;

        let chance = self.chance.filter(|_| self.is_news)?;
        self.is_news = false;
        Some((chance * 100.0).clamp(0.0, MOST))
    }
}

/// The list of the menu in the movie that has all parts.
pub(super) const LIST: &str = "PartInfos";

#[cfg(test)]
mod tests {
    use super::{Aim, Part, ShownPart};

    fn aim(chance: Option<f32>) -> Aim {
        Aim { is_measured: true, chance, bonus: 0.0 }
    }

    #[test]
    fn small_changes_wait() {
        let mut part = ShownPart::new(&Part::default());
        part.take(&Aim::default(), true);
        assert_eq!(part.take_news(), None);
        part.take(&aim(Some(0.5)), false);
        assert_eq!(part.take_news(), Some(50.0));
        part.take(&aim(Some(0.25)), false);
        assert_eq!(part.take_news(), None);
        part.take(&aim(Some(0.25)), true);
        assert_eq!(part.take_news(), Some(25.0));
        part.take(&Aim { bonus: 0.5, ..aim(Some(1.25)) }, false);
        assert_eq!((part.take_news(), part.chance()), (Some(95.0), 1.0));
    }

    #[test]
    fn nobody_waits_for_whether_it_can_be_hit_at_all() {
        let mut part = ShownPart::new(&Part::default());
        part.take(&aim(Some(0.5)), false);
        part.take_news();
        part.take(&aim(None), false);
        assert_eq!(part.take_news(), Some(0.0));
        part.take(&aim(Some(0.5)), false);
        assert_eq!(part.take_news(), Some(50.0));
    }
}
