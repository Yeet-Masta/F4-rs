//! What the running game knows about things, places, time and quests, for conditions and commands.
//!
//! `unknown!` means the same as for [people](super::people).

use f4_ai::{
    conditions::{Question, Scope, Surroundings},
    packages::rules::kind::Kind,
    values::Known,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    cell::Cell,
    equipment::Armor,
    faction::Faction,
    keyword::{Keyword, LocationRefType},
    magic::Delivery,
    projectile::Projectile,
    quest::Quest,
    relationship::Association,
    scene::Scene,
    voice::VoiceType,
    weather::{Weather, WeatherNumbers},
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_script::Value;
use f4_world::{
    ActorKey, ReferenceKey, References,
    calendar::{Span, Spans},
    cells::Place,
    extra::MapMarker,
    ownership::{Around, Who},
    places::locations,
};
use glam::Vec3;

use super::{super::answers, Running, unknown};
use crate::{
    conditions::{
        people::values::Values,
        world::{
            behavior::{Behavior, Ward},
            camera::Camera,
            commands::{ActionNote, Commands},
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
            time::{Clock, TimeSpan},
            vats::{ShotNow, VatsShots},
            weather::Sky,
            workshops::Workshops,
        },
    },
    factions::is_unique,
};

impl Behavior for Running<'_> {
    unknown! {
        step(ActorKey) -> Option<u8>;
        interrupting_kind(ActorKey) -> Option<Kind>;
        warns_about(ActorKey, Link<Any>) -> bool;
        is_alert(ActorKey) -> bool;
        is_waiting(ActorKey) -> bool;
        is_trespassing(ActorKey) -> bool;
        offers_services(ActorKey) -> bool;
        has_no_rumors(ActorKey) -> bool;
        should_help(ActorKey, ActorKey) -> bool;
        refusal(ActorKey, ReferenceKey) -> u32;
        is_starting_action(ActorKey) -> bool;
        is_in_action(ActorKey) -> bool;
        is_seat_occupied(ActorKey, Link<Keyword>) -> bool;
        ward(ActorKey) -> Ward;
        delivery(Link<Any>) -> Option<Delivery>;
    }
}

impl Camera for Running<'_> {
    unknown! {
        dialogue_seconds() -> Option<f32>;
        vats_seconds() -> Option<f32>;
        is_on_left_side() -> bool;
        tests_left_side() -> bool;
        tries_event_camera() -> bool;
        is_camera_under_water() -> bool;
    }
}

impl Commands for Running<'_> {
    unknown! {
        commanded() -> Option<ActorKey>;
        place_of_command() -> Option<ReferenceKey>;
        obeys(ActorKey) -> bool;
        kind_of_command(ActorKey) -> Option<i32>;
        action() -> Option<ActionNote>;
    }
}

impl Game for Running<'_> {
    fn random_below(&mut self, _: u32) -> u32 {
        self.unknown()
    }

    fn is_in_menu(&self) -> bool {
        self.is_in_menu
    }

    unknown! {
        is_gore_disabled() -> bool;
    }
}

impl Health for Running<'_> {
    fn action_points_left(&self, actor: ActorKey) -> f32 {
        self.part_left(actor, Known::ActionPoints.link())
    }

    fn is_unique(&self, actor: ActorKey) -> bool {
        self.engine.person(actor).map_or_else(|| self.unknown(), is_unique)
    }

    unknown! {
        last_hit(ActorKey) -> Option<Hit>;
        hits_by_friends(ActorKey) -> u32;
        cause_of_death(ActorKey) -> Option<u32>;
        killed_with(ActorKey) -> Option<Link<Any>>;
        critical_stage(ActorKey) -> u32;
        was_eaten(ActorKey) -> bool;
        is_player_eating() -> bool;
        is_injured(ActorKey) -> bool;
        is_reanimating(ActorKey) -> bool;
        has_planted_explosive(ActorKey) -> bool;
    }
}

