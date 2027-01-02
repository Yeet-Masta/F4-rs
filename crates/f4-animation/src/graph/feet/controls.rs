//! What a graph says about feet and hands.

use std::sync::Arc;

use f4_formats::Result;

use crate::{
    graph::{
        ragdoll::{RagdollControls, RagdollMix},
        variables::{Slot, limit},
    },
    members::Members,
};

/// As many hands as something can have.
pub const MOST_HANDS: usize = 4;

/// What comes out of a graph for feet and hands, with how much each counts. Nothing stands for 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    pub feet: Option<(f32, FootControls)>,
    pub hands: [Option<(f32, HandControls)>; MOST_HANDS],
    pub ragdoll: Option<Arc<RagdollControls>>,
}

/// Something that plays, with its weight.
pub struct Part<'a>(pub &'a Controls, pub f32);

/// How feet follow the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootControls {
    gains: [f32; GAINS.len()],
    /// Which legs stand on the ground at first. Later all do.
    pub begins: [bool; 8],
}

/// What the numbers of [`FootControls`] are for, in the order of [`GAINS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gain {
    OnOff,
    Rising,
    Falling,
    Planted,
    Raised,
    Holding,
    /// How fast the whole character rises or sinks with its feet.
    Feedback,
    /// How much of that comes from the foot that has to go down farthest. The rest is for the one that goes up.
    DownBias,
    /// How much of the slope of the ground the whole character takes over.
    Align,
    Hip,
    Bend,
    /// How fast the ankle turns.
    Ankle,
}

/// The names of the gains in files.
const GAINS: [(&str, Gain); 12] = [
    ("onOffGain", Gain::OnOff),
    ("groundAscendingGain", Gain::Rising),
    ("groundDescendingGain", Gain::Falling),
    ("footPlantedGain", Gain::Planted),
    ("footRaisedGain", Gain::Raised),
    ("footLockingGain", Gain::Holding),
    ("worldFromModelFeedbackGain", Gain::Feedback),
    ("errorUpDownBias", Gain::DownBias),
    ("alignWorldFromModelGain", Gain::Align),
    ("hipOrientationGain", Gain::Hip),
    ("maxKneeAngleDifference", Gain::Bend),
    ("ankleOrientationGain", Gain::Ankle),
];

/// What a hand holds on to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandControls {
    /// Which hand of the character it is.
    pub hand: usize,
    pub is_on: bool,
    pub target: Grip,
    /// How much of the way it goes there.
    pub part: f32,
    /// How many seconds it takes to get there, and back.
    pub fade_in: f32,
    pub fade_out: f32,
}

/// Something that a hand can hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grip {
    #[default]
    Nothing,
    /// The place of the whole character.
    Character,
    Bone(usize),
}

/// A number of one of the [`HandControls`] that a variable can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandSetting {
    IsOn,
    Target,
    Part,
    FadeOut,
}

impl Grip {
    /// What a file means by the number of a bone, which is negative for the whole character.
    pub fn on(bone: i16) -> Self {
        usize::try_from(bone).map_or(Self::Character, Self::Bone)
    }
}

impl Gain {
    /// The gain that a path in a file means.
    pub fn find(path: &str) -> Option<Self> {
        let name = path.strip_prefix("controlData/gains/")?;
        GAINS.iter().find(|(known, _)| *known == name).map(|(_, gain)| *gain)
    }
}

impl FootControls {
    pub fn read(members: Members) -> Result<Self> {
        /// Less than this counts as no.
        const LEAST: f32 = 1e-4;
        let data = members.part("controlData")?;
        let gains = data.part("gains")?;
        let mut controls = Self { gains: [0.0; GAINS.len()], begins: [false; 8] };
        for (own, (name, _)) in controls.gains.iter_mut().zip(GAINS) {
            *own = gains.real(name)?;
        }
        for (begins, number) in controls.begins.iter_mut().zip(data.reals("enabled")?) {
            // Some files have what is no number there, which counts as yes.
            *begins = number.is_nan() || number >= LEAST;
        }
        Ok(controls)
    }

    /// With these gains. All others are 0.
    #[cfg(test)]
    pub fn of(gains: &[(Gain, f32)]) -> Self {
        let mut controls = Self { gains: [0.0; GAINS.len()], begins: [true; 8] };
        gains.iter().for_each(|(gain, number)| controls.gains[*gain as usize] = *number);
        controls
    }

