//! Shows that [`Saved`] and [`Changed`] are enough to bring things back: a sky, and a door that was moved.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Changed, FormNumbers, Part, Reader, ReferenceChanges, Saved, Writer};

const VERSION: u8 = 15;

#[derive(Debug, Default, PartialEq)]
struct Sky {
    weather: FormId,
    hour: f32,
}

impl Saved for Sky {
    fn parts(&self) -> &'static [Part] {
        &[Part::Weather]
    }

    fn save(&self, _: Part, writer: &mut Writer<'_>) {
        writer.form(self.weather);
        writer.bytes(self.hour.to_le_bytes());
    }

    fn load(&mut self, _: Part, reader: &mut Reader<'_>) -> Result<()> {
        *self = Self { weather: reader.form()?, hour: reader.read()? };
        Ok(())
    }

    fn revert(&mut self) {
        *self = Self::default();
    }
}

/// What the plugins say about a door.
struct DoorRecord {
    position: [f32; 3],
    owner: FormId,
}

#[derive(Debug, PartialEq)]
struct Door {
    position: [f32; 3],
    owner: FormId,
    changes: ReferenceChanges,
}

impl Door {
    fn new(record: &DoorRecord) -> Self {
        Self { position: record.position, owner: record.owner, changes: ReferenceChanges::empty() }
    }
}

impl Changed for Door {
    type Record = DoorRecord;
    type Changes = ReferenceChanges;

    fn changes(&self) -> ReferenceChanges {
        self.changes
    }

    fn save(&self, writer: &mut Writer<'_>) {
        if self.changes.contains(ReferenceChanges::MOVED) {
            writer.bytes(self.position.map(f32::to_le_bytes).as_flattened());
        }
        if self.changes.contains(ReferenceChanges::OWNER) {
            writer.form(self.owner);
        }
    }

    fn load(&mut self, changes: ReferenceChanges, reader: &mut Reader<'_>) -> Result<()> {
        self.changes = changes;
        if changes.contains(ReferenceChanges::MOVED) {
            self.position = reader.read()?;
        }
        if changes.contains(ReferenceChanges::OWNER) {
            self.owner = reader.form()?;
        }
        Ok(())
    }

    fn revert(&mut self, record: &DoorRecord) {
        *self = Self::new(record);
    }
}

#[test]
fn a_part_of_the_game_comes_back() {
    let sky = Sky { weather: FormId(0x0100_0800), hour: 13.5 };
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    sky.save(Part::Weather, &mut writer);
    let data = writer.finish();

    let mut loaded: Box<dyn Saved> = Box::new(Sky { hour: 2.0, ..Sky::default() });
    loaded.revert();
    let mut reader = Reader::new(&data, &numbers, VERSION);
    loaded.load(loaded.parts()[0], &mut reader).unwrap();
    reader.finish().unwrap();

    let mut again = Writer::new(&mut numbers);
    loaded.save(Part::Weather, &mut again);
    assert_eq!(again.finish(), data);
    assert_eq!(data, [&[0, 0, 1][..], &13.5f32.to_le_bytes()].concat());
}

#[test]
fn only_what_changed_about_a_form_is_saved() {
    let record = DoorRecord { position: [1.0, 2.0, 3.0], owner: FormId(0x14) };
    let mut door = Door::new(&record);
    door.position = [4.0, 5.0, 6.0];
    door.changes |= ReferenceChanges::MOVED;
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    door.save(&mut writer);
    let data = writer.finish();
    assert_eq!(data.len(), 12);

    let mut loaded = Door::new(&record);
    loaded.load(ReferenceChanges::from_bits_retain(2), &mut Reader::new(&data, &numbers, VERSION)).unwrap();
    assert_eq!(loaded, door);

    loaded.revert(&record);
    assert_eq!((loaded.position, loaded.changes), (record.position, ReferenceChanges::empty()));
}
