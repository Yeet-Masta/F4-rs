//! The names that players see.

use f4_core::name::Name;

use crate::{FormId, Forms};

impl Forms {
    /// The name that players see of any form, if it has one.
    ///
    /// Water that can be activated and has no name is called like its kind of water, or as the setting `sWaterName`
    /// says.
    pub fn title(&self, id: FormId) -> Option<&str> {
        let own = self.own_title(id);
        own.or_else(|| {
            let water = self.activators.get(id)?.data.water.and_then(|water| self.get(water))?;
            Some(self.own_title(water.id).unwrap_or_else(|| self.usual_name_of_water()))
        })
    }

    fn own_title(&self, id: FormId) -> Option<&str> {
        self.parts(id)?.title.filter(|title| !title.is_empty())
    }

    fn usual_name_of_water(&self) -> &str {
        self.settings.text(Name::new("sWaterName")).unwrap_or("Water")
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType,
        activator::Activator,
        made_up::{forms, numbers, record},
        water::Water,
    };

    #[test]
    fn water_has_the_name_of_its_kind() {
        let full = |name: &str| (b"FULL", format!("{name}\0").into_bytes());
        let forms = forms(&[
            record(Water::TAG, 1, &[full("Dirty water")]),
            record(Water::TAG, 2, &[]),
            record(Activator::TAG, 3, &[(b"WNAM", numbers(&[1]))]),
            record(Activator::TAG, 4, &[(b"WNAM", numbers(&[1])), full("Pump")]),
            record(Activator::TAG, 5, &[(b"WNAM", numbers(&[2]))]),
            record(Activator::TAG, 6, &[(b"WNAM", numbers(&[9]))]),
        ]);
        let title = |id| forms.title(FormId(id));
        assert_eq!([3, 4, 5, 6, 7].map(title), [Some("Dirty water"), Some("Pump"), Some("Water"), None, None]);
    }
}
