//! What Scaleform has beyond Flash.

use std::{cell::Cell, rc::Rc};

use ruffle_core::{
    context::UpdateContext,
    external::{ExternalInterfaceProvider, Value},
    swf::{
        self, Compression, DoAbc2, DoAbc2Flag, FileAttributes, PlaceObject, PlaceObjectAction, Sprite, SwfStr,
        SymbolClassLink, Tag, error::Error,
    },
};

use crate::texts::Words;

/// The package `scaleform.gfx` and the class `Beginning`, which `build.rs` has compiled.
const CLASSES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Beginning.abc"));

/// Adds what Scaleform has beyond Flash to a movie: classes in front of its own, and a `Beginning` in its first frame.
///
/// The first class of a name counts, so that ours take the place of the empty ones that movies bring along.
pub fn with_scaleform(movie: &[u8]) -> Result<Vec<u8>, Error> {
    /// Movies number their things from 1, and none of the game's has so many.
    const NUMBER: u16 = u16::MAX - 1;
    /// In front of everything.
    const DEPTH: u16 = 16_000;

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
    let name = SwfStr::from_utf8_str("Beginning");
    let additions = [
        Tag::FileAttributes(attributes),
        Tag::DoAbc2(DoAbc2 { flags: DoAbc2Flag::LAZY_INITIALIZE, name, data: CLASSES }),
        Tag::DefineSprite(Sprite { id: NUMBER, num_frames: 1, tags: vec![Tag::ShowFrame] }),
        Tag::SymbolClass(vec![SymbolClassLink { id: NUMBER, class_name: name }]),
        Tag::PlaceObject(Box::new(PlaceObject {
            version: 2,
            action: PlaceObjectAction::Place(NUMBER),
            depth: DEPTH,
            matrix: None,
            color_transform: None,
            ratio: None,
            name: Some(name),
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
    // Ruffle reads it at once, so that compression would only take time.
    let header = swf::Header { compression: Compression::None, ..movie.header.swf_header().clone() };
    swf::write::write_swf_raw_tags(&header, &tags, &mut result)?;
    Ok(result)
}

/// Answers what our changes in Ruffle and our ActionScript ask the program.
pub struct Program {
    /// Whether clips that cannot be seen stop. Some movies want this.
    is_invisible_stopped: Cell<bool>,
    words: Rc<dyn Words>,
}

impl Program {
    pub fn new(words: Rc<dyn Words>) -> Self {
        Self { is_invisible_stopped: Cell::default(), words }
    }
}

impl ExternalInterfaceProvider for Program {
    fn call_method(&self, _: &mut UpdateContext<'_>, name: &str, arguments: &[Value]) -> Value {
        match (name, arguments) {
            ("noInvisibleAdvance", []) => Value::Bool(self.is_invisible_stopped.get()),
            ("setNoInvisibleAdvance", [Value::Bool(is_stopped)]) => {
                self.is_invisible_stopped.set(*is_stopped);
                Value::Null
            }
            // What a text that begins with `$` stands for. Without an answer it stays as it is.
            ("translate", [Value::String(text)]) => self.words.shown_for(text).map_or(Value::Null, Value::String),
            // Movies can also call the page around them, which the game does not have.
            _ => Value::Null,
        }
    }

    fn on_callback_available(&self, _: &str) {}

    fn get_id(&self) -> Option<String> {
        None
    }
}
