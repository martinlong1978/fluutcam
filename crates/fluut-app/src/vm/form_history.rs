// SPDX-License-Identifier: MIT OR Apache-2.0

//! The undo and redo of a window's own form (the Tools window): steps of
//! whole-form copies. Typing in one text field is one step. No `egui`.

/// The steps of a form `F`; `K` names the field a change was made in.
#[derive(Clone, Debug)]
pub struct History<F, K> {
    undo: Vec<F>,
    redo: Vec<F>,
    typing: Option<K>,
}

impl<F, K> Default for History<F, K> {
    fn default() -> Self {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
        }
    }
}

impl<F: Clone + PartialEq, K: Copy + PartialEq> History<F, K> {
    /// Changes `form` with `change`. Changes typed in one text field one
    /// after another are one step; `text` says `field` is a text field.
    pub fn edit(&mut self, form: &mut F, field: K, text: bool, change: impl FnOnce(&mut F)) {
        let before = form.clone();
        change(form);
        if *form == before {
            return;
        }
        if !(text && self.typing == Some(field)) {
            self.undo.push(before);
        }
        self.typing = text.then_some(field);
        self.redo.clear();
    }

    /// Typing ended (the field lost focus): the next change is a new step.
    pub fn end_typing(&mut self) {
        self.typing = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, form: &mut F) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(form, prev));
            self.typing = None;
        }
    }

    pub fn redo(&mut self, form: &mut F) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(form, next));
            self.typing = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_in_one_field_is_one_step_and_undo_redo_walk_the_steps() {
        let mut h: History<String, u8> = History::default();
        let mut f = String::new();
        h.edit(&mut f, 1, true, |f| f.push('a'));
        h.edit(&mut f, 1, true, |f| f.push('b'));
        assert_eq!(f, "ab");
        h.edit(&mut f, 2, false, |f| f.push('!'));
        h.undo(&mut f);
        assert_eq!(f, "ab");
        h.undo(&mut f);
        assert_eq!(f, "");
        assert!(!h.can_undo() && h.can_redo());
        h.redo(&mut f);
        assert_eq!(f, "ab");
        // A new change drops what was undone.
        h.edit(&mut f, 3, false, |f| f.push('c'));
        assert!(!h.can_redo());
        // A change that changes nothing is no step.
        let steps = h.undo.len();
        h.edit(&mut f, 3, false, |_| {});
        assert_eq!(h.undo.len(), steps);
        // Losing focus ends a run.
        h.edit(&mut f, 1, true, |f| f.push('x'));
        h.end_typing();
        h.edit(&mut f, 1, true, |f| f.push('y'));
        h.undo(&mut f);
        assert!(f.ends_with('x') && !f.ends_with('y'));
    }
}