    pub fn gain(&self, gain: Gain) -> f32 {
        self.gains[gain as usize]
    }

    pub fn slot(&mut self, gain: Gain) -> Slot<'_> {
        Slot::Real(&mut self.gains[gain as usize])
    }
}

impl HandControls {
    /// Reads the hands of a `hkbHandIkControlsModifier`.
    pub fn read_all(members: Members) -> Result<Box<[Self]>> {
        let hands = members.objects("hands")?.into_iter().map(Members).map(|hand| {
            let data = hand.part("controlData")?;
            let index = hand.count("handIndex")?;
            if index >= MOST_HANDS {
                return Err(hand.invalid(format!("nobody has a hand {index}")));
            }
            Ok(Self {
                hand: index,
                is_on: hand.flag("enable")?,
                target: Grip::default(),
                part: data.real("transformOnFraction")?,
                fade_in: data.real("fadeInDuration")?,
                fade_out: data.real("fadeOutDuration")?,
            })
        });
        hands.collect()
    }

    pub fn slot(&mut self, setting: HandSetting) -> Slot<'_> {
        match setting {
            HandSetting::IsOn => Slot::Bool(&mut self.is_on),
            HandSetting::Target => Slot::Grip(&mut self.target),
            HandSetting::Part => Slot::Real(&mut self.part),
            HandSetting::FadeOut => Slot::Real(&mut self.fade_out),
        }
    }
}

impl HandSetting {
    /// The hand and the setting that a path in a file means.
    pub fn find(path: &str) -> Option<(usize, Self)> {
        let (hand, path) = path.strip_prefix("hands:")?.split_once('/')?;
        let setting = match path {
            "enable" => Self::IsOn,
            "controlData/targetHandle" => Self::Target,
            "controlData/transformOnFraction" => Self::Part,
            "controlData/fadeOutDuration" => Self::FadeOut,
            _ => return None,
        };
        Some((hand.parse().ok()?, setting))
    }
}

impl Controls {
    pub fn take_feet(&mut self, feet: FootControls) {
        self.feet = Some((1.0, feet));
    }

    pub fn take_hands(&mut self, hands: &[HandControls]) {
        for hand in hands.iter().filter(|hand| hand.is_on) {
            self.hands[hand.hand] = Some((1.0, *hand));
        }
    }

    /// What comes of several that play at once. If one `fills_up` after the other, each only gets what is left.
    pub fn mix<'a>(parts: impl Iterator<Item = Part<'a>>, fills_up: bool) -> Self {
        let mut mixed = Self::default();
        let mut room = [1.0_f32; MOST_HANDS + 1 + RagdollMix::KINDS];
        let mut total = 0.0;
        let mut ragdoll: Option<RagdollMix> = None;
        for Part(controls, mut weight) in parts {
            // What is left for one hand is the most that the next one can get, and then the feet, as in the original.
            let mut share = |place: usize| {
                if fills_up {
                    weight = weight.min(room[place]);
                }
                room[place] -= weight;
                weight
            };
            for (place, (hand, own)) in controls.hands.iter().zip(&mut mixed.hands).enumerate() {
                if let Some((part, hand)) = hand {
                    let before = own.map_or(0.0, |(part, _)| part);
                    *own = Some((before + share(place) * part, *hand));
                }
            }
            if let Some((part, feet)) = &controls.feet {
                let share = share(MOST_HANDS);
                let (before, sum) =
                    mixed.feet.get_or_insert((0.0, FootControls { gains: [0.0; GAINS.len()], ..*feet }));
                *before += share * part;
                for (sum, gain) in sum.gains.iter_mut().zip(feet.gains) {
                    *sum += share * gain;
                }
                total += share;
            }
            if let Some(controls) = &controls.ragdoll {
                ragdoll.get_or_insert_default().add(controls, &mut |kind| share(MOST_HANDS + 1 + kind));
            }
        }
        mixed.ragdoll = ragdoll.map(|ragdoll| ragdoll.finish().into());
        if let Some((_, feet)) = &mut mixed.feet
            && total != 0.0
        {
            feet.gains = feet.gains.map(|gain| gain / total);
        }
        mixed.scaled(1.0)
    }

    /// The same with everything counting so many times as much.
    pub fn scaled(mut self, scale: f32) -> Self {
        fn scaled<T>(control: &mut Option<(f32, T)>, scale: f32) {
            if let Some((part, _)) = control {
                *part *= scale;
                if *part <= 0.0 {
                    *control = None;
                }
            }
        }
        scaled(&mut self.feet, scale);
        self.hands.iter_mut().for_each(|hand| scaled(hand, scale));
        if let Some(ragdoll) = &mut self.ragdoll
            && scale != 1.0
        {
            Arc::make_mut(ragdoll).scale(scale);
        }
        self
    }
}

