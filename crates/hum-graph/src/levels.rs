//! Which nodes may run at the same time: those of one level. Made with the stage, on the main thread.

/// The nodes of a stage in levels. A node is one level above the highest node it listens to, by sound or by notes,
/// so that no two nodes of a level have a cable between them, nor a way through others of their level.
#[derive(Default)]
pub(crate) struct Levels {
    /// The places of all nodes, level after level, and within a level in the order of the plan.
    pub nodes: Box<[usize]>,
    /// Where each level ends in `nodes`.
    pub ends: Box<[usize]>,
}

impl Levels {
    /// `cables` are the places of both ends, the source first. A source comes before its target in the plan.
    pub fn new(count: usize, cables: impl Iterator<Item = (usize, usize)>) -> Self {
        let mut cables: Vec<(usize, usize)> = cables.collect();
        // By target, so that the level of a source is final when it is asked for.
        cables.sort_by_key(|&(_, to)| to);
        let mut level = vec![0usize; count];
        for (from, to) in cables {
            debug_assert!(from < to && to < count, "a cable from {from} to {to}");
            level[to] = level[to].max(level[from] + 1);
        }
        let mut nodes: Box<[usize]> = (0..count).collect();
        nodes.sort_by_key(|&node| level[node]);
        let ends = (1..=count).filter(|&end| end == count || level[nodes[end]] != level[nodes[end - 1]]).collect();
        Self { nodes, ends }
    }

    /// Each level as the places of its nodes.
    pub fn each(&self) -> impl Iterator<Item = &[usize]> {
        let starts = [0].into_iter().chain(self.ends.iter().copied());
        starts.zip(self.ends.iter()).map(|(start, &end)| &self.nodes[start..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(count: usize, cables: &[(usize, usize)]) -> Vec<Vec<usize>> {
        Levels::new(count, cables.iter().copied()).each().map(<[usize]>::to_vec).collect()
    }

    #[test]
    fn nodes_without_cables_are_one_level_in_the_order_of_the_plan() {
        assert_eq!(levels(4, &[]), [[0, 1, 2, 3]]);
        assert!(levels(0, &[]).is_empty());
    }

    #[test]
    fn a_node_is_one_level_above_the_highest_one_it_listens_to() {
        // Instruments 0, 1 and 3, a bus 2 for the first two, and the master 4, which also hears 0 directly.
        assert_eq!(levels(5, &[(0, 2), (1, 2), (2, 4), (3, 4), (0, 4)]), [vec![0, 1, 3], vec![2], vec![4]]);
        // The cables may come in any order.
        assert_eq!(levels(4, &[(2, 3), (0, 1), (1, 2)]), [[0], [1], [2], [3]]);
    }

    #[test]
    fn in_random_graphs_every_node_comes_once_and_no_cable_stays_within_a_level() {
        let mut seed = 7u64;
        let mut roll = |sides: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % sides
        };
        for _ in 0..300 {
            let count = 1 + roll(20);
            let cables: Vec<(usize, usize)> =
                (0..roll(40)).filter_map(|_| Some((roll(count), roll(count))).filter(|(from, to)| from < to)).collect();
            let levels = levels(count, &cables);
            let level_of = |node: usize| levels.iter().position(|level| level.contains(&node)).unwrap();
            let mut all: Vec<usize> = levels.concat();
            all.sort();
            assert_eq!(all, (0..count).collect::<Vec<_>>());
            assert!(levels.iter().all(|level| !level.is_empty() && level.is_sorted()));
            for &(from, to) in &cables {
                assert!(level_of(from) < level_of(to), "{from} > {to} in {levels:?}");
            }
            // No level is higher than it has to be: every node above the first has a source right below.
            for (i, level) in levels.iter().enumerate().skip(1) {
                assert!(level.iter().all(|&node| cables.iter().any(|&(from, to)| to == node && level_of(from) == i - 1)));
            }
        }
    }
}
