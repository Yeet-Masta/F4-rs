//! Functions of `Topic`: what people can talk about.

use f4_forms::{Link, answer::Answer, dialogue::DialogueBranch};
use f4_script::{Call, Natives, Object};

use super::{Basics, classes::Topic, number};

/// What is different about conversations than the plugins say.
pub trait Talk: Basics {
    /// Lets players begin with a branch of a conversation, and not only come to it from others.
    fn begin_with(&mut self, branch: Link<DialogueBranch>);

    /// Whether somebody has said this.
    fn has_been_said(&self, answer: Link<Answer>) -> bool;
}

/// Adds the functions of this class.
pub fn add_to<W: Talk>(natives: &mut Natives<W>) {
    natives.class::<Topic>().method("Add", add);
}

/// `Function Add() native`. Nothing happens if the topic is in no branch, where the original crashes.
fn add<W: Talk>(_: &mut Call<'_>, world: &mut W, topic: Object<Topic>) {
    let topic = number(topic).and_then(|topic| world.forms().topics.get(topic));
    if let Some(branch) = topic.and_then(|topic| topic.data.branch) {
        world.begin_with(branch);
    }
}
