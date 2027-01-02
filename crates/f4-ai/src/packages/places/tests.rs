//! Places in a small world, whose numbers one can check by hand. That the game does the same is tested in `f4-oracle`.

use f4_forms::{
    FormId, Link,
    cell::Cell,
    keyword::Keyword,
    package::{PackagePlace, PlaceChoice},
    placed::{Shape, ShapeKind},
    quest::Quest,
    world::World,
};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_world::{Reference, ReferenceKey, References};
use glam::{Vec3, Vec4};

use super::{
    Area, Finder, Kind, Nearness, Presence, Space, Spot, Surroundings,
    saves::{SceneFillers, load_place, save_place},
};

const ROOM: FormId = FormId(0x900);

/// Things in one room. The first one is the person, who was put where they are.
struct Room {
    references: References,
    things: Vec<(ReferenceKey, Presence)>,
    ground: Option<Vec3>,
}

impl Room {
    fn new(things: &[(Kind, Vec3)]) -> Self {
        let mut room = Self { references: References::default(), things: Vec::new(), ground: None };
        for (place, &(kind, position)) in things.iter().enumerate() {
            let key = room.references.add(Reference::object(Self::id(place))).unwrap();
            let presence = Presence {
                position,
                angle: Vec3::ZERO,
                scale: 1.0,
                cell: Some(Link::new(ROOM)),
                space: Some(Space::Room(Link::new(ROOM))),
                is_cell_loaded: true,
                base: None,
                kind,
                shape: None,
                radius: 30.0,
                is_absent: false,
                can_move: false,
                floats: false,
            };
            room.things.push((key, presence));
        }
        room
    }

    fn id(place: usize) -> FormId {
        FormId(0x800 + place as u32)
    }
}

impl Surroundings for Room {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.references.key(id)
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.references.get(reference).map(Reference::id)
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        self.things.iter().find(|(key, _)| *key == reference).map(|&(_, presence)| presence)
    }

    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }

    fn origin(&self, reference: ReferenceKey) -> Option<Spot> {
        self.presence(reference).map(|it| Spot { position: it.position, heading: 0.5, space: it.space })
    }

    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        (cell.id == ROOM).then_some(Space::Room(cell))
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ONE
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        self.ground
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

