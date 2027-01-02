//! Answers to questions, and the choice of one child of several.

use super::{
    By, Kind, Machine, Mind, Moment, NodeId, Number, Test, Then, Value,
    thread::{Choice, ThreadKey},
};

impl<M: Mind> Machine<M> {
    /// A number that is known from the start, or that a question asks for.
    pub(super) fn amount(
        &mut self,
        key: ThreadKey,
        number: &Number<M::Question, f32>,
        moment: &mut Moment<'_, M>,
    ) -> f32 {
        match number {
            Number::Fixed(number) => *number,
            Number::Asked(question) => {
                let (mind, mut here) = self.at(key, moment);
                mind.amount(question, &mut here)
            }
        }
    }

    /// A whole number that is known from the start, or that a question asks for.
    pub(super) fn whole(
        &mut self,
        key: ThreadKey,
        number: &Number<M::Question, u32>,
        moment: &mut Moment<'_, M>,
    ) -> u32 {
        match number {
            Number::Fixed(number) => *number,
            Number::Asked(question) => self.choice(key, question, moment),
        }
    }

    fn choice(&mut self, key: ThreadKey, question: &M::Question, moment: &mut Moment<'_, M>) -> u32 {
        let (mind, mut here) = self.at(key, moment);
        mind.choice(question, &mut here)
    }

    /// Whether something is true.
    pub(super) fn test(&mut self, key: ThreadKey, test: &Test<M::Question>, moment: &mut Moment<'_, M>) -> bool {
        match test {
            Test::Yes(question) => {
                let (mind, mut here) = self.at(key, moment);
                mind.test(question, &mut here)
            }
            Test::Not(other) => !self.test(key, other, moment),
            Test::Both(tests) => tests.iter().all(|test| self.test(key, test, moment)),
            Test::Either(tests) => tests.iter().any(|test| self.test(key, test, moment)),
            Test::Is(question, number) => self.choice(key, question, moment) == *number,
            Test::MoreThan(question, number) => self.choice(key, question, moment) > *number,
            Test::Above(question, number) => {
                let (mind, mut here) = self.at(key, moment);
                mind.amount(question, &mut here) > *number
            }
            Test::Below(question, number) => {
                let (mind, mut here) = self.at(key, moment);
                mind.amount(question, &mut here) < *number
            }
            Test::Chance(chance) => {
                let chance = self.amount(key, chance, moment);
                moment.random.unit() <= chance
            }
        }
    }

    /// The value of a node as a whole number.
    fn whole_value(&mut self, key: ThreadKey, node: NodeId, moment: &mut Moment<'_, M>) -> u32 {
        let forest = moment.forest;
        match &forest.node(node).value {
            Some(Value::Choice(number)) => self.whole(key, number, moment),
            Some(Value::Test(test)) => self.test(key, test, moment).into(),
            // `Forest::new` refuses both where somebody asks.
            Some(Value::Amount(_)) | None => 0,
        }
    }

    /// Whether the value of a node is not 0.
    pub(super) fn has_value(&mut self, key: ThreadKey, node: NodeId, moment: &mut Moment<'_, M>) -> bool {
        self.whole_value(key, node, moment) != 0
    }

    /// The value of a node as a chance or a weight.
    fn amount_value(&mut self, key: ThreadKey, node: NodeId, moment: &mut Moment<'_, M>) -> f32 {
        let forest = moment.forest;
        match &forest.node(node).value {
            Some(Value::Amount(number)) => self.amount(key, number, moment),
            // `Forest::new` refuses both where somebody asks.
            Some(Value::Choice(_) | Value::Test(_)) | None => 0.0,
        }
    }

    /// Chooses the next child of the node where a thread is, and goes there. Fails if there is none.
    pub(super) fn choose_next(
        &mut self,
        key: ThreadKey,
        node: NodeId,
        choice: &mut Choice,
        moment: &mut Moment<'_, M>,
    ) {
        let forest = moment.forest;
        let Kind::Choose { by, then } = forest.node(node).kind else { return };
        // Without a second try, nobody remembers the first.
        let last = if then == Then::End { None } else { choice.chosen };
        let chosen = self.choose(key, node, by, last, &mut choice.used, moment);
        choice.chosen = chosen;
        let thread = &mut self.threads[key];
        match chosen {
            Some(child) => thread.descend(child, forest),
            None => thread.fail(forest),
        }
    }

    /// Chooses a child. `last` is the place of the one before, and `used` has those that the dice have chosen so far.
    pub(super) fn choose(
        &mut self,
        key: ThreadKey,
        node: NodeId,
        by: By,
        last: Option<usize>,
        used: &mut u32,
        moment: &mut Moment<'_, M>,
    ) -> Option<usize> {
        let forest = moment.forest;
        let children = &forest.node(node).children;
        let next = last.map_or(0, |last| last + 1);
        match by {
            By::Order => (next < children.len()).then_some(next),
            By::Condition => (next..children.len()).find(|&place| self.has_value(key, children[place], moment)),
            By::Match => {
                let wanted = self.whole_value(key, node, moment);
                (next..children.len()).find(|&place| self.whole_value(key, children[place], moment) == wanted)
            }
            By::Place => {
                let place = self.whole_value(key, node, moment) as usize;
                (place < children.len()).then_some(place)
            }
            By::Coin => {
                let chance = self.amount_value(key, node, moment);
                Some((chance >= moment.random.unit()).into())
            }
            By::Chance => {
                let mut lucky = Vec::new();
                for (place, &child) in children.iter().enumerate() {
                    if *used & bit(place) == 0 {
                        let chance = self.amount_value(key, child, moment);
                        if moment.random.unit() <= chance {
                            lucky.push(place);
                        }
                    }
                }
                let chosen = *lucky.get(moment.random.below(lucky.len() as u32) as usize)?;
                *used |= bit(chosen);
                Some(chosen)
            }
            By::Weight => {
                let mut weights = Vec::new();
                for (place, &child) in children.iter().enumerate() {
                    if *used & bit(place) == 0 {
                        let weight = self.amount_value(key, child, moment);
                        if weight > 0.0 {
                            weights.push((place, weight));
                        }
                    }
                }
                let chosen = draw(&weights, moment)?;
                *used |= bit(chosen);
                Some(chosen)
            }
        }
    }
}

/// Draws one of several by their weights.
fn draw<M: Mind>(weights: &[(usize, f32)], moment: &mut Moment<'_, M>) -> Option<usize> {
    // Not `sum`, which begins with -0.
    let total = weights.iter().fold(0.0, |total, (_, weight)| total + weight);
    if total <= 0.0 {
        return None;
    }
    let mut left = moment.random.between(0.0, total);
    for &(place, weight) in weights {
        left -= weight;
        if left < 0.0 {
            return Some(place);
        }
    }
    // Rounding can leave a little.
    None
}

/// The bit for a child. There are 32 of them, which begin again after that.
fn bit(place: usize) -> u32 {
    1u32.wrapping_shl(place as u32)
}
