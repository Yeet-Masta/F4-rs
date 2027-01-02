//! Havok's files: every `.hkx` file of the owner, and what meshes have of the same kind.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    sync::{Mutex, PoisonError},
};

use f4_formats::{
    hkx::{Class, Kind, List, Object, Packfile, Value},
    nif::{Block, Nif},
};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game, text},
    havok,
};

/// Meshes of a later version, which the game cannot read either.
const TOO_NEW: [&str; 2] = [r"Meshes\Actors\Mirelurk\LS_Mirelurk.nif", r"Meshes\Interface\Objects\Screen.nif"];

/// Classes of the tool that made the cloth. Some files for hair and clothes still have its
/// objects, which the game cannot read either.
const OF_TOOLS: &str = "hcl";

/// What was found in files.
#[derive(Debug, Default)]
struct Found {
    files: usize,
    objects: usize,
    classes: BTreeSet<String>,
    /// Classes whose members are not known.
    unknown: BTreeSet<String>,
}

/// Whether an archive is the game's or of one of its add-ons. Other archives may have files with other classes.
fn is_own(archive: &Path) -> bool {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("Fallout4 - ") || name.starts_with("DLC")
}

/// Calls `check` with every file of the archives that has this extension, and whether the archive is the game's own.
fn each_file(extension: &str, check: impl Fn(&str, &[u8], bool) -> Result<(), String> + Sync) {
    let archives = archives();
    let files: Vec<_> = archives
        .iter()
        .flat_map(|(path, archive)| archive.entries().iter().map(move |entry| (path, archive, entry)))
        .filter(|(_, _, entry)| path_of(entry).to_ascii_lowercase().ends_with(extension))
        .collect();
    each(&files, |(archive_path, archive, entry)| {
        let path = path_of(entry);
        let contents = archive.read(entry).map_err(|error| error.to_string());
        contents
            .and_then(|contents| check(path, &contents, is_own(archive_path)))
            .map_err(|error| format!("{path}: {error}"))
    });
}

/// Checks that a file can be read and that nothing in it is left.
fn read(data: &[u8], found: Option<&Mutex<Found>>) -> Result<(), String> {
    let file = Packfile::read(data).map_err(|error| error.to_string())?;
    let leftovers = file.leftovers();
    if !leftovers.is_empty() {
        return Err(format!("not explained: {leftovers:x?}"));
    }
    if let Some(object) =
        file.objects().find(|object| object.class().is_some_and(|class| class.signature != object.signature()))
    {
        return Err(format!("{object:?} is of another version"));
    }
    if let Some(found) = found {
        let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
        found.files += 1;
        for object in file.objects() {
            found.objects += 1;
            found.classes.insert(object.class_name().to_owned());
            if object.class().is_none() {
                found.unknown.insert(object.class_name().to_owned());
            }
        }
    }
    Ok(())
}

/// The files of Havok in a mesh.
fn havok_data(mesh: &Nif) -> impl Iterator<Item = &[u8]> {
    mesh.blocks.iter().filter_map(|block| match block {
        Block::BhkPhysicsSystem(system) | Block::BhkRagdollSystem(system) | Block::BSClothExtraData(system) => {
            Some(&*system.data)
        }
        _ => None,
    })
}

#[test]
#[ignore = "needs the game's files"]
fn every_file_can_be_read() {
    let found = Mutex::default();
    each_file(".hkx", |_, contents, is_own| read(contents, is_own.then_some(&found)));
    let Found { files, objects, classes, unknown } = found.into_inner().unwrap();
    assert_eq!((files, objects, classes.len(), unknown.len()), (17_510, 148_491, 129, 20));
    assert!(unknown.iter().all(|class| class.starts_with(OF_TOOLS) && class.contains("Setup")), "{unknown:?}");
}

#[test]
#[ignore = "needs the game's files"]
fn every_part_of_a_mesh_can_be_read() {
    let found = Mutex::default();
    each_file(".nif", |path, contents, is_own| {
        if TOO_NEW.contains(&path) {
            return Ok(());
        }
        let mesh = Nif::read(contents).map_err(|error| error.to_string())?;
        havok_data(&mesh).try_for_each(|data| read(data, is_own.then_some(&found)))
    });
    let Found { files, objects, classes, unknown } = found.into_inner().unwrap();
    assert_eq!((files, objects, classes.len(), unknown.len()), (278_098, 1_930_959, 51, 0));
}

