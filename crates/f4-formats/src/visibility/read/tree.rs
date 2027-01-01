use super::{Header, Sections, expect, position};
use crate::{
    Result,
    reader::Reader,
    visibility::{Bounds, Tree, TreeNode, bits::Bits},
};

/// What a list of where boxes are cut has for leaves.
const NOT_CUT: [f32; 2] = [0.0, f32::MAX];

/// Where a tree is, and the numbers that its leaves have.
pub(super) struct TreeHeader {
    /// How many bits such a number has.
    pub(super) width: u32,
    pub(super) node_count: usize,
    nodes_at: usize,
    pub(super) map_at: usize,
    cut_count: usize,
    cuts_at: usize,
}

impl TreeHeader {
    pub(super) fn read(reader: &mut Reader) -> Result<Self> {
        let [nodes, nodes_at, map_at, cut_count, cuts_at] = reader.read::<[u32; 5]>()?;
        Ok(Self {
            width: nodes & 0x1f,
            node_count: (nodes >> 5) as usize,
            nodes_at: position(nodes_at),
            map_at: position(map_at),
            cut_count: cut_count as usize,
            cuts_at: position(cuts_at),
        })
    }

    /// Reads a tree. All places are relative to `start`.
    pub(super) fn read_tree(&self, file: &mut Sections, start: usize) -> Result<Tree> {
        /// In place of an axis.
        const LEAF: u32 = 3;

        let nodes_at = start + self.nodes_at;
        let mut kinds = file.bits(nodes_at, 2, self.node_count)?;
        let cuts: Vec<f32> = file.list(start + self.cuts_at, self.cut_count)?;
        let (mut splits, mut is_whole) = (0, true);
        let mut nodes = Vec::with_capacity(self.node_count);
        for number in 0..self.node_count {
            let at = cuts.get(number).copied();
            nodes.push(match kinds.next(2) {
                LEAF => {
                    expect(at.is_none_or(|at| NOT_CUT.contains(&at)), start + self.cuts_at, "a leaf is cut")?;
                    TreeNode::Leaf(number - splits)
                }
                axis => {
                    splits += 1;
                    // Otherwise all boxes before this one are leaves or cut already, and it is part of none.
                    is_whole &= splits * 2 > number + 1;
                    TreeNode::Split { axis: axis as usize, at, children: splits * 2 - 1 }
                }
            });
        }
        is_whole &= self.node_count == 0 || self.node_count == splits * 2 + 1;
        expect(is_whole && self.cut_count <= self.node_count, nodes_at, "a tree is not whole")?;
        let tree = Tree { nodes };
        self.check_ranks(file, nodes_at + Bits::size(2, self.node_count), &tree)?;
        Ok(tree)
    }

    /// Behind the nodes, it is written down how many boxes are cut before some of them: before each block of 65,536 nodes,
    /// then from there to each block of 256, and from there to each block of 16. A block that starts with a larger one
    /// is left out.
    fn check_ranks(&self, file: &mut Sections, start: usize, tree: &Tree) -> Result<()> {
        let splits_before = |node: usize| match tree.nodes.get(node) {
            Some(&TreeNode::Leaf(number)) => node - number,
            Some(&TreeNode::Split { children, .. }) => children / 2,
            None => tree.nodes.len() / 2,
        };
        let splits = |size: usize, larger: usize| {
            let nodes = (1..=self.node_count / size).map(move |block| block * size);
            let nodes = nodes.filter(move |node| !node.is_multiple_of(larger));
            nodes.map(move |node| splits_before(node) - splits_before(node / larger * larger))
        };
        let mut ranks: Vec<u8> = Vec::new();
        ranks.extend(splits(1 << 16, usize::MAX).flat_map(|count| (count as u32).to_le_bytes()));
        ranks.extend(splits(1 << 8, 1 << 16).flat_map(|count| (count as u16).to_le_bytes()));
        ranks.resize(ranks.len().next_multiple_of(4), 0);
        ranks.extend(splits(1 << 4, 1 << 8).map(|count| count as u8));
        ranks.resize(ranks.len().next_multiple_of(4), 0);
        expect(file.section(start, ranks.len())? == ranks, start, "the nodes of a tree are not counted right")
    }

    /// The numbers of its leaves, or nothing where all bits are set.
    pub(super) fn read_map(&self, file: &mut Sections, start: usize) -> Result<Vec<Option<u32>>> {
        let leaves = self.node_count.div_ceil(2);
        if self.map_at == 0 {
            return Ok(vec![None; leaves]);
        }
        let mut numbers = file.bits(start + self.map_at, self.width, leaves)?;
        let none = (1 << self.width) - 1;
        Ok((0..leaves).map(|_| Some(numbers.next(self.width)).filter(|&number| number != none)).collect())
    }
}

impl Tree {
    pub(super) fn is_leaf(&self, number: usize) -> bool {
        matches!(self.nodes.get(number), Some(TreeNode::Leaf(_)))
    }

    /// The boxes of all nodes, if the first one has `bounds`.
    pub(super) fn boxes(&self, bounds: Bounds) -> Vec<Bounds> {
        let mut boxes = Vec::with_capacity(self.nodes.len());
        boxes.extend(self.nodes.first().map(|_| bounds));
        // Children are in the order of their parents.
        for (number, node) in self.nodes.iter().enumerate() {
            if let TreeNode::Split { axis, at, .. } = *node {
                boxes.extend(boxes[number].split(axis, at));
            }
        }
        boxes
    }
}

/// For each tile, the way to it through the tree is written down: a one, then for each step whether it is to the lower
/// half, and the last step has the highest bit.
pub(super) fn check_paths(file: &mut Sections, header: &Header, tree: &Tree) -> Result<()> {
    let mut steps = vec![(0_u32, 1_u64); tree.nodes.len()];
    for (number, node) in tree.nodes.iter().enumerate() {
        if let TreeNode::Split { children, .. } = *node {
            let (depth, path) = steps[number];
            steps[children] = (depth + 1, path | 1 << (depth + 1).min(63));
            steps[children + 1] = (depth + 1, path);
        }
    }
    let width = header.path_width;
    let is_deep = steps.iter().any(|&(depth, _)| depth >= width);
    expect(width <= 32 && !is_deep, header.paths_at, "the tree of tiles is too deep")?;
    let mut paths = file.bits(header.paths_at, width, header.tile_count)?;
    let is_right = steps.iter().all(|&(depth, path)| u64::from(paths.next(width)) == path << (width - 1 - depth));
    expect(is_right, header.paths_at, "the way to a tile is wrong")
}
