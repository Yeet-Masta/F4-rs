//! Our side of the made-up world. Each answer is looked up under the same key as in the stand-ins for the game.

use f4_ai::{
    conditions::{Question, Scope, Signature, Surroundings},
    packages::rules::kind::Kind,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, Link,
    actor_value::ActorValue,
    cell::Cell,
    condition::Condition,
    equipment::Armor,
    faction::Faction,
    global::Global,
    keyword::{Keyword, LocationRefType},
    magic::Delivery,
    package::Inputs,
    projectile::Projectile,
    quest::Quest,
    relationship::Association,
    scene::Scene,
    voice::VoiceType,
    weather::{Weather, WeatherNumbers},
    world,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_gameplay::conditions::{
    people::Player,
    world::{
        behavior::{Behavior, Ward},
        camera::Camera,
        commands::{ActionNote, Commands},
        function,
        game::Game,
        health::{Health, Hit},
        items::{Among, Items},
        locations::Places,
        motion::{Bump, Landing, Motion, Posture},
        objects::{MarkerOnMap, Objects, Opening, Pending},
        perks::{Perks, TemplateNow},
        positions::{Positions, Reach},
        quests::{AskedOfEvent, Quests},
        relations::{Infamy, Relations},
        scenes::{Persuasion, Rumor, Scenes},
        scripts::{Holder, ScriptOwner, Scripts},
        signature,
        time::{Clock, TimeSpan},
        vats::{ShotNow, VatsShots},
        weather::Sky,
        workshops::Workshops,
    },
};
use f4_script::Value;
use f4_world::{ActorKey, Reference, ReferenceKey, References, Scale, lock::Lock};
use glam::Vec3;

use super::{
    keys as key, kinds,
    scripts::{self, Owner, TEXTS},
    stage::{self, busy, signed, small},
};
use crate::conditions_people::{
    facts::{self, PLAYER, actor, below, bits, form, real, reference, whether},
    keys as people,
    world::World,
};

/// The made-up world as it is now, as our functions see it.
pub struct Place {
    /// The people of the other test, and what is known of them.
    pub people: World,
    references: References,
    /// If there is one, all forms are of this type.
    pub only_type: Option<Tag>,
}

impl Place {
    /// The world that the facts say now.
    pub fn new() -> Self {
        let people = World::new();
        let mut references = References::default();
        for number in facts::references() {
            let id = FormId(number);
            let mut thing = if facts::is_actor(number) { Reference::actor(id) } else { Reference::object(id) };
            thing.flags = bits(key::FLAGS, number, 0);
            thing.base = link(kinds::base_of(number));
            thing.cell = link(kinds::cell(number));
            thing.position = stage::vector(key::POSITION, number).into();
            thing.angle = stage::angles(number).into();
            thing.scale = Scale::from_hundredths(bits(key::SCALE, number, 0) as u16);
            let added = references.add(thing).unwrap();
            assert_eq!(Some(added), people.key(number), "both have the same keys");
            if stage::has_lock(number) {
                let lock = Lock {
                    level: 0,
                    key: link(form(key::LOCK_KEY, number, 0, kinds::KEY)),
                    flags: bits(key::LOCK_FLAGS, number, 0) as u8,
                    failed_tries: whether(key::IS_LOCK_BROKEN, number, 0).into(),
                };
                references.extra.locks.insert(added, lock);
            }
        }
        Self { people, references, only_type: None }
    }

    fn number(&self, key: impl Into<ReferenceKey>) -> u32 {
        self.references.get(key.into()).unwrap().id().0
    }

    fn whether(&self, key: usize, about: impl Into<ReferenceKey>) -> bool {
        whether(key, self.number(about), 0)
    }

    /// Something that is only true for who does something now.
    fn whether_busy(&self, key: usize, actor: ActorKey) -> bool {
        busy(self.number(actor)).is_some_and(|number| whether(key, number, 0))
    }

    fn has_bit(&self, key: usize, about: impl Into<ReferenceKey>, bit: u32) -> bool {
        bits(key, self.number(about), 0) >> bit & 1 != 0
    }

    fn owner_of(&self, holder: Holder) -> Owner {
        match holder {
            Holder::Reference(whose) => Owner::Form(self.number(whose)),
            Holder::Form(form) => Owner::Form(form.id.0),
            Holder::Alias(quest, alias) => Owner::Alias(quest.id.0, alias),
        }
    }
}

fn link<T>(number: u32) -> Option<Link<T>> {
    FormId(number).link()
}

/// The number of a text.
fn text(content: &str) -> u32 {
    TEXTS.iter().position(|text| *text == content).unwrap() as u32
}

/// The number of a link, or 0 for none.
fn or_none<T>(link: Option<Link<T>>) -> u32 {
    link.map_or(0, |link| link.id.0)
}

impl Surroundings for Place {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.people.reference(id)
    }

    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
        self.people.actor(reference)
    }

    fn linked(&self, whose: ReferenceKey, label: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        self.people.key(reference(key::LINK, self.number(whose), or_none(label)))
    }

    fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
        self.people.combat_target(actor)
    }

    fn killer(&self, dead: ActorKey) -> Option<ReferenceKey> {
        self.people.key(actor(key::KILLER, self.number(dead), 0))
    }

    fn command_target(&self) -> Option<ReferenceKey> {
        None
    }

    fn camera_subject(&self) -> Option<ReferenceKey> {
        None
    }

    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        self.people.key(reference(key::ALIAS, quest.id.0, alias))
    }

    fn event_member(&self, _: &Scope<'_>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn target_of_input(
        &self,
        _: &Inputs,
        _: u8,
        _: Option<ReferenceKey>,
        _: Option<Link<Quest>>,
    ) -> Option<ReferenceKey> {
        None
    }

    fn global(&self, global: Link<Global>) -> f32 {
        real(key::GLOBAL, global.id.0, 0)
    }

    fn signature(&self, condition: &Condition) -> Option<Signature> {
        signature::<Self>(condition)
    }

    fn ask(&mut self, id: u16, question: &Question<'_>) -> Option<f32> {
        function(id)?.ask(self, question)
    }
}

