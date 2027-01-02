//! The part of a save that has how somebody moves.
//!
//! [`Output`] and [`Input`] are the archives of everything in [`f4_navigation::walk::saved`] and here. Beside numbers,
//! they know forms, and they have paths and what was asked for only once, however many parts share them: [`Shared`].

use f4_core::crc::crc32;
use f4_formats::{Error, reader::Number};
use f4_forms::{FormId, Link, navigation::Navigation, navmesh::Place};
use f4_navigation::walk::saved::{Archive, Saved};
use f4_save::{Reader, Text, Writer};
use glam::Vec3;

/// The version of saves that the game writes at last.
const VERSION: u32 = 68;

/// A save that also has forms and numbers of other sizes.
pub trait Stream: Archive {
    /// Which form is meant, or 0 for none. Says whether the save names one: that can be gone with its plugin, and then
    /// the number is 0 as well.
    fn form(&mut self, form: &mut FormId) -> bool;

    /// A whole number of eight bytes.
    fn wide(&mut self, value: &mut u64);

    /// A whole number of two bytes.
    fn short(&mut self, value: &mut u16);

    /// A whole number of one byte.
    fn byte(&mut self, value: &mut u8);

    /// Text, such as the name of an animation.
    fn text(&mut self, text: &mut Text);
}

/// What can only be in a save that has forms.
pub trait SavedWithForms {
    /// Shows all values to a save.
    fn visit(&mut self, stream: &mut impl Stream);
}

/// A save that is written.
#[derive(Debug)]
pub struct Output<'a, 'b>(pub &'a mut Writer<'b>);

impl Archive for Output<'_, '_> {
    fn version(&self) -> u32 {
        VERSION
    }

    fn number(&mut self, value: &mut f32) {
        self.0.bytes(value.to_le_bytes());
    }

    fn whole(&mut self, value: &mut u32) {
        self.0.bytes(value.to_le_bytes());
    }

    fn flag(&mut self, value: &mut bool) {
        self.0.bytes([u8::from(*value)]);
    }
}

impl Stream for Output<'_, '_> {
    fn form(&mut self, form: &mut FormId) -> bool {
        self.0.form(*form);
        form.0 != 0
    }

    fn wide(&mut self, value: &mut u64) {
        self.0.bytes(value.to_le_bytes());
    }

    fn short(&mut self, value: &mut u16) {
        self.0.bytes(value.to_le_bytes());
    }

    fn byte(&mut self, value: &mut u8) {
        self.0.bytes([*value]);
    }

    fn text(&mut self, text: &mut Text) {
        self.0.text(&text.0);
    }
}

/// A save that is read. What comes after the first problem stays as it is.
#[derive(Debug)]
pub struct Input<'a, 'b> {
    reader: &'a mut Reader<'b>,
    problem: Option<Error>,
}

impl<'a, 'b> Input<'a, 'b> {
    /// Goes on where the reader is.
    pub fn new(reader: &'a mut Reader<'b>) -> Self {
        Self { reader, problem: None }
    }

    /// Ends reading.
    ///
    /// # Errors
    ///
    /// The first problem, if there was one.
    pub fn finish(self) -> Result<(), Error> {
        self.problem.map_or(Ok(()), Err)
    }

    /// Whether all went well until now.
    pub fn is_good(&self) -> bool {
        self.problem.is_none()
    }

    /// Notes that what comes next is not known, so that the rest cannot be read either. Only the first problem counts.
    pub fn refuse(&mut self, problem: impl Into<String>) {
        self.problem.get_or_insert_with(|| Error::Invalid { position: 0, problem: problem.into() });
    }

    fn take<T>(&mut self, value: &mut T, read: impl FnOnce(&mut Reader<'b>) -> Result<T, Error>) {
        if self.problem.is_none() {
            match read(self.reader) {
                Ok(read) => *value = read,
                Err(problem) => self.problem = Some(problem),
            }
        }
    }

    fn take_number<T: Number>(&mut self, value: &mut T) {
        self.take(value, Reader::read);
    }
}

impl Archive for Input<'_, '_> {
    fn version(&self) -> u32 {
        self.reader.version().into()
    }

    fn number(&mut self, value: &mut f32) {
        self.take_number(value);
    }

    fn whole(&mut self, value: &mut u32) {
        self.take_number(value);
    }

    fn flag(&mut self, value: &mut bool) {
        self.take(value, |reader| Ok(reader.read::<u8>()? != 0));
    }
}

impl Stream for Input<'_, '_> {
    fn form(&mut self, form: &mut FormId) -> bool {
        let mut is_named = form.0 != 0;
        let mut code = [0_u8; 3];
        // The reader gives 0 for a form that is gone as well, so this looks at the bytes first.
        self.take(&mut code, |reader| reader.clone().read());
        self.take(form, Reader::form);
        if self.problem.is_none() {
            is_named = code != [0; 3];
        }
        is_named
    }

