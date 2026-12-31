//! How what is drawn mixes with what is there.

use f4_formats::material::Blend;
use wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BlendMode {
    /// It replaces what is there.
    Off,
    Standard,
    Additive,
    Multiplied,
    /// Its color was multiplied with its alpha before.
    Premultiplied,
}

impl BlendMode {
    /// How something mixes that is as solid as `alpha` says. The game knows only these few of all pairs of factors, and
    /// takes no other.
    pub fn new(blend: Option<Blend>, alpha: f32) -> Self {
        const ONE: u32 = 0;
        const ZERO: u32 = 1;
        const SOURCE_COLOR: u32 = 2;
        const DESTINATION_COLOR: u32 = 4;
        const SOURCE_ALPHA: u32 = 6;
        const ONE_MINUS_SOURCE_ALPHA: u32 = 7;
        const ONE_MINUS_DESTINATION_ALPHA: u32 = 9;
        match blend.map(|Blend { source, destination }| (source, destination)) {
            None if alpha < 1.0 => Self::Standard,
            Some((SOURCE_ALPHA, ONE_MINUS_SOURCE_ALPHA)) => Self::Standard,
            Some((SOURCE_ALPHA | ONE, ONE) | (SOURCE_ALPHA, ONE_MINUS_DESTINATION_ALPHA)) => Self::Additive,
            Some((ZERO, SOURCE_COLOR) | (DESTINATION_COLOR, ZERO)) => Self::Multiplied,
            Some((ONE, ONE_MINUS_SOURCE_ALPHA)) => Self::Premultiplied,
            _ => Self::Off,
        }
    }

    pub fn state(self) -> Option<BlendState> {
        let (src_factor, dst_factor) = match self {
            Self::Off => return None,
            Self::Standard => (BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha),
            Self::Additive => (BlendFactor::SrcAlpha, BlendFactor::One),
            Self::Multiplied => (BlendFactor::Dst, BlendFactor::Zero),
            Self::Premultiplied => (BlendFactor::One, BlendFactor::OneMinusSrcAlpha),
        };
        let component = BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        Some(BlendState { color: component, alpha: component })
    }
}