impl Player for Place {
    fn player(&self) -> ActorKey {
        self.people.player()
    }
}

impl Clock for Place {
    fn hour(&self) -> f32 {
        real(key::HOUR, 0, 0)
    }

    fn day_of_week(&self) -> u32 {
        below(key::DAY, 0, 0, 7)
    }

    fn is_within(&self, hour: f32, span: TimeSpan) -> bool {
        let span = match span {
            TimeSpan::Sunrise => 0,
            TimeSpan::Morning => 1,
            TimeSpan::Afternoon => 2,
            TimeSpan::Evening => 3,
            TimeSpan::Sunset => 4,
            TimeSpan::Night => 5,
            TimeSpan::Midnight => 6,
            TimeSpan::AnyDay => 8,
            TimeSpan::AnyNight => 9,
        };
        whether(key::TIME_SPAN, span, hour.to_bits())
    }

    fn is_time_passing(&self) -> bool {
        whether(key::IS_RESTING, 0, 0)
    }

    fn milliseconds_played(&self) -> u64 {
        stage::milliseconds()
    }

    fn frame_seconds(&self) -> f32 {
        real(key::FRAME_SECONDS, 0, 0)
    }
}

impl Sky for Place {
    fn weather(&self) -> Option<Link<Weather>> {
        link(stage::weather(0))
    }

    fn weather_before(&self) -> Option<Link<Weather>> {
        link(stage::weather(1))
    }

    fn transition(&self) -> f32 {
        stage::transition()
    }

    fn numbers(&self, weather: Link<Weather>) -> WeatherNumbers {
        let all = stage::weather_numbers(weather.id.0);
        WeatherNumbers { precipitation: [all[6], all[7]], flags: all[11], ..WeatherNumbers::default() }
    }

    fn wind_speed(&self) -> Option<f32> {
        (below(key::WORLD, 0, 0, 4) != 0).then(|| real(key::WIND_SPEED, 0, 0))
    }
}

impl Quests for Place {
    fn stage(&self, quest: Link<Quest>) -> u16 {
        below(key::STAGE, quest.id.0, 0, 0x1_0000) as u16
    }

    fn is_stage_done(&self, quest: Link<Quest>, stage: u16) -> bool {
        whether(key::IS_STAGE_DONE, quest.id.0, stage.into())
    }

    fn is_completed(&self, quest: Link<Quest>) -> bool {
        bits(people::QUEST_FLAGS, quest.id.0, 0) & 2 != 0
    }

    fn event_says(&self, _: &Scope<'_>, asked: AskedOfEvent) -> u32 {
        let AskedOfEvent { what, member, form } = asked;
        if whether(key::EVENT, 0, 0) {
            bits(key::EVENT, (what as u32) << 16 | u32::from(member), or_none(form))
        } else {
            0
        }
    }
}

impl Game for Place {
    fn random_below(&mut self, count: u32) -> u32 {
        below(key::RANDOM, 0, 0, count)
    }

    fn is_in_menu(&self) -> bool {
        below(key::IS_IN_MENU, 0, 0, 3) > 0
    }

    fn is_gore_disabled(&self) -> bool {
        whether(key::IS_GORE_DISABLED, 0, 0)
    }
}

impl Camera for Place {
    fn dialogue_seconds(&self) -> Option<f32> {
        stage::dialogue_seconds()
    }

    fn vats_seconds(&self) -> Option<f32> {
        (crate::conditions_people::stage::vats_mode() != 0).then(|| real(key::VATS_SECONDS, 0, 0))
    }

