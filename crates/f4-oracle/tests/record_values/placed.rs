//! Things, people and projectiles that are placed in cells.

use std::{ffi::c_void, mem, ptr, sync::OnceLock};

use f4_formats::plugin::{Fields, Record, Tag};
use f4_forms::{
    Form, FormType, Link,
    cell::Cell,
    placed::{Placed, PlacedGrenade, PlacedHazard, PlacedMissile, PlacedObject, PlacedPerson, Room, ShapeKind},
    world::World,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records,
    dialogue::keep_letters_of_occasions,
    each_record, extra_data, field,
    labels::{ARE_LABELS_KEYWORDS, FUNCTIONS, make_labels},
    list, number_field,
    packages::same_topic_choice,
    raw, read, real_field, shown, text, with_origin,
};

pub const SPECIAL: Special = Special { least, ..Special::NONE };

fn least(tag: Tag) -> Vec<u8> {
    match &tag.0 {
        // It refuses to place what is not one of anything.
        b"REFR" | b"ACHR" | b"PGRE" | b"PMIS" | b"PHZD" => field(Tag(*b"NAME"), &[7, 0, 0, 0]),
        _ => Vec::new(),
    }
}

/// The items of a `BSSimpleList` of numbers at this address.
fn number_list(mut address: usize) -> Vec<u32> {
    let mut items = Vec::new();
    while address != 0 {
        let part = GameForm { address };
        // SAFETY: each part of the list has an item and the address of the next part.
        unsafe {
            items.extend(Some(part.get::<u32>(0)).filter(|&item| item != 0));
            address = part.get(8);
        }
    }
    items
}

fn same_placed<const TAG: u32>(ours: &Form<Placed<TAG>>, theirs: &GameForm) {
    const HAS_ATTACHED: u16 = 4;
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let base = theirs.get::<usize>(0xe0);
        let base = if base == 0 { 0 } else { GameForm { address: base }.get::<u32>(0x14) };
        assert_eq!(raw(data.base) as u32 & 0xff_ffff, base & 0xff_ffff);
        // The original does not place what is not one of anything.
        if data.base.is_some() {
            let place = [data.angle, data.position].map(|vector| vector.to_array().map(f32::to_bits));
            assert_eq!(place, [0xc0, 0xd0].map(|at| theirs.get::<[u32; 3]>(at)));
        }
        assert_eq!(data.scale, theirs.get::<u16>(0x108));
        assert_eq!(data.has_attached, theirs.get::<u16>(0x18) & HAS_ATTACHED != 0);
        same_numbers_of_placed(data, theirs.get(0x100));
        same_links_of_placed(data, theirs.get(0x100));
        same_looks_of_placed(data, theirs.get(0x100));
    }
}

fn same_numbers_of_placed<const TAG: u32>(data: &Placed<TAG>, list: usize) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let number = |kind| extra_data(list, kind).map(|extra| extra.get::<u32>(0x18));
        assert_eq!(data.actions, number(0xd).map_or(1, |actions| actions as u8));
        assert_eq!(data.count, number(0x24).map(|count| count as u16));
        assert_eq!(data.health.map(f32::to_bits), number(0x25));
        assert_eq!(data.ammo, number(0x6a));
        assert_eq!(data.radius.map(f32::to_bits), number(0x59));
        assert_eq!(data.owner_rank.map(|rank| rank as u32), number(0x23));
        assert_eq!(data.level_choice, number(0x1e));
        assert_eq!(data.look_weight.map(f32::to_bits), number(0x94));
        // The game takes the weight for the cost too, if no cost follows.
        let [ours, weight] = [data.favor_cost, data.look_weight].map(|number| number.map(f32::to_bits));
        let theirs = number(0x97);
        assert!(theirs == ours || theirs.is_some() && theirs == weight, "{ours:?} {theirs:?}");
        assert_eq!(data.is_ignored_by_sandbox, number(0x7c).is_some());
        assert_eq!(data.alpha_cutoff, extra_data(list, 0x9a).map(|extra| extra.get(0x18)));
        let owner = data
            .owner
            .as_ref()
            .map(|owner| (owner.owner.map_or(0, |link| link.id.0 & 0xff_ffff), owner.reference, owner.is_no_crime));
        let theirs = extra_data(list, 0x21);
        let theirs =
            theirs.map(|extra| (extra.get::<u32>(0x18) & 0xff_ffff, extra.get(0x20), extra.get::<u8>(0x24) != 0));
        assert_eq!(owner, theirs);
        let currents = extra_data(list, 0xaa).map_or_else(Vec::new, |extra| {
            let array = GameForm { address: extra.get(0x20) };
            let list = GameForm { address: array.get(0) };
            (0..array.get::<u32>(0xc) as usize).map(|place| list.get::<[u32; 4]>(place * 16)).collect()
        });
        assert!(data.currents.iter().map(|current| current.to_array().map(f32::to_bits)).eq(currents));
        let velocity = data.current_velocity;
        let velocity =
            velocity.map(|velocity| [velocity.angular, velocity.linear].map(|part| part.to_array().map(f32::to_bits)));
        assert_eq!(velocity, extra_data(list, 0xab).map(|extra| extra.get(0x58)));
    }
}

