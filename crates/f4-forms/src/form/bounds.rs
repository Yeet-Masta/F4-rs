//! How large objects are, by the box around their model.

use glam::Vec3;

use crate::Form;

impl<T> Form<T> {
    /// The lowest and the highest corner of the box. Both are 0 for an object without one.
    pub fn corners(&self) -> [Vec3; 2] {
        self.bounds.unwrap_or_default().map(|corner| Vec3::from_array(corner.map(f32::from)))
    }

    /// Half of the longest way through the box, which is the radius of a ball around it.
    pub fn radius(&self) -> f32 {
        half_of_way(self.extents())
    }

    /// The same without the height.
    pub fn ground_radius(&self) -> f32 {
        let [x, y, _] = self.extents();
        half_of_way([x, y])
    }

    fn extents(&self) -> [i16; 3] {
        let [low, high] = self.bounds.unwrap_or_default();
        // A box larger than 32,767 gets a wrong size, as in the original.
        std::array::from_fn(|axis| low[axis].wrapping_sub(high[axis]))
    }
}

fn half_of_way<const N: usize>(extents: [i16; N]) -> f32 {
    let squares = extents.map(|extent| i32::from(extent) * i32::from(extent));
    let sum = squares.into_iter().fold(0, i32::wrapping_add);
    (sum as f32).sqrt() * 0.5
}

#[cfg(test)]
mod tests {
    use crate::{Form, global::Global};

    #[test]
    fn sizes_are_those_of_the_box() {
        let form = Form::<Global> { bounds: Some([[-1, -2, 0], [2, 2, 12]]), ..Form::default() };
        assert_eq!((form.radius(), form.ground_radius()), (6.5, 2.5));
        assert_eq!(form.corners()[1].to_array(), [2.0, 2.0, 12.0]);
        assert_eq!(Form::<Global>::default().radius(), 0.0);
    }
}
