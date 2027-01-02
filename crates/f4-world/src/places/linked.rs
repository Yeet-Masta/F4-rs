//! Locations that scripts linked to each other.

use std::collections::{BTreeSet, HashMap};

use f4_forms::{Link, keyword::Keyword, world_location::WorldLocation};

/// Which locations are linked, by the keyword that says what the link is for. Links have no direction.
#[derive(Clone, Debug, Default)]
pub struct LocationLinks {
    /// The location with the higher number comes first.
    links: HashMap<Link<Keyword>, Vec<[Link<WorldLocation>; 2]>>,
}

fn pair(one: Link<WorldLocation>, other: Link<WorldLocation>) -> [Link<WorldLocation>; 2] {
    [one.max(other), one.min(other)]
}

impl LocationLinks {
    /// Links two locations. Gives whether they were not linked yet; the original tells of it in any case.
    pub fn add(&mut self, one: Link<WorldLocation>, other: Link<WorldLocation>, keyword: Link<Keyword>) -> bool {
        let links = self.links.entry(keyword).or_default();
        let link = pair(one, other);
        let is_new = !links.contains(&link);
        if is_new {
            links.push(link);
        }
        is_new
    }

    /// Undoes what [`add`](Self::add) did. Gives whether they were linked.
    pub fn remove(&mut self, one: Link<WorldLocation>, other: Link<WorldLocation>, keyword: Link<Keyword>) -> bool {
        let Some(links) = self.links.get_mut(&keyword) else { return false };
        let Some(place) = links.iter().position(|link| *link == pair(one, other)) else { return false };
        links.remove(place);
        if links.is_empty() {
            self.links.remove(&keyword);
        }
        true
    }

    /// Whether two locations are linked directly.
    pub fn are_linked(&self, one: Link<WorldLocation>, other: Link<WorldLocation>, keyword: Link<Keyword>) -> bool {
        self.pairs(keyword).contains(&pair(one, other))
    }

    /// All links with a keyword, in the order in which they were made.
    pub fn pairs(&self, keyword: Link<Keyword>) -> &[[Link<WorldLocation>; 2]] {
        self.links.get(&keyword).map_or(&[], Vec::as_slice)
    }

    /// All locations that one gets to from a location by such links, without itself, by their numbers.
    ///
    /// The original has them in the order of a table of hashes.
    pub fn reachable(&self, location: Link<WorldLocation>, keyword: Link<Keyword>) -> BTreeSet<Link<WorldLocation>> {
        let links = self.pairs(keyword);
        let mut found = BTreeSet::from([location]);
        let mut next = vec![location];
        while let Some(location) = next.pop() {
            for &[one, other] in links.iter().filter(|link| link.contains(&location)) {
                let other = if one == location { other } else { one };
                if found.insert(other) {
                    next.push(other);
                }
            }
        }
        found.remove(&location);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::{super::made_up::link, LocationLinks};

    #[test]
    fn links_lead_on_to_others() {
        let mut links = LocationLinks::default();
        let [one, two, three, four] = [1, 2, 3, 4].map(link);
        let (trade, other) = (link(0x800), link(0x801));
        assert!(links.add(one, two, trade) && links.add(three, two, trade) && links.add(three, four, other));
        assert!(!links.add(two, one, trade));
        assert!(links.are_linked(two, one, trade) && !links.are_linked(one, three, trade));
        assert!(links.reachable(one, trade).into_iter().eq([two, three]));
        assert!(links.remove(one, two, trade) && !links.remove(one, two, trade));
        assert!(links.reachable(one, trade).is_empty());
    }
}
