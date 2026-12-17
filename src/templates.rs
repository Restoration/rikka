//! Built-in layout templates

use crate::layout::{Dir, Node};

pub fn l() -> Node {
    Node::Leaf
}

fn split(dir: Dir, weights: &[f32], children: Vec<Node>) -> Node {
    let ratios = if weights.is_empty() { vec![1.0; children.len()] } else { weights.to_vec() };
    assert_eq!(ratios.len(), children.len());
    Node::Split { dir, ratios, children }
}

pub fn row(c: Vec<Node>) -> Node {
    split(Dir::Row, &[], c)
}
pub fn col(c: Vec<Node>) -> Node {
    split(Dir::Col, &[], c)
}
pub fn roww(w: &[f32], c: Vec<Node>) -> Node {
    split(Dir::Row, w, c)
}
pub fn colw(w: &[f32], c: Vec<Node>) -> Node {
    split(Dir::Col, w, c)
}

/// A row of n cells side by side
pub fn rown(n: usize) -> Node {
    row((0..n).map(|_| l()).collect())
}
/// A column of n stacked cells
pub fn coln(n: usize) -> Node {
    col((0..n).map(|_| l()).collect())
}
/// A cols x rows grid
pub fn grid(cols: usize, rows: usize) -> Node {
    col((0..rows).map(|_| rown(cols)).collect())
}

/// One large cell with two on its right (top part of the L-shaped layouts)
fn big_with_two() -> Node {
    roww(&[2.0, 1.0], vec![l(), coln(2)])
}

pub fn all() -> Vec<Node> {
    vec![
        // 1
        l(),
        // 2
        rown(2),
        coln(2),
        roww(&[2.0, 1.0], vec![l(), l()]),
        colw(&[2.0, 1.0], vec![l(), l()]),
        // 3
        rown(3),
        coln(3),
        row(vec![l(), coln(2)]),
        row(vec![coln(2), l()]),
        col(vec![l(), rown(2)]),
        col(vec![rown(2), l()]),
        roww(&[2.0, 1.0], vec![l(), coln(2)]),
        colw(&[2.0, 1.0], vec![l(), rown(2)]),
        // 4
        grid(2, 2),
        rown(4),
        coln(4),
        roww(&[2.0, 1.0], vec![l(), coln(3)]),
        colw(&[2.0, 1.0], vec![l(), rown(3)]),
        col(vec![l(), rown(2), l()]),
        row(vec![l(), coln(2), l()]),
        row(vec![coln(2), coln(2).clone_with(&[2.0, 1.0])]),
        // 5
        col(vec![rown(2), rown(3)]),
        row(vec![coln(2), coln(3)]),
        row(vec![l(), grid(2, 2)]),
        col(vec![l(), grid(2, 2)]),
        colw(&[2.0, 1.0], vec![l(), rown(4)]),
        row(vec![coln(2), l(), coln(2)]),
        col(vec![rown(2), l(), rown(2)]),
        // 6
        grid(3, 2),
        grid(2, 3),
        colw(&[2.0, 1.0], vec![big_with_two(), rown(3)]),
        col(vec![rown(2), rown(4)]),
        row(vec![coln(2), l(), coln(3)]),
        roww(&[2.0, 1.0], vec![l(), coln(5)]),
        // 7
        col(vec![rown(2), rown(3), rown(2)]),
        col(vec![rown(3), rown(4)]),
        colw(&[2.0, 1.0], vec![big_with_two(), rown(4)]),
        row(vec![l(), grid(2, 3)]),
        row(vec![coln(3), l(), coln(3)]),
        // 8
        grid(4, 2),
        grid(2, 4),
        col(vec![rown(3), rown(2), rown(3)]),
        col(vec![rown(2), rown(3), rown(3)]),
        colw(&[2.0, 1.0], vec![big_with_two(), rown(5)]),
        // 9
        grid(3, 3),
        col(vec![rown(2), rown(3), rown(4)]),
        colw(&[2.0, 1.0], vec![big_with_two(), grid(3, 2)]),
        row(vec![coln(4), l(), coln(4)]),
    ]
}

trait WithRatios {
    fn clone_with(self, w: &[f32]) -> Node;
}
impl WithRatios for Node {
    fn clone_with(self, w: &[f32]) -> Node {
        match self {
            Node::Split { dir, children, .. } => split(dir, w, children),
            leaf => leaf,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn templates_are_1_to_9() {
        for t in super::all() {
            let n = t.leaf_count();
            assert!((1..=9).contains(&n), "{n}");
        }
    }
}
