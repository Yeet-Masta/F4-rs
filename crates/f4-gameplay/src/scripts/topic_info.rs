//! Functions of `TopicInfo`: something that somebody says. Nearly every script for a conversation asks for its quest.

use f4_script::{Call, Natives, Object};

use super::{
    classes::{Quest, TopicInfo},
    link, number, object,
    topic::Talk,
};

/// Adds the functions of this class.
pub fn add_to<W: Talk>(natives: &mut Natives<W>) {
    natives.class::<TopicInfo>().method("GetOwningQuest", owning_quest).method("HasBeenSaid", has_been_said);
}

/// `Quest Function GetOwningQuest() native`: that of its topic.
fn owning_quest<W: Talk>(_: &mut Call<'_>, world: &mut W, answer: Object<TopicInfo>) -> Option<Object<Quest>> {
    let forms = world.forms();
    let topic = forms.answers.get(number(answer)?)?.data.topic?;
    object(forms.get(topic)?.data.quest)
}

/// `bool Function HasBeenSaid() native`
fn has_been_said<W: Talk>(_: &mut Call<'_>, world: &mut W, answer: Object<TopicInfo>) -> bool {
    link(Some(answer)).is_some_and(|answer| world.has_been_said(answer))
}
