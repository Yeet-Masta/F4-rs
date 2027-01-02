//! What the player is asked before something goes, and whether they want to come back.

use std::{
    ffi::{CString, c_char, c_void},
    sync::Mutex,
};

use f4_forms::FormId;
use f4_platform::input::layers::{Actions, Change, Layers, Sender};
use f4_ui::menus::workshop::{self, Questions, ReturnOffer, WorkshopSettings};

use crate::{
    border::{Address, call, get, heard, lock, memory, name_at, object_with, say, set, text_at},
    loaded::{nothing, with_forms},
    names::{title, title_in_game},
    original::{self, make_thing},
    ours::note,
    stage::{with_all, write_handle},
};

const THING: FormId = FormId(0xff00_0800);
/// What the player holds.
const HELD: usize = 0x1_458d_f96c;
const PLAYER: usize = 0x1_45aa_4388;

/// The name of the thing, and whether it is a wire.
static THING_NAME: Mutex<(Option<CString>, bool)> = Mutex::new((None, false));
/// What the game is told about the player.
static IS_TRUE: Mutex<[bool; 3]> = Mutex::new([false; 3]);

extern "win64" fn display_name(_: Address) -> *const c_char {
    lock(&THING_NAME).0.as_ref().map_or(std::ptr::null(), |name| name.as_ptr())
}

extern "win64" fn is_wire(_: Address) -> bool {
    lock(&THING_NAME).1
}

extern "win64" fn yes() -> bool {
    true
}

/// `ExamineConfirmMenu::InitDataScrap`
extern "win64" fn ask_to_scrap(data: Address, question: *const c_char, button: *const c_char) -> Address {
    say(format!("{} {}", text_at(question), text_at(button)));
    data
}

/// `BSUIMessageData::SendUIPtrMessage`
extern "win64" fn open(menu: Address) {
    say(name_at(menu));
}

