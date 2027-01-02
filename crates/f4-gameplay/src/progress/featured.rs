//! Magazines, bobbleheads and other items that the game shows when the player finds them.

use super::News;

/// An item whose record has the keyword `FeaturedItem`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeaturedItem {
    /// Whether it has the keyword of bobbleheads as well.
    pub is_bobblehead: bool,
    /// Whether it is a book that nobody has read.
    pub is_unread_book: bool,
}

/// The menu that is open while the player gets an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GotFrom {
    /// Neither of the others.
    World,
    /// The menu of a container. It shows the item itself, and then tells of the bobblehead.
    Container,
    /// The menu of a merchant, which never shows it.
    Merchant,
}

/// What happens to a featured item that the player gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presentation {
    /// Whether it is shown from all sides now.
    pub is_shown: bool,
    /// Whether the player reads it at once.
    pub is_read: bool,
}

impl FeaturedItem {
    /// The player gets one that they did not have yet.
    pub fn taken(self, from: GotFrom, news: &mut Vec<News>) -> Presentation {
        let is_shown = from == GotFrom::World;
        if is_shown {
            self.shown(news);
        }
        Presentation { is_shown, is_read: self.is_unread_book }
    }

    /// It was shown to the player, by the menu of a container or when they took it.
    pub fn shown(self, news: &mut Vec<News>) {
        if self.is_bobblehead {
            news.push(News::Bobblehead);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FeaturedItem, GotFrom, News, Presentation};

    #[test]
    fn magazines_are_read_and_bobbleheads_counted() {
        let magazine = FeaturedItem { is_unread_book: true, ..FeaturedItem::default() };
        let bobblehead = FeaturedItem { is_bobblehead: true, ..FeaturedItem::default() };
        let mut news = Vec::new();
        for (from, is_shown) in [(GotFrom::World, true), (GotFrom::Container, false), (GotFrom::Merchant, false)] {
            assert_eq!(magazine.taken(from, &mut news), Presentation { is_shown, is_read: true });
            assert_eq!(news, []);
            assert_eq!(bobblehead.taken(from, &mut news), Presentation { is_shown, is_read: false });
            assert_eq!(news, if is_shown { vec![News::Bobblehead] } else { vec![] });
            news.clear();
        }
    }
}
