//! Effects that stick to somebody, in and out of saves.

use f4_forms::{FormId, Link};

use super::{
    Clock, Effect, Effects, Entry, Number, People,
    cover::{self, Cover},
    lead::{Hold, Lead},
    model::{self, Model},
    saved::{Animation, Glow, Life, OwnLead, SavedEffect, SavedLead, Sticking},
};
use crate::temporary::glow::{self, Times};

/// How saves name somebody.
pub trait Names<K> {
    /// Their number.
    fn number(&self, who: K) -> FormId;

    /// Who has a number, if they are still there.
    fn find(&self, number: FormId) -> Option<K>;
}

/// An effect that stays as long as its lead has this for its lifetime.
const AS_LONG_AS_LEAD: f32 = -1.0;

impl<K: Copy + PartialEq, N: Copy + PartialEq, C: Copy + PartialEq> Effects<K, N, C> {
    /// What a save has of the effects in the world. Those are left out that come back with what made them.
    ///
    /// `animation` is for what the animations of a model do.
    pub fn save(&self, names: &impl Names<K>, animation: impl Fn(Number) -> Animation) -> Vec<SavedEffect> {
        let entries = self.sticking.iter().filter(|entry| entry.effect.is_saved());
        entries.map(|entry| save(entry, names, &animation)).collect()
    }

    /// The same for the one in a menu.
    pub fn save_in_menu(&self, names: &impl Names<K>, animation: impl Fn(Number) -> Animation) -> Vec<SavedEffect> {
        let entry = self.in_menu.iter().filter(|entry| entry.effect.is_saved());
        entry.map(|entry| save(entry, names, &animation)).collect()
    }

    /// Takes back an effect that a save has, unless it was on somebody who is gone. What is no model or glow on
    /// somebody belongs to others.
    ///
    /// Models and textures are loaded anew. Whether a glow is covered is a part of the save.
    pub fn load(&mut self, saved: &SavedEffect, cell: Option<C>, names: &impl Names<K>, people: &impl People<K>) {
        let (sticking, effect) = match saved {
            SavedEffect::Model(saved) => (&saved.sticking, load_model(saved, names)),
            SavedEffect::Glow(saved) => (&saved.sticking, load_cover(saved, names, people)),
            SavedEffect::Ground(_)
            | SavedEffect::WeaponBlood(_)
            | SavedEffect::Decal(_)
            | SavedEffect::SkinDecal(_)
            | SavedEffect::Burst(_)
            | SavedEffect::Debris(_)
            | SavedEffect::Falling(_)
            | SavedEffect::Other(_)
            | SavedEffect::Sticking(_)
            | SavedEffect::Summoning(_) => return,
        };
        let entry = Entry { number: Number(sticking.life.number), cell, effect };
        match &entry.effect {
            Effect::Cover(cover) if cover.flags.contains(cover::Flags::IN_MENU) => self.in_menu = Some(entry),
            effect if effect.target().is_some() => self.sticking.push(entry),
            _ => {}
        }
    }
}

impl<K, N> Effect<K, N> {
    /// Whether a save has it. Without a lead, it is about to end, and is saved as well.
    fn is_saved(&self) -> bool {
        let lead = match self {
            Self::Model(model) => &model.lead,
            Self::Cover(cover) => &cover.lead,
        };
        lead.as_ref().is_none_or(|lead| lead.is_saved)
    }
}

fn save<K: Copy, N, C>(
    entry: &Entry<K, N, C>,
    names: &impl Names<K>,
    animation: impl Fn(Number) -> Animation,
) -> SavedEffect {
    match &entry.effect {
        Effect::Model(model) => SavedEffect::Model(super::saved::Model {
            sticking: save_sticking(entry.number, &model.clock, model.target, model.lead.as_ref(), names),
            art: number_of(model.art),
            animation: animation(entry.number),
            flags: (model.flags - model::Flags::READY).bits(),
        }),
        Effect::Cover(cover) => {
            let Times { age, seen_for, progress, lifetime, is_over, covered_by } = cover.glow.times();
            let clock = Clock { age, lifetime, is_over };
            SavedEffect::Glow(Glow {
                sticking: save_sticking(entry.number, &clock, cover.target, cover.lead.as_ref(), names),
                progress,
                strength: 1.0,
                scale: 1.0,
                seen_for,
                flags: cover.flags.bits(),
                worn: FormId(0),
                shader: cover.shader.id,
                covered_by,
            })
        }
    }
}

