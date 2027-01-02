//! Which part of which page is free. This knows nothing of the graphics card.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

/// A part of a page. Those that come first on the pages are the lowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The number of its page.
    pub page: usize,
    /// Where it begins, in bytes.
    pub offset: u64,
    /// How many bytes it has.
    pub size: u64,
}

impl Place {
    /// The least that there is. Constants can begin at its multiples on every graphics card.
    const LEAST: u64 = 256;

    /// How large a place is for so many bytes. There are only few sizes, so that others can use it again.
    fn size_for(bytes: u64) -> u64 {
        bytes.next_power_of_two().max(Self::LEAST)
    }

    /// Where it ends on its page.
    pub fn end(self) -> u64 {
        self.offset + self.size
    }

    /// Whether another place begins where this one ends.
    pub fn touches(self, next: Self) -> bool {
        self.page == next.page && self.end() == next.offset
    }
}

/// Lends places.
#[derive(Debug, Default)]
pub struct Places {
    /// How large each page is, in bytes.
    pages: Vec<u64>,
    /// What nobody has had yet of the last usual page.
    rest: Option<Place>,
    /// Places that somebody has had, by their sizes. The lowest are lent first, so that what a picture needs is close
    /// together.
    free: HashMap<u64, BinaryHeap<Reverse<Place>>>,
    /// Places that commands may still read, which are on their way to the graphics card.
    returned: Vec<Place>,
}

impl Places {
    /// How large a page is, in bytes. What needs more gets one of its own.
    pub const PAGE: u64 = 1 << 22;

    /// A place for so many bytes. It can be on a page that was not there before: see [`pages`](Self::pages).
    pub fn take(&mut self, bytes: u64) -> Place {
        let size = Place::size_for(bytes);
        if let Some(Reverse(place)) = self.free.get_mut(&size).and_then(BinaryHeap::pop) {
            return place;
        }
        if size > Self::PAGE {
            return self.new_page(size);
        }
        let rest = match self.rest.take().filter(|rest| rest.size >= size) {
            Some(rest) => rest,
            None => self.new_page(Self::PAGE),
        };
        self.rest = Some(Place { offset: rest.offset + size, size: rest.size - size, ..rest });
        Place { size, ..rest }
    }

    /// All of a new page.
    fn new_page(&mut self, size: u64) -> Place {
        self.pages.push(size);
        Place { page: self.pages.len() - 1, offset: 0, size }
    }

    /// Takes places back. Nobody gets them before the next picture.
    pub fn give_back(&mut self, places: impl IntoIterator<Item = Place>) {
        self.returned.extend(places);
    }

    /// Begins the next picture. All commands that read a place that was given back are on the graphics card by now.
    /// `unused` are places that none has read since the last time.
    pub fn begin_picture(&mut self, unused: impl IntoIterator<Item = Place>) {
        for place in self.returned.drain(..).chain(unused) {
            self.free.entry(place.size).or_default().push(Reverse(place));
        }
    }

    /// How large each page has to be, in bytes.
    pub fn pages(&self) -> &[u64] {
        &self.pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(page: usize, offset: u64, size: u64) -> Place {
        Place { page, offset, size }
    }

    #[test]
    fn places_follow_each_other() {
        let mut places = Places::default();
        let taken = [1, 256, 257, 12_288, 64].map(|bytes| places.take(bytes));
        let expected =
            [place(0, 0, 256), place(0, 256, 256), place(0, 512, 512), place(0, 1024, 16_384), place(0, 17_408, 256)];
        assert_eq!(taken, expected);
        assert!(taken.array_windows().all(|&[one, next]| one.touches(next)));
        assert_eq!(places.pages(), [Places::PAGE]);
    }

    #[test]
    fn places_wait_for_the_next_picture() {
        let mut places = Places::default();
        let [first, second, large] = [100, 200, 300].map(|bytes| places.take(bytes));
        places.give_back([large, second, first]);
        let third = places.take(100);
        assert!(![first, second].contains(&third), "commands may still read {third:?}");
        places.begin_picture([]);
        // The lowest first, and only for what has the same size.
        assert_eq!([256, 256, 512].map(|bytes| places.take(bytes)), [first, second, large]);
        assert_eq!(places.take(1).offset, third.end());
    }

    #[test]
    fn full_pages_are_followed_by_others() {
        let mut places = Places::default();
        let all = [Places::PAGE, 1, Places::PAGE + 1, 1].map(|bytes| places.take(bytes));
        let larger = 2 * Places::PAGE;
        // What has a page of its own does not end the one before.
        assert_eq!(all, [place(0, 0, Places::PAGE), place(1, 0, 256), place(2, 0, larger), place(1, 256, 256)]);
        assert_eq!(places.pages(), [Places::PAGE, Places::PAGE, larger]);
        // What is left of a page is too small, and nobody gets it.
        assert_eq!(places.take(Places::PAGE), place(3, 0, Places::PAGE));
        // All of a page is used.
        let halves = [Places::PAGE / 2; 2].map(|bytes| places.take(bytes));
        assert_eq!(halves, [place(4, 0, Places::PAGE / 2), place(4, Places::PAGE / 2, Places::PAGE / 2)]);
    }
}
