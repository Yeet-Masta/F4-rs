//! What the script extender F4SE adds to each movie, which many mods of menus need.

use f4_oracle::{
    player::{Answers, Data, Opening},
    scaleform::{Files, MENUS, scripts},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    mods::GAME,
};

use super::{FRAMES, errors, lone_calls, surprises};

#[test]
#[ignore = "needs the game's executable and files"]
fn menus_can_use_what_the_script_extender_adds() {
    /// The name under which the game notes calls to the function of a plugin.
    const GREET: &str = "f4se.plugins.Example.Greet";

    let plugins = Data::from([("Example", Data::from([("Greet", Data::GameFunction(GREET.to_owned()))]))]);
    let opening = Opening {
        extender: Some(scripts::f4se(plugins)),
        answers: vec![Answers::always(GREET, Data::from("hello"))],
        ..Opening::default()
    };
    let files = Files::open(&GAME);
    with_scaleform(&files, |scaleform| {
        for name in ["PipboyMenu", "HUDMenu", "MainMenu", "ContainerMenu"] {
            let menu = MENUS.iter().find(|menu| menu.name == name).unwrap();
            let mut both = Both::open_menu_with(scaleform, &files, menu, &opening).unwrap();
            let same = |answer: Data| [Some(answer.clone()), Some(answer)];
            assert_eq!(both.variable("root1.f4se.version.beta"), same(23.0.into()), "{name}");
            let arguments = ["Opened".into(), 1.0.into()];
            assert_eq!(both.call("root1.f4se.SendExternalEvent", &arguments), same(Data::Nothing), "{name}");
            assert_eq!(both.call("root1.f4se.plugins.Example.Greet", &[]), same("hello".into()), "{name}");
            both.run(FRAMES);
            assert_eq!(lone_calls(&mut both), [const { Vec::<String>::new() }; 2], "{name}");
            assert_eq!(surprises(&mut both), Vec::<String>::new(), "{name}");
            let [game, ruffle] = errors(&mut both);
            assert_eq!(game, ruffle, "{name}");
        }
    });
}