    fn is_on_left_side(&self) -> bool {
        whether(key::IS_ON_LEFT_SIDE, PLAYER, 0)
    }

    fn tests_left_side(&self) -> bool {
        whether(key::TESTS_LEFT_SIDE, 0, 0)
    }

    fn tries_event_camera(&self) -> bool {
        // The camera of the other stage has the number 0.
        whether(key::TRIES_EVENT_CAMERA, 0, 0)
    }

    fn is_camera_under_water(&self) -> bool {
        whether(key::CAMERA_WATER, 0, 0)
    }
}

impl Scripts for Place {
    fn owner_of_script(&self, script: &str) -> Option<ScriptOwner> {
        Some([ScriptOwner::Reference, ScriptOwner::Alias][scripts::base_of_script(text(script))? as usize])
    }

    fn has_script(&self, holder: Holder, script: &str) -> bool {
        scripts::has_script(self.owner_of(holder), text(script))
    }

    fn has_variable(&self, script: &str, variable: &str) -> bool {
        scripts::has_variable(text(script), text(variable))
    }

    fn variable(&self, holder: Holder, script: &str, variable: &str) -> Option<Value> {
        scripts::variable(self.owner_of(holder), text(script), text(variable))
    }

    fn conditional_scripts(&self, form: Link<Any>) -> Vec<String> {
        let conditional = scripts::scripts_of(form.id.0).into_iter().filter(|&(_, is_conditional)| is_conditional);
        conditional.map(|(script, _)| TEXTS[script as usize].into()).collect()
    }

    fn aliases_of(&self, reference: ReferenceKey, quest: Link<Quest>) -> Vec<u32> {
        let aliases = scripts::aliases_of(self.number(reference)).into_iter();
        aliases.filter(|&(own, _)| own == quest.id.0).map(|(_, alias)| alias).collect()
    }
}

impl Objects for Place {
    fn references(&self) -> &References {
        &self.references
    }

    fn type_of(&self, form: Link<Any>) -> Option<Tag> {
        self.only_type.or_else(|| kinds::tag(form.id.0))
    }

    fn forms_in(&self, list: Link<Any>) -> Vec<Link<Any>> {
        kinds::listed(list.id.0).into_iter().filter_map(link).collect()
    }

    fn chosen_from(&self, reference: ReferenceKey) -> Option<Link<Any>> {
        link(form(key::CHOSEN_FROM, self.number(reference), 0, kinds::PERSON))
    }

    fn pending(&self, reference: ReferenceKey) -> Pending {
        Pending {
            will_be_enabled: self.whether(key::WILL_BE_ENABLED, reference),
            will_be_disabled: self.whether(key::WILL_BE_DISABLED, reference),
        }
    }

    fn voice(&self, reference: ReferenceKey) -> Option<Link<VoiceType>> {
        link(form(key::VOICE, self.number(reference), 0, kinds::VOICE))
    }

