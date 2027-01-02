//! Which materials a model has after all its parts and its form have changed some.

use std::collections::BTreeMap;

use f4_core::name::Name;
use f4_formats::nif::{Block, Nif};
use f4_forms::{Forms, Link, instance::Additions, material::MaterialSwap, model::SwappedModel};

use super::Files;
use crate::mesh::extra::below;

/// The materials that take the places of others on a model, and its color.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    /// The other materials.
    pub swap: Option<Link<MaterialSwap>>,
    /// The place in the texture with the colors of a palette.
    pub color: Option<f32>,
}

impl From<&SwappedModel> for Paint {
    fn from(model: &SwappedModel) -> Self {
        Self { swap: model.swap, color: model.color }
    }
}

/// The looks of shapes while a model is put together.
///
/// Each change looks at the material that the file of the mesh names, and not at what an earlier change has put there.
/// So the last one that knows a material counts.
pub(super) struct Painter<'a, F> {
    pub forms: &'a Forms,
    pub files: &'a F,
    /// By the block of the shape.
    looks: BTreeMap<usize, Look>,
}

/// What was changed about a shape.
#[derive(Clone, Debug, Default)]
struct Look {
    material: Option<String>,
    color: Option<f32>,
}

impl<'a, F: Files> Painter<'a, F> {
    pub fn new(forms: &'a Forms, files: &'a F) -> Self {
        Self { forms, files, looks: BTreeMap::new() }
    }

    /// Changes what is below an object as a form says it about its own model.
    pub fn paint(&mut self, mesh: &Nif, from: usize, paint: Paint) {
        self.change(mesh, from, paint.swap, None, paint.color);
    }

    /// Changes what is below an object as the parts of a thing say it. Their color counts more than any other.
    pub fn paint_over(&mut self, mesh: &Nif, from: usize, base: Paint, additions: Option<&Additions<'_>>) {
        let color = additions.and_then(|additions| additions.color);
        self.change(mesh, from, base.swap, color, base.color);
        for &swap in additions.into_iter().flat_map(|additions| &additions.material_swaps) {
            self.change(mesh, from, Some(swap), color, base.color);
        }
    }

    /// `first` is a color that counts before that of the swap, and `last` one that counts if there is no other.
    fn change(
        &mut self,
        mesh: &Nif,
        from: usize,
        swap: Option<Link<MaterialSwap>>,
        first: Option<f32>,
        last: Option<f32>,
    ) {
        let swap = swap.and_then(|swap| self.forms.get(swap)).map(|form| &form.data);
        if swap.is_none() && first.is_none() && last.is_none() {
            return;
        }
        for shape in below(mesh, from) {
            let Some(original) = material_of(mesh, shape) else { continue };
            let original = without_folder(&original);
            let look = self.looks.entry(shape).or_default();
            let known = swap.filter(|_| !original.is_empty());
            let new = known.and_then(|swap| swap.material(original));
            let new = new.filter(|new| !new.is_empty() && !new.eq_ignore_ascii_case(original));
            if let Some(new) = new.filter(|new| self.files.has_material(new)) {
                // The new material comes with a color of its own.
                *look = Look { material: Some(new), color: None };
            }
            let color = first.or_else(|| known?.color(original)).or(last);
            look.color = color.or(look.color);
        }
    }

    /// Writes the materials into the mesh, and gives the colors of shapes that do not have that of their material.
    pub fn finish(self, mesh: &mut Nif) -> BTreeMap<usize, f32> {
        let mut colors = BTreeMap::new();
        for (shape, Look { material, color }) in self.looks {
            if let Some(material) = material {
                set_material(mesh, shape, Name::new(&format!(r"Materials\{material}")));
            }
            colors.extend(color.map(|color| (shape, color)));
        }
        colors
    }
}

/// The name of the material of a shape or of particles, or nothing if it has none that could be changed.
fn material_of(mesh: &Nif, object: usize) -> Option<Name> {
    match mesh.blocks.get(shader_of(mesh, object)?)? {
        Block::BSLightingShaderProperty(shader) => Some(shader.surface.shader.object.name),
        Block::BSEffectShaderProperty(shader) => Some(shader.shader.object.name),
        _ => None,
    }
}

fn set_material(mesh: &mut Nif, object: usize, name: Name) {
    let Some(shader) = shader_of(mesh, object) else { return };
    match &mut mesh.blocks[shader] {
        Block::BSLightingShaderProperty(shader) => shader.surface.shader.object.name = name,
        Block::BSEffectShaderProperty(shader) => shader.shader.object.name = name,
        _ => {}
    }
}

fn shader_of(mesh: &Nif, object: usize) -> Option<usize> {
    match mesh.blocks.get(object)? {
        Block::NiParticleSystem(system) => system.geometry.shader.0,
        block => block.shape()?.geometry.shader.0,
    }
}

/// A material as lists of changes name it: from behind the folder `Materials`, wherever that is.
fn without_folder(name: &str) -> &str {
    const FOLDER: &str = r"materials\";
    let lower = name.to_ascii_lowercase();
    let start =
        lower.find(&format!(r"data\{FOLDER}")).map(|start| start + r"data\".len()).or_else(|| lower.find(FOLDER));
    start.map_or(name, |start| &name[start + FOLDER.len()..])
}

#[cfg(test)]
mod tests {
    use super::without_folder;

    #[test]
    fn materials_are_named_from_their_folder_on() {
        assert_eq!(without_folder(r"Materials\Weapons\Gun.BGSM"), r"Weapons\Gun.BGSM");
        assert_eq!(without_folder(r"C:\Materials\x\Data\Materials\Gun.BGSM"), "Gun.BGSM");
        assert_eq!(without_folder(r"Weapons\Gun.BGSM"), r"Weapons\Gun.BGSM");
    }
}
