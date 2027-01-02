//! What flew when the owner saved goes into our projectiles, and comes out as it was.

use std::{collections::BTreeMap, fs, path::Path};

use f4_formats::save::Save;
use f4_forms::{FormId, Link, projectile::Projectile as Record};
use f4_gameplay::projectile::{
    Charge, Design, FiredWith, Known, Projectile, Stance, State, Struck, contact::Material, saved::PlaceOfBody,
};
use f4_physics::BodyKey;
use f4_save::{ChangedForm, FormNumbers, Reader, projectile::FlightKind};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

use crate::assert_near;

/// Keys for all numbers of a save.
struct Everything {
    keys: SlotMap<ReferenceKey, FormId>,
}

impl Known for Everything {
    fn id(&self, key: ReferenceKey) -> FormId {
        self.keys[key]
    }

    fn key(&self, id: FormId) -> Option<ReferenceKey> {
        self.keys.iter().find(|&(_, &known)| known == id).map(|(key, _)| key)
    }

    fn struck(&self, key: ReferenceKey, _limb: Option<u32>) -> Struck {
        Struck::Object(key)
    }

    fn material(&self, id: FormId, _fired_with: &FiredWith) -> Option<Material> {
        let material = Material { kind: Link::new(id), holds_arrows: false, result: None, mark_widths: None };
        (id != FormId(0)).then_some(material)
    }

    fn place_of_body(&self, _owner: ReferenceKey, _body: BodyKey) -> Option<PlaceOfBody> {
        None
    }

    fn body_at(&self, _owner: ReferenceKey, _place: PlaceOfBody) -> Option<BodyKey> {
        None
    }
}

#[test]
#[ignore = "needs saves of the game"]
fn what_flies_in_saves_stays_the_same() {
    /// The bit that says that the model is there.
    const HAS_APPEARED: u64 = 1 << 8;

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves");
    let mut kinds = BTreeMap::<String, usize>::new();
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "fos") {
            continue;
        }
        let data = fs::read(&path).unwrap();
        let save = Save::read(&data).unwrap();
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        for form in &save.changed_forms {
            let id = Reader::new(&form.form, &numbers, form.layout).form().unwrap();
            let contents = form.unpack().unwrap();
            let reader = Reader::new(&contents, &numbers, form.layout);
            let Ok(ChangedForm::Projectile(projectile)) = ChangedForm::read(form.kind, id, form.changes, reader) else {
                continue;
            };
            let Some(mut theirs) = projectile.flight else { continue };
            *kinds.entry(form.kind.to_string()).or_default() += 1;

            let mut keys = SlotMap::with_key();
            let flight = &theirs.0;
            let struck = flight.impacts.iter().map(|impact| impact.target);
            for id in [flight.shooter, flight.target, flight.dropped].into_iter().chain(struck) {
                if id != FormId(0) && !keys.values().any(|&known| known == id) {
                    keys.insert(id);
                }
            }
            let motion = match theirs.1 {
                FlightKind::Missile(_) => Record::MISSILE,
                FlightKind::Grenade => Record::GRENADE,
                FlightKind::Arrow(_) => Record::ARROW,
                FlightKind::Beam => Record::BEAM,
                FlightKind::Flame(_) => Record::FLAMES,
                FlightKind::Cone(_) => Record::CONE,
                FlightKind::Barrier(_) => Record::BARRIER,
            };
            let record = Record { flags: motion, ..Record::default() };
            let design = Design::new(Link::new(FormId(1)), &record, &f4_forms::Forms::default());
            let charge = (flight.explosion != FormId(0)).then(|| Charge {
                explosion: Link::new(flight.explosion),
                is_chain: false,
                throws: false,
                hurts: false,
            });
            let known = Everything { keys };
            let mut ours = Projectile::load(&theirs, Stance::default(), design, charge, &known);
            assert!(ours.state.contains(State::WAITS_FOR_MODEL));
            ours.state -= State::WAITS_FOR_MODEL;
            theirs.0.flags |= HAS_APPEARED;
            for impact in &mut theirs.0.impacts {
                // These come from the model, and the hit counts anew.
                (impact.body_count, impact.body, impact.is_processed) = (0, 0, false);
            }
            // Rotations go through a matrix in the original too, which costs a last bit now and then.
            let (mut flight, kind) = ours.saved(&known);
            let case = format!("{id:?} in {}", path.display());
            assert_near("rotation", &flight.offset.rotation, &theirs.0.offset.rotation, 1e-6, &case);
            flight.offset.rotation = theirs.0.offset.rotation;
            assert_eq!((flight, kind), theirs, "{case}");
        }
    }
    println!("{kinds:?}");
    assert!(!kinds.is_empty(), "nothing flew in any save");
}