/// Runs `action` with a finder for the first thing in a room.
fn find<T>(room: &Room, action: impl FnOnce(&Finder<'_, Room>) -> T) -> T {
    let finder = Finder {
        person: room.things[0].0,
        quest: Some(Link::new(FormId(0xa00))),
        inputs: &|_| None,
        world: room,
        nearness: &Nearness::default(),
    };
    action(&finder)
}

fn place(at: PlaceChoice, radius: u32) -> PackagePlace {
    PackagePlace { at, radius, place_in_collection: 0 }
}

fn near(thing: usize, radius: u32) -> PackagePlace {
    place(PlaceChoice::Reference(Some(Link::new(Room::id(thing)))), radius)
}

#[test]
fn what_it_is_decides_how_near_one_has_to_come() {
    let room = Room::new(&[
        (Kind::Actor, Vec3::ZERO),
        (Kind::Object, Vec3::X * 90.0),
        (Kind::HeadingMarker, Vec3::X * 90.0),
        (Kind::Furniture, Vec3::X * 90.0),
    ]);
    let [object, marker, furniture] =
        [1, 2, 3].map(|thing| find(&room, |finder| finder.area(&near(thing, 10))).unwrap());
    assert_eq!([&object, &marker, &furniture].map(|area| area.radius(&room)), [100.0, 25.0, 25.0]);
    let person = room.things[0].0;
    assert_eq!([&object, &marker, &furniture].map(|area| area.contains(person, &room)), [true, false, false]);
    assert!(marker.turns_at_end(&room) && !furniture.turns_at_end(&room));
    assert_eq!(object.distance_squared(person, &room), Some(8100.0));
}

#[test]
fn an_alias_for_nothing_is_the_person() {
    let room = Room::new(&[(Kind::Actor, Vec3::ZERO)]);
    let area = find(&room, |finder| finder.area(&place(PlaceChoice::Alias(3), 50))).unwrap();
    assert_eq!(area.reference(), Some(room.things[0].0));
    assert!(find(&room, |finder| finder.is_at(&place(PlaceChoice::Alias(3), 50), finder.person)));
}

#[test]
fn a_room_reaches_everywhere() {
    let room = Room::new(&[(Kind::Actor, Vec3::ZERO), (Kind::Object, Vec3::splat(1e5))]);
    for at in [PlaceChoice::Cell(Some(Link::new(ROOM))), PlaceChoice::StartCell] {
        let place = place(at, 0);
        let mut area = find(&room, |finder| finder.area(&place)).unwrap();
        assert!(area.contains(room.things[1].0, &room));
        assert!(find(&room, |finder| finder.is_at(&place, room.things[1].0)));
        assert_eq!(area.find_position(&room), Some(Vec3::ONE));
        assert_eq!(find(&room, |finder| finder.room(&place)), Some(Link::new(ROOM)));
    }
    let missing = place(PlaceChoice::Cell(Some(Link::new(FormId(0x901)))), 0);
    assert_eq!(find(&room, |finder| finder.area(&missing)), None);
}

#[test]
fn one_goes_to_the_ground_in_a_trigger() {
    let mut room = Room::new(&[(Kind::Actor, Vec3::new(40.0, 0.0, -60.0)), (Kind::Object, Vec3::ZERO)]);
    let size = Vec3::new(50.0, 80.0, 60.0);
    room.things[1].1.shape = Some(Shape { kind: ShapeKind::Box, size, color: Vec4::ZERO });
    let area = |room: &Room| find(room, |finder| finder.area(&near(1, 10))).unwrap();
    let mut inside = area(&room);
    assert_eq!([inside.radius(&room), inside.height(&room)], [50.0, 120.0]);
    // On the edge.
    assert!(inside.contains(room.things[0].0, &room));
    assert_eq!(inside.find_position(&room), Some(Vec3::new(0.0, 0.0, -60.0)));

    room.ground = Some(Vec3::new(0.0, 0.0, -20.0));
    assert_eq!(area(&room).find_position(&room), room.ground);

    room.things[0].1.position.x = 51.0;
    assert!(!inside.contains(room.things[0].0, &room));
}

#[test]
fn saves_have_the_bytes_of_the_original() {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    save_place(&near(1, 300), &mut writer);
    let data = writer.finish();
    // The kind, the radius, and a form of the first plugin.
    assert_eq!(data, [0, 0x2c, 1, 0, 0, 0x40, 0x08, 0x01]);
    let mut reader = Reader::new(&data, &numbers, 0);
    assert_eq!(load_place(&PackagePlace::default(), &mut reader).unwrap(), near(1, 300));
    reader.finish().unwrap();

    let room = Room::new(&[(Kind::Actor, Vec3::ZERO), (Kind::HeadingMarker, Vec3::ZERO)]);
    let area = find(&room, |finder| finder.area(&near(1, 10)));
    let mut writer = Writer::new(&mut numbers);
    Area::save(area.as_ref(), &room, &mut writer);
    let data = writer.finish();
    let numbers_of_area = [25.0_f32, 100.0, 5.0_f32.to_radians()].map(f32::to_le_bytes).concat();
    assert_eq!(data, [b"\x01\x06\x00LocRef\x40\x08\x01", &*numbers_of_area, &[1]].concat());
    assert_eq!(Area::load(&room, &mut Reader::new(&data, &numbers, 0)).unwrap(), area);
    assert!(Area::load(&room, &mut Reader::new(b"\x01\x03\x00Foo", &numbers, 0)).is_err());
    assert_eq!(Area::load(&room, &mut Reader::new(&[0], &numbers, 0)).unwrap(), None);
}

#[test]
fn people_who_fill_scenes_are_skipped() {
    let numbers = FormNumbers::default();
    // Two of them: who, when, and a flag.
    let data = [&[2 << 2][..], &[0x40, 0x08, 0, 0, 0, 0, 0, 1], &[0x40, 0x08, 1, 0, 0, 0, 0, 0]].concat();
    let read = |data| PartContents::read(Part::SceneFillers, Reader::new(data, &numbers, 68));
    let PartContents::SceneFillers(fillers) = read(&data).unwrap() else { panic!("another part") };
    assert_eq!(fillers.people.len(), 2);
    // None of them is in the next save.
    assert_eq!(SceneFillers.saved().people, []);
    // No count has both of these bits.
    assert!(read(&[3]).is_err());
}
