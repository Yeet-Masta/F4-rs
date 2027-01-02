//! What the game itself does with objects and values of scripts.

use f4_oracle::game::game;
use f4_script::{Object, Value, value::Argument as _};

use super::{
    both::{Argument, Both, World},
    calls::family,
    original::Variable,
    steps::files,
};

#[test]
#[ignore = "needs the game's executable"]
fn properties_from_outside() {
    const VALUES: [Argument; 5] =
        [Argument::Integer(6), Argument::Number(1.5), Argument::Text("6"), Argument::Bool(true), Argument::None];
    let mut game = game();
    let mut both = Both::new(&mut game, files(family()), &[]);
    let object = both.object("Child", Some(0x800));
    let mut changed = 0;
    for name in ["Zeal", "Fixed", "Sealed", "Double", "Written", "Nothing", "name"] {
        let _or_refused = both.property(object, name);
        for value in VALUES {
            changed += u32::from(both.set_property(object, name, &value).is_ok());
        }
    }
    assert_eq!(changed, 3, "only whole numbers fit, in three properties");
    assert_eq!(both.property(object, "Double"), Ok(Value::Integer(12)));
}

#[test]
#[ignore = "needs the game's executable"]
fn nothing_counts_as_an_empty_array() {
    const ARRAY_OF_ANYTHING: usize = 16;
    let mut game = game();
    let both = Both::new(&mut game, files([]), &[]);
    for given in [Variable::default(), Variable { kind: ARRAY_OF_ANYTHING, value: 0 }] {
        assert_eq!(both.count_items(&given), 0, "{given:?}");
    }
    assert_eq!(Vec::<Option<Object<Nobody>>>::from_value(Value::None, &World::default()), Some(vec![]));
}

/// A class that nobody has.
enum Nobody {}

impl f4_script::Class for Nobody {
    const NAME: &'static str = "Nobody";
}
