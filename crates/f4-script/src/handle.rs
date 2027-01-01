//! What scripts can be on.

use f4_forms::{FormId, script};

/// Something that scripts can be on.
///
/// Scripts go on holding a handle when what it names is gone. Then functions find nothing there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    /// A form, or a reference.
    Form(FormId),
    /// A place in a quest that something can fill.
    Alias {
        /// The quest.
        quest: FormId,
        /// The number of the alias in it.
        alias: u16,
    },
    /// An item that somebody carries.
    Item {
        /// Who carries it.
        owner: FormId,
        /// The number that the item has there.
        item: u16,
    },
    /// An effect of magic that works on somebody.
    Effect {
        /// On whom.
        target: FormId,
        /// The number that the effect has there.
        effect: u16,
    },
    /// Something that forbids the player some controls.
    InputLayer(u32),
}

/// Stands in the place of the alias if there is none.
const NO_ALIAS: u16 = 0xffff;

impl Handle {
    /// The number for nothing.
    pub const NONE: u64 = (NO_ALIAS as u64) << 32;

    /// The number that saves have for it.
    pub fn bits(self) -> u64 {
        let (kind, part, number) = match self {
            Self::Form(form) => (0, NO_ALIAS, form.0),
            Self::Alias { quest, alias } => (0, alias, quest.0),
            Self::Item { owner, item } => (1, item, owner.0),
            Self::Effect { target, effect } => (2, effect, target.0),
            Self::InputLayer(layer) => (3, 0, layer),
        };
        kind << 48 | u64::from(part) << 32 | u64::from(number)
    }

    /// Whether it is something that the game made and can take away: an item that somebody carries, a form that is in no
    /// plugin, or an alias of such a quest.
    pub(crate) fn is_temporary(self) -> bool {
        /// Numbers from here on belong to no plugin.
        const MADE: FormId = FormId(0xff00_0000);

        match self {
            Self::Form(form) | Self::Alias { quest: form, .. } => form >= MADE,
            Self::Item { .. } => true,
            Self::Effect { .. } | Self::InputLayer(_) => false,
        }
    }

    /// What a number in a save means, or nothing for [`NONE`](Self::NONE) and for what no game writes.
    pub fn from_bits(bits: u64) -> Option<Self> {
        let (part, number) = ((bits >> 32) as u16, bits as u32);
        let form = FormId(number);
        match bits >> 48 {
            _ if bits == Self::NONE => None,
            0 if part == NO_ALIAS => Some(Self::Form(form)),
            0 => Some(Self::Alias { quest: form, alias: part }),
            1 => Some(Self::Item { owner: form, item: part }),
            2 => Some(Self::Effect { target: form, effect: part }),
            3 => Some(Self::InputLayer(number)),
            _ => None,
        }
    }
}

impl From<script::Object> for Handle {
    fn from(object: script::Object) -> Self {
        match object.alias {
            Some(alias) => Self::Alias { quest: object.form, alias },
            None => Self::Form(object.form),
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::Handle;

    #[test]
    fn numbers_are_those_of_saves() {
        let form = FormId(0x0100_0800);
        let numbers = [
            (Handle::Form(form), 0x0000_ffff_0100_0800),
            (Handle::Alias { quest: form, alias: 7 }, 0x0000_0007_0100_0800),
            (Handle::Item { owner: form, item: 7 }, 0x0001_0007_0100_0800),
            (Handle::Effect { target: form, effect: 7 }, 0x0002_0007_0100_0800),
        ];
        for (handle, number) in numbers {
            assert_eq!(handle.bits(), number);
            assert_eq!(Handle::from_bits(number), Some(handle));
        }
        assert_eq!(Handle::from_bits(0x0003_0000_0000_0002), Some(Handle::InputLayer(2)));
        assert_eq!([Handle::NONE, 0x0004_0000_0000_0001].map(Handle::from_bits), [None; 2]);
    }
}
