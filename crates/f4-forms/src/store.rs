//! All forms of the running game.

pub mod extra;

use std::collections::HashMap;

use f4_core::name::Name;
use f4_formats::{
    Result,
    plugin::{self, Fields, GroupKind, Item, Items, Record, Tag},
};

use crate::{
    Form, FormId, FormType, Link,
    acoustics::{AcousticSpace, EffectChain, Reverb, SoundSnapshot},
    activator::{Activator, Flora, Furniture, TalkingActivator, Terminal},
    actor_value::ActorValue,
    answer::Answer,
    body::BodyParts,
    camera::{CameraPath, CameraShot, Zoom},
    cell::Cell,
    class::Class,
    color::ColorForm,
    combat::{CombatStyle, DamageType, EquipSlot},
    component::Component,
    dialogue::{DialogueBranch, Topic},
    effect::{AddonNode, ArtObject, Debris, Precipitation, ReferenceEffect, Spline},
    equipment::{AimModel, Ammo, Armor, ArmorModel, Weapon},
    explosion::{Explosion, Hazard},
    faction::Faction,
    footstep::{Footstep, FootstepSet},
    furnishing::{AnimationObject, Container, Door, IdleMarker, MovableStatic, PackIn, Static, StaticCollection},
    global::Global,
    head::HeadPart,
    idle::Idle,
    image::{ImageModifier, ImageSpace},
    impact::{Impact, ImpactSet},
    item::{Book, Holotape, Key, MiscItem},
    keyword::{Action, AttractionRule, Keyword, LocationRefType},
    landscape::{Grass, GroundTexture, Tree},
    leveled::{LeveledCharacter, LeveledItem, LeveledSpell},
    light::{GodRays, LensFlare, Light, LightingTemplate},
    list::{DefaultObject, DefaultObjects, FormList, Outfit, ReferenceGroup},
    load_order::Plugin,
    magic::{Enchantment, Ingestible, Ingredient, MagicEffect, Spell},
    material::{CoverMaterial, MaterialSwap, TextureSet},
    message::{LoadingScreen, Message},
    movement::MovementType,
    music::{MusicTrack, MusicType},
    navigation::NavigationMap,
    package::Package,
    part::{NamingRules, Part, Recipe},
    perk::Perk,
    person::Person,
    physics::{CollisionLayer, MaterialType},
    projectile::Projectile,
    quest::Quest,
    race::Race,
    record::{Field, Origin, Texts},
    region::Region,
    relationship::{Association, Relationship},
    scene::Scene,
    setting::{self, GameSettings},
    shader::EffectShader,
    sky::Climate,
    sound::{PlacedSound, Sound, SoundCategory, SoundMapping, SoundOutput, SoundTags},
    story::{StoryBranch, StoryEvent, StoryQuests},
    transform::Transform,
    voice::VoiceType,
    water::Water,
    weather::Weather,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};

/// The flag of a record that only changes a part of a form.
const PARTIAL: u32 = 0x4000;

/// All forms of one type, in the order in which plugins added them.
#[derive(Clone, Debug)]
pub struct Table<T> {
    forms: Vec<Form<T>>,
    places: HashMap<FormId, usize>,
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Self { forms: Vec::new(), places: HashMap::new() }
    }
}

impl<T> Table<T> {
    /// The form with this number.
    pub fn get(&self, id: FormId) -> Option<&Form<T>> {
        self.places.get(&id).and_then(|&place| self.forms.get(place))
    }

    pub(crate) fn get_mut(&mut self, id: FormId) -> Option<&mut Form<T>> {
        self.places.get(&id).map(|&place| &mut self.forms[place])
    }

