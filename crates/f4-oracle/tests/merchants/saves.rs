//! What the player has invested in a shop, in saves.

use f4_forms::FormId;
use f4_save::{
    ChangedForm, ChangedObject, ChangedReference, Extra, FormNumbers, Reader, ReferenceChanges, Writer,
    reference::ChangedPlace,
};

use super::{Address, call, read, world::with_world, write, zeros};

/// The number of the newest layout of saves.
const LAYOUT: u8 = 68;
const CHANGES: ReferenceChanges = ReferenceChanges::GAME_ONLY;

fn bytes_of(extra: Vec<Extra>) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    let reference = ChangedReference { extra: Some(extra), ..ChangedReference::default() };
    let place = ChangedPlace { place: None, physics: None };
    ChangedForm::Object(Box::new(ChangedObject { place, reference })).write(&mut writer);
    writer.finish()
}

fn read_list(data: &[u8]) -> Vec<Extra> {
    let numbers = FormNumbers::default();
    let reader = Reader::new(data, &numbers, LAYOUT);
    ChangedObject::read(FormId(0x0100_0800), CHANGES, reader).unwrap().reference.extra.unwrap()
}

#[test]
#[ignore = "needs the game's files"]
fn saves_keep_what_is_invested() {
    /// Where the game has what loads and saves, and where that has the number of the layout.
    const SAVE: usize = 0x1_45a7_3360;
    const MANAGER: usize = 0x1_45a7_35c8;
    const LAYOUT_OF_SAVE: usize = 0x364;
    with_world(|world| {
        let game = world.game;
        let save = zeros(0x1000);
        call!(game, 0x1_40cd_b990, fn(Address), save);
        write(save, LAYOUT_OF_SAVE, LAYOUT);
        // SAFETY: the game has pointers there. The world takes the first away when it goes.
        let before = unsafe {
            *game.global::<Address>(SAVE) = save;
            game.global::<Address>(MANAGER).replace(zeros(0x1000))
        };
        let new_list = || call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28));
        let invested = |list| call!(game, 0x1_4009_bae0, fn(Address) -> u64, list);

        for caps in [1, 500, 65_536, u32::MAX] {
            let list = new_list();
            call!(game, 0x1_4009_bb10, fn(Address, u32), list, caps);
            // `ExtraDataList::SaveGame`, into a buffer with more room than it needs.
            let (buffer, bytes) = (zeros(0x1000), zeros(0x1000));
            call!(game, 0x1_40d0_9300, fn(Address), buffer);
            write(buffer, 0x08, bytes);
            write(buffer, 0x10, [0x1000_u32, 0]);
            write(buffer, 0x1b, CHANGES.bits());
            call!(game, 0x1_4009_bfa0, fn(Address, Address), list, buffer);
            let theirs: Vec<u8> = (0..read::<u32>(buffer, 0x14) as usize).map(|place| read(bytes, place)).collect();
            assert_eq!(read_list(&theirs), [Extra::Invested(caps)]);

            // `ExtraDataList::LoadGame`, with the bytes of the port.
            let ours = bytes_of(vec![Extra::Invested(caps)]);
            assert_eq!(ours, theirs);
            let (list, buffer) = (new_list(), zeros(0x1000));
            call!(game, 0x1_4012_3f00, fn(Address), buffer);
            write(buffer, 0x08, ours.as_ptr());
            write(buffer, 0x20, ours.len() as u32);
            write(buffer, 0x40, CHANGES.bits());
            write(buffer, 0x4b, LAYOUT);
            call!(game, 0x1_4009_d540, fn(Address, Address), list, buffer);
            assert_eq!(read::<u32>(buffer, 0x24) as usize, ours.len());
            assert_eq!(invested(list), u64::from(caps));
        }
        // SAFETY: as above.
        unsafe { *game.global::<Address>(MANAGER) = before };
    });
}