fn save_sticking<K: Copy>(
    Number(number): Number,
    clock: &Clock,
    target: Option<K>,
    lead: Option<&Lead<K>>,
    names: &impl Names<K>,
) -> Sticking {
    let &Clock { age, lifetime, is_over } = clock;
    let who = |who: Option<K>| who.map_or(FormId(0), |who| names.number(who));
    let own = |lead: &Lead<K>| OwnLead {
        target: who(lead.target),
        shader: number_of(lead.shader),
        art: number_of(lead.art),
        facing: who(lead.facing),
    };
    Sticking {
        life: Life { lifetime: lifetime.unwrap_or(AS_LONG_AS_LEAD), age, is_begun: false, number },
        is_over,
        target: who(target),
        lead: match lead.filter(|lead| lead.is_saved) {
            None => SavedLead::Elsewhere,
            Some(lead) => match lead.hold {
                Hold::Camera { turns } => SavedLead::Camera { turns, own: own(lead) },
                Hold::Body | Hold::Part | Hold::Weapon => SavedLead::Own(own(lead)),
            },
        },
    }
}

fn number_of<T>(link: Option<Link<T>>) -> FormId {
    link.map_or(FormId(0), |link| link.id)
}

fn link_to<T>(number: FormId) -> Option<Link<T>> {
    (number != FormId(0)).then(|| Link::new(number))
}

fn load_lead<K>(saved: &SavedLead, names: &impl Names<K>) -> Option<Lead<K>> {
    let (own, turns) = match saved {
        SavedLead::Elsewhere => return None,
        SavedLead::Own(own) => (own, None),
        SavedLead::Camera { turns, own } => (own, Some(*turns)),
    };
    let lead = Lead::own(names.find(own.target), names.find(own.facing), false);
    let hold = turns.map_or(lead.hold, |turns| Hold::Camera { turns });
    let (art, shader) = (link_to(own.art), link_to(own.shader));
    Some(Lead { art, shader, hold, ends_with_cell: turns.is_some(), ..lead })
}

fn load_clock(saved: &Sticking) -> Clock {
    let Life { lifetime, age, .. } = saved.life;
    Clock { age, lifetime: Some(lifetime).filter(|&lifetime| lifetime >= 0.0), is_over: saved.is_over }
}

fn load_model<K: Copy, N>(saved: &super::saved::Model, names: &impl Names<K>) -> Effect<K, N> {
    let lead = load_lead(&saved.sticking.lead, names);
    Effect::Model(Model {
        target: names.find(saved.sticking.target),
        facing: lead.as_ref().and_then(|lead| lead.facing),
        art: link_to(saved.art),
        clock: load_clock(&saved.sticking),
        flags: model::Flags::from_bits_retain(saved.flags),
        lead,
    })
}

fn load_cover<K: Copy + PartialEq, N: Copy + PartialEq>(
    saved: &Glow,
    names: &impl Names<K>,
    people: &impl People<K>,
) -> Effect<K, N> {
    let Clock { age, lifetime, is_over } = load_clock(&saved.sticking);
    let &Glow { seen_for, progress, covered_by, .. } = saved;
    let shader = Link::new(saved.shader);
    let times = Times { age, seen_for, progress, lifetime, is_over, covered_by };
    let glow = glow::Glow::with_times(people.shader(shader), times);
    let flags = cover::Flags::from_bits_retain(saved.flags) - cover::Flags::LOADED - cover::Flags::STARTED;
    let lead = load_lead(&saved.sticking.lead, names);
    Effect::Cover(Cover::with_glow((lead, names.find(saved.sticking.target)), shader, glow, flags))
}