/// `MessageMenuManager::CreateYesNoMessage`
extern "win64" fn ask_to_store(_: Address, heading: *const c_char, question: *const c_char) {
    say(format!("{}{}", text_at(heading), text_at(question)));
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_questions_are_the_same() {
    /// The flag of a form that was made in this game.
    const IS_MADE: u8 = 1;
    const KIND: usize = 0x18;
    let functions: [(usize, *const c_void); 13] = [
        // Nobody looks at what the player would get.
        (0x1_401f_3c00, yes as _),
        (0x1_4040_b760, display_name as _),
        (0x1_4015_99b0, title_in_game as _),
        (0x1_4023_6640, nothing as _),
        (0x1_40b1_4ee0, nothing as _),
        (0x1_40b1_4ca0, ask_to_scrap as _),
        (0x1_4204_fc80, open as _),
        (0x1_4021_3720, yes as _),
        (0x1_403f_4070, is_wire as _),
        (0x1_4023_66d0, nothing as _),
        (0x1_412a_da60, ask_to_store as _),
        (0x1_401f_8830, nothing as _),
        (0x1_4040_bc80, nothing as _),
    ];
    with_forms(|loaded, game| {
        let recipes = loaded.recipes();
        let questions = Questions::default();
        let (mut asked, mut of_recipes) = (0, 0);
        for (place, base) in loaded.products().into_iter().enumerate().step_by(7) {
            let address = loaded.address(base);
            let made = place % 2 == 0;
            let flags: u8 = get(address, KIND);
            set(address, KIND, if made { flags | IS_MADE } else { flags & !IS_MADE });
            let thing = make_thing(game, THING, address);
            write_handle(game, thing, HELD);
            let name = [None, Some(""), Some("Ünïcode"), Some("Old Lamp")][place % 4];
            let is_a_wire = place % 5 == 0;
            *lock(&THING_NAME) = (name.map(|name| CString::new(name).unwrap()), is_a_wire);
            loaded.show();
            with_all(game, &functions, |_| {
                heard();
                call!(0x1_4021_3350, (Address, Address), thing, memory(0x40));
                let built = recipes.scrapping(base).or_else(|| recipes.building(base)).filter(|_| made);
                let built = built.map(|recipe| recipe.data.product.map_or("", |product| title(product.id)));
                of_recipes += u32::from(built.is_some() && name.is_none_or(str::is_empty));
                let ours = questions.scrap(name.unwrap_or_default(), built);
                let ours = [format!("{ours} {}", Questions::SCRAP), "ExamineConfirmMenu".to_owned()];
                assert_eq!(heard(), ours, "{base} {name:?}");
                if name.is_some() || is_a_wire {
                    call!(0x1_401f_53c0, (Address), memory(0x40));
                    assert_eq!(heard(), [questions.store(name.unwrap_or_default(), is_a_wire)]);
                }
                asked += 1;
            });
            set(address, KIND, flags);
        }
        set(HELD, 0, 0_u32);
        assert!(asked > 100 && of_recipes > 20, "{asked} {of_recipes}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_player_can_come_back_the_same() {
    extern "win64" fn is_inside() -> bool {
        lock(&IS_TRUE)[0]
    }
    extern "win64" fn sits() -> u32 {
        u32::from(!lock(&IS_TRUE)[1])
    }
    extern "win64" fn may_walk(_: Address, action: u32) -> bool {
        assert_eq!(action, 1);
        lock(&IS_TRUE)[2]
    }
    extern "win64" fn begin() {
        say("build again");
    }
    let functions: [(usize, *const c_void); 5] = [
        (0x1_4021_07a0, is_inside as _),
        (0x1_41b2_0ce0, may_walk as _),
        (0x1_40ea_38b0, nothing as _),
        (0x1_401e_e6f0, begin as _),
        (0x1_40f4_37a0, nothing as _),
    ];
    let mut game = crate::stage::alone();
    with_all(&mut game, &functions, |_| {
        let offer = memory(0x40);
        call!(0x1_40bf_e960, (Address) -> Address, offer);
        let text: *const c_char = call!(0x1_41b4_2900, (Address) -> *const c_char, offer + 0x18);
        let ours = ReturnOffer::new("Hold [TogglePOV] to open Workshop menu.".into(), &WorkshopSettings::default());
        assert_eq!((&*ours.text, ours.seconds), (&*text_at(text), get::<f32>(offer, 0x20)));
        assert_eq!(*ours.action, *name_at(offer + 0x10));

        // The state of somebody who sits or sleeps is in this part of the player.
        const STATE: usize = 0x128;
        let player = memory(0x200);
        set(player, STATE, get::<Address>(object_with(&[(0x120, sits as *const c_void)]), 0));
        set(PLAYER, 0, player);
        for bits in 0..8_u8 {
            let truths = [0, 1, 2].map(|bit| bits >> bit & 1 != 0);
            *lock(&IS_TRUE) = truths;
            let stays = call!(0x1_40bf_fc80, (Address) -> bool, offer);
            assert_eq!(ReturnOffer::stays(truths[0], truths[1]), stays, "{truths:?}");
            heard();
            call!(0x1_40c0_08f0, (Address), offer);
            let mut layers = Layers::default();
            let layer = layers.allocate("").unwrap();
            layers.set_actions(layer, Actions::MOVEMENT, truths[2], Sender::Gameplay);
            assert_eq!(ReturnOffer::is_taken(&layers), !heard().is_empty());
        }
        set(PLAYER, 0, 0_usize);
    });
    original::world().keywords.clear();
}

#[test]
#[ignore = "needs the game's executable"]
fn it_opens_and_closes_for_the_same_reasons() {
    extern "win64" fn offer(request: Address) {
        say(name_at(request + 0x10));
    }
    let functions: [(usize, *const c_void); 2] =
        [(0x1_4204_cb90, crate::border::instead::send as _), (0x1_40ba_9540, offer as _)];
    let mut game = crate::stage::alone();
    with_all(&mut game, &functions, |_| {
        heard();
        call!(0x1_40be_fd00, (),);
        let theirs = heard();
        note(&workshop::opening());
        assert_eq!(heard(), theirs);
        for can_return in [false, true] {
            call!(0x1_40be_fd70, (bool), can_return);
            let theirs = heard();
            if can_return {
                say(&*ReturnOffer::new("".into(), &WorkshopSettings::default()).action);
            }
            note(&workshop::closing());
            assert_eq!(heard(), theirs);
        }

        // Another action is allowed or not, which does not matter.
        for bits in 0..16_u32 {
            let [before, now] = [bits & 3, bits >> 2];
            for (number, sender) in (0..).zip([Sender::Nobody, Sender::Gameplay, Sender::Menu, Sender::Script]) {
                let event = memory(0x10);
                set(event, 0, [now, before, number]);
                call!(0x1_40bf_30d0, (Address, Address) -> u32, 0, event);
                let theirs = heard();
                let [before, now] = [before, now].map(Actions::from_bits_retain);
                workshop::for_change(&Change::Actions { before, now, sender }).iter().for_each(note);
                assert_eq!(heard(), theirs, "{before:?} {now:?} {sender:?}");
            }
        }
    });
}
