//! How much memory the stacks of scripts take.
//!
//! The port does not keep variables in pages. It counts what they would take in the original, as scripts can notice
//! when there is none left: they wait until other stacks give some back.

use crate::time::Limits;

/// How many bytes the original needs for a function that runs, besides its variables.
const FRAME: u32 = 0x40;
/// How many bytes it needs for a variable.
const VARIABLE: u32 = 0x10;

/// The memory for all stacks.
#[derive(Debug)]
pub(super) struct Memory {
    smallest_page: u32,
    largest_page: u32,
    most: u32,
    used: u32,
    /// Whether the last function that needed some had to take less, or more than there is.
    pub is_out: bool,
    /// Lets functions have more than there is.
    pub is_unlimited: bool,
}

/// The pages that a stack has. Only the last one has room that can be used.
#[derive(Debug, Default)]
pub(super) struct Pages {
    /// The size of each.
    sizes: Vec<u32>,
    /// How many bytes of the last one are free.
    free: u32,
}

/// What a stack had before a function began.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    pages: usize,
    free: u32,
}

impl Memory {
    /// What is out of range becomes the nearest that the original allows.
    pub fn new(limits: &Limits) -> Self {
        let page = |size: i32| size.clamp(0x40, 0x2000).unsigned_abs();
        Self {
            smallest_page: page(limits.smallest_page),
            largest_page: page(limits.largest_page),
            most: limits.memory.clamp(0x1_2c00, 0x10_0000).unsigned_abs(),
            used: 0,
            is_out: false,
            is_unlimited: false,
        }
    }

    /// Makes room for a function with this many variables. If there is none, everything stays as it was.
    ///
    /// The result says what to give [back](Self::release) at the end of the function.
    pub fn reserve(&mut self, pages: &mut Pages, variables: usize) -> Option<Mark> {
        let mark = Mark { pages: pages.sizes.len(), free: pages.free };
        // So many that they do not fit into the number would not fit into the memory either.
        let variables = u32::try_from(variables).ok()?;
        let is_reserved = self.reserve_frame(pages, variables) && self.reserve_variables(pages, variables);
        if !is_reserved {
            self.release(pages, mark);
        }
        is_reserved.then_some(mark)
    }

    /// Takes back what a stack got since then.
    pub fn release(&mut self, pages: &mut Pages, mark: Mark) {
        self.used -= pages.sizes.drain(mark.pages..).sum::<u32>();
        pages.free = mark.free;
    }

    /// Makes room for what each function needs, in one piece.
    fn reserve_frame(&mut self, pages: &mut Pages, variables: u32) -> bool {
        if pages.free < FRAME {
            let Some(size) = self.page(variables.saturating_mul(VARIABLE).saturating_add(FRAME)) else { return false };
            pages.sizes.push(size);
            pages.free = size;
            if size < FRAME {
                return false;
            }
        }
        pages.free -= FRAME;
        true
    }

    /// Makes room for variables, which can be in several pages.
    fn reserve_variables(&mut self, pages: &mut Pages, variables: u32) -> bool {
        let mut left = variables;
        loop {
            let fitting = left.min(pages.free / VARIABLE);
            pages.free -= fitting * VARIABLE;
            left -= fitting;
            if left == 0 {
                return true;
            }
            let Some(size) = self.page(left.saturating_mul(VARIABLE)) else { return false };
            pages.sizes.push(size);
            pages.free = size;
            if size < VARIABLE {
                return false;
            }
        }
    }

    /// The size of a new page. If there is no room for what is wanted, it is smaller.
    fn page(&mut self, wanted: u32) -> Option<u32> {
        let left = self.most.checked_sub(self.used);
        let wanted = wanted.max(self.smallest_page);
        self.is_out = left.is_none_or(|left| wanted > left);
        let size = if self.is_out && !self.is_unlimited {
            // What was taken without a limit does not count here, which is an error of the original.
            left.map_or(self.largest_page, |left| left.min(self.largest_page))
        } else {
            wanted
        };
        self.used += size;
        (size > 0).then_some(size)
    }
}

impl Pages {
    /// How many there are.
    pub fn count(&self) -> usize {
        self.sizes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{Memory, Pages};
    use crate::time::Limits;

    #[test]
    fn functions_give_back_what_they_got() {
        let mut memory = Memory::new(&Limits::default());
        let mut pages = Pages::default();
        // 64 bytes and 2 variables of 16 leave 32 of the smallest page, which is too little for another function.
        let first = memory.reserve(&mut pages, 2).unwrap();
        assert_eq!((memory.used, pages.free), (128, 32));
        // This one gets 64 + 10 * 16 bytes.
        let second = memory.reserve(&mut pages, 10).unwrap();
        assert_eq!((memory.used, pages.free), (352, 0));
        memory.release(&mut pages, second);
        assert_eq!((memory.used, pages.free), (128, 32));
        memory.release(&mut pages, first);
        assert_eq!((memory.used, pages.count()), (0, 0));
    }

    #[test]
    fn the_last_page_can_be_small() {
        let mut memory = Memory::new(&Limits::default());
        let mut pages = Pages::default();
        memory.reserve(&mut pages, (153_536 - 64) / 16).unwrap();
        assert!(!memory.is_out);
        // 64 bytes are left, which is less than the smallest page, but enough for a function without variables.
        let mark = memory.reserve(&mut pages, 0).unwrap();
        assert_eq!((memory.used, pages.sizes.as_slice()), (153_600, &[153_536, 64][..]));
        assert!(memory.is_out);
        assert!(memory.reserve(&mut pages, 0).is_none());

        // One variable is too much, and nothing is taken.
        memory.release(&mut pages, mark);
        assert!(memory.reserve(&mut pages, 1).is_none());
        assert_eq!((memory.used, pages.count(), pages.free), (153_536, 1, 0));
    }

    #[test]
    fn what_has_no_limit_can_take_more_than_there_is() {
        let mut memory = Memory::new(&Limits::default());
        let mut pages = Pages::default();
        memory.is_unlimited = true;
        memory.reserve(&mut pages, 10_000).unwrap();
        assert_eq!((memory.used, memory.is_out), (160_064, true));
        // With the limit again, there is less than nothing left. The original takes that for a lot, so that functions
        // still get some pages.
        memory.is_unlimited = false;
        memory.reserve(&mut pages, 28).unwrap();
        assert_eq!((pages.sizes.as_slice(), memory.is_out), (&[160_064, 512][..], true));
    }
}
