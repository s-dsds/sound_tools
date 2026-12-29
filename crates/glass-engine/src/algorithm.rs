//! Who bends whom. Every connection goes from a higher operator to a lower one, so working from
//! the sixth down to the first is all the order there is.

use crate::params::OPS;

/// One way to connect the operators, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Algorithm {
    pub name: &'static str,
    /// Bender and bent.
    pub edges: &'static [(usize, usize)],
}

pub const COUNT: usize = 8;

pub const ALL: [Algorithm; COUNT] = [
    Algorithm { name: "Three pairs", edges: &[(1, 0), (3, 2), (5, 4)] },
    Algorithm { name: "Two threes", edges: &[(2, 1), (1, 0), (5, 4), (4, 3)] },
    Algorithm { name: "Pair and four", edges: &[(1, 0), (5, 4), (4, 3), (3, 2)] },
    Algorithm { name: "Two forks", edges: &[(1, 0), (2, 0), (4, 3), (5, 3)] },
    Algorithm { name: "One bends five", edges: &[(5, 0), (5, 1), (5, 2), (5, 3), (5, 4)] },
    Algorithm { name: "Fork and pair", edges: &[(3, 2), (2, 0), (1, 0), (5, 4)] },
    Algorithm { name: "Six sines", edges: &[] },
    Algorithm { name: "Two pairs, two sines", edges: &[(1, 0), (3, 2)] },
];

pub const NAMES: [&str; COUNT] = {
    let mut names = [""; COUNT];
    let mut i = 0;
    while i < COUNT {
        names[i] = ALL[i].name;
        i += 1;
    }
    names
};

impl Algorithm {
    pub fn of(index: usize) -> &'static Self {
        &ALL[index.min(COUNT - 1)]
    }

    /// Whether operator `op` bends another one; if not, it is heard.
    pub fn bends(&self, op: usize) -> bool {
        self.edges.iter().any(|(from, _)| *from == op)
    }

    /// Bit `n` for every operator `n` that `op` hears of, itself included.
    pub fn tree(&self, op: usize) -> u8 {
        let mut tree = 1u8 << op;
        // Benders are higher than the bent: one pass upwards finds them all.
        for to in 0..OPS {
            if tree >> to & 1 == 1 {
                self.edges.iter().filter(|(_, bent)| *bent == to).for_each(|(from, _)| tree |= 1 << from);
            }
        }
        tree
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benders_are_higher_and_every_one_is_different() {
        for (i, a) in ALL.iter().enumerate() {
            assert!(a.edges.iter().all(|(from, to)| from > to && *from < OPS), "{}", a.name);
            assert!((0..OPS).any(|op| !a.bends(op)), "{} is heard", a.name);
            let mut edges = a.edges.to_vec();
            edges.sort();
            for b in &ALL[..i] {
                let mut others = b.edges.to_vec();
                others.sort();
                assert_ne!(edges, others, "{} and {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn a_tree_reaches_to_the_last_bender() {
        assert_eq!(ALL[2].tree(2), 0b11_1100);
        assert_eq!(ALL[1].tree(0), 0b00_0111);
        assert_eq!(ALL[4].tree(3), 0b10_1000);
        assert_eq!(ALL[6].tree(5), 0b10_0000);
    }
}