#[cfg(test)]
mod tests {
    use f4_forms::shader::EffectShader;

    use super::*;
    use crate::effects::saved::Block;

    /// Somebody's number is their letter.
    struct Letters;

    impl Names<char> for Letters {
        fn number(&self, who: char) -> FormId {
            FormId(who.into())
        }

        fn find(&self, number: FormId) -> Option<char> {
            char::from_u32(number.0).filter(char::is_ascii_lowercase)
        }
    }

    impl People<char> for EffectShader {
        fn can_have_several(&self, _: char) -> bool {
            false
        }

        fn shader(&self, _: Link<EffectShader>) -> &EffectShader {
            self
        }
    }

    fn animation(_: Number) -> Animation {
        Animation { layout: 68, contents: Block(vec![1, 2, 3]) }
    }

    #[test]
    fn effects_come_back_as_they_were() {
        let shader = EffectShader::default();
        let lead = |who| Lead { art: Some(Link::new(FormId(7))), ..Lead::own(Some(who), Some('z'), false) };
        let mut effects = Effects::<char, u8, u8>::default();
        let mut model = Model::new(lead('a'), Some(5.0), true);
        model.flags |= model::Flags::READY;
        effects.add(Number(3), Effect::Model(model), None, &shader);
        let times = Times { age: 1.0, seen_for: 2.0, progress: 3.0, lifetime: None, is_over: true, covered_by: 4 };
        let glow = glow::Glow::with_times(&shader, times);
        let started = cover::Flags::LOADED | cover::Flags::STARTED | cover::Flags::RESTARTS;
        let cover = Cover::with_glow((None, Some('b')), Link::new(FormId(9)), glow, started);
        effects.add(Number(4), Effect::Cover(cover), None, &shader);
        let weather = Model::new(Lead::of_weather('a', None, true), None, false);
        effects.add(Number(5), Effect::Model(weather), None, &shader);

        let saved = effects.save(&Letters, animation);
        let [SavedEffect::Model(model), SavedEffect::Glow(glow)] = saved.as_slice() else { panic!("{saved:?}") };
        assert_eq!((model.art, model.flags), (FormId(7), model::Flags::THIRD_PERSON.bits()));
        assert_eq!(model.sticking.life, Life { lifetime: 5.0, age: 0.0, is_begun: false, number: 3 });
        assert!(matches!(&model.sticking.lead, SavedLead::Own(own) if own.facing == FormId('z'.into())));
        assert_eq!((glow.sticking.life.lifetime, glow.sticking.life.age), (-1.0, 1.0));
        assert_eq!((glow.progress, glow.seen_for, glow.covered_by), (3.0, 2.0, 4));
        assert_eq!(glow.sticking.lead, SavedLead::Elsewhere);

        let mut loaded = Effects::<char, u8, u8>::default();
        saved.iter().for_each(|effect| loaded.load(effect, None, &Letters, &shader));
        let Some(Effect::Cover(cover)) = loaded.get(Number(4)) else { panic!("it is gone") };
        // Its textures have to be loaded again.
        assert_eq!((cover.glow.times(), cover.flags), (times, cover::Flags::RESTARTS));
        let Some(Effect::Model(model)) = loaded.get(Number(3)) else { panic!("it is gone") };
        assert_eq!((model.target, model.facing, model.clock.lifetime), (Some('a'), Some('z'), Some(5.0)));

        // Somebody who is not there any more.
        let mut nobody = saved[0].clone();
        if let SavedEffect::Model(model) = &mut nobody {
            model.sticking.target = FormId(1);
        }
        let mut loaded = Effects::<char, u8, u8>::default();
        loaded.load(&nobody, None, &Letters, &shader);
        assert_eq!(loaded.iter().count(), 0);
    }
}
