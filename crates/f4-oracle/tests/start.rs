#![allow(warnings)]
//! x
use f4_oracle::game::{Game, game, text};
use std::{
    collections::BTreeMap,
    ffi::{CString, c_char, c_int, c_void},
    sync::{Mutex, MutexGuard, PoisonError},
};

#[derive(Default)]
struct Disk {
    files: BTreeMap<String, (String, Vec<u8>, u64)>,
    open: Vec<Option<(String, usize)>>,
    searches: Vec<Vec<(String, u32, u64, u64)>>,
}
static DISK: Mutex<Option<Disk>> = Mutex::new(None);
struct Guard(MutexGuard<'static, Option<Disk>>);
impl std::ops::Deref for Guard {
    type Target = Disk;
    fn deref(&self) -> &Disk {
        self.0.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for Guard {
    fn deref_mut(&mut self) -> &mut Disk {
        self.0.as_mut().unwrap()
    }
}
fn disk() -> Guard {
    Guard(DISK.lock().unwrap_or_else(PoisonError::into_inner))
}
const HANDLE: usize = 0x7000_0000;
fn key(path: &str) -> String {
    let path = path.replace('/', "\\").to_ascii_uppercase();
    let path = path.strip_prefix("C:\\GAME\\").unwrap_or(&path);
    path.split('\\').filter(|p| !p.is_empty() && *p != ".").collect::<Vec<_>>().join("\\").to_ascii_uppercase()
}
unsafe extern "win64" fn create(path: *const u8, _a: u32, _s: u32, _p: usize, _d: u32, _f: u32, _t: usize) -> usize {
    let path = unsafe { text(path) };
    let mut disk = disk();
    eprintln!("open {path}");
    if !disk.files.contains_key(&key(&path)) {
        return usize::MAX;
    }
    disk.open.push(Some((key(&path), 0)));
    HANDLE + disk.open.len() - 1
}
unsafe extern "win64" fn read(file: usize, to: *mut u8, size: u32, done: *mut u32, at: *const u32) -> c_int {
    let mut disk = disk();
    let (name, mut position) = disk.open[file - HANDLE].clone().unwrap();
    if !at.is_null() {
        position = unsafe { *at.add(4) } as usize
    }
    let data = &disk.files[&name].1;
    let rest = &data[position.min(data.len())..];
    let rest = &rest[..rest.len().min(size as usize)];
    unsafe {
        to.copy_from(rest.as_ptr(), rest.len());
        if !done.is_null() {
            *done = rest.len() as u32
        }
    }
    position += rest.len();
    disk.open[file - HANDLE].as_mut().unwrap().1 = position;
    1
}
unsafe extern "win64" fn size(file: usize, to: *mut u64) -> c_int {
    let disk = disk();
    let (name, _) = disk.open[file - HANDLE].as_ref().unwrap();
    unsafe { *to = disk.files[name].1.len() as u64 };
    1
}
unsafe extern "win64" fn seek(file: usize, by: i64, to: *mut i64, whence: u32) -> c_int {
    let mut disk = disk();
    let (name, position) = disk.open[file - HANDLE].clone().unwrap();
    let base = match whence {
        0 => 0,
        1 => position,
        _ => disk.files[&name].1.len(),
    } as i64;
    disk.open[file - HANDLE].as_mut().unwrap().1 = (base + by) as usize;
    if !to.is_null() {
        unsafe { *to = base + by }
    }
    1
}
extern "win64" fn close(file: usize) -> c_int {
    if let Some(at) = file.checked_sub(HANDLE)
        && let Some(place) = disk().open.get_mut(at)
    {
        *place = None
    }
    1
}
unsafe extern "win64" fn time(file: usize, a: *mut u64, b: *mut u64, c: *mut u64) -> c_int {
    let disk = disk();
    let (name, _) = disk.open[file - HANDLE].as_ref().unwrap();
    for to in [a, b, c] {
        if !to.is_null() {
            unsafe { to.write_unaligned(disk.files[name].2) }
        }
    }
    1
}
/// patterns with `*` and `?`
fn fits(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern, name) {
        ([], []) => true,
        ([b'*', rest @ ..], _) => (0..=name.len()).any(|skip| fits(rest, &name[skip..])),
        ([b'?', p @ ..], [_, n @ ..]) => fits(p, n),
        ([p, ps @ ..], [n, ns @ ..]) => p == n && fits(ps, ns),
        _ => false,
    }
}
unsafe fn fill(to: *mut u8, (name, attributes, size, time): &(String, u32, u64, u64)) {
    unsafe {
        to.write_bytes(0, 320);
        to.cast::<u32>().write(*attributes);
        for place in [4, 12, 20] {
            to.add(place).cast::<u64>().write_unaligned(*time)
        }
        to.add(28).cast::<u32>().write((size >> 32) as u32);
        to.add(32).cast::<u32>().write(*size as u32);
        to.add(44).copy_from(name.as_ptr(), name.len());
    }
}
unsafe extern "win64" fn first(pattern: *const u8, to: *mut u8) -> usize {
    let whole = unsafe { text(pattern) };
    let whole = key(&whole);
    eprintln!("find {whole}");
    let (folder, pattern) = whole.rsplit_once('\\').unwrap_or(("", &whole));
    let mut disk = disk();
    let mut found = BTreeMap::new();
    for (path, (real, data, time)) in &disk.files {
        let rest = if folder.is_empty() {
            Some(&path[..])
        } else {
            path.strip_prefix(folder).and_then(|p| p.strip_prefix('\\'))
        };
        let Some(rest) = rest else { continue };
        let name = &real[real.len() - rest.len()..];
        let (name, attributes, size) = match name.split_once('\\') {
            Some((name, _)) => (name, 16, 0),
            None => (name, 32, data.len() as u64),
        };
        if fits(pattern.as_bytes(), name.to_ascii_uppercase().as_bytes()) {
            found.insert(name.to_ascii_uppercase(), (name.to_owned(), attributes, size, *time));
        }
    }
    let mut found: Vec<_> = found.into_values().rev().collect();
    let Some(one) = found.pop() else { return usize::MAX };
    unsafe { fill(to, &one) };
    disk.searches.push(found);
    HANDLE * 2 + disk.searches.len() - 1
}
unsafe extern "win64" fn next(search: usize, to: *mut u8) -> c_int {
    let Some(one) = disk().searches[search - HANDLE * 2].pop() else { return 0 };
    unsafe { fill(to, &one) };
    1
}
unsafe extern "win64" fn module(_: usize, to: *mut u8, _: u32) -> u32 {
    let name = b"C:\\Game\\Fallout4.exe\0";
    unsafe { to.copy_from(name.as_ptr(), name.len()) };
    name.len() as u32 - 1
}
unsafe extern "win64" fn current(_: u32, to: *mut u8) -> u32 {
    let name = b"C:\\Game\0";
    unsafe { to.copy_from(name.as_ptr(), name.len()) };
    name.len() as u32 - 1
}
unsafe extern "win64" fn attributes(path: *const u8, _: u32, to: *mut u8) -> c_int {
    let path = key(&unsafe { text(path) });
    eprintln!("attributes {path}");
    let disk = disk();
    let (kind, size, time) = match disk.files.get(&path) {
        Some((_, data, time)) => (32, data.len() as u64, *time),
        None if disk.files.keys().any(|other| other.strip_prefix(&path).is_some_and(|rest| rest.starts_with('\\'))) => {
            (16, 0, 0)
        }
        None => return 0,
    };
    unsafe {
        to.cast::<u32>().write(kind);
        for place in [4, 12, 20] {
            to.add(place).cast::<u64>().write_unaligned(time)
        }
        to.add(28).cast::<u32>().write((size >> 32) as u32);
        to.add(32).cast::<u32>().write(size as u32);
    }
    1
}
extern "win64" fn last_error() -> u32 {
    2
}
extern "win64" fn end(_: usize) -> c_int {
    1
}

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    use f4_formats::archive::PathHash;
    let mut data = b"BTDX\x01\0\0\0GNRL".to_vec();
    data.extend((files.len() as u32).to_le_bytes());
    data.extend([0; 8]);
    let mut at = data.len() + files.len() * 36;
    for (path, contents) in files {
        let hash = PathHash::new(path);
        for number in
            [hash.file, hash.extension, hash.folder, 0x10_0100, at as u32, 0, 0, contents.len() as u32, 0xbaad_f00d]
        {
            data.extend(number.to_le_bytes())
        }
        at += contents.len();
    }
    for (_, contents) in files {
        data.extend(contents.as_bytes())
    }
    data
}

fn link(game: &mut Game) {
    for (place, function) in [
        (0x1_42c1_73b8_usize, create as *const c_void),
        (0x1_42c1_73d8, read as _),
        (0x1_42c1_73b0, size as _),
        (0x1_42c1_7390, seek as _),
        (0x1_42c1_73a8, time as _),
        (0x1_42c1_7568, first as _),
        (0x1_42c1_7168, next as _),
        (0x1_42c1_7570, end as _),
        (0x1_42c1_7458, module as _),
        (0x1_42c1_7560, last_error as _),
        (0x1_42c1_7508, close as _),
        (0x1_42c1_7588, attributes as _),
        (0x1_42c1_7348, current as _),
    ] {
        unsafe { *game.global(place) = function }
    }
    let _ = close;
}

#[test]
#[ignore = "needs the game's executable"]
fn trial() {
    let mut game = game();
    let mut d = Disk::default();
    for (path, data) in [
        ("Fallout4.ccc", b"CCone.esl\r\nccTwo.esm\r\n".to_vec()),
        ("Data\\A.ba2", archive(&[("strings\\a.txt", "first"), ("meshes\\b.nif", "first")])),
        ("Data\\B.ba2", archive(&[("strings\\a.txt", "second")])),
        ("Data\\Meshes\\b.nif", b"loose".to_vec()),
    ] {
        d.files.insert(key(path), (path.into(), data, 5));
    }
    *DISK.lock().unwrap() = Some(d);
    link(&mut game);
    type One = unsafe extern "win64" fn(*const c_char);
    let t = |s: &str| CString::new(s).unwrap().into_raw().cast_const();
    unsafe {
        game.function::<unsafe extern "win64" fn(bool)>(0x1_41b7_cf20)(false);
        eprintln!("inited");
        game.function::<One>(0x1_41b7_d230)(t("DATA"));
        game.function::<unsafe extern "win64" fn()>(0x1_4292_be40)();
        eprintln!("ccc {}", *game.global::<u32>(0x1_4673_3988));
        let list = game.function::<unsafe extern "win64" fn(*const c_char, usize, usize)>(0x1_41b7_d9d0);
        let exists = game.function::<unsafe extern "win64" fn(*const c_char, usize) -> bool>(0x1_41b7_d650);
        eprintln!("exists {} {}", exists(t("strings\\a.txt"), 0), exists(t("meshes\\b.nif"), 0));
        list(t("A.ba2, B.ba2"), 0, 0);
        eprintln!("exists {} {}", exists(t("strings\\a.txt"), 0), exists(t("meshes\\b.nif"), 0));
        game.function::<unsafe extern "win64" fn(*const c_char, *const c_char, usize)>(0x1_41b7_db30)(
            t("MESHES\\"),
            t("data\\"),
            0,
        );
        for p in ["strings\\a.txt", "meshes\\b.nif"] {
            let mut stream: *mut *const usize = std::ptr::null_mut();
            let r = game
                .function::<unsafe extern "win64" fn(*const c_char, *mut *mut *const usize, bool, usize) -> u32>(
                    0x1_41b7_d440,
                )(t(p), &mut stream, false, 0);
            eprintln!("{p}: {r} {stream:?}");
            let vt = *stream;
            let open: unsafe extern "win64" fn(*mut *const usize) -> u32 = std::mem::transmute(*vt.add(1));
            let rd: unsafe extern "win64" fn(*mut *const usize, *mut u8, u64, *mut u64) -> u32 =
                std::mem::transmute(*vt.add(6));
            let mut b = [0_u8; 50];
            let mut n = 0;
            eprintln!(
                "open {} read {} {:?}",
                open(stream),
                rd(stream, b.as_mut_ptr(), 5, &mut n),
                String::from_utf8_lossy(&b[..n as usize])
            );
        }
    }
}
