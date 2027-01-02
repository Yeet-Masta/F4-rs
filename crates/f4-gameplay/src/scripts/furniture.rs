//! Functions of `Furniture`.

use f4_script::{Call, Natives, Object};

use super::{
    Basics,
    classes::{Form, Furniture},
    number, object,
};

/// Adds the functions of this class.
pub fn add_to<W: Basics>(natives: &mut Natives<W>) {
    natives.class::<Furniture>().method("GetAssociatedForm", associated_form);
}

/// `Form Function GetAssociatedForm() native`, such as the power armor that a frame is for.
fn associated_form<W: Basics>(_: &mut Call<'_>, world: &mut W, furniture: Object<Furniture>) -> Option<Object<Form>> {
    let (id, forms) = (number(furniture)?, world.forms());
    let of_terminal = || forms.terminals.get(id).map(|terminal| &terminal.data.furniture);
    let furniture = forms.furniture.get(id).map(|furniture| &furniture.data).or_else(of_terminal)?;
    object(furniture.associated)
}
