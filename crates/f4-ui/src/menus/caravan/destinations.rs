//! Which settlements can be chosen.

use std::sync::Arc;

use f4_forms::FormId;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::Rules;

/// What somebody wants to choose a settlement for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Purpose {
    /// Somebody moves there, which is the default object `WorkshopAssignHome_DO`.
    Home,
    /// Somebody goes between two settlements, which is the default object `WorkshopAssignCaravan_DO`.
    Caravan,
    /// Something else that a script wants. Only the script knows what the keyword means.
    #[default]
    Other,
}

/// Who is sent, or the workbench for which a settlement is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asker {
    /// What it is in the world.
    pub key: ReferenceKey,
    /// Its name.
    pub name: Arc<str>,
    /// The location of the settlement to which it belongs, if it does.
    pub home: Option<FormId>,
    /// Whether it is the workbench of a settlement.
    pub is_workbench: bool,
}

/// What the player has to choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Who or what it is about.
    pub asker: Option<Asker>,
    /// What for.
    pub purpose: Purpose,
    /// The question before a settlement is chosen, in which the movie puts its name. If it is empty, the usual one is
    /// asked.
    pub question: Arc<str>,
    /// The location that is chosen at first.
    pub highlighted: Option<FormId>,
    /// If there is such a list, a settlement needs one of these keywords.
    pub included: Option<Vec<FormId>>,
    /// If there is such a list, a settlement may have none of these keywords.
    pub excluded: Option<Vec<FormId>>,
    /// Whether settlements without people are left out.
    pub only_with_people: bool,
    /// Whether settlements that are not the player's are left out.
    pub only_owned: bool,
    /// Whether the menu has its usual heading.
    pub has_heading: bool,
    /// Whether only those count that raiders could take over from the workbench that asks, or from one of their outposts.
    pub only_for_raiders: bool,
    /// Whether settlements that a quest needs cannot be chosen.
    pub disables_reserved: bool,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            asker: None,
            purpose: Purpose::Other,
            question: Arc::default(),
            highlighted: None,
            included: None,
            excluded: None,
            only_with_people: false,
            only_owned: true,
            has_heading: true,
            only_for_raiders: false,
            disables_reserved: false,
        }
    }
}

/// What the menu has to know of a settlement.
#[derive(Clone, Debug, PartialEq)]
pub struct Settlement {
    /// Its workbench.
    pub workbench: ReferenceKey,
    /// Its location: the first one around the workbench with the keyword `LocTypeWorkshopSettlement`.
    pub location: Option<FormId>,
    /// The name of the location.
    pub name: Arc<str>,
    /// The keywords of the workbench.
    pub keywords: Vec<FormId>,
    /// Whether it is the player's (`WorkshopPlayerOwnership`).
    pub is_owned: bool,
    /// Whether things are shared already between it and the home of who asks.
    pub is_supplied: bool,
    /// Whether a quest needs its workbench.
    pub is_reserved: bool,
    /// How many people live there.
    pub people: u32,
    /// The world in which it is, and the ones above that.
    pub worlds: Vec<FormId>,
    /// Where the workbench is.
    pub position: Vec3,
}

/// What counts for the choice besides the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    /// The player's charisma.
    pub charisma: f32,
    /// The world in which the player is, and the ones above that.
    pub worlds_of_player: Vec<FormId>,
    /// The keyword of outposts of raiders, the default object `MapMarkerRaider_DO`.
    pub raiders: Option<FormId>,
    /// The keyword of settlements that work for raiders, the default object `MapMarkerVassal_DO`.
    pub vassals: Option<FormId>,
}

impl Settlement {
    fn has(&self, keyword: Option<FormId>) -> bool {
        keyword.is_some_and(|keyword| self.keywords.contains(&keyword))
    }

    fn has_any(&self, keywords: &[FormId]) -> bool {
        keywords.iter().any(|keyword| self.keywords.contains(keyword))
    }
}