/// How much of the way goes by in a step, if `gain` is that of a thirtieth of a second. Unlike most of a graph, this is
/// right at any frame rate.
pub fn gain_in(gain: f32, seconds: f32) -> f32 {
    const STEPS_PER_SECOND: f32 = 30.0;
    limit(1.0 - (1.0 - gain).powf(seconds * STEPS_PER_SECOND), 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feet(weight: f32, gain: f32) -> Controls {
        let feet = FootControls { gains: [gain; GAINS.len()], begins: [true; 8] };
        Controls { feet: Some((weight, feet)), ..Controls::default() }
    }

    fn hand(target: Grip, part: f32) -> Controls {
        let hand = HandControls { hand: 1, is_on: true, target, part, fade_in: 0.0, fade_out: 0.0 };
        let mut controls = Controls::default();
        controls.take_hands(&[hand, HandControls { hand: 2, is_on: false, ..hand }]);
        controls
    }

    #[test]
    fn gains_are_a_mean_and_weights_are_a_sum() {
        let (one, other) = (feet(1.0, 0.2), feet(1.0, 0.6));
        let nothing = Controls::default();
        let mixed = Controls::mix([Part(&one, 0.25), Part(&other, 0.25), Part(&nothing, 0.5)].into_iter(), false);
        let (weight, feet) = mixed.feet.unwrap();
        assert!((weight - 0.5).abs() < 1e-6 && (feet.gain(Gain::Align) - 0.4).abs() < 1e-6, "{weight} {feet:?}");
        assert_eq!(Controls::mix([Part(&one, 0.0)].into_iter(), false).feet, None);
    }

    #[test]
    fn of_layers_each_only_gets_what_is_left() {
        let (one, other) = (feet(1.0, 1.0), feet(1.0, 0.0));
        let mixed = Controls::mix([Part(&one, 0.75), Part(&other, 1.0)].into_iter(), true);
        let (weight, feet) = mixed.feet.unwrap();
        assert_eq!((weight, feet.gain(Gain::Hip)), (1.0, 0.75));
    }

    #[test]
    fn a_hand_holds_what_comes_last() {
        let (one, other) = (hand(Grip::Bone(4), 0.5), hand(Grip::Character, 1.0));
        let mixed = Controls::mix([Part(&one, 0.5), Part(&other, 0.5)].into_iter(), false);
        let (weight, held) = mixed.hands[1].unwrap();
        assert_eq!((weight, held.target, held.part), (1.0, Grip::Character, 1.0));
        // One that is turned off says nothing.
        assert_eq!(mixed.hands[2], None);
        assert_eq!([-1, 3].map(Grip::on), [Grip::Character, Grip::Bone(3)]);
    }

    #[test]
    fn gains_do_not_depend_on_the_frame_rate() {
        let twice = 1.0 - (1.0 - gain_in(0.3, 1.0 / 60.0)).powi(2);
        assert!((gain_in(0.3, 1.0 / 30.0) - 0.3).abs() < 1e-6 && (twice - 0.3).abs() < 1e-6);
        assert_eq!([gain_in(1.0, 0.1), gain_in(0.5, 0.0)], [1.0, 0.0]);
    }

    #[test]
    fn paths_in_files_name_a_hand_and_a_number() {
        assert_eq!(HandSetting::find("hands:2/controlData/targetHandle"), Some((2, HandSetting::Target)));
        assert_eq!(HandSetting::find("hands:x/enable"), None);
        assert_eq!(Gain::find("controlData/gains/footLockingGain"), Some(Gain::Holding));
        assert_eq!(Gain::find("footLockingGain"), None);
    }
}
