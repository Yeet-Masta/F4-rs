//! What a push between two bodies does, and how hard it has to be.

use glam::Vec3;

use super::{
    Pace,
    movers::{End, Mover},
};

/// How two motions turn if they are pushed at some place in some direction: for each, the arm of that push around its
/// center, along its own axes.
pub type Arms = [Vec3; 2];

/// The arms of a push at a point that moves the first one in a direction and the second one against it. `reach` is added
/// to the place only for the first one.
pub fn arms_at(ends: &[End; 2], point: Vec3, reach: Vec3, direction: Vec3) -> Arms {
    let [first, second] = ends;
    [first.along((point - first.center + reach).cross(direction)), second.along(direction.cross(point - second.center))]
}

/// The arms of what turns the first one around an axis, and the second one against it.
pub fn arms_around([first, second]: &[End; 2], axis: Vec3) -> Arms {
    [first.along(axis), second.along(-axis)]
}

/// How much a push of 1 with some arms changes the speed along another one, or along itself. `along` is how much both
/// directions have in common: 1 for the same, and 0 for what only turns.
pub fn give(ends: &[End; 2], one: &Arms, other: &Arms, along: f32) -> f32 {
    let [first, second] = ends;
    let turned = one[0] * other[0] * first.inverse_inertia + one[1] * other[1] * second.inverse_inertia;
    let moved = (first.inverse_mass + second.inverse_mass) * along;
    // The original adds the parts in this order.
    (turned.x + turned.z) + (turned.y + moved)
}

/// How hard both have to be pushed to change their speed by 1, for a speed that gives way by `give`.
pub fn mass_of(give: f32) -> f32 {
    if give == 0.0 { 0.0 } else { Pace::DAMPING / give }
}

/// How fast two come apart along a direction.
pub fn speed_apart([first, second]: &[Mover; 2], direction: Vec3, arms: &Arms) -> f32 {
    let turning = arms[0] * first.spin + arms[1] * second.spin;
    (turning + (first.velocity - second.velocity) * direction).element_sum()
}

/// The same from the speeds that both really had in the last step.
pub fn last_speed_apart([first, second]: &[End; 2], direction: Vec3, arms: &Arms) -> f32 {
    let turning = arms[0] * first.last_spin + arms[1] * second.last_spin;
    (turning + (first.last_velocity - second.last_velocity) * direction).element_sum()
}

/// Pushes the first one in a direction, and the second one against it.
pub fn push([first, second]: &mut [Mover; 2], impulse: f32, direction: Vec3, arms: &Arms) {
    first.velocity += direction * (impulse * first.inverse_mass);
    second.velocity -= direction * (impulse * second.inverse_mass);
    first.spin += arms[0] * (first.inverse_inertia * impulse);
    second.spin += arms[1] * (second.inverse_inertia * impulse);
}