impl Request {
    /// What the player is asked who sends somebody away while building. `question` is `sWorkshopNPCConfirmNewHome` or
    /// `sWorkshopNPCConfirmCaravan`, and `raiders` as in [`Limits::raiders`].
    ///
    /// Raiders only go to outposts of raiders (`is_outpost` is whether they live in one), and others to all but those.
    pub fn for_worker(asker: Asker, purpose: Purpose, question: Arc<str>, is_outpost: bool, raiders: FormId) -> Self {
        let keywords = Some(vec![raiders]);
        let (included, excluded) = if is_outpost { (keywords, None) } else { (None, keywords) };
        Self { asker: Some(asker), purpose, question, included, excluded, ..Self::default() }
    }

    /// The settlements that are offered, with their locations.
    pub fn destinations<'a>(
        &'a self,
        settlements: &'a [Settlement],
        rules: &'a Rules,
        limits: &'a Limits,
    ) -> impl Iterator<Item = (&'a Settlement, FormId)> {
        let offered = settlements.iter().filter(|settlement| self.offers(settlement, settlements, rules, limits));
        offered.filter_map(|settlement| Some((settlement, settlement.location?)))
    }

    /// How many settlements are offered, for scripts that ask before they open the menu. For a workbench, they count
    /// only if any settlement is near it.
    pub fn count(&self, settlements: &[Settlement], rules: &Rules, limits: &Limits) -> usize {
        let has_neighbor = |asker: &Asker| {
            let place = settlements.iter().find(|settlement| settlement.workbench == asker.key)?.position;
            let others = settlements.iter().filter(|other| other.workbench != asker.key);
            Some(others.map(|other| other.position.distance(place)).any(|distance| distance < rules.reach_of_raiders))
        };
        let workbench = self.asker.as_ref().filter(|asker| asker.is_workbench);
        match workbench.map(has_neighbor) {
            Some(None | Some(false)) => 0,
            None | Some(Some(true)) => self.destinations(settlements, rules, limits).count(),
        }
    }

    /// Whether a settlement is offered, but cannot be chosen: a quest needs it, or nobody else can live there.
    pub fn is_disabled(&self, settlement: &Settlement, rules: &Rules, limits: &Limits) -> bool {
        let is_full =
            || self.purpose == Purpose::Home && settlement.people as f32 >= limits.charisma + rules.most_people as f32;
        self.disables_reserved && settlement.is_reserved || is_full()
    }

    fn offers(&self, settlement: &Settlement, all: &[Settlement], rules: &Rules, limits: &Limits) -> bool {
        let home = self.asker.as_ref().and_then(|asker| asker.home);
        let is_home = home.is_some() && home == settlement.location;
        let is_supplied = home.is_some() && settlement.is_supplied;
        let is_possible = match self.purpose {
            Purpose::Home => !is_home,
            Purpose::Caravan => !is_home && !is_supplied,
            Purpose::Other => true,
        };
        is_possible
            && (!self.only_owned || settlement.is_owned)
            && self.included.as_ref().is_none_or(|keywords| settlement.has_any(keywords))
            && self.excluded.as_ref().is_none_or(|keywords| !settlement.has_any(keywords))
            && (!self.only_with_people || settlement.people != 0)
            // What the raiders have already is offered, too.
            && (!self.only_for_raiders
                || settlement.has(limits.raiders)
                || settlement.has(limits.vassals)
                || self.can_be_raided(settlement, all, rules, limits))
    }

    /// Whether raiders can take a settlement over from the workbench that asks. If none asks, one of their outposts has
    /// to be near enough.
    fn can_be_raided(&self, settlement: &Settlement, all: &[Settlement], rules: &Rules, limits: &Limits) -> bool {
        let is_near = |other: &Settlement| {
            let worlds = if settlement.worlds.is_empty() { &limits.worlds_of_player } else { &settlement.worlds };
            other.workbench != settlement.workbench
                && worlds.iter().any(|world| other.worlds.contains(world))
                && other.position.distance(settlement.position) < rules.reach_of_raiders
        };
        match self.asker.as_ref().filter(|asker| asker.is_workbench) {
            Some(asker) => all.iter().filter(|other| other.workbench == asker.key).any(is_near),
            None => all.iter().filter(|other| other.has(limits.raiders) && other.is_owned).any(is_near),
        }
    }
}
