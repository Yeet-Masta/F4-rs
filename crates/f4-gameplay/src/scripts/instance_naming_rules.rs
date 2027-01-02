//! Functions of `InstanceNamingRules`: how weapons and armor are named after their parts.

use std::collections::BTreeMap;

use f4_forms::{FormId, Forms, Link, part::NamingRules};
use f4_script::{Call, Natives, Object, native::Severity};

use super::{Basics, classes::InstanceNamingRules, link};

/// Rules that scripts changed.
pub trait ChangingRules: Basics {
    /// What scripts changed, to change it, and what the plugins say.
    fn merged_rules(&mut self) -> (&mut MergedRules, &Forms);
}

/// Rules for names to which scripts added those of others. Add-ons do so for the weapons of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergedRules(BTreeMap<FormId, Merged>);

/// Rules with those of others.
#[derive(Clone, Debug, Default, PartialEq)]
struct Merged {
    rules: NamingRules,
    sources: Vec<Link<NamingRules>>,
}

impl MergedRules {
    /// Adds all rules of `source` to `rules`, as both are now.
    pub fn merge(&mut self, rules: Link<NamingRules>, source: Link<NamingRules>, forms: &Forms) {
        let added = self.rules(source, forms).cloned().unwrap_or_default();
        let of_plugin = || forms.get(rules).map(|rules| rules.data.clone()).unwrap_or_default();
        let merged = self.0.entry(rules.id).or_insert_with(|| Merged { rules: of_plugin(), sources: Vec::new() });
        merged.rules.merge(&added);
        merged.sources.push(source);
    }

    /// The rules of a form with all that was added to them.
    pub fn rules<'a>(&'a self, rules: Link<NamingRules>, forms: &'a Forms) -> Option<&'a NamingRules> {
        let merged = self.0.get(&rules.id).map(|merged| &merged.rules);
        merged.or_else(|| forms.get(rules).map(|rules| &rules.data))
    }

    /// The forms whose rules were added to others, in this order. Saves have them.
    pub fn sources(&self, rules: Link<NamingRules>) -> &[Link<NamingRules>] {
        self.0.get(&rules.id).map_or(&[], |merged| &merged.sources)
    }
}

/// Adds the functions of this class.
pub fn add_to<W: ChangingRules>(natives: &mut Natives<W>) {
    natives.class::<InstanceNamingRules>().method("MergeWith", merge_with);
}

/// `Function MergeWith(InstanceNamingRules aSource) native`
fn merge_with<W: ChangingRules>(
    call: &mut Call<'_>,
    world: &mut W,
    rules: Object<InstanceNamingRules>,
    source: Option<Object<InstanceNamingRules>>,
) {
    let Some(source) = link(source) else {
        call.complain(Severity::Error, "Cannot merge an InstanceNamingRules form with a None object");
        return;
    };
    if let Some(rules) = link(Some(rules)) {
        let (merged, forms) = world.merged_rules();
        merged.merge(rules, source, forms);
    }
}
