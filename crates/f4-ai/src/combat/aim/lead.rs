//! Where a shot has to go that takes a while and falls on its way.

use std::f32::consts::FRAC_PI_4;

/// How far up one has to shoot to hit something, in radians: the lower one of the two ways. What is out of reach is shot
/// at half-way up, which goes farthest.
///
/// `distance` is how far away it is as seen from above, `rise` how much higher it is, and `fall` the speed that the
/// projectile gains downwards in each second.
pub fn angle_to_hit(distance: f32, rise: f32, speed: f32, fall: f32) -> f32 {
    let square = speed * speed;
    let pull = distance * fall;
    let left_over = square * square - (rise * 2.0 * square + pull * distance) * fall;
    if left_over > 0.0 {
        let root = left_over.sqrt();
        let scale = 1.0 / pull;
        let [low, high] = [(square - root) * scale, (root + square) * scale];
        if low < high { low } else { high }.atan()
    } else {
        FRAC_PI_4
    }
}

/// How many seconds something flies that is shot so far up.
pub fn flight_time(distance: f32, angle: f32, speed: f32) -> f32 {
    distance / (angle.cos() * speed)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_4;

    use super::{angle_to_hit, flight_time};

    #[test]
    fn a_shot_at_the_angle_hits() {
        let (distance, rise, speed, fall) = (800.0, 120.0, 1500.0, 600.0);
        let angle = angle_to_hit(distance, rise, speed, fall);
        let seconds = flight_time(distance, angle, speed);
        let height = speed * angle.sin() * seconds - 0.5 * fall * seconds * seconds;
        assert!((height - rise).abs() < 0.01, "{height}");
        // The other way goes up steeply.
        assert!(angle < FRAC_PI_4);
    }

    #[test]
    fn what_is_out_of_reach_is_shot_at_half_way_up() {
        assert_eq!(angle_to_hit(10_000.0, 0.0, 100.0, 600.0), FRAC_PI_4);
    }
}
