//! What saves keep of somebody who casts.

use f4_formats::Result;
use f4_save::{Reader, Writer};

use super::{CastProblem, Casting, Hand, Phase, Stand};
use crate::packages::{
    places::{Area, Surroundings, saves::save_link},
    rules::objects::ObjectKind,
    tree::use_object::aiming::TravelKeeper,
};

impl<T> Casting<T> {
    /// Writes what is remembered.
    pub fn save<K: TravelKeeper<Travel = T> + Surroundings>(&self, keeper: &K, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), keeper, writer);
        // The area in which the target has to be. The original has room for one, but nothing ever sets it.
        Area::save(None, keeper, writer);
        writer.bytes([u8::from(self.travel.is_some())]);
        if let Some(travel) = &self.travel {
            keeper.save_travel(travel, writer);
        }
        save_link(self.magic, writer);
        writer.bytes(self.kind.map_or(0, ObjectKind::number).to_le_bytes());
        writer.bytes(self.problem.0.to_le_bytes());
        for reference in [self.caster, self.target] {
            writer.form(reference.and_then(|reference| keeper.id(reference)).unwrap_or_default());
        }
        writer.bytes(self.casts_left.to_le_bytes());
        writer.bytes(self.seconds_left.to_le_bytes());
        for number in [self.stand as u32, self.phase as u32, self.hand as u32] {
            writer.bytes(number.to_le_bytes());
        }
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
            magic: reader.form()?.link(),
            kind: ObjectKind::from_number(reader.read()?),
            problem: CastProblem(reader.read()?),
            caster: keeper.reference(reader.form()?),
            target: keeper.reference(reader.form()?),
            casts_left: reader.read()?,
            seconds_left: reader.read()?,
            stand: Stand::from_number(reader.read()?),
            phase: Phase::from_number(reader.read()?),
            hand: if reader.read::<u32>()? == Hand::Left as u32 { Hand::Left } else { Hand::Right },
        })
    }
}

impl Stand {
    fn from_number(number: u32) -> Self {
        [Self::OnTheWay, Self::Turning].into_iter().find(|&stand| stand as u32 == number).unwrap_or_default()
    }
}

impl Phase {
    fn from_number(number: u32) -> Self {
        [Self::Equipping, Self::Casting, Self::Pausing, Self::Done, Self::Releasing]
            .into_iter()
            .find(|&phase| phase as u32 == number)
            .unwrap_or_default()
    }
}