    fn is_labeled(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool {
        whether(people::HAS_KEYWORD, self.number(reference), keyword.id.0)
    }

    fn is_in_alias(&self, quest: Link<Quest>, alias: u32, reference: ReferenceKey) -> bool {
        whether(key::IS_IN_ALIAS, quest.id.0, alias << 8 ^ self.number(reference))
    }

    fn has_model(&self, reference: ReferenceKey) -> bool {
        self.whether(key::HAS_MODEL, reference)
    }

    fn graph_integer(&self, reference: ReferenceKey, name: &str) -> Option<i32> {
        let (number, name) = (self.number(reference), text(name));
        whether(key::INTEGER_OF_GRAPH, number, name ^ 0x100).then(|| signed(key::INTEGER_OF_GRAPH, number, name))
    }

    fn graph_number(&self, reference: ReferenceKey, name: &str) -> Option<f32> {
        let (number, name) = (self.number(reference), text(name));
        whether(key::NUMBER_OF_GRAPH, number, name ^ 0x100).then(|| real(key::NUMBER_OF_GRAPH, number, name))
    }

    fn destruction_stage(&self, reference: ReferenceKey) -> Option<u32> {
        small(key::DESTRUCTION, self.number(reference), 0).try_into().ok()
    }

    fn opening(&self, reference: ReferenceKey) -> Opening {
        let all = [Opening::None, Opening::Open, Opening::Opening, Opening::Closed, Opening::Closing];
        all[below(key::OPENING, self.number(reference), 0, 5) as usize]
    }

    fn is_open_at_first(&self, reference: ReferenceKey) -> bool {
        self.whether(key::IS_OPEN_AT_FIRST, reference)
    }

    fn can_have_flames(&self, reference: ReferenceKey) -> bool {
        let number = self.number(reference);
        whether(people::MODEL, number, 0)
            && whether(key::MODEL_FLAGS, number, 0)
            && bits(key::MODEL_FLAGS, number, 1) >> 4 & 1 != 0
    }

    fn has_flames(&self, reference: ReferenceKey) -> bool {
        self.whether(people::MODEL, reference) && self.whether(key::HAS_FLAMES, reference)
    }

    fn is_water(&self, base: Link<Any>) -> bool {
        whether(key::WATER, base.id.0, 0)
    }

    fn map_marker(&self, reference: ReferenceKey) -> Option<MarkerOnMap> {
        self.whether(key::MARKER, reference).then(|| MarkerOnMap {
            is_visible: self.whether(key::IS_MARKER_VISIBLE, reference),
            can_travel: self.whether(key::CAN_TRAVEL, reference),
        })
    }

    fn holder(&self, item: ReferenceKey) -> Option<ReferenceKey> {
        self.people.key(reference(key::HOLDER, self.number(item), 0))
    }

    fn forgives_broken_locks(&self) -> bool {
        false
    }

    fn carries(&self, actor: ActorKey, item: Link<Any>) -> bool {
        whether(key::CARRIES, self.number(actor), item.id.0)
    }

    fn owner_of_itself(&self, reference: ReferenceKey) -> Option<Link<Any>> {
        link(form(key::OWNER, self.number(reference), 0, kinds::PERSON))
    }

    fn may_take(&self, actor: ActorKey, reference: ReferenceKey) -> bool {
        whether(key::MAY_TAKE, self.number(reference), self.number(actor))
    }

    fn owns(&self, actor: ActorKey, reference: ReferenceKey) -> bool {
        whether(key::MAY_TAKE, self.number(reference), self.number(actor) ^ 1 << 8)
    }
}

impl Items for Place {
    fn can_hold_items(&self, holder: ReferenceKey) -> bool {
        stage::can_hold_items(self.number(holder))
    }

    fn items(&self, holder: ReferenceKey) -> Vec<(Link<Any>, u32)> {
        let items = stage::items(self.number(holder)).into_iter();
        items.map(|(item, count)| (Link::new(FormId(item)), count)).collect()
    }

    fn components(&self, holder: ReferenceKey, component: Option<Link<Any>>) -> u32 {
        bits(key::COMPONENTS, self.number(holder), or_none(component))
    }

    fn count_labeled(&self, holder: ReferenceKey, keyword: Link<Keyword>, among: Among) -> u32 {
        let among = match among {
            Among::All => 0,
            Among::WornArmor => 0x1000,
        };
        bits(key::COUNT_LABELED, self.number(holder), keyword.id.0 ^ among << 8)
    }

    fn wears_labeled(&self, holder: ReferenceKey, keyword: Link<Keyword>) -> bool {
        whether(key::WEARS_LABELED, self.number(holder), keyword.id.0)
    }

    fn worn_armor(&self, actor: ActorKey) -> Vec<Link<Armor>> {
        let holder = self.number(actor);
        if !kinds::has_inventory(holder) {
            return Vec::new();
        }
        let items = kinds::contents(holder).into_iter().enumerate();
        items
            .filter(|&(index, (item, _))| facts::kind_of(item) == kinds::ARMOR && kinds::is_worn(holder, index))
            .map(|(_, (item, _))| Link::new(FormId(item)))
            .collect()
    }

    fn covers(&self, armor: Link<Armor>, body_part: u32) -> bool {
        whether(key::COVERS, armor.id.0, body_part)
    }

    fn worth(&self, holder: ReferenceKey) -> i32 {
        signed(key::WORTH, self.number(holder), 0)
    }

    fn worth_of_clothes(&self, whose: ReferenceKey) -> f32 {
        real(key::WORTH_OF_CLOTHES, self.number(whose), 0)
    }

    fn loaded_ammo(&self, actor: ActorKey) -> u32 {
        bits(key::LOADED_AMMO, self.number(actor), 0)
    }

    fn is_overloaded(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_OVERLOADED, actor)
    }

    fn is_carryable(&self, kind: Tag) -> bool {
        let number = (0..=u8::MAX).find(|&number| kinds::tag(facts::numbered(number, 0)) == Some(kind)).unwrap();
        whether(key::CAN_BE_CARRIED, number.into(), 0)
    }

    fn is_read(&self, book: Link<Any>) -> bool {
        bits(key::BOOK_FLAGS, book.id.0, 0) & 8 != 0
    }

    fn kind_of_note(&self, note: Link<Any>) -> i8 {
        bits(key::KIND_OF_NOTE, note.id.0, 0) as i8
    }

    fn is_poison(&self, item: Link<Any>) -> bool {
        facts::kind_of(item.id.0) == kinds::SPELL && whether(key::IS_POISON, item.id.0, 0)
    }

