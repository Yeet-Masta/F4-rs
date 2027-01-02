//! What a clip does with the bones and with the whole character.

use super::{ClipState, Step};
use crate::{
    animation::{Animation, Layer},
    graph::{
        blend::{Output, PartialPose, Sum},
        family::Source,
        node::{Clip, ClipFlags, Play},
        project::Body,
    },
    mirror::Mirrored,
    motion::Cut,
    pose::Placement,
};

/// A clip that began again while it played still shows for a while where it was before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Echo {
    /// How many seconds of the animation it is ahead.
    offset: f32,
    weight: f32,
    /// How much of its weight goes in a second.
    loss: f32,
}

/// The way in the animation that the character moves along in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Way {
    from: f32,
    to: f32,
    /// How often it came round to the start.
    rounds: i32,
    cut: Cut,
}

impl ClipState {
    /// Finds out how the character moves in a step. Without one it has come to the end, and moves no more unless the
    /// clip `MOVES_ON`.
    pub(super) fn find_way(&self, clip: &Clip, source: &Source, step: Option<Step>, seconds: f32) -> Option<Way> {
        let [start, end] = self.settings.cropped;
        let cut = Cut { start, end };
        let way = |from, to, rounds| Some(Way { from, to, rounds, cut });
        let speed = self.speed(clip, self.settings.length(source));
        let ends = step.is_none_or(|step| step.goes_beyond);
        match step {
            _ if ends && clip.flags.contains(ClipFlags::MOVES_ON) && clip.play != Play::ByUser => {
                // The movement of the last moments goes on and on.
                let start = self.began_cropped[0];
                let end = start + self.settings.length(source);
                if speed > 0.0 {
                    way((end - seconds).max(start), end, 0)
                } else {
                    way((start + seconds).min(end), start, 0)
                }
            }
            Some(Step { from, to, .. }) if clip.play == Play::ThereAndBack => way(from, to, 0),
            Some(Step { from, to, rounds, .. }) => way(from, to, rounds),
            None => None,
        }
    }

    /// Keeps where the clip is as an echo that fades away, as it is about to begin again.
    pub(super) fn add_echo(&mut self, clip: &Clip, source: &Source, offset: f32, fade: f32) {
        /// Of more than this many, the faintest one gives way.
        const MOST: usize = 2;
        let duration = self.settings.length(source);
        for echo in &mut self.echoes {
            echo.offset += offset;
            if echo.offset > duration && clip.play == Play::Repeat {
                echo.offset -= duration;
            }
        }
        let weight = 1.0 - self.echoes.iter().map(|echo| echo.weight).sum::<f32>();
        let echo = Echo { offset, weight, loss: 1.0 / fade };
        if self.echoes.len() < MOST {
            self.echoes.push(echo);
        } else if let Some(faintest) = self.echoes.iter_mut().min_by(|one, other| one.weight.total_cmp(&other.weight))
            && faintest.weight < weight
        {
            *faintest = echo;
        }
    }

    pub(super) fn fade_echoes(&mut self, seconds: f32) {
        for echo in &mut self.echoes {
            echo.weight -= seconds * echo.loss;
        }
        self.echoes.retain(|echo| echo.weight > 0.0);
    }

    pub fn output(&self, clip: &Clip, source: &Source, body: &Body) -> Output {
        let mirror = body.mirror.as_ref().filter(|_| clip.flags.contains(ClipFlags::IS_MIRRORED));
        let Some(animation) = &source.animation else {
            let rest = body.skeleton.rest_pose();
            let rest = mirror.map_or_else(|| rest.clone(), |mirror| mirror.pose(&rest, Mirrored::Places));
            return Output::still(PartialPose::whole(rest, Layer::Replaces));
        };
        let motion = self.way.zip(animation.motion()).map(|(way, motion)| {
            let motion = motion.between(way.from, way.to, way.rounds, way.cut);
            mirror.map_or(motion, |mirror| mirror.motion(&motion))
        });

        let kind = if animation.layer() == Layer::Replaces { Mirrored::Places } else { Mirrored::Additions };
        let mut pose = PartialPose { layer: animation.layer(), ..PartialPose::missing(body.skeleton.bones().len()) };
        for (bone, place) in animation.bones().iter().zip(self.tracks(clip, source, animation)) {
            let Some(bone) = *bone else { continue };
            let (bone, place) = match mirror {
                Some(mirror) => match mirror.bone(bone, &place, kind) {
                    Some(mirrored) => mirrored,
                    None => continue,
                },
                None => (bone, place),
            };
            if let (Some(own), Some(weight)) = (pose.bones.get_mut(bone), pose.weights.get_mut(bone)) {
                (*own, *weight) = (place, 1.0);
            }
        }
        Output { motion: motion.unwrap_or_default(), ..Output::still(pose) }
    }