impl Items for Running<'_> {
    fn can_hold_items(&self, holder: ReferenceKey) -> bool {
        self.engine.can_hold_items(holder)
    }

    fn items(&self, holder: ReferenceKey) -> Vec<(Link<Any>, u32)> {
        self.engine.items(holder).into_iter().map(|(object, count)| (Link::new(object), count)).collect()
    }

    fn is_carryable(&self, kind: Tag) -> bool {
        answers::is_item(kind)
    }

    unknown! {
        components(ReferenceKey, Option<Link<Any>>) -> u32;
        count_labeled(ReferenceKey, Link<Keyword>, Among) -> u32;
        wears_labeled(ReferenceKey, Link<Keyword>) -> bool;
        worn_armor(ActorKey) -> Vec<Link<Armor>>;
        covers(Link<Armor>, u32) -> bool;
        worth(ReferenceKey) -> i32;
        worth_of_clothes(ReferenceKey) -> f32;
        loaded_ammo(ActorKey) -> u32;
        is_overloaded(ActorKey) -> bool;
        is_read(Link<Any>) -> bool;
        kind_of_note(Link<Any>) -> i8;
        is_poison(Link<Any>) -> bool;
        changed_item_has(Link<Keyword>) -> bool;
    }
}

impl Places for Running<'_> {
    fn is_inside(&self, location: Link<WorldLocation>, other: Link<WorldLocation>) -> bool {
        locations::is_within(location, other, &self.engine.forms)
    }

    fn nearest_with(
        &self,
        location: Link<WorldLocation>,
        keyword: Option<Link<Keyword>>,
    ) -> Option<Link<WorldLocation>> {
        locations::nearest_with(location, keyword, &self.engine.forms)
    }

    fn location_has_keyword(&self, location: Link<WorldLocation>, keyword: Link<Keyword>) -> bool {
        locations::has_keyword(location, keyword, &self.engine.forms)
    }

    fn worldspace(&self, reference: ReferenceKey) -> Option<Link<World>> {
        match self.place(reference)? {
            Place::Room(_) => None,
            Place::Square(world, _) => Some(world),
        }
    }

    fn is_interior(&self, cell: Link<Cell>) -> bool {
        self.engine.forms.get(cell).is_some_and(|cell| cell.data.is_room())
    }

    fn zone_of_world(&self, world: Link<World>) -> Option<Link<EncounterZone>> {
        self.engine.forms.get(world)?.data.encounter_zone
    }

    fn are_in_same_space(&self, one: ReferenceKey, other: ReferenceKey) -> bool {
        match (self.place(one), self.place(other)) {
            (Some(Place::Room(one)), Some(Place::Room(other))) => one == other,
            (Some(Place::Square(one, _)), Some(Place::Square(other, _))) => one == other,
            _ => false,
        }
    }

    unknown! {
        first_location(ReferenceKey) -> Option<Link<WorldLocation>>;
        location_has_role(Link<WorldLocation>, Link<LocationRefType>) -> bool;
        alive_at(Link<WorldLocation>, Link<LocationRefType>) -> u32;
        is_cleared(Link<WorldLocation>) -> bool;
        is_loaded(Link<WorldLocation>) -> bool;
        keyword_value(Link<WorldLocation>, Option<Link<Keyword>>) -> f32;
        never_resets(Link<WorldLocation>) -> bool;
        has_role(ReferenceKey, Link<LocationRefType>) -> bool;
        owner_of_cell(Link<Cell>) -> Option<Link<Any>>;
        owns_cell(ActorKey, Link<Cell>) -> bool;
        zone_of_cell(Link<Cell>) -> Option<Link<EncounterZone>>;
    }
}

impl Motion for Running<'_> {
    unknown! {
        moving_toward(ActorKey) -> f32;
        velocity(ActorKey) -> Option<Vec3>;
        is_turning(ActorKey) -> bool;
        is_sprinting(ActorKey) -> bool;
        is_on_path(ActorKey) -> bool;
        posture(ActorKey) -> Option<Posture>;
        bump(ActorKey) -> Option<Bump>;
        landing(ActorKey) -> Option<Landing>;
        height_of_used(ActorKey) -> f32;
    }
}

