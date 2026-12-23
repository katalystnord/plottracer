//! The agent's own steps (`AgentStepLog`): what its undo may take back, and only while its last step is still the
//! latest thing that happened to the document.

/// Each step by the state it left the document in (`Doc::stamp`).
#[derive(Default)]
pub struct StepLog(Vec<(u64, String)>);

impl StepLog {
    pub fn record(&mut self, stamp: u64, label: String) {
        self.0.push((stamp, label));
    }

    /// The step an undo would take back now, or why there is none.
    pub fn check(&self, present: u64) -> Result<String, &'static str> {
        match self.0.last() {
            None => Err("You have no step left to undo."),
            Some((stamp, label)) if *stamp == present => Ok(label.clone()),
            Some(_) => Err("The user has changed the figure since your last step; call get_state."),
        }
    }

    /// The person changed the document after the agent's last step.
    pub fn overtaken(&self, present: u64) -> bool {
        self.0.last().is_some_and(|(s, _)| *s != present)
    }

    pub fn pop(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_undone_only_while_it_is_the_latest_change() {
        let mut l = StepLog::default();
        assert_eq!(l.check(1), Err("You have no step left to undo."));
        l.record(2, "first".into());
        l.record(5, "second".into());
        assert_eq!(l.check(5).as_deref(), Ok("second"));
        assert!(l.check(6).is_err() && l.overtaken(6));
        l.pop();
        assert_eq!((l.check(2).as_deref(), l.count()), (Ok("first"), 1));
    }
}
