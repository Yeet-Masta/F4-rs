//! What saves keep of somebody who uses a weapon.

use f4_formats::Result;
use f4_save::{Reader, Writer};

use super::{Armed, Attacking};
use crate::packages::{
    places::{Area, Surroundings, saves::save_link},
    rules::objects::ObjectKind,
    tree::use_object::aiming::TravelKeeper,
};

impl<T> Armed<T> {
    /// Writes what is remembered. An attack that has begun is forgotten.
    pub fn save<K: TravelKeeper<Travel = T> + Surroundings>(&self, keeper: &K, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), keeper, writer);
        // The area in which the target has to be. The original has room for one, but nothing ever sets it.
        Area::save(None, keeper, writer);
        writer.bytes([u8::from(self.travel.is_some())]);
        if let Some(travel) = &self.travel {
            keeper.save_travel(travel, writer);
        }
        save_link(self.object, writer);
        writer.bytes(self.kind.map_or(0, ObjectKind::number).to_le_bytes());
        for reference in [self.attacker, self.target] {
            writer.form(reference.and_then(|reference| keeper.id(reference)).unwrap_or_default());
        }
        for count in [self.shots, self.shots_fired, self.volleys_fired] {
            writer.bytes(count.to_le_bytes());
        }
        writer.bytes(self.seconds_left.to_le_bytes());
        writer.bytes([self.plain_attacks, self.power_attacks]);
    }

    /// Reads what is remembered.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: TravelKeeper<Travel = T> + Surroundings>(keeper: &K, reader: &mut Reader<'_>) -> Result<Self> {
        let area = Area::load(keeper, reader)?;
        let _area_of_target = Area::load(keeper, reader)?;
        Ok(Self {
            area,
            travel: if reader.read::<u8>()? != 0 { Some(keeper.load_travel(reader)?) } else { None },
            object: reader.form()?.link(),
            kind: ObjectKind::from_number(reader.read()?),
            attacker: keeper.reference(reader.form()?),
            target: keeper.reference(reader.form()?),
            shots: reader.read()?,
            shots_fired: reader.read()?,
            volleys_fired: reader.read()?,
            seconds_left: reader.read()?,
            plain_attacks: reader.read()?,
            power_attacks: reader.read()?,
            attacking: Attacking::No,
        })
    }
}