fn same_links_of_placed<const TAG: u32>(data: &Placed<TAG>, extra_list: usize) {
    let extra = |kind| extra_data(extra_list, kind);
    let low = |link: Option<Link<f4_forms::Any>>| raw(link) as u32;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let links = [
            (0x70, raw(data.encounter_zone)),
            (0x90, raw(data.item_list)),
            (0x89, raw(data.location)),
            (0xa8, raw(data.teleport_name)),
            (0x60, raw(data.multi_bound)),
            (0xb9, raw(data.material_swap)),
            (0x63, raw(data.emittance)),
        ];
        for (kind, link) in links {
            assert_eq!(link, extra(kind).map_or(0, |extra| extra.get::<u64>(0x18)), "{kind:#x}");
        }
        for (kind, link) in [(0x43, data.spawn_container), (0xac, data.attached_to), (0xbc, data.acoustic_parent)] {
            assert_eq!(low(link), extra(kind).map_or(0, |extra| extra.get::<u32>(0x18)), "{kind:#x}");
        }
        let part = |kind| extra(kind).map(|extra| GameForm { address: extra.get(0x18) });
        let lock = data.lock.map(|lock| (lock.level, raw(lock.key), lock.flags));
        assert_eq!(lock, part(0x2a).map(|lock| (lock.get(0), lock.get(8), lock.get(0x10))));
        let teleport = data.teleport.as_ref().map(|teleport| {
            let place = [teleport.position, teleport.angle].map(|vector| vector.to_array().map(f32::to_bits));
            (raw(teleport.cell), low(teleport.door), place, teleport.flags)
        });
        let theirs =
            part(0x2b).map(|teleport| (teleport.get(0), teleport.get(8), teleport.get(0xc), teleport.get(0x24)));
        assert_eq!(teleport, theirs);
        let portal = data.mesh_portal.map(|portal| (raw(portal.mesh), portal.triangle));
        assert_eq!(portal, extra(0x57).map(|extra| (extra.get(0x18), extra.get(0x20))));
        let marker = part(0x2c);
        let ours = data.marker.as_ref();
        assert_eq!(
            ours.map(|marker| (shown(&marker.name).to_owned(), marker.flags, marker.flags, marker.kind)),
            marker.map(|marker| (text(&marker, 8), marker.get(0x10), marker.get(0x11), marker.get(0x12)))
        );
        let linked = extra(0x50).map_or((Vec::new(), false), |extra| {
            const IS_INSIDE: u32 = 1 << 31;
            let items = if extra.get::<u32>(0x18) & IS_INSIDE != 0 { extra.address + 0x20 } else { extra.get(0x20) };
            let items = GameForm { address: items };
            let id = |keyword: usize| if keyword == 0 { 0 } else { GameForm { address: keyword }.get::<u32>(0x14) };
            let items = (0..extra.get::<u32>(0x30) as usize).map(|place| {
                let [keyword, object] = items.get::<[usize; 2]>(place * 0x10);
                (id(keyword) & 0xff_ffff, object as u32)
            });
            (items.collect(), extra.get::<u8>(0x38) != 0)
        });
        let ours = data.linked.iter().map(|link| (raw(link.keyword) as u32 & 0xff_ffff, low(link.object)));
        assert_eq!((ours.collect(), data.is_linked_for_now), linked);
        let power = extra(0xd0).map_or_else(Vec::new, |extra| extra.array::<[u32; 2]>(0x18));
        assert!(data.power_links.iter().map(|link| [low(link.object), link.kind]).eq(power));
        let grids = extra(0xbf).map_or_else(Vec::new, |extra| extra.array::<usize>(0x20));
        let grids = grids.into_iter().map(|address| {
            let grid = GameForm { address };
            let nodes = grid.array::<[u32; 3]>(0x30);
            nodes[..grid.get::<u32>(0x48) as usize].to_vec()
        });
        let ours = data.power_grids.iter();
        let ours =
            ours.map(|grid| grid.iter().map(|node| [node.object, node.other, node.wire].map(low)).collect::<Vec<_>>());
        assert_eq!(ours.collect::<Vec<_>>(), grids.collect::<Vec<_>>());
        // It adds 0 too, and takes it out later.
        let types = extra(0x8b).map_or_else(Vec::new, |extra| extra.array::<u64>(0x18));
        assert!(
            data.location_types.iter().map(|&kind| raw(Some(kind))).eq(types.into_iter().filter(|&kind| kind != 0))
        );
        let parent = data.enable_parent.map(|parent| (low(Some(parent.object)), parent.flags));
        assert_eq!(parent, extra(0x36).map(|extra| (extra.get(0x1c), extra.get(0x18))));
        let parents = data.activate_parents.as_ref().map(|activate| {
            let parents = activate.parents.iter().map(|&(object, delay)| (low(object), delay.to_bits()));
            (activate.flags, parents.collect::<Vec<_>>())
        });
        let theirs = extra(0x52).map(|extra| {
            let parents = list(&extra, 0x20);
            (extra.get(0x18), parents.iter().map(|parent| (parent.get(0), parent.get(4))).collect())
        });
        assert_eq!(parents, theirs);
        let patrol = part(0x6b);
        assert_eq!(data.patrol.is_some(), patrol.is_some());
        if let (Some(ours), Some(theirs)) = (&data.patrol, patrol) {
            assert_eq!((ours.time.to_bits(), raw(ours.action.animation)), (theirs.get(0), theirs.get(8)));
            same_topic_choice(&ours.action.topic, theirs.get(0x14));
        }
        let room = data.room.as_ref().map(|room| {
            let Room { flags, image_space, lighting, rooms } = &**room;
            (*flags, raw(*lighting), raw(*image_space), rooms.iter().map(|&room| low(Some(room))).collect())
        });
        let theirs = part(0x77);
        let theirs =
            theirs.map(|room| (room.get(0x20), room.get(0x28), room.get(0x30), number_list(room.address + 0x10)));
        assert_eq!(room, theirs);
        assert_eq!(data.portal.map(|rooms| rooms.map(low)), part(0x73).map(|rooms| rooms.get(0)));
        assert_eq!(data.occlusion_planes.map(|planes| planes.map(low)), part(0x72).map(|planes| planes.get(0)));
    }
}

