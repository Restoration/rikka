//! A layout is a tree of horizontal and vertical splits.
//! Leaves are cells, numbered in depth-first order.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    /// Children side by side (dividers are vertical lines)
    Row,
    /// Children stacked vertically (dividers are horizontal lines)
    Col,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Leaf,
    Split {
        dir: Dir,
        ratios: Vec<f32>,
        children: Vec<Node>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Boundary between two children of a split (drag it to change the ratio)
#[derive(Clone, Debug)]
pub struct Divider {
    /// Child indices from the root down to the split node
    pub path: Vec<usize>,
    /// Between children[index] and children[index + 1]
    pub index: usize,
    pub dir: Dir,
    /// Rectangle of the gap (zero width when spacing is 0)
    pub rect: R,
    /// Usable length along the split direction, excluding gaps
    pub avail: f32,
}

pub struct Computed {
    pub cells: Vec<R>,
    pub dividers: Vec<Divider>,
}

pub const MIN_RATIO: f32 = 0.06;

impl Node {
    pub fn leaf_count(&self) -> usize {
        match self {
            Node::Leaf => 1,
            Node::Split { children, .. } => children.iter().map(Node::leaf_count).sum(),
        }
    }

    pub fn compute(&self, outer: R, gap: f32) -> Computed {
        let mut out = Computed { cells: Vec::new(), dividers: Vec::new() };
        let mut path = Vec::new();
        self.walk(outer, gap, &mut path, &mut out);
        out
    }

    fn walk(&self, r: R, gap: f32, path: &mut Vec<usize>, out: &mut Computed) {
        match self {
            Node::Leaf => out.cells.push(r),
            Node::Split { dir, ratios, children } => {
                let n = children.len();
                let len = match dir {
                    Dir::Row => r.w,
                    Dir::Col => r.h,
                };
                let avail = (len - gap * (n as f32 - 1.0)).max(0.0);
                let sum: f32 = ratios.iter().sum::<f32>().max(1e-6);
                let mut pos = match dir {
                    Dir::Row => r.x,
                    Dir::Col => r.y,
                };
                for (i, child) in children.iter().enumerate() {
                    let clen = avail * ratios[i] / sum;
                    let cr = match dir {
                        Dir::Row => R::new(pos, r.y, clen, r.h),
                        Dir::Col => R::new(r.x, pos, r.w, clen),
                    };
                    path.push(i);
                    child.walk(cr, gap, path, out);
                    path.pop();
                    pos += clen;
                    if i + 1 < n {
                        let rect = match dir {
                            Dir::Row => R::new(pos, r.y, gap, r.h),
                            Dir::Col => R::new(r.x, pos, r.w, gap),
                        };
                        out.dividers.push(Divider { path: path.clone(), index: i, dir: *dir, rect, avail });
                        pos += gap;
                    }
                }
            }
        }
    }

    fn node_at_mut(&mut self, path: &[usize]) -> &mut Node {
        match path.split_first() {
            None => self,
            Some((&i, rest)) => match self {
                Node::Split { children, .. } => children[i].node_at_mut(rest),
                Node::Leaf => self,
            },
        }
    }

    /// Move a divider by delta (a fraction of the usable length)
    pub fn drag_divider(&mut self, path: &[usize], index: usize, delta: f32) {
        if let Node::Split { ratios, .. } = self.node_at_mut(path) {
            let sum: f32 = ratios.iter().sum::<f32>().max(1e-6);
            for r in ratios.iter_mut() {
                *r /= sum;
            }
            let lo = MIN_RATIO - ratios[index];
            let hi = ratios[index + 1] - MIN_RATIO;
            if lo > hi {
                return;
            }
            let d = delta.clamp(lo, hi);
            ratios[index] += d;
            ratios[index + 1] -= d;
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::*;

    #[test]
    fn grid_cells_and_dividers() {
        let g = grid(2, 2);
        let c = g.compute(R::new(0.0, 0.0, 110.0, 110.0), 10.0);
        assert_eq!(c.cells.len(), 4);
        assert_eq!(c.cells[3], R::new(60.0, 60.0, 50.0, 50.0));
        // One along the vertical axis plus one inside each row
        assert_eq!(c.dividers.len(), 3);
    }

    #[test]
    fn divider_drag_clamps() {
        let mut n = row(vec![l(), l()]);
        n.drag_divider(&[], 0, 10.0);
        if let Node::Split { ratios, .. } = &n {
            assert!((ratios[1] - MIN_RATIO).abs() < 1e-5);
            assert!((ratios[0] - (1.0 - MIN_RATIO)).abs() < 1e-5);
        }
    }
}