    /// All forms.
    pub fn iter(&self) -> std::slice::Iter<'_, Form<T>> {
        self.forms.iter()
    }

    /// How many forms there are.
    pub fn len(&self) -> usize {
        self.forms.len()
    }

    /// Whether there are no forms.
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    /// Changes each form.
    pub(crate) fn change(&mut self, change: impl FnMut(&mut Form<T>)) {
        self.forms.iter_mut().for_each(change);
    }

    /// Adds a form. If there is one with its number, it takes the other's place.
    fn add(&mut self, form: Form<T>) {
        let place = *self.places.entry(form.id).or_insert(self.forms.len());
        match self.forms.get_mut(place) {
            // What a plugin takes out of the game stays as it was for those that still use it.
            Some(old) if form.is_deleted() => old.flags = form.flags,
            Some(old) => *old = form,
            None => self.forms.push(form),
        }
    }
}

impl<'a, T> IntoIterator for &'a Table<T> {
    type Item = &'a Form<T>;
    type IntoIter = std::slice::Iter<'a, Form<T>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Something in a plugin that the game ignores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The type of the record.
    pub record: Tag,
    /// The form.
    pub id: FormId,
    /// What is wrong.
    pub kind: ProblemKind,
}

/// What is wrong with a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// Nothing knows this field, or it is longer than it should be.
    Unread(Tag),
    /// There is a form of another type with the same number.
    OtherType(Tag),
    /// It changes a part of a form that does not exist, or has no parts.
    NoWhole,
}

/// A type of form that [`Forms`] has a table of.
pub trait Stored: FormType {
    /// The table of this type.
    fn table(forms: &Forms) -> &Table<Self>;
}

