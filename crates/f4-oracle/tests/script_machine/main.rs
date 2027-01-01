//! Runs the same compiled scripts with the game's own machine and with the port.

#![expect(clippy::fn_to_numeric_cast_any, reason = "tables")]
mod compiled;
mod original;

use f4_oracle::game::game;

use self::{
    compiled::{Class, Function},
    original::Original,
};

#[test]
#[ignore = "needs the game's executable"]
fn probe() {
    let root = Class { name: "ScriptObject", ..Class::default() };
    let class = Class {
        name: "Sum",
        states: vec![(
            "",
            vec![
                Function::global("int Add()", "int a", "AddInts a 3 4\nReturn a"),
                Function::global("int Div()", "int a", "Assign a 9\nDivideInts a 3 0\nReturn a"),
            ],
        )],
        ..Class::default()
    };
    let mut game = game();
    let files = [root, class].map(|class| (class.name.to_owned(), class.file()));
    let original = Original::new(&mut game, files);
    println!("{:?}", original.class("Sum"));
    println!("{:?}", original.call("Sum", None, "Add", &[]));
    println!("{:?}", original.call("Sum", None, "Div", &[]));
    println!("{:?}", original.log());
}
