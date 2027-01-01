//! Swapped materials.

use std::{collections::HashSet, ffi::c_void};

use f4_formats::plugin::{Fields, Tag};
use f4_forms::{FormType, material::MaterialSwap};
use f4_oracle::{game::game, records::GameForm};

use crate::{Special, compare, each_record, field, read};

pub const SPECIAL: Special = Special::NONE;

#[test]
#[ignore = "needs the game's executable and files"]
fn materials_are_swapped_the_same_way() {
    type Get<R> = unsafe extern "win64" fn(*const c_void, &usize, &mut usize) -> R;
    const NAME: usize = 0x1_41b4_1d40;
    const MATERIAL: usize = 0x1_402d_67e0;
    const COLOR: usize = 0x1_402d_6ad0;

    // Real materials for the patterns, some of which are only like a part of them.
    let mut materials = HashSet::new();
    each_record(
        |tag| tag == MaterialSwap::TAG,
        |record| {
            for field in Fields::new(&record.data().unwrap()) {
                let field = field.unwrap();
                if matches!(&field.tag.0, b"BNAM" | b"SNAM") && field.data.contains(&b'*') {
                    let path = String::from_utf8(field.data.to_vec()).unwrap();
                    materials.extend(["", "02", r"a\*"].map(|any| path.trim_end_matches('\0').replace('*', any)));
                }
            }
        },
    );
    let own = [
        ("a*b*c", "x*y*z"),
        ("*b", "x*y"),
        ("a*", "*x*"),
        ("*b*", "*"),
        ("a?", "x*"),
        ("a*b", "x*y*z*w"),
        ("a[bc]", "none"),
        ("a", "exact"),
        ("a**c", "**x"),
        ("*", "all*"),
    ];
    let texts = ["a", "ab", "AC", "abc", "aXbYc", "xab", "xaBcb", "abab", "", "b", "ac"];
    let own_records: Vec<_> = own
        .iter()
        .map(|(from, to)| {
            let [from, to] = [from, to].map(|text| [text.as_bytes(), &[0]].concat());
            [field(Tag(*b"BNAM"), &from), field(Tag(*b"SNAM"), &to)].concat()
        })
        .collect();

    let mut count = 0;
    let materials: Vec<_> = materials.iter().map(String::as_str).collect();
    let mut check = |ours: &MaterialSwap, theirs: &GameForm, materials: &[&str]| {
        // Locking the game for each material would take most of the time.
        let game = game();
        for &material in materials {
            // Which of some patterns counts depends on memory.
            let is_like =
                |from: &str| from.eq_ignore_ascii_case(material) || f4_core::wildcard::matches(material, from);
            if ours.swaps.iter().filter(|swap| is_like(&swap.from)).count() > 1 && ours.color(material).is_none() {
                continue;
            }
            let form = theirs.address as *const c_void;
            let text = std::ffi::CString::new(material).unwrap();
            let (mut name, mut to) = (0, 0);
            // SAFETY: the signatures are those of the original, for which a text is one pointer.
            let (is_found, to, color) = unsafe {
                game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(NAME)(&mut name, text.as_ptr());
                let is_found = game.function::<Get<bool>>(MATERIAL)(form, &name, &mut to);
                let color = game.function::<unsafe extern "win64" fn(*const c_void, &usize) -> f32>(COLOR)(form, &name);
                (is_found, game.text((&raw const to).addr()), color)
            };
            let swapped = ours.material(material);
            assert_eq!(swapped.is_some(), is_found, "{material} {ours:?}");
            // If the game had the same text before in other case, it uses that.
            assert!(swapped.unwrap_or_default().eq_ignore_ascii_case(&to), "{material} {to} {ours:?}");
            assert_eq!(ours.color(material).unwrap_or(f32::MAX).to_bits(), color.to_bits());
            count += 1;
        }
    };
    compare::<MaterialSwap>(&[b"BNAM", b"SNAM", b"FNAM"], &[], true, |ours, theirs| {
        let own: Vec<_> = ours.data.swaps.iter().map(|swap| &*swap.from).collect();
        check(&ours.data, theirs, &own);
        if ours.data.swaps.iter().any(|swap| swap.from.contains('*')) {
            check(&ours.data, theirs, &materials);
        }
    });
    let color = field(Tag(*b"CNAM"), &0.5f32.to_le_bytes());
    for record in &own_records {
        // The same material twice, fields in another order, and a pattern after another material.
        for record in [
            record.clone(),
            [&record[..], record].concat(),
            [&color[..], record].concat(),
            [&record[..], &color, record].concat(),
            [&record[..], &color, &own_records[7]].concat(),
        ] {
            let theirs = game().load_form(MaterialSwap::TAG, 131, &record);
            check(&read::<MaterialSwap>(131, &record, None).data, &theirs, &texts);
        }
    }
    println!("{count} materials");
}
