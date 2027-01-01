//! Objects of a running graph, read by the names that Havok has for their members.

use std::{collections::HashSet, ptr};

use f4_formats::hkx::{Class, Kind};

use crate::{
    game::{Game, text},
    havok::Array,
};

/// An object of Havok in the game's memory.
#[derive(Clone, Copy)]
pub struct Object<'a> {
    game: &'a Game,
    address: *const u8,
    class: &'static Class,
}

/// Where the compiler's description of a class has the distance of its name from the start of the executable, and where
/// the name begins there.
const CLASS_IN_LOCATOR: usize = 12;
const NAME_IN_CLASS: usize = 16;
const START_OF_IMAGE: usize = 0x1_4000_0000;

impl<'a> Object<'a> {
    /// The object at an address. There is none if the address is null or its class is not in files of the game.
    ///
    /// # Safety
    ///
    /// The address must be null or that of an object of Havok with virtual functions, which lives as long as `'a`.
    pub unsafe fn at(game: &'a Game, address: *const u8) -> Option<Self> {
        if address.is_null() {
            return None;
        }
        // SAFETY: before its virtual functions, a class has the address of its description. The name in it has `.?AV`
        // before it and `@@` after it.
        let name = unsafe {
            let locator = address.cast::<*const *const u8>().read().sub(1).read();
            let class = locator.add(CLASS_IN_LOCATOR).cast::<u32>().read() as usize;
            text(ptr::with_exposed_provenance(START_OF_IMAGE + class + NAME_IN_CLASS))
        };
        // A class within another is `StateInfo@hkbStateMachine` here, and `hkbStateMachineStateInfo` in files.
        let name: String = name.strip_prefix(".?AV")?.strip_suffix("@@")?.split('@').rev().collect();
        let class = Class::find(&name)?;
        Some(Self { game, address, class })
    }

    /// Its class.
    pub fn class(self) -> &'static Class {
        self.class
    }

    /// Where it is, which tells it from others.
    pub fn address(self) -> usize {
        self.address.addr()
    }

    /// The place of a member.
    ///
    /// # Panics
    ///
    /// If the class has no member of this name and size.
    fn place<T>(self, member: &str) -> *const T {
        let found = self.class.ancestry().flat_map(|class| class.members).find(|found| found.name == member);
        let found = found.unwrap_or_else(|| panic!("{} has no {member}", self.class.name));
        assert_eq!(found.kind.size(), size_of::<T>(), "{}::{member}", self.class.name);
        // SAFETY: the member lies within the object.
        unsafe { self.address.add(found.offset).cast() }
    }

    /// A number.
    ///
    /// # Safety
    ///
    /// The member must be one of this type.
    pub unsafe fn get<T: Copy>(self, member: &str) -> T {
        // SAFETY: the caller vouches for it.
        unsafe { self.place::<T>(member).read() }
    }

    /// The object that a member leads to.
    ///
    /// # Safety
    ///
    /// The member must be the address of an object of Havok.
    pub unsafe fn link(self, member: &str) -> Option<Self> {
        // SAFETY: the caller vouches for it. What an object refers to lives at least as long.
        unsafe { Self::at(self.game, self.get(member)) }
    }

    /// Text, which is empty if there is none.
    ///
    /// # Safety
    ///
    /// The member must be a `hkStringPtr`.
    pub unsafe fn text(self, member: &str) -> String {
        // SAFETY: the caller vouches for it.
        unsafe { owned_text(self.get(member)) }
    }

    /// The values of a list.
    ///
    /// # Safety
    ///
    /// The member must be a `hkArray` with values of this type.
    pub unsafe fn list<T: Copy>(self, member: &str) -> Vec<T> {
        // SAFETY: the caller vouches for it, and nothing changes it meanwhile.
        unsafe { (*self.place::<Array<T>>(member)).items().to_vec() }
    }

    /// The objects that a list leads to.
    ///
    /// # Safety
    ///
    /// The member must be a `hkArray` with addresses of objects.
    pub unsafe fn links(self, member: &str) -> Vec<Self> {
        // SAFETY: as for `link`.
        unsafe { self.list(member).into_iter().filter_map(|address| Self::at(self.game, address)).collect() }
    }

    /// The names of its class and of everything that belongs to it, without other nodes of the graph.
    pub fn parts(self) -> HashSet<&'static str> {
        let mut seen = HashSet::from([self.address()]);
        let mut names = HashSet::new();
        let mut left = vec![self];
        while let Some(object) = left.pop() {
            names.insert(object.class.name);
            let mut links = Vec::new();
            // SAFETY: the object is as its class says.
            unsafe { collect_links(object.class, object.address, &mut links) };
            // SAFETY: links of an object lead to other objects.
            let linked = links.into_iter().filter_map(|address| unsafe { Self::at(self.game, address) });
            left.extend(linked.filter(|next| {
                // Effects of transitions are nodes, but no others lead to them.
                let is_part = !next.class.is_a("hkbNode") || next.class.is_a("hkbTransitionEffect");
                is_part && seen.insert(next.address())
            }));
        }
        names
    }
}

/// Collects the links in an object or in a part of one.
///
/// # Safety
///
/// There must be an object or a part of this class at the address.
unsafe fn collect_links(class: &'static Class, address: *const u8, links: &mut Vec<*const u8>) {
    for member in class.ancestry().flat_map(|class| class.members) {
        // SAFETY: the caller vouches for the class, which has the member here.
        unsafe { collect_from(member.kind, address.add(member.offset), links) };
    }
}

/// Collects the links in a value.
///
/// # Safety
///
/// There must be a value of this kind at the address.
unsafe fn collect_from(kind: Kind, address: *const u8, links: &mut Vec<*const u8>) {
    // SAFETY: the caller vouches for the kind of the value.
    unsafe {
        match kind {
            Kind::Link(_) | Kind::AnyLink => links.push(address.cast::<*const u8>().read()),
            Kind::Struct(class) => collect_links(class, address, links),
            Kind::Several(count, kind) => {
                for index in 0..count {
                    collect_from(*kind, address.add(index * kind.size()), links);
                }
            }
            Kind::Array(kind) => {
                let Array { items, count, .. } = address.cast::<Array<u8>>().read();
                for index in 0..usize::try_from(count).expect("lists have no negative length") {
                    collect_from(*kind, items.add(index * kind.size()), links);
                }
            }
            // The others are only numbers and text, or belong to the running game. No graph has a near list.
            Kind::Bool
            | Kind::I8
            | Kind::U8
            | Kind::I16
            | Kind::U16
            | Kind::I32
            | Kind::U32
            | Kind::I64
            | Kind::U64
            | Kind::Real
            | Kind::Half
            | Kind::Vector
            | Kind::Quaternion
            | Kind::Matrix3
            | Kind::Matrix4
            | Kind::Pose
            | Kind::Text
            | Kind::NearArray(_)
            | Kind::Unsaved(_)
            | Kind::UnsavedArray => {}
        }
    }
}

/// The text of a `hkStringPtr`, whose lowest bit says who frees it.
///
/// # Safety
///
/// It must be such an address, or null.
pub unsafe fn owned_text(address: *const u8) -> String {
    let address = address.map_addr(|address| address & !1);
    // SAFETY: the caller vouches for it.
    if address.is_null() { String::new() } else { unsafe { text(address) } }
}