    fn wide(&mut self, value: &mut u64) {
        self.take_number(value);
    }

    fn short(&mut self, value: &mut u16) {
        self.take_number(value);
    }

    fn byte(&mut self, value: &mut u8) {
        self.take_number(value);
    }

    fn text(&mut self, text: &mut Text) {
        self.take(text, |reader| Ok(Text(reader.text()?.into())));
    }
}

/// Things that several parts of somebody share, such as the path that they follow. A save has each once, where it comes
/// first, and later only its number.
///
/// There is one of these for paths, one for what was asked for, and one for what animations did, for each person.
#[derive(Clone, Debug)]
pub struct Shared<T> {
    known: Vec<(u32, Option<T>)>,
}

// Not derived, as that would ask for a default of `T`.
impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self { known: Vec::new() }
    }
}

/// The number that stands for nothing, both for things and for kinds.
const NOTHING: u32 = 0;

impl<T: Clone + PartialEq> Shared<T> {
    /// Writes something, or that there is nothing. If it was not written before, its kind follows, and then what `write`
    /// says of it.
    ///
    /// The original takes the address of a thing as its number, and this counts from 1. Nobody can tell the difference,
    /// as a number only has to be the same for the same thing.
    pub fn write(
        &mut self,
        thing: Option<&T>,
        kind: u32,
        output: &mut Output<'_, '_>,
        write: impl FnOnce(&T, &mut Output<'_, '_>),
    ) {
        if let Some(thing) = self.write_number(thing, output) {
            output.whole(&mut { kind });
            write(thing, output);
        }
    }

    /// Writes only the number of something, as is done for what animations did. Gives the thing if it was not written
    /// before.
    pub fn write_number<'t>(&mut self, thing: Option<&'t T>, output: &mut Output<'_, '_>) -> Option<&'t T> {
        let known = self.known.iter().find(|(_, known)| known.as_ref() == thing);
        let (mut number, is_new) = match (thing, known) {
            (None, _) => (NOTHING, false),
            (Some(_), Some(&(number, _))) => (number, false),
            // There are never so many things.
            (Some(_), None) => (self.known.len() as u32 + 1, true),
        };
        output.whole(&mut number);
        if is_new {
            self.known.push((number, thing.cloned()));
        }
        thing.filter(|_| is_new)
    }

    /// Reads something. The first time, `read` is asked for it with its kind. Nothing is said of a kind that it does not
    /// know, so where that ends is not known either, and it has to note a problem.
    pub fn read(
        &mut self,
        input: &mut Input<'_, '_>,
        read: impl FnOnce(u32, &mut Input<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        self.read_number(input, |input| {
            let mut kind = NOTHING;
            input.whole(&mut kind);
            if kind == NOTHING { None } else { read(kind, input) }
        })
    }

    /// Reads the number of something. What is not known yet comes from `find`.
    pub fn read_number<'a, 'b>(
        &mut self,
        input: &mut Input<'a, 'b>,
        find: impl FnOnce(&mut Input<'a, 'b>) -> Option<T>,
    ) -> Option<T> {
        let mut number = NOTHING;
        input.whole(&mut number);
        if number == NOTHING {
            return None;
        }
        if let Some((_, thing)) = self.known.iter().find(|(known, _)| *known == number) {
            return thing.clone();
        }
        let thing = find(input);
        self.known.push((number, thing.clone()));
        thing
    }
}

/// The number of a kind of cell, request or path in saves, by the name that it has in the original.
pub fn kind(name: &str) -> u32 {
    crc32(0, name.bytes())
}

/// The only kind of cell.
const CELL: &str = "PathingCell";

impl SavedWithForms for Option<Place> {
    fn visit(&mut self, stream: &mut impl Stream) {
        let mut number = if self.is_some() { kind(CELL) } else { NOTHING };
        stream.whole(&mut number);
        if number == NOTHING {
            *self = None;
            return;
        }
        let (mut world, mut square, mut cell) = match *self {
            Some(Place::World { world, x, y }) => (world.id, (x as u32) << 16 | u32::from(y as u16), FormId(0)),
            Some(Place::Cell(cell)) => (FormId(0), 0, cell.map_or(FormId(0), |cell| cell.id)),
            None => Default::default(),
        };
        if stream.form(&mut world) {
            stream.whole(&mut square);
            let [x, y] = [square >> 16, square].map(|half| half as u16 as i16);
            // The world is gone if its plugin is.
            *self = world.link().map(|world| Place::World { world, x, y });
        } else {
            stream.form(&mut cell);
            *self = cell.link().map(|cell| Place::Cell(Some(cell)));
        }
    }
}