    /// Where the tracks of the animation are now, with the echoes.
    fn tracks(&self, clip: &Clip, source: &Source, animation: &Animation) -> Vec<Placement> {
        if self.echoes.is_empty() {
            return animation.tracks(self.time);
        }
        let mut sums = vec![Sum::NOTHING; animation.bones().len()];
        let mut left = 1.0;
        let echoes = self.echoes.iter().map(|echo| (echo.offset, Some(echo.weight)));
        for (offset, weight) in echoes.chain([(0.0, None)]) {
            let (time, rounds) = self.time_after(source, offset);
            let time =
                if clip.play == Play::Once && rounds != 0 { source.duration + self.began_cropped[0] } else { time };
            let weight = weight.unwrap_or(left);
            left -= weight;
            for (sum, place) in sums.iter_mut().zip(animation.tracks(time)) {
                sum.add(&place, weight);
            }
        }
        sums.iter().map(|sum| sum.mean().unwrap_or_default()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::node::ClipSettings;

    const LENGTH: f32 = 2.0;

    fn source() -> Source {
        Source { duration: LENGTH, ..Source::default() }
    }

    fn start(play: Play, flags: ClipFlags, speed: f32) -> (Clip, ClipState) {
        let settings =
            ClipSettings { start_time: 0.0, speed, enforced_duration: 0.0, user_part: 0.0, cropped: [0.0; 2] };
        let clip =
            Clip { animation: "Walk.hkt".into(), is_chosen_outside: false, settings, play, flags, triggers: [].into() };
        let mut state = ClipState::new(&clip);
        state.restart(&clip, &source());
        (clip, state)
    }

    /// From where to where the character moves in each step, and how many rounds it goes meanwhile.
    fn ways(play: Play, flags: ClipFlags, speed: f32, steps: &[f32]) -> Vec<Option<(f32, f32, i32)>> {
        let (clip, mut state) = start(play, flags, speed);
        let mut way = |seconds: &f32| {
            state.advance(&clip, &source(), *seconds);
            state.way.map(|way| (way.from, way.to, way.rounds))
        };
        steps.iter().map(&mut way).collect()
    }

    #[test]
    fn characters_move_until_the_end_of_a_clip() {
        let steps = [1.5, 1.0, 0.25];
        let none = ClipFlags::empty();
        assert_eq!(
            ways(Play::Repeat, none, 1.0, &steps),
            [Some((0.0, 1.5, 0)), Some((1.5, 0.5, 1)), Some((0.5, 0.75, 0))]
        );
        assert_eq!(ways(Play::Once, none, 1.0, &steps), [Some((0.0, 1.5, 0)), Some((1.5, 2.0, 0)), None]);
        // There and back is one way in an animation that only goes there.
        assert_eq!(ways(Play::ThereAndBack, none, 1.0, &steps)[1], Some((1.5, 1.5, 0)));
    }

    #[test]
    fn some_go_on_with_the_last_moments() {
        let on = ClipFlags::MOVES_ON;
        let steps = [1.5, 1.0, 0.25];
        assert_eq!(ways(Play::Once, on, 1.0, &steps), [Some((0.0, 1.5, 0)), Some((1.0, 2.0, 0)), Some((1.75, 2.0, 0))]);
        // One that ends exactly with a step has nothing left over.
        assert_eq!(ways(Play::Once, on, 1.0, &[1.5, 0.5])[1], Some((1.5, 2.0, 0)));
        assert_eq!(ways(Play::Once, on, -1.0, &[3.0, 0.25]), [Some((2.0, 0.0, 0)), Some((0.25, 0.0, 0))]);
    }

    #[test]
    fn echoes_fade_and_the_faintest_gives_way() {
        let (clip, mut state) = start(Play::Repeat, ClipFlags::empty(), 1.0);
        state.add_echo(&clip, &source(), 0.5, 1.0);
        assert_eq!(state.echoes, [Echo { offset: 0.5, weight: 1.0, loss: 1.0 }]);
        state.fade_echoes(0.25);
        // The older one moves on with the clip, round and round, and the newer gets what is left.
        state.add_echo(&clip, &source(), 1.75, 2.0);
        let echoes = [Echo { offset: 0.25, weight: 0.75, loss: 1.0 }, Echo { offset: 1.75, weight: 0.25, loss: 0.5 }];
        assert_eq!(state.echoes, echoes);
        state.fade_echoes(0.5);
        assert_eq!(state.echoes.len(), 1, "nothing is left of the second");
        state.add_echo(&clip, &source(), 0.25, 4.0);
        state.fade_echoes(0.125);
        state.add_echo(&clip, &source(), 1.0, 4.0);
        assert_eq!(state.echoes.iter().map(|echo| echo.offset).collect::<Vec<_>>(), [1.0, 1.25]);
    }
}
