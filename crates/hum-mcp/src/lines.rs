//! Lines out of a stream of bytes, with a limit, so that nobody can fill the memory by never ending one.

use std::collections::VecDeque;

/// The longest message taken from an assistant. A whole song as text is a small part of it.
pub(crate) const LONGEST: usize = 4 << 20;

#[derive(Debug, PartialEq)]
pub(crate) enum Line {
    Text(Vec<u8>),
    /// A line over the limit. Told once, when the limit is passed; the rest of it is thrown away.
    TooLong,
}

pub(crate) struct Lines {
    longest: usize,
    held: Vec<u8>,
    skipping: bool,
    ready: VecDeque<Line>,
}

impl Lines {
    pub fn new(longest: usize) -> Lines {
        Lines { longest, held: Vec::new(), skipping: false, ready: VecDeque::new() }
    }

    pub fn feed(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let (piece, ended, rest) = match bytes.iter().position(|b| *b == b'\n') {
                Some(end) => (&bytes[..end], true, &bytes[end + 1..]),
                None => (bytes, false, &bytes[bytes.len()..]),
            };
            bytes = rest;
            if !self.skipping && self.held.len() + piece.len() > self.longest {
                self.held = Vec::new();
                self.skipping = true;
                self.ready.push_back(Line::TooLong);
            }
            if !self.skipping {
                self.held.extend_from_slice(piece);
            }
            if ended {
                self.skipping = false;
                let line = std::mem::take(&mut self.held);
                if !line.iter().all(u8::is_ascii_whitespace) {
                    self.ready.push_back(Line::Text(line));
                }
            }
        }
    }

    pub fn next(&mut self) -> Option<Line> {
        self.ready.pop_front()
    }

    pub fn is_empty(&self) -> bool {
        self.ready.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Option<Line> {
        Some(Line::Text(s.as_bytes().to_vec()))
    }

    #[test]
    fn a_line_may_arrive_in_pieces_and_several_at_once() {
        let mut lines = Lines::new(100);
        lines.feed(b"on");
        assert_eq!(lines.next(), None);
        lines.feed(b"e\ntwo\n\n  \r\nthr");
        assert_eq!(lines.next(), text("one"));
        assert_eq!(lines.next(), text("two"));
        assert_eq!(lines.next(), None);
        lines.feed(b"ee\n");
        assert_eq!(lines.next(), text("three"));
    }

    #[test]
    fn an_endless_line_is_told_once_and_holds_no_memory_and_the_next_line_is_read() {
        let mut lines = Lines::new(10);
        for _ in 0..1000 {
            lines.feed(b"xxxx");
        }
        assert_eq!(lines.next(), Some(Line::TooLong));
        assert_eq!(lines.next(), None);
        assert_eq!(lines.held.capacity(), 0);
        lines.feed(b"x\nnext\n");
        assert_eq!(lines.next(), text("next"));
        assert_eq!(lines.next(), None);
    }

    #[test]
    fn a_line_of_exactly_the_limit_is_taken() {
        let mut lines = Lines::new(4);
        lines.feed(b"abcd\nabcde\n");
        assert_eq!(lines.next(), text("abcd"));
        assert_eq!(lines.next(), Some(Line::TooLong));
        assert_eq!(lines.next(), None);
    }
}