impl Objects for Running<'_> {
    fn references(&self) -> &References {
        &self.engine.references
    }

    fn type_of(&self, form: Link<Any>) -> Option<Tag> {
        self.engine.forms.type_of(form.id)
    }

    fn forms_in(&self, list: Link<Any>) -> Vec<Link<Any>> {
        let list = self.engine.forms.lists.get(list.id);
        list.into_iter().flat_map(|list| &list.data.forms).copied().flatten().collect()
    }

    fn chosen_from(&self, _: ReferenceKey) -> Option<Link<Any>> {
        // Nobody chooses from leveled lists yet: who is placed from one still has the list as their base.
        None
    }

    fn pending(&self, _: ReferenceKey) -> Pending {
        // What scripts want to do with something is done at once here.
        Pending::default()
    }

    fn map_marker(&self, reference: ReferenceKey) -> Option<MarkerOnMap> {
        let marker = self.engine.references.extra.map_markers.get(reference)?;
        let has = |flag| marker.flags & flag != 0;
        Some(MarkerOnMap { is_visible: has(MapMarker::IS_VISIBLE), can_travel: has(MapMarker::CAN_TRAVEL) })
    }

    fn forgives_broken_locks(&self) -> bool {
        // The player has no perks yet.
        false
    }

    fn owner_of_itself(&self, reference: ReferenceKey) -> Option<Link<Any>> {
        match self.engine.references.owner(reference, Around::default(), &self.engine.forms)? {
            Who::Base(owner) => Some(owner),
            Who::Actor(owner) => self.thing(self.reference(owner)?)?.base,
        }
    }

    unknown! {
        voice(ReferenceKey) -> Option<Link<VoiceType>>;
        is_labeled(ReferenceKey, Link<Keyword>) -> bool;
        is_in_alias(Link<Quest>, u32, ReferenceKey) -> bool;
        has_model(ReferenceKey) -> bool;
        graph_integer(ReferenceKey, &str) -> Option<i32>;
        graph_number(ReferenceKey, &str) -> Option<f32>;
        destruction_stage(ReferenceKey) -> Option<u32>;
        opening(ReferenceKey) -> Opening;
        is_open_at_first(ReferenceKey) -> bool;
        can_have_flames(ReferenceKey) -> bool;
        has_flames(ReferenceKey) -> bool;
        is_water(Link<Any>) -> bool;
        holder(ReferenceKey) -> Option<ReferenceKey>;
        carries(ActorKey, Link<Any>) -> bool;
        may_take(ActorKey, ReferenceKey) -> bool;
        owns(ActorKey, ReferenceKey) -> bool;
    }
}

impl Perks for Running<'_> {
    unknown! {
        is_estimating_damage() -> bool;
        is_making_poison() -> bool;
        mixed_effect_has(Link<Keyword>) -> bool;
        template(&Question<'_>) -> Option<TemplateNow>;
    }
}

impl Positions for Running<'_> {
    fn distance_to(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32 {
        self.way(from, to, reach).map_or(f32::MAX, Vec3::length)
    }

    fn distance_squared(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32 {
        self.way(from, to, reach).map_or(f32::MAX, Vec3::length_squared)
    }

    fn heading(&self, actor: ActorKey) -> f32 {
        self.thing(actor.into()).map_or(0.0, |actor| actor.angle.z)
    }

    fn looks_for(&mut self, _: ActorKey, _: ActorKey) -> bool {
        self.unknown()
    }

    unknown! {
        activation_distance() -> f32;
        first_position(ReferenceKey) -> Vec3;
        first_angle(ReferenceKey) -> Vec3;
        player_sees(ReferenceKey) -> bool;
        distance_to_transmitter(ReferenceKey) -> f32;
        water_height(ReferenceKey) -> f32;
        is_wet(ActorKey) -> bool;
        is_water_dangerous(ReferenceKey) -> bool;
        is_under_water(ActorKey) -> bool;
    }
}

impl Quests for Running<'_> {
    unknown! {
        stage(Link<Quest>) -> u16;
        is_stage_done(Link<Quest>, u16) -> bool;
        is_completed(Link<Quest>) -> bool;
        event_says(&Scope<'_>, AskedOfEvent) -> u32;
    }
}

impl Relations for Running<'_> {
    unknown! {
        association(ActorKey, ActorKey) -> Option<Link<Association>>;
        has_association(ActorKey, Link<Association>) -> bool;
        regard(ActorKey) -> i32;
        worth_of_friendship() -> i32;
        infamy(Link<Faction>) -> Infamy;
        days_in_jail() -> u32;
        stolen_items_sold() -> i32;
    }
}

