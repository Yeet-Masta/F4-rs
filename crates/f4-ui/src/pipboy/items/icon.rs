//! The picture that a thing has among the favorites.

use f4_core::name::Name;
use f4_forms::{FormId, Forms, Link, keyword::Keyword, store::Stored};

use self::Known::{Key, Record};
use crate::items::{Object, Thing};

/// Where plugins say which form the game means.
#[derive(Clone, Copy, Debug)]
enum Known {
    /// In a record of its own, by its name.
    Record(&'static str),
    /// In the record with all of them, by four letters.
    Key([u8; 4]),
}

/// A picture, by the number that the movie has for it, and the labels that a thing has to have for it.
type Choice = (u32, &'static [Known]);

const RIFLE: Known = Record("KeywordBasicRifle_DO");

/// The pictures of weapons. The first one that fits counts.
const WEAPONS: &[Choice] = &[
    (15, &[Record("KeywordMissileLauncher_DO")]),
    (16, &[Record("KeywordFatman_DO")]),
    (17, &[Record("KeywordMinigun_DO")]),
    (18, &[Record("KeywordGatlingLaser_DO")]),
    (19, &[Record("KeywordCryolator_DO")]),
    (20, &[Record("KeywordFlamer_DO")]),
    (21, &[Record("KeywordFlareGun_DO")]),
    (22, &[Record("KeywordGammaGun_DO")]),
    (23, &[Record("KeywordJunkJet_DO")]),
    (24, &[Record("KeywordRailwayRifle_DO")]),
    (25, &[Record("KeywordSyringer_DO")]),
    (26, &[Record("KeywordBroadsider_DO")]),
    (27, &[Record("KeywordAlienBlaster_DO")]),
    (28, &[Record("KeywordRipper_DO")]),
    (29, &[Record("KeywordShishkebab_DO")]),
    (32, &[Record("KeywordBottlecapMine_DO")]),
    (34, &[Record("KeywordCryoGrenade_DO")]),
    (33, &[Record("KeywordCryoMine_DO")]),
    (38, &[Record("KeywordPulseGrenade_DO")]),
    (37, &[Record("KeywordPulseMine_DO")]),
    (36, &[Record("KeywordPlasmaGrenade_DO")]),
    (35, &[Record("KeywordPlasmaMine_DO")]),
    (39, &[Record("KeywordMolotovCocktail_DO")]),
    (40, &[Record("KeywordNukaGrenade_DO")]),
    (5, &[Record("KeywordShotgun_DO")]),
    (7, &[Record("KeywordAssaultRifle_DO")]),
    (8, &[Record("KeywordGaussRifle_DO")]),
    (9, &[Record("KeywordLaserMusket_DO")]),
    (10, &[Record("KeywordLaserType_DO"), RIFLE]),
    (3, &[Record("KeywordLaserType_DO")]),
    (11, &[Record("KeywordPlasmaType_DO"), RIFLE]),
    (4, &[Record("KeywordPlasmaType_DO")]),
    (12, &[Record("Keyword1HMeleeWeap_DO")]),
    (13, &[Record("Keyword2HMeleeWeap_DO")]),
    (14, &[Record("KeywordH2HWeap_DO")]),
    (2, &[Record("KeywordBasicPistol_DO")]),
    (6, &[RIFLE]),
    (31, &[Key(*b"MIIK")]),
    (30, &[Key(*b"GRIK")]),
];

/// The same for armor: gloves, helmets and clothes.
const ARMOR: &[Choice] = &[(44, &[Key(*b"GLIK")]), (45, &[Key(*b"HEIK")]), (47, &[Key(*b"CLIK")])];

/// The same for food and drugs: drugs, alcohol, food and medicine, and then what survival mode has effects for.
const AID: &[Choice] = &[
    (54, &[Key(*b"CHIK")]),
    (57, &[Key(*b"ALIK")]),
    (56, &[Key(*b"FOIK")]),
    (42, &[Key(*b"MBIK")]),
    (50, &[Record("HardcoreDiseaseEffectKeyword_DO")]),
    (52, &[Record("HardcoreHungerEffectKeyword_DO")]),
    (51, &[Record("HardcoreSleepEffectKeyword_DO")]),
    (53, &[Record("HardcoreThirstEffectKeyword_DO")]),
    (49, &[Record("HardcoreAdrenalineEffectKeyword_DO")]),
];

/// The same for junk: kits for repairing robots.
const MISC: &[Choice] = &[(41, &[Key(*b"RKIK")])];

/// The same for drugs that have a picture of their own.
const DRUGS: [(u32, Known); 3] =
    [(55, Record("StimpackObject_DO")), (55, Record("SuperStimpackObject_DO")), (58, Record("StealthBoyObject_DO"))];

/// Pictures with the labels of the plugins that are loaded. Those with a label that no plugin has are missing.
type Found = Vec<(u32, Vec<Link<Keyword>>)>;

/// The pictures of all kinds of things.
#[derive(Clone, Debug, Default)]
pub struct Icons {
    weapons: Found,
    armor: Found,
    aid: Found,
    misc: Found,
    drugs: Vec<(u32, FormId)>,
}

impl Icons {
    /// Looks the labels up.
    pub fn find(forms: &Forms) -> Self {
        let find = |choices: &[Choice]| {
            let labels = |known: &[Known]| known.iter().map(|known| known.find(forms)).collect::<Option<_>>();
            choices.iter().filter_map(|(icon, known)| Some((*icon, labels(known)?))).collect()
        };
        Self {
            weapons: find(WEAPONS),
            armor: find(ARMOR),
            aid: find(AID),
            misc: find(MISC),
            drugs: DRUGS.iter().filter_map(|(icon, known)| Some((*icon, known.any(forms)?))).collect(),
        }
    }

    /// The number that the movie has for the picture of a thing.
    pub fn of(&self, thing: &Thing<'_>, forms: &Forms) -> u32 {
        const PISTOL: u32 = 2;
        const OUTFIT: u32 = 43;
        const BOOK: u32 = 46;
        const AMMO: u32 = 48;
        const DRUG: u32 = 54;
        const ANYTHING: u32 = 59;

        let object = thing.object;
        let mut own = object.labels().to_vec();
        if let Object::Ingestible(form) = object {
            // Food and drugs also have the labels of their effects.
            let effects = form.data.magic.effects.iter().filter_map(|applied| forms.get(applied.effect));
            own.extend(effects.flat_map(|effect| &effect.data.keywords.0));
        }
        let choose = |choices: &Found| {
            let fits = |labels: &[Link<Keyword>]| labels.iter().all(|label| own.contains(label));
            choices.iter().find(|(_, labels)| fits(labels)).map(|(icon, _)| *icon)
        };
        match object {
            // Parts can give a weapon other labels.
            Object::Weapon(_) => {
                let fits = |labels: &[Link<Keyword>]| labels.iter().all(|label| thing.has_label(Some(*label), forms));
                self.weapons.iter().find(|(_, labels)| fits(labels)).map_or(PISTOL, |(icon, _)| *icon)
            }
            Object::Armor(_) => choose(&self.armor).unwrap_or(OUTFIT),
            Object::Ingestible(_) => {
                let drug = self.drugs.iter().find(|(_, drug)| *drug == object.id()).map(|(icon, _)| *icon);
                drug.or_else(|| choose(&self.aid)).unwrap_or(DRUG)
            }
            Object::Misc(_) => choose(&self.misc).unwrap_or(ANYTHING),
            Object::Book(_) => BOOK,
            Object::Ammo(_) => AMMO,
            Object::Holotape(_) | Object::Ingredient(_) | Object::Key(_) | Object::Light(_) => ANYTHING,
        }
    }
}

impl Known {
    fn any(self, forms: &Forms) -> Option<FormId> {
        match self {
            Self::Record(name) => record(name, forms),
            Self::Key(key) => {
                let all = forms.default_object_lists.iter().filter_map(|list| *list.data.forms.get(&key)?);
                Some(all.into_iter().next_back()?.id)
            }
        }
    }

    fn find(self, forms: &Forms) -> Option<Link<Keyword>> {
        typed(self.any(forms)?, forms)
    }
}

/// The form that a default object with a record of its own means.
fn record(name: &str, forms: &Forms) -> Option<FormId> {
    Some(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?.id)
}

/// A link to a form, if it exists and has the right type.
fn typed<T: Stored>(id: FormId, forms: &Forms) -> Option<Link<T>> {
    forms.get(Link::<T>::new(id)).map(|form| Link::new(form.id))
}

/// The form of a type that a default object means, by the name of the object's record.
pub(super) fn known<T: Stored>(name: &str, forms: &Forms) -> Option<Link<T>> {
    typed(record(name, forms)?, forms)
}
