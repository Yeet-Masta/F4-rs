//! What the editor found out about what can be seen from where: that every file can be read, and that we see what the
//! game's own library does.

#[path = "visibility/library.rs"]
mod library;

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::visibility::{TreeNode, VisibilityMap};
use f4_oracle::{
    data::{archives, check_archived, path_of},
    game::game,
};
use f4_render::{
    View,
    visibility::{VisibilitySettings, Visible},
};
use glam::{Mat3, Vec3};

use self::library::{MuchRoom, Original, Question, random_box, random_question};

/// The usual CRC-32C, which these files have in their header, of all that follows it.
fn checksum(data: &[u8]) -> u32 {
    /// The polynomial with its bits in reverse.
    const POLYNOMIAL: u32 = 0x82f6_3b78;

    let table: [u32; 256] = std::array::from_fn(|byte| {
        (0..8).fold(byte as u32, |crc, _| if crc & 1 == 1 { crc >> 1 ^ POLYNOMIAL } else { crc >> 1 })
    });
    !data.iter().fold(!0, |crc, &byte| table[usize::from(crc as u8 ^ byte)] ^ crc >> 8)
}

#[test]
#[ignore = "needs the game's files"]
fn every_map_can_be_read() {
    let count = check_archived(".uvd", |_, contents| {
        if contents[4..8] != checksum(&contents[8..]).to_le_bytes() {
            return Err("the checksum is another one".into());
        }
        // This fails if a single byte is left.
        let map = VisibilityMap::read(&contents).map_err(|error| error.to_string())?;
        // A map that hides nothing would be of no use, but a few cells are empty.
        if map.objects.is_empty() && contents.len() > 0x1_0000 {
            return Err("no objects".into());
        }
        Ok(())
    });
    assert!(count >= 966, "only {count}");
}

#[test]
#[ignore = "needs the game and its files"]
fn nothing_that_the_game_sees_is_missing() {
    /// How many cells to look at, and how often in each.
    const CELLS: usize = 200;
    const LOOKS: usize = 40;
    /// How many things that move to look for each time.
    const BOXES: usize = 20;

    let mut game = game();
    let _room = MuchRoom::new(&mut game);
    let archives = archives();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let maps: Vec<_> = entries.filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".uvd")).collect();
    let mut random = Random::new(20);
    let (mut cells, mut looks, mut same, mut outside) = (0, 0, 0, 0);
    let (mut boxes, mut more_boxes) = ([0; 2], 0);
    let (mut theirs_seen, mut ours_seen, mut objects) = (0, 0, 0);
    // An odd step, so that all archives and kinds of cells get their turn.
    let step = (maps.len() / CELLS).max(1) | 1;
    for (archive, entry) in (0..step).flat_map(|first| maps.iter().skip(first).step_by(step)) {
        let file = archive.read(entry).unwrap();
        let map = VisibilityMap::read(&file).unwrap();
        let leaves = map.tiles.iter().zip(&map.tree.nodes).filter(|(_, node)| matches!(node, TreeNode::Leaf(_)));
        let tiles: Vec<_> =
            leaves.filter_map(|(tile, _)| tile.as_ref()).filter(|tile| !tile.cells.is_empty()).collect();
        if tiles.is_empty() || map.objects.len() < 20 {
            continue;
        }
        let mut original = Original::new(&game, &file, map.objects.len());
        for _ in 0..LOOKS {
            let question = random_question(&map, &tiles, &mut random);
            let theirs = original.look(&question);
            let view = View::new(&question.camera, &question.frustum);
            let ours = Visible::new(&map, &view, &question.settings, |door| question.doors[door]);
            looks += 1;
            let (Some(theirs), Some(ours)) = (&theirs, &ours) else {
                // Where the game has no cell, it sees nothing or gives up. We may still have one just beside the camera.
                let sees_any = theirs.is_some_and(|theirs| theirs.contains(&true));
                assert!(!sees_any, "{}: only the game finds {:?}", path_of(entry), question.camera);
                outside += 1;
                continue;
            };
            let missing = theirs.iter().zip(&ours.objects).filter(|&(&theirs, &ours)| theirs && !ours).count();
            assert_eq!(missing, 0, "{}: {:?} with {:?}", path_of(entry), question.camera, question.settings);
            let [count, our_count] =
                [theirs, &ours.objects].map(|seen| seen.iter().filter(|&&is_seen| is_seen).count());
            for _ in 0..BOXES {
                let bounds = random_box(&map, question.camera.translation, &mut random);
                let (theirs, ours) = (original.sees(&bounds), ours.sees(&bounds));
                let context = || format!("{}: {:?} with {:?}", path_of(entry), question.camera, question.settings);
                assert!(ours || !theirs, "{bounds:?} is missing, {}", context());
                boxes[usize::from(theirs)] += 1;
                more_boxes += usize::from(ours && !theirs);
            }
            same += usize::from(count == our_count);
            theirs_seen += count;
            ours_seen += our_count;
            objects += theirs.len();
        }
        cells += 1;
        if cells == CELLS {
            break;
        }
    }
    let result = format!(
        "{looks} looks in {cells} cells, {outside} from a wall, {same} with the same objects; the game sees {theirs_seen} \
         of {objects}, we {ours_seen}; boxes that the game does not see and sees: {boxes:?}, we see {more_boxes} more"
    );
    assert!(cells >= 50 && looks - outside >= 2000, "{result}");
    // To see everything would be right as well, but of no use.
    assert!(same * 10 >= (looks - outside) * 9 && ours_seen * 100 <= theirs_seen * 101, "{result}");
    assert!(theirs_seen * 5 < objects, "{result}");
}

/// The library has little room for its pictures. When it runs out, it sees more than there is to see, and we do not.
#[test]
#[ignore = "needs the game and its files"]
fn only_a_lack_of_room_makes_the_game_see_more() {
    let mut game = game();
    let archives = archives();
    let mut entries =
        archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let (archive, entry) = entries
        .find(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with("dlcnukaworld.esm\\0001092a.uvd"))
        .expect("DLCNukaWorld's main archive is there");
    let file = archive.read(entry).unwrap();
    let map = VisibilityMap::read(&file).unwrap();
    let rotation = Mat3::from_cols(
        Vec3::new(0.994_999_95, -0.044_474_26, -0.089_426_58),
        Vec3::new(0.098_623_11, 0.296_177_98, 0.950_027_4),
        Vec3::new(-0.015_765_581, -0.954_096_73, 0.299_083_3),
    );
    let question = Question {
        camera: Transform { rotation, translation: Vec3::new(-3775.0283, 3402.8862, 480.7342), scale: 1.0 },
        frustum: Frustum {
            left: -1.3565006,
            right: 1.3565006,
            top: 1.148039,
            bottom: -1.148039,
            near: 13.3155365,
            far: 353_840.0,
            orthographic: false,
        },
        settings: VisibilitySettings::default(),
        doors: [1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1].map(|is_open| is_open == 1).to_vec(),
    };
    let view = View::new(&question.camera, &question.frustum);
    let ours = Visible::new(&map, &view, &question.settings, |door| question.doors[door]).unwrap();
    let count_missing = |theirs: Vec<bool>| theirs.iter().zip(&ours.objects).filter(|&(&a, &b)| a && !b).count();

    let with_little_room = Original::new(&game, &file, map.objects.len()).look(&question).unwrap();
    assert_eq!(count_missing(with_little_room), 81);
    let _room = MuchRoom::new(&mut game);
    let with_much_room = Original::new(&game, &file, map.objects.len()).look(&question).unwrap();
    assert_eq!(count_missing(with_much_room), 0);
}
