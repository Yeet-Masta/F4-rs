//! Files that belong to a model, by the name of the model's file.

/// The folder of all models.
const MESHES: &str = r"Data\Meshes\";

/// The model that stands for another one far away, if the files have one: `Tree_far.NIF` for `Tree.nif`.
///
/// As in the original, a name without a point is left as it is, and a point in the name of a folder counts.
pub fn far_model(model: &str) -> String {
    match model.rsplit_once('.') {
        Some((name, _)) => format!("{name}_far.NIF"),
        None => model.to_owned(),
    }
}

/// The model of an object for land that is far away, with its folder: `Data\Meshes\Tree_lod.NIF` for `Tree.nif`.
///
/// The last four letters are replaced, whatever they are. There is none for a shorter name.
pub fn distant_model(model: &str) -> Option<String> {
    let name = model.get(..model.len().checked_sub(4)?)?;
    Some(format!("{MESHES}{name}_lod.NIF"))
}

/// The texture with the directions of a surface that belongs to the one with its colors: `Wall_n.dds` for `Wall.dds`.
pub fn normal_map(texture: &str) -> Option<String> {
    texture.rsplit_once('.').map(|(name, _)| format!("{name}_n.dds"))
}

/// The file with the material that a model has on sides that face a certain direction, such as up, with its folder:
/// `Data\Meshes\Oak.nif.Dm`, or `Data\Meshes\Oak.nif.1.50Dm` for an object of that size.
///
/// Files for drawing in a single pass end in `Ds`.
pub fn directional_material(model: &str, scale: Option<f32>, in_single_pass: bool) -> String {
    let kind = if in_single_pass { "Ds" } else { "Dm" };
    match scale {
        // The original forgets the second point.
        Some(scale) => format!("{MESHES}{model}.{scale:.2}{kind}"),
        None => format!("{MESHES}{model}.{kind}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{directional_material, distant_model, far_model, normal_map};

    #[test]
    fn names_follow_the_model() {
        assert_eq!(far_model(r"Trees\Oak.nif"), r"Trees\Oak_far.NIF");
        assert_eq!(far_model(r"Old.Trees\Oak"), "Old_far.NIF");
        assert_eq!(far_model("Oak"), "Oak");
        assert_eq!(distant_model("Oak.nif").as_deref(), Some(r"Data\Meshes\Oak_lod.NIF"));
        assert_eq!(distant_model("Oak"), None);
        assert_eq!(normal_map("Wall.dds").as_deref(), Some("Wall_n.dds"));
        assert_eq!(normal_map("Wall"), None);
        assert_eq!(directional_material("Oak.nif", None, false), r"Data\Meshes\Oak.nif.Dm");
        assert_eq!(directional_material("Oak.nif", Some(1.5), true), r"Data\Meshes\Oak.nif.1.50Ds");
    }
}