impl Scenes for Running<'_> {
    unknown! {
        is_playing(Link<Scene>) -> bool;
        is_action_over(Link<Scene>, u32) -> bool;
        part_of_action(Link<Scene>, u32) -> f32;
        is_talking(ActorKey) -> bool;
        line_seconds(ActorKey) -> f32;
        persuasion() -> Option<Persuasion>;
        rumor(ReferenceKey) -> Option<Rumor>;
    }
}

impl Scripts for Running<'_> {
    unknown! {
        owner_of_script(&str) -> Option<ScriptOwner>;
        has_script(Holder, &str) -> bool;
        has_variable(&str, &str) -> bool;
        variable(Holder, &str, &str) -> Option<Value>;
        conditional_scripts(Link<Any>) -> Vec<String>;
        aliases_of(ReferenceKey, Link<Quest>) -> Vec<u32>;
    }
}

impl Clock for Running<'_> {
    fn hour(&self) -> f32 {
        self.engine.calendar.hour
    }

    fn day_of_week(&self) -> u32 {
        self.engine.calendar.weekday()
    }

    fn is_within(&self, hour: f32, span: TimeSpan) -> bool {
        let span = match span {
            TimeSpan::Sunrise => Span::Sunrise,
            TimeSpan::Morning => Span::Morning,
            TimeSpan::Afternoon => Span::Afternoon,
            TimeSpan::Evening => Span::Evening,
            TimeSpan::Sunset => Span::Sunset,
            TimeSpan::Night => Span::Night,
            TimeSpan::Midnight => Span::Midnight,
            TimeSpan::AnyDay => Span::AnyDay,
            TimeSpan::AnyNight => Span::AnyNight,
        };
        self.engine.forms.settings.group::<Spans>().contains(span, hour)
    }

    unknown! {
        is_time_passing() -> bool;
        milliseconds_played() -> u64;
        frame_seconds() -> f32;
    }
}

impl VatsShots for Running<'_> {
    unknown! {
        shot_now() -> Option<ShotNow>;
        distance_for_blow(ActorKey) -> f32;
        projectile_of_shot(&ShotNow) -> Option<Link<Projectile>>;
        projectile_of_spell(Link<Any>, bool) -> Option<Link<Projectile>>;
        projectile_in_vats(Link<Projectile>) -> Option<Link<Projectile>>;
        flags_of_projectile(Link<Projectile>) -> u32;
        needs_both_hands(Link<Any>) -> bool;
        kind_of_weapon(Link<Any>) -> i8;
    }
}

impl Sky for Running<'_> {
    unknown! {
        weather() -> Option<Link<Weather>>;
        weather_before() -> Option<Link<Weather>>;
        transition() -> f32;
        numbers(Link<Weather>) -> WeatherNumbers;
        wind_speed() -> Option<f32>;
    }
}

impl Workshops for Running<'_> {
    unknown! {
        can_produce(ReferenceKey) -> bool;
        count_built(Link<Any>) -> u32;
        lost_production(ReferenceKey, Link<ActorValue>) -> Option<f32>;
        is_building() -> bool;
        robot_at_workbench() -> Option<Option<ActorKey>>;
    }
}
