//! Faces that have no expressions, such as those of robots. Variables of their behavior graph move them.

use f4_core::name::Name;

/// A face that a behavior graph moves.
#[derive(Clone, Debug, PartialEq)]
pub struct VariableFace {
    variables: Vec<(Name, f32)>,
}

impl VariableFace {
    /// A face at rest. The `names` are those of the variables, in the order of the numbers of a spoken line.
    pub fn new(names: impl IntoIterator<Item = Name>) -> Self {
        Self { variables: names.into_iter().map(|name| (name, 0.0)).collect() }
    }

    /// Moves the face by the numbers of a line that is being said, or back to rest when there are none any more.
    ///
    /// Gives the variables to set in the graph, which are all of them or none. Lines with another number of values are
    /// for other faces and change nothing.
    pub fn update(&mut self, line: Option<&[f32]>) -> &[(Name, f32)] {
        let moves = match line {
            Some(line) => line.len() == self.variables.len(),
            None => self.variables.iter().any(|&(_, value)| value != 0.0),
        };
        if !moves {
            return &[];
        }
        for (index, (_, value)) in self.variables.iter_mut().enumerate() {
            *value = line.map_or(0.0, |line| line[index]);
        }
        &self.variables
    }
}
