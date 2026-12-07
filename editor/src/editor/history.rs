use serde_json::Value;

struct Snapshot {
    revision: u64,
    source: Box<[u8]>,
    selected: usize,
}

impl Snapshot {
    fn new(revision: u64, source: &Value, selected: usize) -> Self {
        Self {
            revision,
            source: serde_json::to_vec(source)
                .expect("serialize chart snapshot")
                .into_boxed_slice(),
            selected,
        }
    }

    fn source(&self) -> Value {
        serde_json::from_slice(&self.source).expect("deserialize chart snapshot")
    }
}

pub(super) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    revision: u64,
    saved: Option<u64>,
    next: u64,
}

impl History {
    pub fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            saved: Some(0),
            next: 1,
        }
    }

    pub fn reset(&mut self, saved: bool) {
        self.undo.clear();
        self.redo.clear();
        self.revision = 0;
        self.saved = saved.then_some(0);
        self.next = 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.saved != Some(self.revision)
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.revision);
    }

    pub fn record(&mut self, previous_source: &Value, previous_selected: usize) {
        self.undo.push(Snapshot::new(
            self.revision,
            previous_source,
            previous_selected,
        ));
        self.redo.clear();
        self.revision = self.next;
        self.next += 1;
    }

    pub fn peek_undo(&self) -> Option<Value> {
        self.undo.last().map(Snapshot::source)
    }

    pub fn commit_undo(
        &mut self,
        current_source: &Value,
        current_selected: usize,
    ) -> Option<usize> {
        let target = self.undo.pop()?;
        self.redo.push(Snapshot::new(
            self.revision,
            current_source,
            current_selected,
        ));
        self.revision = target.revision;
        Some(target.selected)
    }

    pub fn peek_redo(&self) -> Option<Value> {
        self.redo.last().map(Snapshot::source)
    }

    pub fn commit_redo(
        &mut self,
        current_source: &Value,
        current_selected: usize,
    ) -> Option<usize> {
        let target = self.redo.pop()?;
        self.undo.push(Snapshot::new(
            self.revision,
            current_source,
            current_selected,
        ));
        self.revision = target.revision;
        Some(target.selected)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::History;

    #[test]
    fn undo_redo_tracks_dirty_and_selection() {
        let mut history = History::new();
        history.reset(true);
        assert!(!history.is_dirty());
        assert!(!history.can_undo());
        assert!(!history.can_redo());

        let v0 = json!({ "angleData": [0] });
        let v1 = json!({ "angleData": [90] });
        let v2 = json!({ "angleData": [90, 90] });

        history.record(&v0, 0);
        assert!(history.is_dirty());
        assert!(history.can_undo());
        assert!(!history.can_redo());

        history.record(&v1, 0);
        assert_eq!(history.peek_undo(), Some(v1.clone()));
        assert_eq!(history.commit_undo(&v2, 1), Some(0));
        assert!(history.is_dirty());
        assert!(history.can_redo());

        assert_eq!(history.peek_undo(), Some(v0.clone()));
        assert_eq!(history.commit_undo(&v1, 0), Some(0));
        assert!(!history.is_dirty());
        assert!(!history.can_undo());
        assert!(history.can_redo());

        assert_eq!(history.peek_redo(), Some(v1.clone()));
        assert_eq!(history.commit_redo(&v0, 0), Some(0));
        assert!(history.is_dirty());

        history.mark_saved();
        assert!(!history.is_dirty());

        assert_eq!(history.commit_undo(&v1, 0), Some(0));
        assert!(history.is_dirty());

        history.record(&v0, 0);
        assert!(!history.can_redo());
        assert!(history.is_dirty());
        assert_eq!(history.peek_undo(), Some(v0));
    }

    #[test]
    fn history_has_no_upper_limit() {
        let mut history = History::new();
        history.reset(false);
        assert!(history.is_dirty());

        let total = 1500usize;
        for step in 0..total {
            history.record(&json!({ "angleData": [step] }), step);
        }
        let mut current = json!({ "angleData": [total] });
        for expected in (0..total).rev() {
            let previous = history.peek_undo().unwrap();
            assert_eq!(previous, json!({ "angleData": [expected] }));
            assert_eq!(history.commit_undo(&current, expected + 1), Some(expected));
            current = previous;
        }
        assert!(!history.can_undo());
        assert!(history.is_dirty());
    }
}