    fn changed_item_has(&self, keyword: Link<Keyword>) -> bool {
        whether(key::CHANGED_ITEM, keyword.id.0, 0)
    }
}

impl Places for Place {
    fn first_location(&self, reference: ReferenceKey) -> Option<Link<WorldLocation>> {
        link(stage::place_of(self.number(reference), true))
    }

    fn is_inside(&self, location: Link<WorldLocation>, other: Link<WorldLocation>) -> bool {
        stage::is_inside(location.id.0, other.id.0)
    }

    fn nearest_with(
        &self,
        location: Link<WorldLocation>,
        keyword: Option<Link<Keyword>>,
    ) -> Option<Link<WorldLocation>> {
        link(form(key::NEAREST, location.id.0, or_none(keyword), kinds::LOCATION))
    }

    fn location_has_keyword(&self, location: Link<WorldLocation>, keyword: Link<Keyword>) -> bool {
        whether(key::PLACE_HAS_KEYWORD, location.id.0, keyword.id.0)
    }

    fn location_has_role(&self, location: Link<WorldLocation>, role: Link<LocationRefType>) -> bool {
        whether(key::PLACE_HAS_ROLE, location.id.0, role.id.0)
    }

    fn alive_at(&self, location: Link<WorldLocation>, role: Link<LocationRefType>) -> u32 {
        bits(key::ALIVE, location.id.0, role.id.0)
    }

    fn is_cleared(&self, location: Link<WorldLocation>) -> bool {
        whether(key::IS_CLEARED, location.id.0, 0)
    }

    fn is_loaded(&self, location: Link<WorldLocation>) -> bool {
        stage::loaded_cells(location.id.0) > 0
    }

    fn keyword_value(&self, location: Link<WorldLocation>, keyword: Option<Link<Keyword>>) -> f32 {
        real(key::KEYWORD_VALUE, location.id.0, or_none(keyword))
    }

    fn never_resets(&self, location: Link<WorldLocation>) -> bool {
        whether(key::ZONE_OF_LOCATION, location.id.0, 0) && bits(key::ZONE_OF_LOCATION, location.id.0, 1) & 1 != 0
    }

    fn has_role(&self, reference: ReferenceKey, role: Link<LocationRefType>) -> bool {
        whether(key::HAS_ROLE, self.number(reference), role.id.0)
    }

    fn worldspace(&self, reference: ReferenceKey) -> Option<Link<world::World>> {
        link(form(key::WORLDSPACE, self.number(reference), 0, kinds::WORLDSPACE))
    }

    fn is_interior(&self, cell: Link<Cell>) -> bool {
        bits(key::IS_INTERIOR, cell.id.0, 0) & 1 != 0
    }

    fn owner_of_cell(&self, cell: Link<Cell>) -> Option<Link<Any>> {
        link(form(key::OWNER_OF_CELL, cell.id.0, 0, kinds::PERSON))
    }

    fn owns_cell(&self, actor: ActorKey, cell: Link<Cell>) -> bool {
        whether(key::OWNS_CELL, cell.id.0, self.number(actor))
    }

    fn zone_of_cell(&self, cell: Link<Cell>) -> Option<Link<EncounterZone>> {
        link(form(key::ZONE_OF_CELL, cell.id.0, 0, kinds::ZONE))
    }

    fn zone_of_world(&self, world: Link<world::World>) -> Option<Link<EncounterZone>> {
        link(form(key::ZONE_OF_WORLD, world.id.0, 0, kinds::ZONE))
    }

    fn are_in_same_space(&self, one: ReferenceKey, other: ReferenceKey) -> bool {
        whether(key::IS_IN_SAME_SPACE, self.number(one), self.number(other))
    }
}