/// A `hkClass`, the game's own description of a class.
#[repr(C)]
struct GameClass {
    name: *const u8,
    parent: *const Self,
    size: u32,
    interfaces: u32,
    enums: *const c_void,
    enum_count: u32,
    members: *const GameMember,
    member_count: u32,
}

/// A `hkClassMember`.
#[repr(C)]
struct GameMember {
    name: *const u8,
    class: *const GameClass,
    values: *const c_void,
    kind: u8,
    item_kind: u8,
    count: u16,
    flags: u16,
    offset: u16,
    attributes: *const c_void,
}

impl GameClass {
    fn name(&self) -> String {
        // SAFETY: the game has all names of its classes as text for as long as it runs.
        unsafe { text(self.name) }
    }

    fn parent(&self) -> Option<&Self> {
        // SAFETY: this is the address of a class or nothing.
        unsafe { self.parent.as_ref() }
    }

    fn members(&self) -> &[GameMember] {
        if self.member_count == 0 {
            return &[];
        }
        // SAFETY: a class has this many members.
        unsafe { std::slice::from_raw_parts(self.members, self.member_count as usize) }
    }
}

impl GameMember {
    fn name(&self) -> String {
        // SAFETY: as for classes.
        unsafe { text(self.name) }
    }

    /// The class of the part or object that it holds.
    fn class(&self) -> Option<&GameClass> {
        // SAFETY: this is the address of a class or nothing.
        unsafe { self.class.as_ref() }
    }
}

/// All classes that the game has registered, with those that they extend or mention, by name.
fn game_classes(game: &Game) -> BTreeMap<String, &GameClass> {
    /// `hkBuiltinTypeRegistry::StaticLinkedClasses`, a list with an empty address at its end.
    const CLASSES: usize = 0x1_42e4_0880;
    let mut classes = BTreeMap::new();
    let mut next = game.global::<*const GameClass>(CLASSES).cast_const();
    // SAFETY: the game's own list. Its start has filled in the classes, and nothing changes them.
    unsafe {
        let mut left = Vec::new();
        while !(*next).is_null() {
            left.push(*next);
            next = next.add(1);
        }
        while let Some(class) = left.pop() {
            let Some(class) = class.as_ref() else { continue };
            if classes.insert(class.name(), class).is_none() {
                left.push(class.parent);
                left.extend(class.members().iter().map(|member| member.class));
            }
        }
    }
    classes
}

/// How many bytes a member takes.
fn size_in_game(game: &Game, member: &GameMember) -> usize {
    // SAFETY: the signature of `hkClassMember::getSizeInBytes`.
    let size = unsafe { game.function::<unsafe extern "win64" fn(*const GameMember) -> i32>(0x1_417c_4730)(member) };
    usize::try_from(size).expect("the game knows the size")
}

/// What a member holds, written as [`described`] does it.
fn described_by_game(game: &Game, member: &GameMember) -> String {
    /// Only the running game uses it.
    const NOT_SAVED: u16 = 0x400;
    const LINK: u8 = 20;
    const ARRAY: u8 = 22;
    const ENUM: u8 = 24;
    const STRUCT: u8 = 25;
    const FLAGS: u8 = 31;
    const NEAR_ARRAY: u8 = 34;

    let class = member.class().map(GameClass::name);
    let value = |kind| match (kind, &class) {
        (LINK, Some(class)) => format!("Link {class}"),
        (LINK, None) => "AnyLink".into(),
        (STRUCT, Some(class)) => format!("Struct {class}"),
        _ => plain(kind).into(),
    };
    if member.flags & NOT_SAVED != 0 {
        return match member.kind {
            ARRAY => "UnsavedArray".into(),
            _ => format!("Unsaved {}", size_in_game(game, member)),
        };
    }
    let one = match member.kind {
        ARRAY => format!("Array {}", value(member.item_kind)),
        NEAR_ARRAY => format!("NearArray {}", value(member.item_kind)),
        ENUM | FLAGS => value(member.item_kind),
        kind => value(kind),
    };
    match member.count {
        0 => one,
        count => format!("Several {count} {one}"),
    }
}