fn same_looks_of_placed<const TAG: u32>(data: &Placed<TAG>, list: usize) {
    let bits = |vector: glam::Vec3| vector.to_array().map(f32::to_bits);
    let extra = |kind| extra_data(list, kind);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let part = |kind| extra(kind).map(|extra| GameForm { address: extra.get(0x18) });
        let ragdoll = data.ragdoll.as_ref().map(|ragdoll| {
            let bones = ragdoll.bones.iter().map(|bone| (bone.number, [bits(bone.position), bits(bone.angle)]));
            (bones.collect::<Vec<_>>(), bits(ragdoll.angle))
        });
        let theirs = part(0x14).map(|ragdoll| {
            let bones = GameForm { address: ragdoll.get(8) };
            let bones =
                (0..ragdoll.get::<u8>(0).into()).map(|place| (bones.get(place * 0x1c), bones.get(place * 0x1c + 4)));
            (bones.collect(), ragdoll.get(0x10))
        });
        assert_eq!(ragdoll, theirs);
        let shape = data.shape.as_ref().map(|shape| {
            let kind = match shape.kind {
                ShapeKind::Box => 1,
                ShapeKind::Sphere => 2,
                ShapeKind::Plane => 3,
                ShapeKind::Line => 4,
                ShapeKind::Ellipsoid => 5,
            };
            (kind, bits(shape.size), shape.color.to_array().map(f32::to_bits))
        });
        assert_eq!(shape, part(0x67).map(|shape| (shape.get::<u32>(8), shape.get(0xc), shape.get(0x18))));
        assert_eq!(data.collision_layer, part(0x6e).map(|layer| layer.get(0)));
        assert_eq!(data.half_extents.map(bits), part(0x5f).map(|size| size.get(0)));
        let light = data.light.as_ref().map(|light| {
            [light.field_of_view, light.fade, light.end_distance, light.shadow_bias, light.near_clip, light.air]
        });
        assert_eq!(light.map(|light| light.map(f32::to_bits)), extra(0x91).map(|extra| extra.get(0x18)));
        let scale = data.decal_scale.map(|scale| scale.to_array().map(f32::to_bits));
        assert_eq!(scale, extra(0xbe).map(|extra| extra.get(0x18)));
        let wire = data
            .wire
            .as_ref()
            .map(|wire| ([wire.slack, wire.thickness].map(f32::to_bits), bits(wire.half_extents), wire.is_loose));
        let theirs = extra(0xb4).map(|extra| (extra.get(0x18), extra.get(0x20), extra.get::<u8>(0x2c) != 0));
        assert_eq!(wire, theirs);
        let radio = data.radio.as_ref();
        let radio = radio
            .map(|radio| ([radio.frequency, radio.weak_from, radio.weak_to].map(f32::to_bits), radio.is_everywhere));
        assert_eq!(radio, extra(0x64).map(|extra| (extra.get(0x18), extra.get::<u8>(0x24) != 0)));
    }
}