impl Positions for Place {
    fn distance_to(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32 {
        let Reach { counts_disabled, counts_other_spaces } = reach;
        stage::distance(key::DISTANCE, self.number(from), self.number(to), counts_disabled, counts_other_spaces)
    }

    fn distance_squared(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32 {
        let Reach { counts_disabled, counts_other_spaces } = reach;
        let numbers = [from, to].map(|key| self.number(key));
        stage::distance(key::DISTANCE_SQUARED, numbers[0], numbers[1], counts_disabled, counts_other_spaces)
    }

    fn activation_distance(&self) -> f32 {
        real(key::ACTIVATION_DISTANCE, 0, 0)
    }

    fn first_position(&self, reference: ReferenceKey) -> Vec3 {
        stage::vector(key::FIRST_POSITION, self.number(reference)).into()
    }

    fn first_angle(&self, reference: ReferenceKey) -> Vec3 {
        stage::vector(key::FIRST_ANGLE, self.number(reference)).into()
    }

    fn heading(&self, actor: ActorKey) -> f32 {
        stage::angle(key::HEADING, self.number(actor))
    }

    fn player_sees(&self, target: ReferenceKey) -> bool {
        self.whether(key::PLAYER_SEES, target)
    }

    fn looks_for(&mut self, observer: ActorKey, target: ActorKey) -> bool {
        whether(key::SEES, self.number(observer), self.number(target))
    }

    fn distance_to_transmitter(&self, station: ReferenceKey) -> f32 {
        real(key::TRANSMITTER, self.number(station), 0)
    }

    fn water_height(&self, reference: ReferenceKey) -> f32 {
        real(key::WATER_HEIGHT, self.number(reference), 0)
    }

    fn is_wet(&self, actor: ActorKey) -> bool {
        self.has_bit(key::IS_IN_WATER, actor, 18)
    }

    fn is_water_dangerous(&self, reference: ReferenceKey) -> bool {
        let cell = kinds::cell(self.number(reference));
        cell != 0 && whether(key::WATER_OF_CELL, cell, 0) && whether(key::IS_WATER_DANGEROUS, cell, 0)
    }

    fn is_under_water(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 31)
    }
}

impl Motion for Place {
    fn moving_toward(&self, actor: ActorKey) -> f32 {
        stage::angle(key::MOVING_TOWARD, self.number(actor))
    }

    fn velocity(&self, actor: ActorKey) -> Option<Vec3> {
        let number = self.number(actor);
        whether(key::BODY, number, 0).then(|| stage::vector(key::BODY, number).into())
    }

    fn is_turning(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_TURNING, actor)
    }

    fn is_sprinting(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_SPRINTING, actor)
    }

    fn is_on_path(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_ON_PATH, actor)
    }

    fn posture(&self, actor: ActorKey) -> Option<Posture> {
        self.whether(key::SPINE, actor).then(|| Posture {
            faces_up: self.whether(key::FACES_UP, actor),
            is_left_up: self.whether(key::IS_LEFT_UP, actor),
        })
    }

    fn bump(&self, actor: ActorKey) -> Option<Bump> {
        busy(self.number(actor)).map(|number| Bump {
            kind: small(key::BUMP, number, 0),
            direction: stage::angle(key::BUMP_DIRECTION, number),
        })
    }

    fn landing(&self, actor: ActorKey) -> Option<Landing> {
        [None, Some(Landing::Hasty), Some(Landing::Crash)][below(key::LANDING, self.number(actor), 0, 3) as usize]
    }

    fn height_of_used(&self, actor: ActorKey) -> f32 {
        busy(self.number(actor)).map_or(0.0, |number| real(key::HEIGHT_OF_USED, number, 0))
    }
}

impl Health for Place {
    fn last_hit(&self, actor: ActorKey) -> Option<Hit> {
        let number = self.number(actor);
        whether(key::LAST_HIT, number, 0).then(|| Hit {
            limb: signed(key::LAST_HIT, number, 2),
            is_critical: bits(key::LAST_HIT, number, 1) & 8 != 0,
        })
    }

    fn hits_by_friends(&self, actor: ActorKey) -> u32 {
        below(key::HITS_BY_FRIENDS, self.number(actor), 0, 9)
    }

    fn cause_of_death(&self, actor: ActorKey) -> Option<u32> {
        small(key::CAUSE_OF_DEATH, self.number(actor), 0).try_into().ok()
    }

    fn killed_with(&self, actor: ActorKey) -> Option<Link<Any>> {
        link(form(key::LOST_LIMBS, busy(self.number(actor))?, 0, kinds::WEAPON))
    }

    fn critical_stage(&self, actor: ActorKey) -> u32 {
        below(key::CRITICAL_STAGE, self.number(actor), 0, 4)
    }

    fn was_eaten(&self, actor: ActorKey) -> bool {
        self.whether(key::WAS_EATEN, actor)
    }

    fn is_player_eating(&self) -> bool {
        whether(key::EATS, PLAYER, 0)
    }

    fn is_injured(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_INJURED, actor)
    }

    fn action_points_left(&self, actor: ActorKey) -> f32 {
        real(key::ACTION_POINTS, self.number(actor), 0)
    }

    fn is_reanimating(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_REANIMATING, actor)
    }

    fn has_planted_explosive(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::EXPLOSIVE, actor)
    }

    fn is_unique(&self, actor: ActorKey) -> bool {
        bits(key::PERSON_FLAGS, kinds::base_of(self.number(actor)), 0) >> 5 & 1 != 0
    }
}

impl Behavior for Place {
    fn step(&self, actor: ActorKey) -> Option<u8> {
        let number = busy(self.number(actor))?;
        let package = form(key::PACKAGE_NOW, number, 0, kinds::PACKAGE);
        (package != 0).then(|| stage::step(package, number) as u8)
    }

    fn interrupting_kind(&self, actor: ActorKey) -> Option<Kind> {
        let number = busy(self.number(actor)).filter(|&number| whether(key::INTERRUPTION, number, 0))?;
        Kind::from_number(stage::interrupting_kind(number))
    }

