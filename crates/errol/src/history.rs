//! Snapshot-based undo/redo.
//!
//! The app compares the live diagram with the last committed snapshot when no
//! gesture or text edit is in progress; any difference becomes one undo step.

use errol_core::Diagram;

const MAX_STEPS: usize = 200;

pub struct History {
    undo: Vec<Diagram>,
    redo: Vec<Diagram>,
    committed: Diagram,
}

impl History {
    pub fn new(d: &Diagram) -> Self {
        History { undo: Vec::new(), redo: Vec::new(), committed: d.clone() }
    }

    /// Records `current` as a new step if it differs from the last one.
    pub fn commit(&mut self, current: &Diagram) {
        if *current != self.committed {
            self.undo.push(std::mem::replace(&mut self.committed, current.clone()));
            if self.undo.len() > MAX_STEPS {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn can_undo(&self, current: &Diagram) -> bool {
        !self.undo.is_empty() || *current != self.committed
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, current: &mut Diagram) {
        self.commit(current);
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.committed, prev.clone()));
            *current = prev;
        }
    }

    pub fn redo(&mut self, current: &mut Diagram) {
        self.commit(current);
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.committed, next.clone()));
            *current = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo() {
        let mut d = Diagram::default();
        let mut h = History::new(&d);
        d.name = "a".into();
        h.commit(&d);
        d.name = "b".into();
        h.undo(&mut d);
        assert_eq!(d.name, "a");
        h.undo(&mut d);
        assert_eq!(d.name, "New diagram");
        h.redo(&mut d);
        assert_eq!(d.name, "a");
        h.redo(&mut d);
        assert_eq!(d.name, "b");
        assert!(!h.can_redo());
    }
}
