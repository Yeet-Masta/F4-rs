//! Puts classes of our own into a movie.

use std::{fs, sync::OnceLock};

use ruffle_core::swf::{
    self, DoAbc2, DoAbc2Flag, FileAttributes, PlaceObject, PlaceObjectAction, Sprite, SwfStr, SymbolClassLink, Tag,
};

/// The files with our classes, and where packages expect them.
const SOURCES: [(&str, &str); 6] = [
    ("Questions.as", include_str!("../actionscript/Questions.as")),
    ("scaleform/gfx/DisplayObjectEx.as", include_str!("../actionscript/scaleform/gfx/DisplayObjectEx.as")),
    ("scaleform/gfx/Extensions.as", include_str!("../actionscript/scaleform/gfx/Extensions.as")),
    ("scaleform/gfx/FocusManager.as", include_str!("../actionscript/scaleform/gfx/FocusManager.as")),
    ("scaleform/gfx/InteractiveObjectEx.as", include_str!("../actionscript/scaleform/gfx/InteractiveObjectEx.as")),
    ("scaleform/gfx/TextFieldEx.as", include_str!("../actionscript/scaleform/gfx/TextFieldEx.as")),
];

/// The class that answers questions.
const QUESTIONS: &str = "Questions";

/// Our classes in the form in which movies have them. Ruffle brings the compiler, which needs Java.
fn classes() -> &'static [u8] {
    static CLASSES: OnceLock<Vec<u8>> = OnceLock::new();
    CLASSES.get_or_init(|| {
        let folder = tempfile::tempdir().expect("a folder for the compiler can be made");
        let mut arguments = vec!["-AS3", "-optimize", "-import", ruffle_core::PLAYERGLOBAL_ABC_PATH];
        for (name, source) in SOURCES {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().expect("it is in the folder")).expect("folders can be made");
            fs::write(path, source).expect("the sources can be written");
        }
        // A file is compiled after those that it needs.
        for name in [1, 4, 5, 3, 2].map(|index| SOURCES[index].0) {
            arguments.extend(["-in", name]);
        }
        arguments.push(SOURCES[0].0);
        let mut config = asc::AscConfig::new(arguments);
        config.working_directory(folder.path());
        asc::run_asc(config).expect("Java runs the compiler, and our classes have no errors");
        fs::read(folder.path().join(QUESTIONS).with_extension("abc")).expect("the compiler has written the classes")
    })
}

/// Adds our classes to a movie, in front of its own, and something of the class `Questions` to its first frame.
///
/// The first class of a name counts, so that ours take the place of the empty ones that movies bring for Scaleform's.
pub fn added_to(movie: &[u8]) -> Result<Vec<u8>, swf::error::Error> {
    /// Movies number their things from 1, and none has so many.
    const THING: u16 = u16::MAX - 1;
    /// In front of everything.
    const DEPTH: u16 = u16::MAX / 4;

    let movie = swf::decompress_swf(movie)?;
    let version = movie.header.version();
    // The attributes have to stay the first tag.
    let mut reader = swf::read::Reader::new(&movie.data, version);
    let attributes = match reader.read_tag()? {
        Tag::FileAttributes(attributes) => attributes,
        _ => {
            reader = swf::read::Reader::new(&movie.data, version);
            FileAttributes::empty()
        }
    };
    let name = SwfStr::from_utf8_str(QUESTIONS);
    let additions = [
        Tag::FileAttributes(attributes),
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::LAZY_INITIALIZE, name, data: classes() }),
        Tag::DefineSprite(Sprite { id: THING, num_frames: 1, tags: vec![Tag::ShowFrame] }),
        Tag::SymbolClass(vec![SymbolClassLink { id: THING, class_name: name }]),
        Tag::PlaceObject(Box::new(PlaceObject {
            version: 2,
            action: PlaceObjectAction::Place(THING),
            depth: DEPTH,
            matrix: None,
            color_transform: None,
            ratio: None,
            name: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: None,
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        })),
    ];
    let mut tags = Vec::new();
    for tag in &additions {
        swf::write::write_tag(tag, version, &mut tags)?;
    }
    tags.extend_from_slice(reader.get_ref());
    let mut result = Vec::new();
    swf::write::write_swf_raw_tags(movie.header.swf_header(), &tags, &mut result)?;
    Ok(result)
}