    fn warns_about(&self, actor: ActorKey, list: Link<Any>) -> bool {
        self.whether_busy(key::RUNNING_PACKAGE, actor) && whether(key::WARNS, self.number(actor), list.id.0)
    }

    fn is_alert(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_ALERT, actor)
    }

    fn is_waiting(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_WAITING, actor)
    }

    fn is_trespassing(&self, actor: ActorKey) -> bool {
        self.has_bit(key::MORE_FLAGS, actor, 12)
    }

    fn offers_services(&self, actor: ActorKey) -> bool {
        self.whether(key::OFFERS_SERVICES, actor)
    }

    fn has_no_rumors(&self, actor: ActorKey) -> bool {
        self.whether(key::HAS_NO_RUMORS, actor)
    }

    fn should_help(&self, actor: ActorKey, other: ActorKey) -> bool {
        whether(key::SHOULD_HELP, self.number(actor), self.number(other))
    }

    fn refusal(&self, actor: ActorKey, target: ReferenceKey) -> u32 {
        below(key::REFUSAL, self.number(target), self.number(actor), 9)
    }

    fn is_starting_action(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_STARTING_ACTION, actor)
    }

    fn is_in_action(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_IN_ACTION, actor)
    }

    fn is_seat_occupied(&self, actor: ActorKey, seat: Link<Keyword>) -> bool {
        whether(key::IS_SEAT_OCCUPIED, self.number(actor), seat.id.0)
    }

    fn ward(&self, actor: ActorKey) -> Ward {
        [Ward::None, Ward::Absorbing, Ward::Broken][below(key::WARD, self.number(actor), 0, 3) as usize]
    }

    fn delivery(&self, spell: Link<Any>) -> Option<Delivery> {
        use Delivery as D;
        let all = [D::Caster, D::Touched, D::Aimed, D::TargetActor, D::TargetLocation];
        Some(all[below(key::DELIVERY, spell.id.0, 0, 5) as usize])
    }
}

impl Relations for Place {
    fn association(&self, one: ActorKey, other: ActorKey) -> Option<Link<Association>> {
        let [one, other] = [one, other].map(|actor| kinds::base_of(self.number(actor)));
        link(stage::association(one, other)?)
    }

    fn has_association(&self, actor: ActorKey, kind: Link<Association>) -> bool {
        whether(key::HAS_ASSOCIATION, kinds::base_of(self.number(actor)), kind.id.0)
    }

    fn regard(&self, actor: ActorKey) -> i32 {
        signed(key::REGARD, self.number(actor), 0)
    }

    fn worth_of_friendship(&self) -> i32 {
        const FRIEND: u32 = 3;
        signed(key::WORTH_OF_LEVEL, FRIEND, 0)
    }

    fn infamy(&self, faction: Link<Faction>) -> Infamy {
        let caps = |key| bits(key, faction.id.0, 0);
        Infamy {
            total: caps(key::INFAMY),
            violent: caps(key::VIOLENT_INFAMY),
            nonviolent: caps(key::NONVIOLENT_INFAMY),
        }
    }

    fn days_in_jail(&self) -> u32 {
        bits(key::DAYS_IN_JAIL, 0, 0)
    }

    fn stolen_items_sold(&self) -> i32 {
        signed(key::STOLEN_SOLD, 0, 0)
    }
}

impl Scenes for Place {
    fn is_playing(&self, scene: Link<Scene>) -> bool {
        bits(key::SCENE_FLAGS, scene.id.0, 0) & 1 != 0
    }

    fn is_action_over(&self, scene: Link<Scene>, action: u32) -> bool {
        whether(key::IS_ACTION_OVER, scene.id.0, action)
    }

    fn part_of_action(&self, scene: Link<Scene>, action: u32) -> f32 {
        real(key::PART_OF_ACTION, scene.id.0, action)
    }

    fn is_talking(&self, actor: ActorKey) -> bool {
        self.whether(key::IS_TALKING, actor)
    }

    fn line_seconds(&self, actor: ActorKey) -> f32 {
        real(key::LINE_SECONDS, self.number(actor), 0)
    }

    fn persuasion(&self) -> Option<Persuasion> {
        whether(key::PERSUASION, 0, 0)
            .then(|| Persuasion { topic: small(key::SUCCESS_OF_TOPIC, 0, 0), line: small(key::SUCCESS_OF_LINE, 0, 0) })
    }

    fn rumor(&self, teller: ReferenceKey) -> Option<Rumor> {
        let teller = self.number(teller);
        let (has_topic, quest) = stage::rumor_data(teller);
        whether(key::RUMOR, teller, 0).then(|| Rumor { quest: link(quest).filter(|_| has_topic) })
    }
}