/// A place in the world, and the part of a mesh that it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Where it is.
    pub position: Vec3,
    /// The cell around it.
    pub place: Option<Place>,
    /// The mesh that it is on, if that is known.
    pub mesh: Option<Link<Navigation>>,
    /// The place of the triangle in the mesh, if that is known.
    pub triangle: Option<u16>,
    /// Bits that saves have. The lowest says that one can get from one mesh of the cell to all others. What the others
    /// are for is not known.
    pub unknown_flags: u8,
    /// Bits for whoever uses the place. Those who warp do not need any.
    pub unknown_notes: u8,
}

impl Default for Spot {
    /// Nowhere.
    fn default() -> Self {
        let (place, mesh, triangle) = (None, None, None);
        Self { position: Vec3::MAX, place, mesh, triangle, unknown_flags: 0, unknown_notes: 0 }
    }
}

impl Spot {
    /// A position in a cell of which the mesh is not known.
    pub fn new(position: Vec3, place: Place) -> Self {
        Self { position, place: Some(place), ..Self::default() }
    }
}

impl SavedWithForms for Spot {
    fn visit(&mut self, stream: &mut impl Stream) {
        /// The triangle if none is known.
        const NO_TRIANGLE: u16 = u16::MAX;
        self.position.visit(stream);
        self.place.visit(stream);
        let mut mesh = self.mesh.map_or(FormId(0), |mesh| mesh.id);
        stream.form(&mut mesh);
        let mut triangle = self.triangle.unwrap_or(NO_TRIANGLE);
        stream.short(&mut triangle);
        stream.byte(&mut self.unknown_flags);
        stream.byte(&mut self.unknown_notes);
        self.mesh = mesh.link();
        self.triangle = self.mesh.and(Some(triangle)).filter(|&triangle| triangle != NO_TRIANGLE);
    }
}

#[cfg(test)]
mod tests {
    use f4_save::FormNumbers;

    use super::*;

    fn write(write: impl FnOnce(&mut Output<'_, '_>)) -> Vec<u8> {
        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        write(&mut Output(&mut writer));
        writer.finish()
    }

    #[test]
    fn what_is_shared_is_there_once() {
        let mut shared = Shared::default();
        let bytes = write(|output| {
            for thing in [Some(&7_u8), None, Some(&9), Some(&7)] {
                shared.write(thing, 0x0102_0304, output, |thing, output| output.byte(&mut { *thing }));
            }
        });
        let kind = [4, 3, 2, 1];
        let expected = [&[1, 0, 0, 0][..], &kind, &[7], &[0; 4], &[2, 0, 0, 0], &kind, &[9], &[1, 0, 0, 0]].concat();
        assert_eq!(bytes, expected);

        let (forms, mut shared) = (FormNumbers::default(), Shared::default());
        let mut reader = Reader::new(&bytes, &forms, 68);
        let mut input = Input::new(&mut reader);
        let mut read = || {
            shared.read(&mut input, |kind, input| {
                let mut thing = 0;
                input.byte(&mut thing);
                (kind == 0x0102_0304).then_some(thing)
            })
        };
        assert_eq!([(); 4].map(|()| read()), [Some(7_u8), None, Some(9), Some(7)]);
        input.finish().unwrap();
        reader.finish().unwrap();
    }

    #[test]
    fn a_place_in_a_world_that_is_gone_is_nowhere() {
        let world = Link::new(FormId(0x0200_0800));
        let mut place = Some(Place::World { world, x: -1, y: 2 });
        let bytes = write(|output| place.visit(output));
        // The number of the kind, the first place in the list of forms, and the square.
        assert_eq!(bytes, [0x3c, 0xa0, 0xe9, 0xa5, 0, 0, 1, 2, 0, 0xff, 0xff]);

        for (form, expected) in [(0x0300_0800, Some(FormId(0x0300_0800))), (0, None)] {
            let forms = FormNumbers::new(vec![FormId(form)]);
            let mut reader = Reader::new(&bytes, &forms, 68);
            let mut input = Input::new(&mut reader);
            place.visit(&mut input);
            input.finish().unwrap();
            reader.finish().unwrap();
            assert_eq!(place, expected.map(|world| Place::World { world: Link::new(world), x: -1, y: 2 }));
        }
    }

    #[test]
    fn what_comes_after_the_end_stays_as_it_is() {
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&[0, 0, 0x80, 0x3f, 1], &forms, 68);
        let mut input = Input::new(&mut reader);
        let (mut number, mut whole, mut flag) = (0.0, 5, false);
        input.number(&mut number);
        input.whole(&mut whole);
        input.flag(&mut flag);
        assert_eq!((number, whole, flag), (1.0, 5, false));
        assert!(input.finish().is_err());
    }
}
