//! Experimental semantic payloads; not a wire format or execution authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    pub max_tokens: u32,
    pub max_millis: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Task { objective: String, constraints: Vec<String>, budget: Budget },
    Result { summary: String, evidence: Vec<String> },
    Review { feedback: String },
    Clarification { question: String },
    Cancel { reason: String },
    Error { description: String },
}
#[derive(Debug, PartialEq, Eq)]
pub enum ValidationError { Text, Count, Budget, Total }
fn check_text(s: &str, total: &mut usize) -> Result<(), ValidationError> {
    if s.trim().is_empty() || s.len() > 4096 || s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(ValidationError::Text);
    }
    *total = total.checked_add(s.len()).ok_or(ValidationError::Total)?;
    if *total > 16384 { return Err(ValidationError::Total); }
    Ok(())
}
impl Payload {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let mut total = 0;
        let (text, items): (&str, &[String]) = match self {
            Self::Task { objective, constraints, budget } => {
                if budget.max_tokens == 0 || budget.max_millis == 0 {
                    return Err(ValidationError::Budget);
                }
                (objective, constraints)
            }
            Self::Result { summary, evidence } => (summary, evidence),
            Self::Review { feedback } => (feedback, &[]),
            Self::Clarification { question } => (question, &[]),
            Self::Cancel { reason } => (reason, &[]),
            Self::Error { description } => (description, &[]),
        };
        if items.len() > 32 { return Err(ValidationError::Count); }
        check_text(text, &mut total)?;
        for item in items { check_text(item, &mut total)?; }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_task_and_result() {
        assert_eq!(Payload::Task { objective: "Review artifact".into(), constraints: vec!["Read only".into()], budget: Budget { max_tokens: 100, max_millis: 500 } }.validate(), Ok(()));
        assert_eq!(Payload::Result { summary: "Reviewed".into(), evidence: vec!["artifact:1".into()] }.validate(), Ok(()));
    }
    #[test]
    fn rejects_invalid_budget_and_text() {
        assert_eq!(Payload::Task { objective: "x".into(), constraints: vec![], budget: Budget { max_tokens: 0, max_millis: 1 } }.validate(), Err(ValidationError::Budget));
        for summary in [" ".into(), "x\0".into(), "x".repeat(4097)] {
            assert_eq!(Payload::Result { summary, evidence: vec![] }.validate(), Err(ValidationError::Text));
        }
    }
    #[test]
    fn rejects_aggregate_and_count() {
        assert_eq!(Payload::Result { summary: "x".into(), evidence: vec!["x".into(); 33] }.validate(), Err(ValidationError::Count));
        assert_eq!(Payload::Result { summary: "x".into(), evidence: vec!["x".repeat(4096); 4] }.validate(), Err(ValidationError::Total));
    }
}