/// Stands in for what lets the game read placed things in this test.
pub fn prepare_for_placed() {
    /// What the game's casts did before.
    static CAST: OnceLock<usize> = OnceLock::new();
    type Cast = unsafe extern "win64" fn(*mut c_void, i32, *const c_void, *const c_void, i32) -> *mut c_void;

    /// Takes labels for keywords too, and not only for things.
    unsafe extern "win64" fn cast(
        object: *mut c_void,
        offset: i32,
        source: *const c_void,
        target: *const c_void,
        is_reference: i32,
    ) -> *mut c_void {
        const KEYWORD: usize = 0x1_436c_df48;
        // SAFETY: the test only finds labels, and this has the signature of what it stands in for.
        unsafe {
            if ARE_LABELS_KEYWORDS.get() && target.addr() == KEYWORD {
                return object;
            }
            mem::transmute::<usize, Cast>(CAST.get().copied().unwrap())(object, offset, source, target, is_reference)
        }
    }
    extern "win64" fn nothing(_: *mut c_void) {}
    /// Stands in for what makes models for shapes. Its first function would remove one.
    unsafe extern "win64" fn make_shape(kind: u32, size: &[u32; 3], color: &[u32; 4]) -> *const c_void {
        static FUNCTIONS: [extern "win64" fn(*mut c_void); 1] = [nothing];
        if !(1..=5).contains(&kind) {
            return ptr::null();
        }
        let mut shape = [0_u32; 10];
        let functions = (&raw const FUNCTIONS).addr();
        [shape[0], shape[1]] = [functions as u32, (functions >> 32) as u32];
        shape[2] = kind;
        shape[3..6].copy_from_slice(size);
        shape[6..].copy_from_slice(color);
        let shape: Box<[u64]> =
            shape.as_chunks::<2>().0.iter().map(|&[low, high]| u64::from(high) << 32 | u64::from(low)).collect();
        Box::leak(shape).as_ptr().cast()
    }

    make_labels();
    keep_letters_of_occasions();
    ARE_LABELS_KEYWORDS.set(true);
    // The game only places things.
    let thing = game().load_form(Tag(*b"MISC"), 131, &[]);
    // SAFETY: all forms begin with the address of their functions, and the other addresses are those of functions with
    // these signatures.
    unsafe {
        FUNCTIONS.set(thing.get(0));
        // The game has the address of the function that casts here.
        let place = game().global::<usize>(0x1_42c1_8050);
        CAST.get_or_init(|| *place);
        *place = cast as *const c_void as usize;
        game().replace(0x1_401b_bc00, make_shape as *const c_void);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn placed_things_mean_the_same() {
    prepare_for_placed();
    let mut old: Option<(Form<PlacedObject>, GameForm)> = None;
    let mut count = 0;
    each_record(
        |tag| [Cell::TAG, World::TAG].contains(&tag),
        |record| {
            fn unread<const TAG: u32>(record: &Record<'_>) -> Vec<Tag> {
                with_origin(|origin| Form::<Placed<TAG>>::read(record, origin, None).unwrap().1)
            }
            let unread = match record.tag {
                PlacedObject::TAG => unread::<{ u32::from_le_bytes(*b"REFR") }>(record),
                PlacedPerson::TAG => unread::<{ u32::from_le_bytes(*b"ACHR") }>(record),
                PlacedGrenade::TAG => unread::<{ u32::from_le_bytes(*b"PGRE") }>(record),
                PlacedMissile::TAG => unread::<{ u32::from_le_bytes(*b"PMIS") }>(record),
                PlacedHazard::TAG => unread::<{ u32::from_le_bytes(*b"PHZD") }>(record),
                _ => return,
            };
            assert_eq!(unread, []);
            if record.tag != PlacedObject::TAG {
                return;
            }
            count += 1;
            let data = record.data().unwrap();
            let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
            let data = fields.flat_map(|part| field(part.tag, part.data)).collect::<Vec<u8>>();
            let new = match old.take() {
                // All of them with a form of their own would need too much memory.
                Some((ours, theirs)) if count % 16 != 0 => {
                    game().load_form_again(&theirs, record.tag, record.version, &data);
                    (read(record.version, &data, Some(&ours)), theirs)
                }
                _ => (read(record.version, &data, None), game().load_form(record.tag, record.version, &data)),
            };
            same_placed(&new.0, &new.1);
            old = Some(new);
        },
    );
    println!("{count} things");
    assert_ne!(count, 0);
}

/// Records for what no real one has.
fn unusual_placed_things() -> Vec<(u16, Vec<Vec<u8>>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let (numbers, reals) = (number_field, real_field);
    let radius = |radius: f32| reals(b"XRDS", &[radius]);
    let current = reals(b"XWCU", &[[1.0, 2.0, 3.0].as_slice(), &[0.0; 9]].concat());
    vec![
        // Actions, in both orders, and the usual one.
        (131, vec![numbers(b"XACT", &[0]), part(b"ONAM", &[])]),
        (131, vec![part(b"ONAM", &[]), numbers(b"XACT", &[1])]),
        (131, vec![part(b"ONAM", &[]), numbers(b"XACT", &[0x204])]),
        (131, vec![numbers(b"XACT", &[1]), part(b"ONAM", &[]), part(b"ONAM", &[])]),
        // Numbers that say what is so without them, after others.
        (131, vec![numbers(b"XCNT", &[5]), numbers(b"XCNT", &[1]), reals(b"XHLT", &[0.5]), reals(b"XHLT", &[-1.0])]),
        (131, vec![numbers(b"XAMC", &[5]), numbers(b"XAMC", &[0]), radius(5.0), radius(0.0)]),
        (
            131,
            vec![numbers(b"XRNK", &[5]), numbers(b"XRNK", &[u32::MAX]), numbers(b"XLCM", &[2]), numbers(b"XLCM", &[4])],
        ),
        (
            131,
            vec![numbers(b"XESP", &[5, 1]), numbers(b"XESP", &[0, 1]), numbers(b"XMSP", &[5]), numbers(b"XMSP", &[0])],
        ),
        (131, vec![reals(b"XHTW", &[0.5]), reals(b"XFVC", &[5.0])]),
        (131, vec![reals(b"XFVC", &[5.0]), reals(b"XHTW", &[0.5])]),
        (131, vec![reals(b"XHTW", &[0.5]), reals(b"XHTW", &[1.0]), reals(b"XFVC", &[5.0]), reals(b"XFVC", &[0.0])]),
        (131, vec![reals(b"XLIG", &[1.0, 2.0]), reals(b"XLIG", &[0.0, 0.0, 0.0, 1.0])]),
        (131, vec![reals(b"XSCL", &[0.004_999]), numbers(b"XIS2", &[]), numbers(b"XATP", &[])]),
        (131, vec![reals(b"XSCL", &[-1.235])]),
        // The field after these does not count.
        (131, vec![numbers(b"XCZC", &[5]), radius(5.0), numbers(b"XCNT", &[5])]),
        (131, vec![numbers(b"XCZR", &[5]), numbers(b"XCZA", &[5]), radius(5.0)]),
        // Markers that lack something.
        (131, vec![part(b"XMRK", &[]), part(b"FULL", b"a\0"), part(b"TNAM", &[1, 2]), radius(5.0)]),
        (131, vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"TNAM", &[1, 2]), radius(5.0)]),
        (
            131,
            vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"FULL", b"a\0"), radius(5.0), numbers(b"XCNT", &[5])],
        ),
        (131, vec![part(b"XMRK", &[]), radius(5.0), numbers(b"XCNT", &[5])]),
        (131, vec![part(b"XMRK", &[]), part(b"FNAM", &[3]), part(b"FNAM", &[4]), part(b"FULL", b"a\0")]),
        // Bodies whose bones do not fit.
        (131, vec![reals(b"XRGB", &[1.0, 2.0, 3.0]), part(b"XRGD", &[7; 0x1c * 2 + 1])]),
        (131, vec![part(b"XRGD", &[7; 0x1c * 2]), reals(b"XRGB", &[1.0, 2.0, 3.0]), part(b"XRGD", &[8; 0x1c])]),
        // Water that does not flow, and that does.
        (131, vec![numbers(b"XWCN", &[3]), current, numbers(b"XWCN", &[3]), numbers(b"XWCU", &[0; 12]), radius(5.0)]),
        (131, vec![numbers(b"XWCN", &[0]), radius(5.0), radius(6.0)]),
        (131, vec![reals(b"XCVL", &[0.0; 3]), reals(b"XCVR", &[0.0, 0.0, 1.0]), reals(b"XCVL", &[1.0, 2.0, 3.0])]),
        (131, vec![reals(b"XCVL", &[1.0, 2.0, 3.0]), reals(b"XCVL", &[0.0; 3])]),
        (0x82, vec![reals(b"XBSD", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]), numbers(b"XTRI", &[5])]),
        (0x82, vec![numbers(b"XBSD", &[1, 2, 3, 4, 5, 6, 7, 1])]),
        (131, vec![numbers(b"XBSD", &[1, 2, 3, 4, 5, 1]), numbers(b"XBSD", &[1])]),
        (131, vec![numbers(b"XBSD", &[1])]),
        (131, vec![numbers(b"XPRM", &[1, 2, 3, 4, 5, 6, 7, 5]), numbers(b"XPRM", &[1, 2, 3, 4, 5, 6, 7, 6])]),
        (131, vec![reals(b"XPDD", &[1.0, 2.0]), reals(b"XMBO", &[1.0, 2.0, 3.0]), numbers(b"XRDO", &[1, 2, 3, 1])]),
    ]
}