macro_rules! forms {
    ($($(#[$doc:meta])* $table:ident: $type:ty;)*) => {
        /// All forms of the running game.
        #[derive(Debug)]
        pub struct Forms {
            $($(#[$doc])* pub $table: Table<$type>,)*
            /// The settings that plugins change.
            pub settings: GameSettings,
            /// The locations of squares of land in worlds, by their places as x and y. If records say something else
            /// about one, the last record counts, whichever location it is about.
            pub squares: HashMap<(Link<World>, [i16; 2]), Link<WorldLocation>>,
            /// What the game ignores in the plugins.
            pub problems: Vec<Problem>,
            types: HashMap<FormId, Tag>,
            names: HashMap<Name, FormId>,
        }

        impl Default for Forms {
            /// Has the forms that the game itself defines.
            fn default() -> Self {
                let mut forms = Self {
                    $($table: Table::default(),)*
                    settings: GameSettings::default(),
                    squares: HashMap::new(),
                    problems: Vec::new(),
                    types: HashMap::new(),
                    names: HashMap::new(),
                };
                for form in ActorValue::built_in() {
                    forms.types.insert(form.id, ActorValue::TAG);
                    forms.names.extend(form.name.map(|name| (name, form.id)));
                    forms.actor_values.add(form);
                }
                forms
            }
        }

        impl Forms {
            /// Whether there is a table for this type of record.
            pub fn has_type(tag: Tag) -> bool {
                tag == setting::TAG $(|| tag == <$type>::TAG)*
            }

            /// Lets all forms look for those that they link to. The game does that once, when it has read all plugins.
            pub fn finish(&mut self) {
                $(
                    // Forms of other types are asked meanwhile.
                    let mut changed = std::mem::take(&mut self.$table.forms);
                    for form in &mut changed {
                        form.link(self);
                    }
                    self.$table.forms = changed;
                )*
                self.link_own_types();
            }

            fn read_record(&mut self, record: &Record<'_>, origin: Origin<'_>) -> Result<()> {
                match record.tag {
                    setting::TAG => self.read_setting(record, origin),
                    $(<$type>::TAG => {
                        if let Some(form) = self.read_form(record, origin)? {
                            self.$table.add(form);
                        }
                        Ok(())
                    })*
                    _ => Ok(()),
                }
            }
        }

        $(impl Stored for $type {
            fn table(forms: &Forms) -> &Table<Self> {
                &forms.$table
            }
        })*
    };
}
forms! {
    /// What people do with an object.
    actions: Action;
    /// What actors have a number for.
    actor_values: ActorValue;
    /// What models can have attached to them.
    addon_nodes: AddonNode;
    /// Models for effects.
    art_objects: ArtObject;
    /// What people can be to each other.
    associations: Association;
    /// How people are drawn to objects.
    attraction_rules: AttractionRule;
    /// Movements of the camera for occasions.
    camera_paths: CameraPath;
    /// Single movements of the camera.
    camera_shots: CameraShot;
    /// What actors are good at.
    classes: Class;
    /// What objects collide with.
    collision_layers: CollisionLayer;
    /// Colors that players choose.
    colors: ColorForm;
    /// What things are made of.
    components: Component;
    /// Kinds of damage.
    damage_types: DamageType;
    /// Pieces of what breaks.
    debris: Debris;
    /// Light and textures on what an effect is on.
    effect_shaders: EffectShader;
    /// Where actors hold things.
    equip_slots: EquipSlot;
    /// Explosions.
    explosions: Explosion;
    /// Groups of actors.
    factions: Faction;
    /// Numbers that scripts and conditions share.
    globals: Global;
    /// Beams of light in dusty air.
    god_rays: GodRays;
    /// Places that hurt.
    hazards: Hazard;
    /// Changes of the whole picture for a time.
    image_modifiers: ImageModifier;
    /// How bright and colorful the picture of places is.
    image_spaces: ImageSpace;
    /// What happens where something hits, for each kind of surface.
    impact_sets: ImpactSet;
    /// What happens where something hits one kind of surface.
    impacts: Impact;
    /// Labels.
    keywords: Keyword;
    /// Reflections in the lens of the camera.
    lens_flares: LensFlare;
    /// Light and fog that rooms share.
    lighting_templates: LightingTemplate;
    /// Lists of forms.
    lists: FormList;
    /// What objects and people are for places.
    location_ref_types: LocationRefType;
    /// Materials that take the places of others.
    material_swaps: MaterialSwap;
    /// What surfaces are made of.
    material_types: MaterialType;
    /// How fast actors move.
    movement_types: MovementType;
    /// What people wear.
    outfits: Outfit;
    /// What falls from the sky.
    precipitation: Precipitation;
    /// What flies from weapons.
    projectiles: Projectile;
    /// What can be shown on objects.
    reference_effects: ReferenceEffect;
    /// What people are to each other.
    relationships: Relationship;
    /// Items without a use of their own.
    misc_items: MiscItem;
    /// Keys.
    keys: Key;
    /// What can be read.
    books: Book;
    /// Holotapes.
    holotapes: Holotape;
    /// Doors.
    doors: Door;
    /// What has items in it.
    containers: Container;
    /// What physics can move.
    movable_statics: MovableStatic;
    /// Effects of magic.
    magic_effects: MagicEffect;
    /// What people cast, or what works on them all the time.
    spells: Spell;
    /// The magic of objects.
    enchantments: Enchantment;
    /// Items of which some are taken.
    leveled_items: LeveledItem;
    /// People or creatures of which one appears.
    leveled_characters: LeveledCharacter;
    /// Spells of which some are taken.
    leveled_spells: LeveledSpell;
    /// People, and everything else that can walk and fight.
    people: Person;
    /// Races of people, and kinds of creatures.
    races: Race;
    /// What people are good at.
    perks: Perk;
    /// Food, drinks and drugs.
    ingestibles: Ingestible;
    /// What drugs and poisons are made of.
    ingredients: Ingredient;
    /// Parts of weapons, armor and furniture.
    parts: Part;
    /// Rules for the names of what is made of parts.
    naming_rules: NamingRules;
    /// How things are made.
    recipes: Recipe;
    /// Bullets, cells and the like.
    ammo: Ammo;
    /// Weapons.
    weapons: Weapon;
    /// What people wear.
    armor: Armor;
    /// What armor looks like on bodies.
    armor_models: ArmorModel;
    /// What can be used.
    activators: Activator;
    /// Plants and what else something can be taken from.
    flora: Flora;
    /// What people sit, lie, lean or work at.
    furniture: Furniture;
    /// Computer terminals.
    terminals: Terminal;
    /// What stays where it is.
    statics: Static;
    /// Sounds with a volume of their own.
    sound_categories: SoundCategory;
    /// Sounds in the world.
    placed_sounds: PlacedSound;
    /// Sounds of weapons by labels.
    sound_mappings: SoundMapping;
    /// Sounds for what animations say.
    sound_tags: SoundTags;
    /// What feet do to the ground.
    footsteps: Footstep;
    /// The footsteps of people and creatures.
    footstep_sets: FootstepSet;
    /// Parts of conversations.
    dialogue_branches: DialogueBranch;
    /// Areas with enemies.
    encounter_zones: EncounterZone;
    /// How the view changes when somebody aims.
    zooms: Zoom;
    /// What people hold only during an animation.
    animation_objects: AnimationObject;
    /// Forms that the game's own code needs.
    default_objects: DefaultObject;
    /// How precisely one shoots.
    aim_models: AimModel;
    /// Wires and the like.
    splines: Spline;
    /// How loud sounds are in situations.
    sound_snapshots: SoundSnapshot;
    /// Echoes.
    reverbs: Reverb;
    /// How places sound.
    acoustic_spaces: AcousticSpace;
    /// Changes to sounds.
    effect_chains: EffectChain;
    /// Weathers and times of day of worlds.
    climates: Climate;
    /// What the ground is made of.
    ground_textures: GroundTexture;
    /// Plants that are there many times.
    grasses: Grass;
    /// Trees that the wind moves.
    trees: Tree;
    /// Groups of references.
    reference_groups: ReferenceGroup;
    /// What covers objects, such as snow.
    cover_materials: CoverMaterial;
    /// Places where people do something now and then.
    idle_markers: IdleMarker;
    /// What heads are made of.
    head_parts: HeadPart;
    /// What the game tells players.
    messages: Message;
    /// What gives light.
    lights: Light;
    /// Objects that are drawn as one.
    static_collections: StaticCollection;
    /// Objects that editors put into cells together.
    pack_ins: PackIn;
    /// What is shown while the game loads.
    loading_screens: LoadingScreen;
    /// How people fight.
    combat_styles: CombatStyle;
    /// Music for places and situations.
    music_types: MusicType;
    /// What music is made of.
    music_tracks: MusicTrack;
    /// Things that speak.
    talking_activators: TalkingActivator;
    /// Nodes with other nodes, which decide which quests begin.
    story_branches: StoryBranch;
    /// The nodes for events.
    story_events: StoryEvent;
    /// Nodes with quests that can begin.
    story_quests: StoryQuests;
    /// Animations.
    idles: Idle;
    /// Kinds of water.
    waters: Water;
    /// The parts of bodies.
    body_parts: BodyParts;
    /// The forms that the game's own code needs, in one record.
    default_object_lists: DefaultObjects;
    /// Kinds of weather.
    weathers: Weather;
    /// Parts of worlds with their own weather and sounds.
    regions: Region;
    /// Parts of the world such as towns and houses.
    locations: WorldLocation;
    /// Worlds.
    worlds: World;
    /// What there is to know about all meshes to walk on, in one form.
    navigation_maps: NavigationMap;
    /// Rooms and squares of land.
    cells: Cell;
    /// What people can talk about.
    topics: Topic;
    /// Stories.
    quests: Quest;
    /// What people do.
    packages: Package;
    /// What people say about topics.
    answers: Answer;
    /// What people do and say together.
    scenes: Scene;
    /// How sounds get to the loudspeakers.
    sound_outputs: SoundOutput;
    /// What can be heard.
    sounds: Sound;
    /// Textures that go together.
    texture_sets: TextureSet;
    /// How menus show objects.
    transforms: Transform;
    /// Voices of actors.
    voices: VoiceType;
}

/// What the records of a group belong to.
#[derive(Clone, Copy)]
enum Owner {
    None,
    Topic(FormId),
    World(FormId),
}

impl Forms {
    /// Adds the forms of a plugin, and replaces those of earlier ones that it changes.
    ///
    /// Plugins must be loaded in [their order](crate::load_order::LoadOrder::plugins).
    ///
    /// # Errors
    ///
    /// If a record of the plugin is broken.
    pub fn load(&mut self, plugin: &Plugin, data: &[u8], texts: Option<&Texts>) -> Result<()> {
        let (_, items) = plugin::read(data)?;
        self.read_items(items, Origin { plugin, texts }, Owner::None)
    }

    /// Reads all records, which belong to this owner.
    fn read_items(&mut self, items: Items<'_>, origin: Origin<'_>, owner: Owner) -> Result<()> {
        for item in items {
            match item? {
                Item::Record(record) if record.flags & Record::IGNORED != 0 => {}
                Item::Record(record) if record.tag == Answer::TAG => {
                    let id = origin.plugin.form_id(record.id);
                    let old_topic = self.answers.get(id).and_then(|old| old.data.topic);
                    self.read_record(&record, origin)?;
                    if let Owner::Topic(topic) = owner {
                        self.place_answer(id, old_topic, topic);
                    }
                }
                Item::Record(record) if record.tag == WorldLocation::TAG => {
                    let id = origin.plugin.form_id(record.id);
                    let known = self.locations.get(id).map_or(0, |old| old.data.cells.len());
                    self.read_record(&record, origin)?;
                    self.place_location(id, known);
                }
                Item::Record(record) => {
                    self.read_record(&record, origin)?;
                    if let Owner::World(world) = owner
                        && record.tag == Cell::TAG
                    {
                        self.place_cell(origin.plugin.form_id(record.id), world);
                    }
                }
                Item::Group(group) => {
                    // Those of quests have their dialogue as well.
                    let has_forms = |tag| Self::has_type(tag) || tag == Tag(*b"QUST");
                    if !matches!(group.kind, GroupKind::Type(tag) if !has_forms(tag)) {
                        let owner = match group.kind {
                            GroupKind::Topic(id) => Owner::Topic(origin.plugin.form_id(id)),
                            GroupKind::World(id) => Owner::World(origin.plugin.form_id(id)),
                            GroupKind::ExteriorBlock { .. } | GroupKind::ExteriorSubBlock { .. } => owner,
                            _ => Owner::None,
                        };
                        self.read_items(group.items, origin, owner)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Puts an answer that was just read where it belongs in its topic, and takes it out of the one that it was in.
    fn place_answer(&mut self, id: FormId, old_topic: Option<Link<Topic>>, topic: FormId) {
        let Some(answer) = self.answers.get_mut(id).filter(|answer| !answer.is_deleted()) else { return };
        answer.data.topic = topic.link();
        let place = answer.data.place;
        if let Some(old) = old_topic.and_then(|old| self.topics.get_mut(old.id)) {
            old.data.answers.retain(|other| other.id != id);
        }
        if let Some(topic) = self.topics.get_mut(topic) {
            topic.data.place(Link::new(id), place);
        }
    }

    /// Gives a location that was just read the squares of land that its record says, which are behind the `known` ones.
    fn place_location(&mut self, id: FormId, known: usize) {
        let Some(location) = self.locations.get(id) else { return };
        for change in location.data.cells.iter().skip(known) {
            let Some(world) = change.world.map(|world| Link::new(world.id)) else { continue };
            for &square in &change.cells {
                if change.do_belong {
                    self.squares.insert((world, square), Link::new(id));
                } else {
                    self.squares.remove(&(world, square));
                }
            }
        }
    }

    /// Puts a cell that was just read where it belongs in its world.
    ///
    /// The first cell stays if another has the same place.
    fn place_cell(&mut self, id: FormId, world: FormId) {
        let Some(cell) = self.cells.get_mut(id).filter(|cell| !cell.is_deleted()) else { return };
        cell.data.world = world.link();
        let is_persistent = cell.flags & Cell::IS_PERSISTENT != 0;
        let (Some(position), Some(world)) = (cell.data.position(), self.worlds.get_mut(world)) else { return };
        if is_persistent {
            world.data.persistent_cell.get_or_insert(Link::new(id));
        } else {
            // The original only keeps so much of the numbers.
            world.data.cells.entry(position.map(|number| number as i16)).or_insert(Link::new(id));
        }
    }

    fn read_setting(&mut self, record: &Record<'_>, origin: Origin<'_>) -> Result<()> {
        let data = record.data()?;
        let mut fields = Fields::new(&data);
        // The name must be the first field.
        let Some(name) = fields.next().transpose()?.filter(|field| field.tag == Tag(*b"EDID")) else { return Ok(()) };
        let name = Name::new(&Field::new(name.tag, name.data, record.version, origin).text());
        if let Some(field) = fields.next().transpose()? {
            self.settings.read(name, &mut Field::new(field.tag, field.data, record.version, origin));
        }
        Ok(())
    }

    fn read_form<T: Stored>(&mut self, record: &Record<'_>, origin: Origin<'_>) -> Result<Option<Form<T>>> {
        let id = origin.plugin.form_id(record.id);
        let problem = |kind| Problem { record: record.tag, id, kind };
        let old = self.types.get(&id);
        let is_part = record.flags & PARTIAL != 0;
        if is_part && old.is_none() {
            self.problems.push(problem(ProblemKind::NoWhole));
            return Ok(None);
        }
        if let Some(&old) = old.filter(|&&old| old != T::TAG) {
            self.problems.push(problem(ProblemKind::OtherType(old)));
            return Ok(None);
        }

        let old = T::table(self).get(id);
        let result = if is_part {
            old.and_then(|old| old.read_part(record, origin))
        } else {
            Some(Form::read(record, origin, old))
        };
        let Some(result) = result else {
            self.problems.push(problem(ProblemKind::NoWhole));
            return Ok(None);
        };
        let (form, unread) = result?;
        self.problems.extend(unread.into_iter().map(|tag| problem(ProblemKind::Unread(tag))));
        self.types.insert(id, T::TAG);
        if let Some(name) = form.name {
            self.names.insert(name, id);
        }
        Ok(Some(form))
    }

    /// The form that a link means, if it exists and has the right type.
    pub fn get<T: Stored>(&self, link: Link<T>) -> Option<&Form<T>> {
        T::table(self).get(link.id)
    }

    /// The type of the form with this number.
    pub fn type_of(&self, id: FormId) -> Option<Tag> {
        self.types.get(&id).copied()
    }

    /// The number of the form with this name.
    pub fn named(&self, name: Name) -> Option<FormId> {
        self.names.get(&name).copied()
    }

    /// The name of a form, if it has one. This looks through all names, so it is for somebody who reads the answer.
    pub fn name_of(&self, id: FormId) -> Option<Name> {
        // A plugin can give a form another name, and then it has both.
        let names = self.names.iter().filter(|&(_, &named)| named == id).map(|(&name, _)| name);
        names.min_by(|one, other| one.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use std::{slice, time::SystemTime};

    use f4_core::settings::settings;
    use f4_formats::plugin::Header;

    use super::*;
    use crate::load_order::{Found, LoadOrder};

    settings! {
        struct Group {
            on: bool = Game("bOn", true),
            count: i32 = Game("iCount", 1),
            size: f32 = Game("fSize", 1.0),
            other: f32 = Game("fOther", 7.0),
        }
    }

    /// A record of a plugin.
    fn record(tag: &str, id: u32, flags: u32, fields: &[(&str, &[u8])]) -> Vec<u8> {
        let mut data = Vec::new();
        for (tag, contents) in fields {
            data.extend(tag.as_bytes());
            data.extend((contents.len() as u16).to_le_bytes());
            data.extend(*contents);
        }
        let head = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
        [tag.as_bytes(), head.as_flattened(), &data].concat()
    }

    /// The forms of `first.esm` and of `second.esm`, which builds on it.
    fn load(first: &[Vec<u8>], second: &[Vec<u8>]) -> Forms {
        let found = |name: &str, masters: &[&str]| Found {
            name: name.into(),
            written: SystemTime::UNIX_EPOCH,
            header: Header {
                version: 1.0,
                masters: masters.iter().map(|&name| name.to_owned()).collect(),
                ..Header::default()
            },
        };
        let found = vec![found("second.esm", &["first.esm"]), found("first.esm", &[])];
        let order = LoadOrder::new(found, &[], "*second.esm\n*first.esm").unwrap();
        let mut forms = Forms::default();
        for (plugin, records) in order.plugins().iter().zip([first, second]) {
            let header = record("TES4", 0, 0, &[("HEDR", &[0; 12])]);
            forms.load(plugin, &[header, records.concat()].concat(), None).unwrap();
        }
        forms
    }

    #[test]
    fn later_plugins_replace_forms() {
        let list = |id, items: &[u32]| {
            let items: Vec<_> = items.iter().map(|item| item.to_le_bytes()).collect();
            let items: Vec<_> = items.iter().map(|item| ("LNAM", &item[..])).collect();
            record("FLST", id, 0, &[&[("EDID", &b"list\0"[..])], &items[..]].concat())
        };
        let first = [list(0x800, &[0x801, 0x14, 0]), list(0x801, &[]), list(0x802, &[0x801])];
        let second = [
            list(0x0100_0800, &[0x0000_0801, 0x0100_0800]),
            list(0x800, &[0x0100_0800]),
            record("FLST", 0x802, Form::<FormList>::DELETED, &[]),
        ];
        let forms = load(&first, &second);
        let ids = |table: &Table<FormList>| table.iter().map(|form| form.id.0).collect::<Vec<_>>();
        assert_eq!(ids(&forms.lists), [0x800, 0x801, 0x802, 0x0100_0800]);
        let items = |id| forms.lists.get(FormId(id)).unwrap().data.forms.iter().map(|form| form.map(|form| form.id.0));
        assert_eq!(items(0x800).collect::<Vec<_>>(), [Some(0x0100_0800)]);
        assert_eq!(items(0x0100_0800).collect::<Vec<_>>(), [Some(0x801), Some(0x0100_0800)]);
        assert_eq!(items(0x802).collect::<Vec<_>>(), [Some(0x801)]);
        assert!(forms.lists.get(FormId(0x802)).unwrap().is_deleted());
        assert_eq!(forms.named(Name::new("LIST")), Some(FormId(0x800)));
        assert_eq!(forms.type_of(FormId(0x801)), Some(FormList::TAG));
        assert_eq!(forms.problems, []);

        let forms = load(&first[..1], &[]);
        let items = &forms.lists.get(FormId(0x800)).unwrap().data.forms;
        assert_eq!(
            items.iter().map(|form| form.map(|form| form.id.0)).collect::<Vec<_>>(),
            [Some(0x801), Some(0x14), None]
        );
    }

    #[test]
    fn squares_of_land_belong_to_the_last_location_that_says_so() {
        const WORLD: u32 = 0x900;
        /// Two squares in the east, as north and east.
        const SQUARES: [u32; 2] = [1 << 16, 1 << 16 | 1];
        let change = |tag, id, flags, squares: &[u32]| {
            let numbers: Vec<_> = [WORLD].iter().chain(squares).flat_map(|number| number.to_le_bytes()).collect();
            record("LCTN", id, flags, &[(tag, &numbers)])
        };
        let squares = |second: &[Vec<u8>]| {
            let first = [change("LCEC", 0x801, 0, &SQUARES), change("LCEC", 0x802, 0, &[])];
            let forms = load(&first, second);
            SQUARES.map(|square| {
                let square = [(square >> 16) as i16, square as i16];
                forms.squares.get(&(Link::new(FormId(WORLD)), square)).map(|location| location.id.0)
            })
        };
        assert_eq!(squares(&[]), [Some(0x801); 2]);
        // A new location takes both, and then the older one says that one of them is its own no more.
        let taken = change("ACEC", 0x0100_0803, 0, &SQUARES);
        let given_back = change("RCEC", 0x801, PARTIAL, &SQUARES[..1]);
        assert_eq!(squares(&[taken.clone(), given_back.clone()]), [None, Some(0x0100_0803)]);
        assert_eq!(squares(&[given_back, taken]), [Some(0x0100_0803); 2]);
    }

    #[test]
    fn worlds_keep_their_cells() {
        const CELLS_OF_WORLD: u32 = 1;
        let cell = |id, flags, position: [i32; 2]| {
            let position = [position[0], position[1], 0].map(i32::to_le_bytes);
            record("CELL", id, flags, &[("DATA", &[0; 2]), ("XCLC", position.as_flattened())])
        };
        let cells = [
            cell(0x801, 0, [-3, 0x1_0002]),
            cell(0x802, Cell::IS_PERSISTENT, [0, 0]),
            cell(0x803, 0, [-3, 2]),
            cell(0x804, 0, [0, 0]),
        ]
        .concat();
        let head = [cells.len() as u32 + 24, 0x800, CELLS_OF_WORLD, 0, 0].map(u32::to_le_bytes);
        let group = [b"GRUP", head.as_flattened(), &cells].concat();
        let world = record("WRLD", 0x800, 0, &[]);
        // The second plugin changes the world and none of its cells.
        for second in [&[][..], slice::from_ref(&world)] {
            let forms = load(&[world.clone(), group.clone()], second);
            let world = &forms.worlds.get(FormId(0x800)).unwrap().data;
            let cells: Vec<_> = world.cells.iter().map(|(&position, cell)| (position, cell.id.0)).collect();
            assert_eq!(cells, [([-3, 2], 0x801), ([0, 0], 0x804)]);
            assert_eq!(world.persistent_cell.map(|cell| cell.id.0), Some(0x802));
            assert!(forms.cells.iter().all(|cell| cell.data.world.map(|world| world.id.0) == Some(0x800)));
        }
    }

    #[test]
    fn problems_are_kept() {
        let first = [
            record("GLOB", 0x800, 0, &[("FLTV", &[0, 0, 0x80, 0x3f, 9]), ("ABCD", &[])]),
            record("KYWD", 0x800, 0, &[]),
            record("GLOB", 0x900, PARTIAL, &[]),
            record("GLOB", 0x901, 0, &[("FLTV", &[1])]),
        ];
        let forms = load(&first, &[]);
        assert_eq!(forms.globals.iter().map(|form| form.data.value).collect::<Vec<_>>(), [1.0, 0.0]);
        assert!(forms.keywords.is_empty());
        let kinds: Vec<_> = forms.problems.iter().map(|problem| (problem.id.0, problem.kind)).collect();
        let expected = [
            (0x800, ProblemKind::Unread(Tag(*b"FLTV"))),
            (0x800, ProblemKind::Unread(Tag(*b"ABCD"))),
            (0x800, ProblemKind::OtherType(Global::TAG)),
            (0x900, ProblemKind::NoWhole),
            (0x901, ProblemKind::Unread(Tag(*b"FLTV"))),
        ];
        assert_eq!(kinds, expected);
    }

    #[test]
    fn settings_change() {
        let setting = |name: &str, value: &[u8]| {
            record("GMST", 0x800, 0, &[("EDID", format!("{name}\0").as_bytes()), ("DATA", value)])
        };
        let first = [
            setting("BON", &[0, 1, 0, 0]),
            setting("iCount", &[0xff; 4]),
            setting("fSize", &2.0_f32.to_le_bytes()),
            setting("sText", b"text\0"),
        ];
        let forms = load(&first, &[setting("fSize", &3.0_f32.to_le_bytes())]);
        let group: Group = forms.settings.group();
        assert_eq!((group.on, group.count, group.size, group.other), (false, -1, 3.0, 7.0));
        assert_eq!(forms.settings.text(Name::new("stext")), Some("text"));
        assert_eq!(forms.settings.len(), 4);
    }
}
