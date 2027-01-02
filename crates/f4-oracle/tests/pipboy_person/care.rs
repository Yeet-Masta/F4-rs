//! What the movie can call on the page of the player's state.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::Mutex,
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, sound::Sound};
use f4_platform::input::controls::Context;
use f4_ui::{
    Value,
    cursor::Cursor,
    menu::Reach,
    pipboy::{
        Pipboy,
        arm::{Effect, Gesture, Wearer},
        menu::{self, Host, Part, Request},
        person::{Care, Medicine, stats::StatsPage},
    },
    stack::{Change, Surroundings},
};
use f4_world::Message;

use super::{
    Address, call, locked,
    perks::perks,
    person::{MEDICINE, Ours, with_all, with_person, with_world},
    player::dress,
    read,
    values::Store,
    zeros,
};

/// What the game did.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(line: String) {
    locked(&LOG).push(line);
}

/// `ActorEquipManager::EquipObject`, which begins with the thing and its numbers.
extern "win64" fn equip(_: Address, _: Address, thing: &[Address; 2]) -> bool {
    log(format!("takes {}", FormId(read(thing[0], 0x14))));
    true
}

/// `UIUtils::PlayPipboySound`.
unsafe extern "win64" fn play_sound(name: *const c_char) {
    // SAFETY: the game gives the name of a sound.
    log(format!("sound {}", unsafe { CStr::from_ptr(name) }.to_str().unwrap()));
}

/// `BSSoundHandle::Stop`.
extern "win64" fn stop(_: Address) -> bool {
    log("quiet".to_owned());
    true
}

/// `BSAudioManager::GetSoundHandle`.
extern "win64" fn prepare(_: Address, _: Address, sound: Address) -> bool {
    /// Where the record of a sound has what it is for others.
    const DESCRIPTOR: usize = 0x20;
    log(format!("perk {}", FormId(read(sound - DESCRIPTOR, 0x14))));
    true
}

extern "win64" fn nothing() -> usize {
    0
}

/// The perks by their numbers, and other forms, which have no sound.
static FORMS: Mutex<Vec<(u32, Address)>> = Mutex::new(Vec::new());

extern "win64" fn form_of_number(number: u32) -> Address {
    locked(&FORMS).iter().find(|(id, _)| *id == number).map_or(0, |(_, form)| *form)
}

/// None of this is asked for by the page.
macro_rules! not_asked {
    () => {
        unreachable!("the page does not need this")
    };
}

impl Surroundings for Ours {
    fn messages(&mut self) -> &mut Vec<Message> {
        not_asked!()
    }
    fn add_keys(&mut self, _: Context) {
        not_asked!()
    }
    fn remove_keys(&mut self, _: Context) -> bool {
        not_asked!()
    }
    fn has_button_for(&self, _: Name) -> bool {
        not_asked!()
    }
    fn uses_gamepad(&self) -> bool {
        not_asked!()
    }
    fn tell(&mut self, _: Change) {
        not_asked!()
    }
}

impl Wearer for Ours {
    fn play(&mut self, _: Gesture) -> bool {
        not_asked!()
    }
    fn apply(&mut self, _: Effect) {
        not_asked!()
    }
    fn may_use_pipboy(&self) -> bool {
        not_asked!()
    }
    fn is_in_power_armor(&self) -> bool {
        not_asked!()
    }
    fn is_light_on(&self) -> bool {
        not_asked!()
    }
    fn has_gamepad(&self) -> bool {
        not_asked!()
    }
    fn is_open(&self, _: Name) -> bool {
        not_asked!()
    }
    fn may_save(&self) -> bool {
        not_asked!()
    }
    fn is_camera_near(&self) -> bool {
        not_asked!()
    }
    fn now(&self) -> u64 {
        not_asked!()
    }
}

impl Host for Ours {
    fn pipboy(&mut self) -> &mut Pipboy {
        not_asked!()
    }
    fn random(&mut self) -> &mut Random {
        not_asked!()
    }
    fn request(&mut self, request: Request) {
        let Request::Sound(name) = request else { panic!("{request:?}") };
        self.log.push(format!("sound {name}"));
    }
    fn touch(&self, _: [i32; 2]) -> Option<[f32; 2]> {
        not_asked!()
    }
}

impl Care for Ours {
    fn take(&mut self, medicine: Medicine) {
        self.log.push(format!("takes {}", MEDICINE[medicine as usize]));
    }

    fn play_perk_sound(&mut self, sound: Link<Sound>) {
        self.log.push(format!("perk {}", sound.id));
    }

    fn stop_perk_sound(&mut self) {
        self.log.push("quiet".to_owned());
    }
}

#[test]
#[ignore = "needs the game"]
fn the_buttons_do_the_same() {
    with_person(|loaded, game, player| {
        let perks = perks(game);
        let mut ours = Ours::new(perks, dress(player, &mut Random::new(1), loaded, game));
        let mut forms: Vec<_> = perks.addresses.iter().map(|(id, form)| (*id, *form)).collect();
        forms.extend(MEDICINE.map(|id| (id.0, loaded.address(id))));
        *locked(&FORMS) = forms;
        let (menu, mut store) = (zeros(0x40), Store::new());
        let mut heard = 0;

        let mut compare = |function: &str, argument: Option<u32>| {
            locked(&LOG).clear();
            match argument {
                Some(number) => call!(game, 0x1_40b9_fa00, fn(Address, u32), menu, number),
                None => {
                    let address = match function {
                        "UseStimpak" => 0x1_40b9_f8c0,
                        "UseRadaway" => 0x1_40b9_f970,
                        _ => 0x1_40b9_fa80,
                    };
                    call!(game, address, fn(Address), menu);
                }
            }
            let mut behavior = menu::kind::<Ours>(game.settings(0), Vec::new).behavior;
            let reach = &mut Reach {
                movie: &mut store,
                engine: &mut ours,
                behavior: &mut behavior,
                cursor: &mut Cursor::default(),
                open: &[],
                functions: &[],
                added: &[],
            };
            let arguments: Vec<Value> = argument.into_iter().map(Value::from).collect();
            StatsPage.call(function, &arguments, reach);
            let (ours, theirs) = (std::mem::take(&mut ours.log), std::mem::take(&mut *locked(&LOG)));
            assert_eq!(ours, theirs, "{function} {argument:?}");
            heard += usize::from(ours.iter().any(|line| line.starts_with("perk")));
        };
        let mut action = || {
            for count in [0, 1, 7] {
                with_world(|world| world.medicine = [count; 2]);
                compare("UseStimpak", None);
                compare("UseRadaway", None);
            }
            compare("StopPerkSound", None);
            let medicine = MEDICINE.map(|id| id.0);
            for id in perks.forms.perks.iter().map(|perk| perk.id.0).chain(medicine).chain([0, u32::MAX]) {
                compare("PlayPerkSound", Some(id));
            }
        };

        let functions: [(usize, *const c_void); 7] = [
            (0x1_40e1_bcd0, equip as *const c_void),
            (0x1_412b_e2b0, play_sound as *const c_void),
            (0x1_41ac_8110, stop as *const c_void),
            (0x1_41ac_9a70, nothing as *const c_void),
            (0x1_41ac_a5d0, prepare as *const c_void),
            (0x1_41ac_8040, nothing as *const c_void),
            (0x1_4015_2c90, form_of_number as *const c_void),
        ];
        with_all(&functions, &mut action);
        assert!(heard > 50, "only {heard} perks have a sound");
    });
}
