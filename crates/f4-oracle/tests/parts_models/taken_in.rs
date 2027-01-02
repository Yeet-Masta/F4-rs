//! A mesh that is taken into another one: all links in all kinds of blocks go along.

use std::{collections::BTreeMap, fmt::Write};

use f4_formats::nif::{Block, Link, Nif};
use f4_oracle::data::{archives, path_of};

use super::things::sample;

/// What a block says, with each link this many blocks further.
fn shifted(block: &Block, by: usize) -> String {
    const LINK: &str = "Link(Some(";
    let text = format!("{block:?}");
    let mut parts = text.split(LINK);
    let mut shifted = parts.next().unwrap().to_owned();
    for part in parts {
        let (number, rest) = part.split_once(')').unwrap();
        write!(shifted, "{LINK}{}){rest}", number.parse::<usize>().unwrap() + by).unwrap();
    }
    shifted
}

#[test]
#[ignore = "needs the game's files"]
fn links_go_along() {
    /// A few of each class are enough.
    const MOST: usize = 4;
    const LARGEST: u64 = 100_000;
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut with_links = 0;
    let found = archives().into_iter().filter(|(path, _)| path.to_string_lossy().contains("Meshes"));
    for (_, archive) in found {
        let is_small = |path: &str| path.to_ascii_lowercase().ends_with(".nif");
        let entries = archive.entries().iter().filter(|entry| is_small(path_of(entry))).collect();
        for entry in sample(entries, 23) {
            let contents = archive.read(entry).unwrap();
            if contents.len() as u64 > LARGEST {
                continue;
            }
            let mesh = Nif::read(&contents).unwrap();
            let mut whole = Nif { blocks: mesh.blocks[..1].to_vec(), roots: vec![Link(Some(0))] };
            let roots = whole.append(mesh.clone());
            assert!(roots.iter().map(|root| root.0).eq(mesh.roots.iter().map(|root| root.0.map(|root| root + 1))));
            for (block, new) in mesh.blocks.iter().zip(&whole.blocks[1..]) {
                let count = seen.entry(block.kind()).or_default();
                *count += 1;
                if *count <= MOST {
                    let expected = shifted(block, 1);
                    with_links += usize::from(expected != format!("{block:?}"));
                    assert!(expected == format!("{new:?}"), "{}: {}", path_of(entry), block.kind());
                }
            }
        }
    }
    println!("{} classes, {with_links} blocks with links", seen.len());
    assert!(seen.len() > 70 && with_links > 150, "{} {with_links}", seen.len());
}
