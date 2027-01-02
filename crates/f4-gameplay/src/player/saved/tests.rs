use f4_formats::Error;
use f4_forms::FormId;
use f4_save::{FormNumbers, LongList, Reader, Writer};

use super::{Ammo, AmmoStack, HeldItem, LoadedWeapon, ResistedCrime, SavedPlayer, stored::Source, stored::Stored};

const LAYOUT: u8 = 68;

fn write(value: &impl Stored) -> Vec<u8> {
    let mut numbers = FormNumbers::new(Vec::new());
    let mut writer = Writer::new(&mut numbers);
    value.write(&mut writer);
    writer.finish()
}

fn read<T: Stored>(bytes: &[u8]) -> Result<T, Error> {
    let numbers = FormNumbers::new(Vec::new());
    let mut reader = Reader::new(bytes, &numbers, LAYOUT);
    let value = T::read(&mut Source::new(&mut reader))?;
    reader.finish()?;
    Ok(value)
}

#[test]
fn ammunition_has_its_stacks_one_after_the_other() {
    let ammo = Ammo {
        base: FormId(0x0001_f276),
        stacks: LongList(vec![AmmoStack { count: 300, flags: 0x0102 }, AmmoStack { count: 1, flags: 0 }]),
    };
    // A form of the first plugin has the second highest bit, and its bytes are turned around. In front of each stack
    // stands that nothing makes its pieces differ.
    let bytes =
        [&[0x41, 0xf2, 0x76, 2, 0, 0, 0][..], &[0, 0x2c, 0x01, 0, 0, 0x02, 0x01], &[0, 1, 0, 0, 0, 0, 0]].concat();
    assert_eq!(write(&ammo), bytes);
    assert_eq!(read::<Ammo>(&bytes).unwrap(), ammo);

    let mut with_extra = bytes;
    with_extra[7] = 1 << 2;
    assert!(matches!(read::<Ammo>(&with_extra), Err(Error::Invalid { .. })));
}

#[test]
fn only_weapons_have_more_in_a_hand() {
    let mut item = HeldItem { base: FormId(0), stack: u32::MAX, slot: FormId(0), equip_index: 2, weapon: None };
    let front = [&[0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0][..], &[2, 0, 0, 0]].concat();
    assert_eq!(write(&item), [&front[..], &[0; 4]].concat());

    item.weapon = Some(LoadedWeapon { ammo: FormId(0), shots: 12, state: -1 });
    let bytes = write(&item);
    assert_eq!(bytes[front.len() + 4..], [0, 0, 0, 12, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
    assert_eq!(read::<HeldItem>(&bytes).unwrap(), item);

    let unknown = [&front[..], &[1, 2, 3, 4]].concat();
    let Err(Error::Invalid { position, .. }) = read::<HeldItem>(&unknown) else { panic!("it has an unknown kind") };
    assert_eq!(position, unknown.len());
}

#[test]
fn a_crime_has_a_place_only_if_there_is_one() {
    assert_eq!(write(&ResistedCrime(None)), [0xff]);
    assert_eq!(write(&ResistedCrime(Some((3, 0x0102)))), [3, 0x02, 0x01]);
    assert_eq!(read::<ResistedCrime>(&[0xff]).unwrap(), ResistedCrime(None));
}

#[test]
fn a_player_that_is_cut_off_is_an_error() {
    let bytes = write(&SavedPlayer::default());
    assert_eq!(read::<SavedPlayer>(&bytes).unwrap(), SavedPlayer::default());
    for length in 0..bytes.len() {
        assert!(read::<SavedPlayer>(&bytes[..length]).is_err(), "{length} bytes are enough");
    }
}

#[test]
fn old_layouts_are_refused() {
    let (bytes, numbers) = (write(&SavedPlayer::default()), FormNumbers::new(Vec::new()));
    let read = |layout| SavedPlayer::read(&mut Reader::new(&bytes, &numbers, layout));
    assert!(read(SavedPlayer::OLDEST_LAYOUT).is_ok());
    assert!(read(SavedPlayer::OLDEST_LAYOUT - 1).is_err());
}
