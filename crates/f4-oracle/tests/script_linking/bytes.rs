//! Changes the bytes of a compiled script.

/// What a script says about its source for people.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    /// Groups of properties: the class, the group, its flags and its properties.
    pub groups: Vec<(String, String, u32, Vec<String>)>,
    /// Orders of structs: the class, the struct and its members.
    pub orders: Vec<(String, String, Vec<String>)>,
    /// What the bits of flags mean.
    pub flags: Vec<(String, u8)>,
}

/// Where the parts of a file begin.
pub struct Parts {
    /// The number of names.
    names: usize,
    /// Whether there are notes about the source, and these.
    pub debug: usize,
    /// The number of flags, behind the notes.
    flags: usize,
}

fn short(data: &[u8], at: &mut usize) -> usize {
    let number = u16::from_le_bytes([data[*at], data[*at + 1]]);
    *at += 2;
    number.into()
}

fn text(data: &[u8], at: &mut usize) -> String {
    let length = short(data, at);
    *at += length;
    String::from_utf8(data[*at - length..*at].to_vec()).unwrap()
}

/// Finds the parts of a file that the tests have written themselves, and its names.
pub fn parts(file: &[u8]) -> (Parts, Vec<String>) {
    /// The magic number, the version, the game and the time.
    const HEADER: usize = 16;
    let mut at = HEADER;
    (0..3).for_each(|_| _ = text(file, &mut at));
    let names = at;
    let count = short(file, &mut at);
    let list = (0..count).map(|_| text(file, &mut at)).collect();
    let debug = at;
    at += 1 + 8;
    for _ in 0..short(file, &mut at) {
        // Three names and what it is for.
        at += 3 * 2 + 1;
        at += 2 * short(file, &mut at);
    }
    for head in [3 * 2 + 4, 2 * 2] {
        for _ in 0..short(file, &mut at) {
            at += head;
            at += 2 * short(file, &mut at);
        }
    }
    (Parts { names, debug, flags: at }, list)
}

/// Puts these notes into a file in the place of its own.
pub fn annotate(file: &[u8], notes: &Notes) -> Vec<u8> {
    let (parts, mut names) = parts(file);
    let mut number = |name: &str| {
        let place = names.iter().position(|old| old == name).unwrap_or_else(|| {
            names.push(name.into());
            names.len() - 1
        });
        (place as u16).to_le_bytes()
    };
    let length = |count: usize| (count as u16).to_le_bytes();

    // They are there, the source was changed at no time, and the lines of no function are known.
    let mut debug = vec![1];
    debug.extend([0; 8 + 2]);
    debug.extend(length(notes.groups.len()));
    for (class, group, flags, properties) in &notes.groups {
        debug.extend([number(class), number(group), number("")].concat());
        debug.extend(flags.to_le_bytes());
        debug.extend(length(properties.len()));
        properties.iter().for_each(|property| debug.extend(number(property)));
    }
    debug.extend(length(notes.orders.len()));
    for (class, name, members) in &notes.orders {
        debug.extend([number(class), number(name), length(members.len())].concat());
        members.iter().for_each(|member| debug.extend(number(member)));
    }
    debug.extend(length(notes.flags.len()));
    for (flag, bit) in &notes.flags {
        debug.extend(number(flag));
        debug.push(*bit);
    }

    let mut changed = file[..parts.names].to_vec();
    changed.extend(length(names.len()));
    for name in &names {
        changed.extend(length(name.len()));
        changed.extend(name.as_bytes());
    }
    changed.extend(debug);
    // Its own flags are none.
    changed.extend(&file[parts.flags + 2..]);
    changed
}
