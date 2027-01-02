//! What the owner's plugins have for V.A.T.S., as the port and the game read it.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    sync::OnceLock,
};

use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    actor_value::ActorValue,
    body::BodyParts,
    camera::{CameraPath, CameraShot, Zoom},
    equipment::{AimModel, Weapon},
    load_order::{Found, LoadOrder, Plugin},
    projectile::Projectile,
};
use f4_oracle::{data, game::Game, records::GameForm, shading::Memory};

use super::kept;

/// The types of records that matter here.
const READ: [Tag; 8] = [
    ActorValue::TAG,
    Projectile::TAG,
    Weapon::TAG,
    AimModel::TAG,
    Zoom::TAG,
    BodyParts::TAG,
    CameraPath::TAG,
    CameraShot::TAG,
];

/// A record with its fields.
struct Raw {
    tag: Tag,
    version: u16,
    data: Vec<u8>,
}

/// All forms of the plugins, and the same as records.
pub struct Owned {
    pub forms: Forms,
    records: HashMap<FormId, Raw>,
    /// The shots of paths that have one of them twice.
    pub in_circles: HashSet<FormId>,
}

/// The forms. The first time takes a moment.
pub fn owned() -> &'static Owned {
    static OWNED: OnceLock<Owned> = OnceLock::new();
    OWNED.get_or_init(Owned::load)
}

/// Gives the parts of bodies names that need no other file: three letters that stand for the number of the text. Without
/// them, all parts would have the same name. Two numbers in a row have the same letters, as both halves of a limb can have
/// the same name.
fn name_parts(file: &mut [u8]) {
    const HEAD: &[u8] = b"BPTN\x04\0";
    for place in 0..file.len() - HEAD.len() - 4 {
        if file[place..].starts_with(HEAD) {
            let text = &mut file[place + HEAD.len()..][..4];
            let number = u32::from_le_bytes(text.try_into().unwrap()) >> 1;
            let letter = |shift: u32| b'0' + (number >> shift & 63) as u8;
            text.copy_from_slice(&[letter(0), letter(6), letter(12), 0]);
        }
    }
}

/// A plugin without the groups that nobody needs here.
fn only_needed(file: &[u8]) -> Vec<u8> {
    let number = |place: usize| u32::from_le_bytes(file[place..place + 4].try_into().unwrap()) as usize;
    let mut place = 24 + number(4);
    let mut result = file[..place].to_vec();
    while place < file.len() {
        let end = place + number(place + 4);
        if READ.iter().any(|tag| tag.0 == file[place + 8..place + 12]) {
            result.extend(&file[place..end]);
        }
        place = end;
    }
    result
}

fn find_records(items: Items<'_>, plugin: &Plugin, records: &mut HashMap<FormId, Raw>) {
    /// Texts are in other files, scripts need a machine, and templates need parts.
    const LEFT_OUT: [&[u8; 4]; 8] = [b"VMAD", b"FULL", b"DESC", b"OBTE", b"OBTF", b"OBTS", b"STOP", b"ONAM"];
    for item in items {
        match item.unwrap() {
            Item::Group(group) => find_records(group.items, plugin, records),
            Item::Record(record) => {
                let data = record.data().unwrap();
                let fields = Fields::new(&data).map(Result::unwrap);
                let fields = fields.filter(|field| !LEFT_OUT.contains(&&field.tag.0));
                let data = fields.flat_map(|field| {
                    [&field.tag.0[..], &(field.data.len() as u16).to_le_bytes(), field.data].concat()
                });
                let raw = Raw { tag: record.tag, version: record.version, data: data.collect() };
                records.insert(plugin.form_id(record.id), raw);
            }
        }
    }
}

impl Owned {
    fn load() -> Self {
        let mut contents = BTreeMap::new();
        let found = data::files("esm").into_iter().map(|path| {
            let mut data = only_needed(&fs::read(&path).unwrap());
            name_parts(&mut data);
            let (mut header, _) = plugin::read(&data).unwrap();
            header.localized = false;
            let written = path.metadata().unwrap().modified().unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            contents.insert(name.clone(), data);
            Found { name, written, header }
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        let (mut forms, mut records) = (Forms::default(), HashMap::new());
        for plugin in order.plugins() {
            let data = &contents[&plugin.name];
            forms.load(plugin, data, None).unwrap();
            find_records(plugin::read(data).unwrap().1, plugin, &mut records);
        }
        let paths = forms.camera_paths.iter().map(|path| &path.data.shots);
        let is_circle = |shots: &&Vec<Link<CameraShot>>| (1..shots.len()).any(|end| shots[..end].contains(&shots[end]));
        let in_circles = paths.filter(is_circle).flatten().map(|shot| shot.id).collect();
        Self { forms, records, in_circles }
    }

    /// Lets the game read a form, without links to others.
    pub fn read(&self, game: &Game, id: FormId) -> GameForm {
        let Raw { tag, version, data } = &self.records[&id];
        game.load_form(*tag, *version, data)
    }
}

/// A weapon of the game with what one aims with.
pub struct GameWeapon {
    /// The form.
    pub form: usize,
    /// The numbers of this one weapon, if it is not like all others. They are the same as those in the form, which has
    /// them from [`GameWeapon::INSTANCE`] on.
    pub instance: &'static mut Memory,
}

impl GameWeapon {
    /// Where a form has the numbers that a single weapon can have on its own.
    pub const INSTANCE: usize = 0x198;

    pub fn read(game: &Game, form: &Form<Weapon>) -> Self {
        /// Where a form has its aim model and its zoom, and factors that are put right after loading.
        const AIM: usize = 0x220;
        const ZOOM: usize = 0x228;
        const LEAST_ONE: [usize; 3] = [0x260, 0x264, 0x268];
        const DELAY: usize = 0x258;
        const SIZE: usize = 0x140;

        let owned = owned();
        let weapon = owned.read(game, form.id).address;
        let address = |id: Option<FormId>| {
            id.filter(|id| owned.records.contains_key(id)).map_or(0, |id| owned.read(game, id).address)
        };
        let instance = kept();
        // SAFETY: the places are those of `TESObjectWEAP`, and the test alone has the form.
        unsafe {
            ((weapon + AIM) as *mut usize).write(address(form.data.aim.map(|aim| aim.id)));
            ((weapon + ZOOM) as *mut usize).write(address(form.data.zoom.map(|zoom| zoom.id)));
            for place in LEAST_ONE {
                let factor = (weapon + place) as *mut f32;
                if *factor <= 0.0 {
                    *factor = 1.0;
                }
            }
            let delay = (weapon + DELAY) as *mut f32;
            *delay = delay.read().max(0.0);
            let numbers = ((weapon + Self::INSTANCE) as *const [u8; SIZE]).read();
            instance.set(0, numbers);
        }
        Self { form: weapon, instance }
    }

    /// What the game passes around: the form, and the numbers of this one weapon if it has its own.
    pub fn object(&mut self, has_instance: bool) -> [usize; 2] {
        // Somebody else holds it too, so that the game does not free it.
        self.instance.set(8, 1000u32);
        [self.form, if has_instance { self.instance.address() } else { 0 }]
    }
}
