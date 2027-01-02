//! The same list in a movie of the game and in ours.

use f4_oracle::game::Game;
use f4_ui::movie::{Movie, Object};

use super::{
    Address, call, locked,
    values::{Raw, Store, THEIRS, Tree},
    write, zeros,
};

/// The object that a menu of the game fills, and the same for ours.
pub struct Movies {
    pub ours: Store,
    pub info: Object,
    theirs: Object,
    /// A menu of the game, which has little more than that object.
    pub menu: Address,
    list: &'static str,
}

/// An object with a list, in which something is from before.
fn new_info(store: &mut Store, list: &str) -> Object {
    let info = store.create_object(None).object().unwrap().clone();
    let items = store.create_array(&["old".into(), 7_u32.into()]);
    store.set_member(&info, list, items);
    info
}

impl Movies {
    pub fn new(list: &'static str) -> Self {
        let mut ours = Store::new();
        let info = new_info(&mut ours, list);
        let theirs = new_info(&mut locked(&THEIRS), list);
        let menu = zeros(0x40);
        write(menu, 8, Box::leak(Box::new(Raw::of_object(theirs.number() as usize))) as *mut Raw);
        Self { ours, info, theirs, menu, list }
    }

    /// Lets the menu of the game show its group.
    pub fn show(&self, game: &Game, function: usize) {
        call!(game, function, fn(Address), self.menu);
    }

    /// Compares the lists, and gives what is in them.
    #[track_caller]
    pub fn compare(&self, when: &str) -> Vec<Tree> {
        let ours = self.ours.object(self.info.number());
        let theirs = locked(&THEIRS).object(self.theirs.number());
        assert_eq!(ours, theirs, "the movies differ {when}");
        let Tree::Object(mut members) = ours else { panic!("no object") };
        let Some(Tree::List(items)) = members.remove(self.list) else { panic!("no list") };
        items
    }
}

/// A member of an object in a movie.
pub fn member<'a>(tree: &'a Tree, name: &str) -> &'a Tree {
    let Tree::Object(members) = tree else { panic!("no object") };
    members.get(name).unwrap_or(&Tree::Nothing)
}
