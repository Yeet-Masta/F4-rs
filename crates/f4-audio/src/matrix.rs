//! Puts a sound on the loudspeakers.

use crate::{effect::Frame, speakers::Matrix};

/// Adds the channels of a sound to the samples of all loudspeakers, which follow each other in `mixed`.
///
/// The volumes go evenly from `from` to `to`, and reach that with the first sample after these.
pub fn mix(frames: &[Frame], from: &Matrix, to: &Matrix, speakers: usize, mixed: &mut [f32]) {
    let length = frames.len() as f32;
    let steps: Matrix = std::array::from_fn(|channel| {
        std::array::from_fn(|speaker| (to[channel][speaker] - from[channel][speaker]) / length)
    });
    for (index, (frame, mixed)) in frames.iter().zip(mixed.chunks_exact_mut(speakers)).enumerate() {
        for (speaker, sample) in mixed.iter_mut().enumerate() {
            let volume = |channel: usize| index as f32 * steps[channel][speaker] + from[channel][speaker];
            *sample += volume(0) * frame[0] + volume(1) * frame[1];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_change_evenly() {
        let matrix = |left: f32, right: f32| {
            let mut matrix = Matrix::default();
            matrix[0][..2].copy_from_slice(&[left, right]);
            matrix
        };
        let mut mixed = [1.0; 8];
        mix(&[[2.0, 9.0]; 4], &matrix(0.0, 1.0), &matrix(1.0, 1.0), 2, &mut mixed);
        // The second channel has no volume anywhere.
        assert_eq!(mixed, [1.0, 3.0, 1.5, 3.0, 2.0, 3.0, 2.5, 3.0]);
    }
}
