//! What a reference carries.

use f4_forms::FormId;

use crate::{
    extra::Extra,
    fields::{LongList, fields},
};

fields! {
    /// Things of one kind that a reference carries.
    pub struct Item {
        /// What they are.
        pub base: FormId,
        /// Those that are alike are in one stack.
        pub stacks: LongList<Stack>,
    }

    /// Things that are alike in everything.
    pub struct Stack {
        /// What makes them differ from others of their kind.
        pub extra: Vec<Extra>,
        /// How many there are.
        pub count: u32,
        /// Among others, where they are worn. The bits are not known yet.
        pub flags: u16,
    }
}
