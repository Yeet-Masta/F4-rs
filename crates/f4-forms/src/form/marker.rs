//! Objects that only editors show.

use crate::{
    FormId, FormType, Forms,
    acoustics::AcousticSpace,
    activator::Activator,
    form::flags::FormFlags,
    furnishing::{IdleMarker, Static},
    light::Light,
    material::TextureSet,
    sound::PlacedSound,
};

impl FormId {
    /// The flat wall that hides what is behind it.
    pub const PLANE_MARKER: Self = Self(0x17);
    /// The border of a room, outside of which nothing is drawn.
    pub const ROOM_MARKER: Self = Self(0x1F);
    /// The way from one room to another, through which one can see.
    pub const PORTAL_MARKER: Self = Self(0x20);

    /// Whether this is one of the objects that say what one can see from where.
    pub fn is_for_visibility(self) -> bool {
        [Self::PLANE_MARKER, Self::ROOM_MARKER, Self::PORTAL_MARKER].contains(&self)
    }
}

impl Forms {
    /// Whether an object is only a marker, which players never see.
    pub fn is_marker(&self, id: FormId) -> bool {
        /// The flag of records for markers. In the running game, the bit means another thing.
        const IS_MARKER: u32 = FormFlags::IS_DESTROYED.bits();
        /// The model of activators that only are there in the editor.
        const EDITOR_MODEL: &str = "EditorMarker.NIF";

        let Some(tag) = self.type_of(id) else { return false };
        let parts = self.parts(id).unwrap_or_default();
        let model = parts.model.and_then(|model| model.path.as_deref()).unwrap_or_default();
        parts.flags & IS_MARKER != 0
            || match tag {
                TextureSet::TAG | PlacedSound::TAG | AcousticSpace::TAG | IdleMarker::TAG => true,
                Static::TAG => id.is_for_visibility(),
                Activator::TAG => model.eq_ignore_ascii_case(EDITOR_MODEL),
                Light::TAG => model.is_empty(),
                _ => false,
            }
    }
}