/// The kinds of values without anything else to them, by the numbers of `hkClassMember::Type`.
fn plain(kind: u8) -> &'static str {
    match kind {
        1 => "Bool",
        2 | 3 => "I8",
        4 => "U8",
        5 => "I16",
        6 => "U16",
        7 => "I32",
        8 => "U32",
        9 => "I64",
        10 | 30 => "U64",
        11 => "Real",
        12 => "Vector",
        13 => "Quaternion",
        14 | 15 => "Matrix3",
        16 => "Pose",
        17 | 18 => "Matrix4",
        29 | 33 => "Text",
        32 => "Half",
        _ => panic!("values of type {kind} are not expected"),
    }
}

fn described(kind: Kind) -> String {
    match kind {
        Kind::Link(class) => format!("Link {class}"),
        Kind::Struct(class) => format!("Struct {}", class.name),
        Kind::Array(kind) => format!("Array {}", described(*kind)),
        Kind::NearArray(kind) => format!("NearArray {}", described(*kind)),
        Kind::Several(count, kind) => format!("Several {count} {}", described(*kind)),
        Kind::Unsaved(size) => format!("Unsaved {size}"),
        kind => format!("{kind:?}"),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn classes_are_as_the_game_describes_them() {
    let game = &*game();
    game.havok();
    let of_game = game_classes(game);
    for class in Class::all() {
        let same = of_game[class.name];
        let parent = same.parent().map(GameClass::name);
        assert_eq!(class.parent.map(|parent| parent.name), parent.as_deref(), "{}", class.name);
        assert_eq!(class.size, same.size as usize, "{}", class.name);
        // SAFETY: the signature of `hkClass::getSignature`, whose second argument asks for nothing special.
        let signature =
            unsafe { game.function::<unsafe extern "win64" fn(*const GameClass, i32) -> u32>(0x1_414f_ff60)(same, 0) };
        assert_eq!(class.signature, signature, "{}", class.name);

        let ours: Vec<_> = class
            .members
            .iter()
            .map(|member| (member.offset, member.name.to_owned(), described(member.kind)))
            .collect();
        let theirs: Vec<_> = same
            .members()
            .iter()
            .map(|member| (member.offset.into(), member.name(), described_by_game(game, member)))
            .collect();
        assert_eq!(ours, theirs, "{}", class.name);
        for (member, same) in class.members.iter().zip(same.members()) {
            assert_eq!(member.kind.size(), size_in_game(game, same), "{}::{}", class.name, member.name);
        }
    }
}

/// Finds classes, ancestors and sizes by both, as the code for graphs and bodies asks for them.
#[test]
#[ignore = "needs the game's executable"]
fn classes_are_found_as_in_the_game() {
    /// `hkHavokCurrentClasses::hkHavokDefaultClassRegistry`, the list that the game's reader asks.
    const REGISTRY: usize = 0x1_45b0_2b98;
    type ByName = unsafe extern "win64" fn(*const c_void, *const c_char) -> *const GameClass;
    type IsSuperClass = unsafe extern "win64" fn(*const GameClass, *mut bool, *const GameClass) -> *mut bool;
    type ItemSize = unsafe extern "win64" fn(*const GameMember) -> i32;

    let game = &*game();
    game.havok();
    let registry = game.global::<c_void>(REGISTRY).cast_const();
    // SAFETY: the signatures of `hkStaticClassNameRegistry::getClassByName`, `hkClass::isSuperClass`, which returns the
    // address of its answer, and `hkClassMember::getArrayMemberSize`.
    let (by_name, is_super_class, item_size) = unsafe {
        (
            game.function::<ByName>(0x1_417f_b440),
            game.function::<IsSuperClass>(0x1_414f_f470),
            game.function::<ItemSize>(0x1_417c_4c40),
        )
    };
    let find = |name: &str| {
        let name = CString::new(name).expect("names have no zero in them");
        // SAFETY: the start of the game has filled the registry, and the name ends with a zero.
        unsafe { by_name(registry, name.as_ptr()).as_ref() }
    };

    assert!(Class::find("hkNoSuchClass").is_none() && find("hkNoSuchClass").is_none());
    let classes: Vec<_> = Class::all()
        .iter()
        .map(|class| {
            let same = find(class.name).unwrap_or_else(|| panic!("the game does not know {}", class.name));
            assert_eq!(same.name(), class.name);
            assert_eq!(Class::find(class.name).map(|found| found.name), Some(class.name));
            (*class, same)
        })
        .collect();

    let mut relatives = 0;
    for &(class, same) in &classes {
        for &(other, other_same) in &classes {
            let mut theirs = false;
            // SAFETY: both are classes of the game, and the answer is a byte.
            unsafe { is_super_class(other_same, &raw mut theirs, same) };
            assert_eq!(class.is_a(other.name), theirs, "{} and {}", class.name, other.name);
            relatives += usize::from(theirs && class.name != other.name);
        }
    }
    assert!(relatives > 300, "only {relatives} pairs of a class and its ancestor");

    let mut lists = 0;
    for &(class, same) in &classes {
        for (member, same) in class.members.iter().zip(same.members()) {
            // The game gives no size for enums, which are never in the lists of these classes.
            if let Kind::Array(item) = member.kind {
                // SAFETY: a member of the game's own class, which is a list.
                let theirs = unsafe { item_size(same) };
                assert_eq!(i32::try_from(item.size()), Ok(theirs), "{}::{}", class.name, member.name);
                lists += 1;
            }
        }
    }
    assert!(lists > 100, "only {lists} lists");
}

/// A file that the game has read, and how its objects are related to ours.
struct InGame<'a> {
    /// The address of each object by its place in the file.
    objects: BTreeMap<usize, *const u8>,
    /// Objects that are still to be compared.
    left: Vec<(Object<'a>, *const u8)>,
}

/// Lets the game read a file. Returns the address of the root, which stays as long as the process.
fn load(game: &Game, file: &[u8]) -> *const u8 {
    /// Where a `hkNativeResource` has the address of the contents.
    const CONTENTS: usize = 0x20;
    let aligned: Vec<u128> = file
        .chunks(size_of::<u128>())
        .map(|chunk| {
            let mut bytes = [0; size_of::<u128>()];
            bytes[..chunk.len()].copy_from_slice(chunk);
            u128::from_le_bytes(bytes)
        })
        .collect();
    // SAFETY: the signature of `hkNativePackfileUtils::load`, which copies the file. Without a registry it uses its own.
    unsafe {
        type Load = unsafe extern "win64" fn(*const u128, i32, *const c_void) -> *const u8;
        let size = i32::try_from(file.len()).expect("files are small");
        let resource = game.function::<Load>(0x1_4174_a0e0)(aligned.as_ptr(), size, std::ptr::null());
        resource.add(CONTENTS).cast::<*const u8>().read()
    }
}

/// Reads from the game's memory.
///
/// # Safety
///
/// There must be a value of this type.
unsafe fn read_at<T>(address: *const u8, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { address.add(offset).cast::<T>().read_unaligned() }
}

impl<'a> InGame<'a> {
    /// Compares everything in a file with what the game has made of it. Returns how many objects there were.
    ///
    /// # Safety
    ///
    /// The game must have read the same file, and have its root at this address.
    unsafe fn compare(file: &'a Packfile<'a>, root: *const u8) -> Result<usize, String> {
        let mut in_game = Self { objects: BTreeMap::new(), left: vec![] };
        in_game.link(Some(file.root()), root)?;
        while let Some((object, address)) = in_game.left.pop() {
            // SAFETY: such an object starts with the address of its functions.
            if object.is_a("hkBaseObject") && unsafe { read_at::<usize>(address, 0) } == 0 {
                return Err(format!("the game does not know the class of {object:?}"));
            }
            // SAFETY: the address is from the link that leads to the same object in the file.
            unsafe { in_game.object(object, address) }?;
        }
        Ok(in_game.objects.len())
    }

    /// Compares the members of an object.
    ///
    /// # Safety
    ///
    /// The game must have an object of the same class at the address.
    unsafe fn object(&mut self, object: Object<'a>, address: *const u8) -> Result<(), String> {
        for (member, value) in object.members() {
            let bytes = &object.bytes()[member.offset..][..member.kind.size()];
            // SAFETY: the game's object is as large as its class says, and has the member at the same place.
            unsafe { self.value(member.kind, &value, bytes, address.add(member.offset)) }
                .map_err(|error| format!("{object:?}, {}: {error}", member.name))?;
        }
        Ok(())
    }

    /// Compares a value, of which the file has these bytes.
    ///
    /// # Safety
    ///
    /// The game must have a value of the same kind at the address.
    unsafe fn value(&mut self, kind: Kind, value: &Value<'a>, bytes: &[u8], address: *const u8) -> Result<(), String> {
        // SAFETY: the game has a value of the same kind here, and only reads are done.
        unsafe {
            match value {
                Value::Unsaved => Ok(()),
                Value::Link(object) => self.link(*object, read_at(address, 0)),
                Value::Struct(object) => self.object(*object, address),
                Value::Text(ours) => {
                    let theirs: *const u8 = read_at(address, 0);
                    let theirs =
                        (!theirs.is_null()).then(|| f4_formats::reader::text(CStr::from_ptr(theirs.cast()).to_bytes()));
                    if *ours == theirs { Ok(()) } else { Err(format!("{ours:?}, but {theirs:?} in the game")) }
                }
                Value::List(list) => self.list(kind, *list, address),
                _ => {
                    let theirs = std::slice::from_raw_parts(address, bytes.len());
                    if bytes == theirs { Ok(()) } else { Err(format!("{value:?}, but {theirs:x?} in the game")) }
                }
            }
        }
    }

    /// Compares a link, and remembers the object for later.
    fn link(&mut self, object: Option<Object<'a>>, address: *const u8) -> Result<(), String> {
        match (object, address.is_null()) {
            (None, true) => return Ok(()),
            (Some(object), false) => match self.objects.insert(object.place(), address) {
                None if object.class().is_some() => self.left.push((object, address)),
                Some(known) if known != address => return Err(format!("{object:?} is two objects in the game")),
                _ => {}
            },
            _ => return Err(format!("{object:?}, but {address:p} in the game")),
        }
        Ok(())
    }

    /// Compares the values of a list.
    ///
    /// # Safety
    ///
    /// The game must have a list of the same kind at the address.
    unsafe fn list(&mut self, kind: Kind, list: List<'a>, address: *const u8) -> Result<(), String> {
        const COUNT: usize = 8;
        // SAFETY: the game has a list of the same kind here.
        let (values, count) = unsafe {
            match kind {
                Kind::Array(_) => (read_at(address, 0), read_at::<u32>(address, COUNT) as usize),
                Kind::NearArray(_) => {
                    let [count, distance]: [u16; 2] = read_at(address, 0);
                    (address.add(distance.into()), count.into())
                }
                _ => (address, list.len()),
            }
        };
        if count != list.len() {
            return Err(format!("{} values, but {count} in the game", list.len()));
        }
        let size = list.kind().size();
        for (index, (value, bytes)) in list.iter().zip(list.bytes().chunks(size)).enumerate() {
            // SAFETY: the game has as many values.
            unsafe { self.value(list.kind(), &value, bytes, values.add(index * size)) }
                .map_err(|error| format!("value {index}: {error}"))?;
        }
        Ok(())
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_reads_the_same_files() {
    let game = &*game();
    game.havok();
    let mut failures = vec![];
    for (_, archive) in archives().iter().filter(|(path, _)| is_own(path)) {
        for entry in archive.entries().iter().filter(|entry| path_of(entry).to_ascii_lowercase().ends_with(".hkx")) {
            let data = archive.read(entry).unwrap();
            if let Err(error) = compare(game, &data) {
                failures.push(format!("{}: {error}", path_of(entry)));
            }
        }
    }
    assert!(failures.is_empty(), "{} failed: {:#?}", failures.len(), &failures[..failures.len().min(20)]);
}

/// Compares everything in a file with what the game makes of it.
fn compare(game: &Game, data: &[u8]) -> Result<(), String> {
    let file = Packfile::read(data).map_err(|error| error.to_string())?;
    // SAFETY: the game reads the same file.
    let objects = unsafe { InGame::compare(&file, load(game, data)) }?;
    // What belongs to an object of the cloth tool cannot be found through it.
    let all_known = file.objects().all(|object| object.class().is_some());
    if all_known && objects != file.objects().len() {
        return Err(format!("{objects} of {} objects belong to the root", file.objects().len()));
    }
    Ok(())
}

/// Calls `check` with the files of Havok in every tenth mesh of the game's first archive, and the path of the mesh.
fn each_in_some_meshes(mut check: impl FnMut(&str, &[u8])) {
    const STEP: usize = 10;
    let archives = archives();
    let (_, archive) =
        archives.iter().find(|(path, _)| path.ends_with("Fallout4 - Meshes.ba2")).expect("the game's meshes");
    let meshes = archive.entries().iter().filter(|entry| path_of(entry).to_ascii_lowercase().ends_with(".nif"));
    for entry in meshes.step_by(STEP).filter(|entry| !TOO_NEW.contains(&path_of(entry))) {
        let mesh = Nif::read(&archive.read(entry).unwrap()).unwrap();
        havok_data(&mesh).for_each(|data| check(path_of(entry), data));
    }
}

/// Looks for the members of objects by number and by name.
#[test]
#[ignore = "needs the game's executable and files"]
fn members_are_found_as_in_the_game() {
    type Count = unsafe extern "win64" fn(*const GameClass) -> i32;
    type ByIndex = unsafe extern "win64" fn(*const GameClass, i32) -> *const GameMember;
    type ByName = unsafe extern "win64" fn(*const GameClass, *const c_char) -> *const GameMember;

    let game = &*game();
    game.havok();
    let of_game = game_classes(game);
    // SAFETY: the signatures of `hkClass::getNumMembers`, `getMember` and `getMemberByName`.
    let (count, by_index, by_name) = unsafe {
        (
            game.function::<Count>(0x1_414f_f920),
            game.function::<ByIndex>(0x1_414f_f720),
            game.function::<ByName>(0x1_414f_f7a0),
        )
    };

    let mut seen = BTreeSet::new();
    each_in_some_meshes(|_, data| {
        let file = Packfile::read(data).unwrap();
        for object in file.objects() {
            let Some(class) = object.class().filter(|class| seen.insert(class.name)) else { continue };
            let same = of_game[class.name];
            let ours: Vec<_> = object.members().collect();
            // SAFETY: the game's own class.
            assert_eq!(i32::try_from(ours.len()), Ok(unsafe { count(same) }), "{}", class.name);
            for (index, (member, value)) in (0..).zip(&ours) {
                let name = CString::new(member.name).unwrap();
                // SAFETY: the class has as many members, and one of this name.
                let (numbered, named) = unsafe { (&*by_index(same, index), &*by_name(same, name.as_ptr())) };
                assert_eq!((member.name, member.offset), (&*numbered.name(), numbered.offset.into()));
                assert!(std::ptr::eq(numbered, named), "{} has two members {}", class.name, member.name);
                let found = object.get(member.name);
                assert_eq!(format!("{found:?}"), format!("{:?}", Some(value)), "{}::{}", class.name, member.name);
            }
            // SAFETY: as above, but without such a member.
            let theirs = unsafe { by_name(same, c"noSuchMember".as_ptr()) };
            assert!(object.get("noSuchMember").is_none() && theirs.is_null());
        }
    });
    assert!(seen.len() >= 40, "only {seen:?}");
}

/// A `hkRootLevelContainer::NamedVariant`, an object in the root of a file.
#[repr(C)]
struct GameVariant {
    name: *const u8,
    class_name: *const u8,
    object: *const u8,
}

/// Looks for the objects in the root of a file by their class, one after the other.
#[test]
#[ignore = "needs the game's executable and files"]
fn objects_are_found_by_class_as_in_the_game() {
    type ByClass = unsafe extern "win64" fn(*const u8, *const c_char, *const u8) -> *const u8;

    let game = &*game();
    game.havok();
    // SAFETY: the signature of `hkRootLevelContainer::findObjectByType`, which goes on after the object that it gets.
    let by_class = unsafe { game.function::<ByClass>(0x1_4174_8eb0) };

    let (mut roots, mut repeated) = (0, 0);
    each_in_some_meshes(|path, data| {
        let file = Packfile::read(data).unwrap();
        let Some(variants) = file.root().get("namedVariants") else { return };
        let classes: Vec<_> = variants
            .as_list()
            .unwrap()
            .iter()
            .map(|entry| entry.as_object().unwrap().get("variant").unwrap().as_object().unwrap().class_name())
            .collect();
        let root = load(game, data);
        // SAFETY: the root begins with the address of a list, which is as long as in the file.
        let theirs: &[GameVariant] = unsafe { std::slice::from_raw_parts(read_at(root, 0), classes.len()) };
        for class in BTreeSet::from_iter(&classes) {
            let name = CString::new(*class).unwrap();
            let expected = classes.iter().zip(theirs).filter(|(own, _)| *own == class).map(|(_, same)| same.object);
            let expected: Vec<_> = expected.chain([std::ptr::null()]).collect();
            let mut previous = std::ptr::null();
            for &object in &expected {
                // SAFETY: the root of a file that the game has read, and an object of it or nothing.
                previous = unsafe { by_class(root, name.as_ptr(), previous) };
                assert_eq!(previous, object, "{class} in {path}");
            }
            repeated += usize::from(expected.len() > 2);
        }
        roots += 1;
    });
    assert!(roots >= 20 && repeated > 0, "{roots} files, {repeated} with two objects of a class");
}

/// Collision, ragdolls and cloth of a sample of meshes, which the game's own loader of meshes has to take too.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_reads_the_same_collision() {
    /// One mesh in this many.
    const STEP: usize = 50;
    let game = &*game();
    let havok = game.havok();
    let mut failures = vec![];
    let mut kinds = BTreeMap::new();
    for (_, archive) in archives().iter().filter(|(path, _)| is_own(path)) {
        let meshes = archive.entries().iter().filter(|entry| path_of(entry).to_ascii_lowercase().ends_with(".nif"));
        for entry in meshes.step_by(STEP).filter(|entry| !TOO_NEW.contains(&path_of(entry))) {
            let mesh = Nif::read(&archive.read(entry).unwrap()).unwrap();
            for data in havok_data(&mesh) {
                if let Err(error) = compare(game, data) {
                    failures.push(format!("{}: {error}", path_of(entry)));
                }
            }
            for block in &mesh.blocks {
                let Block::BhkPhysicsSystem(system) = block else { continue };
                let file = Packfile::read(&system.data).unwrap();
                let bodies = file.root().get("bodyCinfos").unwrap().as_list().unwrap();
                let shapes: Vec<_> =
                    bodies.iter().map(|body| body.as_object().unwrap().get("shape").unwrap().as_object()).collect();
                let theirs: Vec<_> = havok
                    .load_collision(&system.data)
                    .shapes()
                    .iter()
                    .map(|shape| shape.map(|shape| shape.kind()))
                    .collect();
                let ours: Vec<_> = shapes.into_iter().map(|shape| shape.map(kind_of)).collect();
                assert_eq!(ours, theirs, "{}", path_of(entry));
                for kind in theirs.into_iter().flatten() {
                    *kinds.entry(kind).or_insert(0) += 1;
                }
            }
        }
    }
    println!("{kinds:?}");
    assert!(kinds.len() >= 9, "only {kinds:?}");
    assert!(failures.is_empty(), "{} failed: {:#?}", failures.len(), &failures[..failures.len().min(20)]);
}

/// What the game should say that a shape is.
fn kind_of(shape: Object) -> havok::Kind {
    use havok::Kind;
    match shape.class_name() {
        "hknpConvexShape" => Kind::Convex,
        "hknpConvexPolytopeShape" => Kind::Polytope,
        "hknpSphereShape" => Kind::Ball,
        "hknpCapsuleShape" => Kind::Capsule,
        "hknpCompressedMeshShape" => {
            // Each item has the numbers of four corners. A convex shape among them has three equal ones in their place.
            let data = shape.get("data").unwrap().as_object().unwrap();
            let tree = data.get("meshTree").unwrap().as_object().unwrap();
            let parts = tree.get("primitives").unwrap().as_list().unwrap();
            if parts.bytes().chunks(4).any(|part| part[1] == part[2] && part[2] == part[3]) {
                Kind::MixedMesh
            } else {
                Kind::Mesh
            }
        }
        "hknpStaticCompoundShape" => Kind::FixedParts,
        "hknpDynamicCompoundShape" => Kind::MovingParts,
        "hknpScaledConvexShape" => Kind::Scaled,
        class => panic!("shapes of class {class} are not expected"),
    }
}