/// The same for what things have to do with others.
fn unusual_links_of_placed_things() -> Vec<(u16, Vec<Vec<u8>>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let (numbers, reals) = (number_field, real_field);
    let radius = |radius: f32| reals(b"XRDS", &[radius]);
    vec![
        // What people do where they stop, also twice. The original cannot read a topic in the old way.
        (
            131,
            vec![
                reals(b"XPRD", &[2.0]),
                part(b"XPPA", &[]),
                numbers(b"INAM", &[5]),
                numbers(b"TNAM", &[0]),
                radius(5.0),
            ],
        ),
        (
            131,
            vec![
                reals(b"XPRD", &[2.0]),
                part(b"XPPA", &[]),
                radius(5.0),
                numbers(b"PDTO", &[1, 6]),
                reals(b"XPRD", &[3.0]),
            ],
        ),
        (
            131,
            vec![
                [reals(b"XPRD", &[2.0]), part(b"XPPA", &[]), numbers(b"INAM", &[5]), numbers(b"PDTO", &[0, 6])]
                    .concat(),
                [part(b"XPPA", &[]), numbers(b"PDTO", &[0, 0])].concat(),
            ],
        ),
        // Links: the same keyword twice, no keyword, and nothing to link to.
        (131, vec![numbers(b"XLKR", &[5, 6]), numbers(b"XLKR", &[7]), numbers(b"XLKR", &[5, 8]), part(b"XLKT", &[])]),
        (
            131,
            vec![
                numbers(b"XLKR", &[5, 0]),
                numbers(b"XLKR", &[7, 8]),
                numbers(b"XLKR", &[7, 0]),
                numbers(b"XLKR", &[0, 5]),
            ],
        ),
        (131, vec![part(b"XLKT", &[]), numbers(b"XLKR", &[5, 0])]),
        (
            131,
            vec![
                numbers(b"XLRT", &[5, 6, 5]),
                numbers(b"XLRT", &[6, 7]),
                numbers(b"XPLK", &[5, 6]),
                numbers(b"XPLK", &[7]),
            ],
        ),
        (
            131,
            vec![
                [numbers(b"XWPG", &[2]), numbers(b"XWPN", &[5, 6, 7]), numbers(b"XWPN", &[8, 9, 10])].concat(),
                [numbers(b"XWPG", &[3]), numbers(b"XWPN", &[11, 12, 13])].concat(),
            ],
        ),
        (
            131,
            vec![
                numbers(b"XNDP", &[5, 6]),
                numbers(b"XNDP", &[7, 8]),
                numbers(b"XPOD", &[5, 6]),
                numbers(b"XORD", &[1, 2, 3, 4]),
            ],
        ),
        (
            131,
            vec![part(b"XAPD", &[3]), numbers(b"XAPR", &[5, 6]), numbers(b"XAPR", &[7, 8]), numbers(b"XAPD", &[0x102])],
        ),
        (0x53, vec![numbers(b"XOWN", &[5])]),
        (0x53, vec![numbers(b"XOWN", &[5]), numbers(b"XOWN", &[0])]),
        (131, vec![numbers(b"XOWN", &[5, 6, 1]), numbers(b"XOWN", &[0, 0, 0])]),
        // Rooms, with all that they can have.
        (
            131,
            vec![
                numbers(b"XRMR", &[0x5_c002]),
                numbers(&[b'L'; 4], &[5]),
                numbers(b"INAM", &[6]),
                numbers(b"XRMR", &[9]),
                numbers(b"XLRM", &[7]),
                numbers(b"XLRM", &[8]),
                radius(5.0),
            ],
        ),
        (131, vec![numbers(b"XRMR", &[0x4001]), numbers(b"INAM", &[6]), numbers(b"XLRM", &[0]), radius(5.0)]),
        (
            131,
            vec![numbers(b"XRMR", &[0x8000]), numbers(b"LNAM", &[6]), radius(5.0), numbers(b"XRMR", &[0]), radius(6.0)],
        ),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn changed_placed_things_mean_the_same() {
    prepare_for_placed();
    let base = number_field(b"NAME", &[7]);
    for (version, fields) in [unusual_placed_things(), unusual_links_of_placed_things()].concat() {
        let data = [base.clone(), fields.concat()].concat();
        compare_one(version, &data, same_placed::<{ u32::from_le_bytes(*b"REFR") }>);
    }
    // A weight is not a cost, which it replaces in the game.
    let data = [base.clone(), real_field(b"XFVC", &[5.0]), real_field(b"XHTW", &[0.5])].concat();
    let theirs = game().load_form(PlacedObject::TAG, 131, &data);
    // SAFETY: the places and types are those of the original's classes.
    let cost = unsafe { extra_data(theirs.get(0x100), 0x97).map(|extra| extra.get::<f32>(0x18)) };
    assert_eq!((cost, read::<PlacedObject>(131, &data, None).data.favor_cost), (Some(0.5), Some(5.0)));
    // A later plugin does not have to say again what something is one of.
    let ours: Form<PlacedObject> = read(131, &base, None);
    let theirs = game().load_form(PlacedObject::TAG, 131, &base);
    game().load_form_again(&theirs, PlacedObject::TAG, 131, &[]);
    same_placed(&read(131, &[], Some(&ours)), &theirs);
    // The game makes as much room as some of these say.
    let counts = [b"FULL", b"NAME", b"XMRK", b"XRMR", b"XWCN", b"XWCU", b"XWPG"];
    compare_records::<PlacedObject>(&counts, &[], false, same_placed);
    compare_records::<PlacedPerson>(&counts, &[], false, same_placed);
    compare_records::<PlacedGrenade>(&counts, &[], false, same_placed);
    compare_records::<PlacedMissile>(&counts, &[], false, same_placed);
    compare_records::<PlacedHazard>(&counts, &[], false, same_placed);
}
