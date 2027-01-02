//! What a book says, as the movie can show it.

use std::sync::Arc;

/// A text for the movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    /// The text with its tags.
    pub text: Arc<str>,
    /// The files of the pictures in it, in their order.
    pub pictures: Vec<String>,
}

/// Prepares the text of a book.
///
/// The movie needs single quotation marks in tags, and no returns beside the signs for a new line.
pub fn prepare(text: &str) -> Prepared {
    let mut prepared = String::with_capacity(text.len());
    let mut pictures = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let (before, tag) = rest.split_at(start);
        // A sign for "less than" is no tag, but counts as one until the next begins or ends.
        let end = tag[1..].find(['<', '>']).map_or(tag.len(), |end| end + 1);
        let (tag, behind) = tag.split_at(end);
        prepared.extend(before.chars().map(without_return));
        match picture(tag) {
            Some((place, file)) => {
                let named = normal(file);
                let is_path =
                    |part: &str| part.get(..PREFIX.len()).is_some_and(|part| part.eq_ignore_ascii_case(PREFIX));
                let name = if is_path(file) { &named[PREFIX.len()..] } else { &named };
                if !name.is_empty() {
                    pictures.push(name.to_owned());
                }
                let shown = if is_path(file) { format!("{}{name}", &file[..PREFIX.len()]) } else { named };
                prepared.extend(tag[..place].chars().map(in_tag));
                prepared.push_str(&shown);
                prepared.extend(tag[place + file.len()..].chars().map(in_tag));
            }
            None => prepared.extend(tag.chars().map(in_tag)),
        }
        rest = behind;
    }
    prepared.extend(rest.chars().map(without_return));
    Prepared { text: prepared.into(), pictures }
}

/// What movies write before the name of a picture that the game has.
const PREFIX: &str = "img://";

/// Where the file is named in a tag such as `<img src='img://Folder\Picture.dds'`, and its name.
fn picture(tag: &str) -> Option<(usize, &str)> {
    /// Where the name begins. The original takes nothing else there but `src` with a single space.
    const NAME: usize = "<img src='".len();

    let name = tag.strip_prefix("<img").and_then(|_| tag.get(NAME..))?;
    Some((NAME, &name[..name.find(['\'', '"'])?]))
}

/// The name of a file as archives have it.
fn normal(file: &str) -> String {
    file.to_ascii_lowercase().replace('/', "\\")
}

fn in_tag(letter: char) -> char {
    if letter == '"' { '\'' } else { without_return(letter) }
}

fn without_return(letter: char) -> char {
    if letter == '\r' { ' ' } else { letter }
}

#[cfg(test)]
mod tests {
    use super::prepare;

    #[test]
    fn quotation_marks_stay_outside_of_tags() {
        let prepared = prepare("\"Hello\"\r\n<font face=\"$Handwritten\">\"you\"</font>");
        assert_eq!(&*prepared.text, "\"Hello\" \n<font face='$Handwritten'>\"you\"</font>");
        assert!(prepared.pictures.is_empty());
    }

    #[test]
    fn pictures_are_found_by_their_files() {
        let prepared =
            prepare("a<img src=\"img://Textures/Interface/Note.DDS\" height='9'>b<img src='Plain.png'><img>");
        assert_eq!(prepared.pictures, ["textures\\interface\\note.dds", "plain.png"]);
        let text = "a<img src='img://textures\\interface\\note.dds' height='9'>b<img src='plain.png'><img>";
        assert_eq!(&*prepared.text, text);
        assert_eq!(prepare("5 < 6 <img src='a.dds'>").pictures, ["a.dds"]);
        // Neither a name that does not end nor an empty one is a file.
        assert!(prepare("<img src='a.dds").pictures.is_empty());
        assert!(prepare("<img src='' /><img src='img://'/>").pictures.is_empty());
    }
}