impl Commands for Place {
    fn commanded(&self) -> Option<ActorKey> {
        self.people.actor_key(actor(key::COMMANDED, 0, 0))
    }

    fn place_of_command(&self) -> Option<ReferenceKey> {
        self.people.key(reference(key::PLACE_OF_COMMAND, 0, 0))
    }

    fn obeys(&self, actor: ActorKey) -> bool {
        self.whether_busy(key::COMMAND_PACKAGE, actor)
    }

    fn kind_of_command(&self, actor: ActorKey) -> Option<i32> {
        busy(self.number(actor)).map(|number| signed(key::KIND_OF_COMMAND, number, 0))
    }

    fn action(&self) -> Option<ActionNote> {
        whether(key::ACTION, 0, 0).then(|| ActionNote(bits(key::ACTION, 1, 0).to_le_bytes()))
    }
}

impl Perks for Place {
    fn is_estimating_damage(&self) -> bool {
        whether(key::IS_ESTIMATING, 0, 0)
    }

    fn is_making_poison(&self) -> bool {
        bits(key::PLAYER_FLAGS, 0, 0) & 8 != 0
    }

    fn mixed_effect_has(&self, keyword: Link<Keyword>) -> bool {
        whether(key::MIXED_EFFECT, 0, 1) && whether(key::MIXED_EFFECT, 0, keyword.id.0)
    }

    fn template(&self, _: &Question<'_>) -> Option<TemplateNow> {
        let keywords = facts::forms(kinds::KEYWORD).filter(|&keyword| whether(key::TEMPLATE_KEYWORD, 1, keyword));
        stage::has_template().then(|| TemplateNow {
            keywords: keywords.filter_map(link).collect(),
            has_own_keywords: whether(key::TEMPLATE, 1, 0),
        })
    }
}

impl Workshops for Place {
    fn can_produce(&self, reference: ReferenceKey) -> bool {
        self.whether(key::CAN_PRODUCE, reference)
    }

    fn count_built(&self, object: Link<Any>) -> u32 {
        bits(key::COUNT_BUILT, object.id.0, 0)
    }

    fn lost_production(&self, workshop: ReferenceKey, value: Link<ActorValue>) -> Option<f32> {
        let workshop = self.number(workshop);
        whether(key::IS_WORKSHOP, workshop, 0).then(|| real(key::LOST_PRODUCTION, workshop, value.id.0))
    }

    fn is_building(&self) -> bool {
        whether(key::IS_MENU_OPEN, 0, 0)
    }

    fn robot_at_workbench(&self) -> Option<Option<ActorKey>> {
        whether(key::BUILDS_ROBOT, 0, 0).then(|| self.people.actor_key(actor(key::ROBOT, 0, 0)))
    }
}

impl VatsShots for Place {
    fn shot_now(&self) -> Option<ShotNow> {
        let shot = stage::shot()?;
        let has = |byte: usize, bit: u8| shot.bits[byte] >> bit & 1 != 0;
        Some(ShotNow {
            action: shot.action,
            target: self.people.key(shot.target),
            limb: shot.limb,
            weapon: link(shot.weapon),
            critical_effect: link(shot.effect),
            hit: shot.hit,
            does_hit: has(0, 7),
            is_critical: has(1, 1),
            is_by_stranger: has(0, 0),
            paralyzes: has(0, 1),
            is_left_handed: has(0, 2),
            is_paired: has(1, 2),
        })
    }

    fn distance_for_blow(&self, target: ActorKey) -> f32 {
        real(key::DISTANCE_FOR_BLOW, self.number(target), 0)
    }

    fn projectile_of_shot(&self, shot: &ShotNow) -> Option<Link<Projectile>> {
        let weapon = shot.weapon?.id.0;
        whether(key::AMMO, PLAYER, 0).then(|| link(form(key::PROJECTILE, weapon, 0, kinds::PROJECTILE))).flatten()
    }

    fn projectile_of_spell(&self, spell: Link<Any>, with_both_hands: bool) -> Option<Link<Projectile>> {
        link(stage::projectile_of_spell(spell.id.0, with_both_hands))
    }

    fn projectile_in_vats(&self, projectile: Link<Projectile>) -> Option<Link<Projectile>> {
        link(form(key::PROJECTILE, projectile.id.0, 3, kinds::PROJECTILE))
    }

    fn flags_of_projectile(&self, projectile: Link<Projectile>) -> u32 {
        stage::projectile_flags(projectile.id.0)
    }

    fn needs_both_hands(&self, spell: Link<Any>) -> bool {
        whether(key::NEEDS_BOTH_HANDS, spell.id.0, 0)
    }

    fn kind_of_weapon(&self, weapon: Link<Any>) -> i8 {
        stage::kind_of_weapon(weapon.id.0) as i8
    }
}
