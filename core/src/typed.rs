//! Experimental typed payload codec, not a stable wire specification.
use crate::{message::{Envelope, Kind}, semantic::{Budget, Payload}};
const MAX: usize = 16384 + 4 * 33 + 16;
fn put_text(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}
fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8], &'static str> {
    if n > input.len() { return Err("truncated payload"); }
    let (a,b) = input.split_at(n); *input = b; Ok(a)
}
fn read_text(input: &mut &[u8]) -> Result<String, &'static str> {
    let n = u16::from_be_bytes(take(input,2)?.try_into().map_err(|_| "length")?) as usize;
    if n > 4096 { return Err("text limit"); }
    Ok(std::str::from_utf8(take(input,n)?).map_err(|_| "invalid UTF8")?.to_owned())
}
pub fn encode(payload: &Payload) -> Result<Vec<u8>, &'static str> {
    payload.validate().map_err(|_| "invalid semantic payload")?;
    let mut out = vec![1];
    let (text, items): (&str, &[String]) = match payload {
        Payload::Task { objective, constraints, budget } => {
            out.push(0);
            out.extend_from_slice(&budget.max_tokens.to_be_bytes());
            out.extend_from_slice(&budget.max_millis.to_be_bytes());
            (objective, constraints)
        }
        Payload::Result { summary, evidence } => { out.push(1); (summary, evidence) }
        Payload::Review { feedback } => { out.push(2); (feedback, &[]) }
        Payload::Clarification { question } => { out.push(3); (question, &[]) }
        Payload::Cancel { reason } => { out.push(4); (reason, &[]) }
        Payload::Error { description } => { out.push(5); (description, &[]) }
    };
    put_text(&mut out,text);
    out.push(items.len() as u8);
    for item in items { put_text(&mut out,item); }
    Ok(out)
}
pub fn decode(mut input: &[u8]) -> Result<Payload, &'static str> {
    if input.len() > MAX { return Err("semantic size limit"); }
    if take(&mut input,1)?[0] != 1 { return Err("semantic version"); }
    let kind = take(&mut input,1)?[0];
    let budget = match kind {
        0 => Some(Budget {
            max_tokens: u32::from_be_bytes(take(&mut input,4)?.try_into().map_err(|_| "tokens")?),
            max_millis: u64::from_be_bytes(take(&mut input,8)?.try_into().map_err(|_| "time")?),
        }),
        1..=5 => None,
        _ => return Err("semantic kind"),
    };
    let text = read_text(&mut input)?;
    let count = take(&mut input,1)?[0] as usize;
    if kind >= 2 && count != 0 { return Err("unexpected items"); }
    if count > 32 { return Err("item limit"); }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count { items.push(read_text(&mut input)?); }
    if !input.is_empty() { return Err("trailing bytes"); }
    let payload = match budget {
        Some(budget) => Payload::Task { objective: text, constraints: items, budget },
        None => match kind {
            1 => Payload::Result { summary: text, evidence: items },
            2 => Payload::Review { feedback: text },
            3 => Payload::Clarification { question: text },
            4 => Payload::Cancel { reason: text },
            5 => Payload::Error { description: text },
            _ => return Err("semantic kind"),
        },
    };
    payload.validate().map_err(|_| "invalid semantic payload")?;
    Ok(payload)
}
pub fn validate_envelope(envelope: &Envelope) -> Result<Payload, &'static str> {
    envelope.validate()?;
    let payload = decode(&envelope.payload)?;
    match (&envelope.kind, &payload) {
        (Kind::Task, Payload::Task { .. }) | (Kind::Result, Payload::Result { .. })
        | (Kind::Review, Payload::Review { .. })
        | (Kind::Clarification, Payload::Clarification { .. })
        | (Kind::Cancel, Payload::Cancel { .. })
        | (Kind::Error, Payload::Error { .. }) => Ok(payload),
        _ => Err("semantic kind mismatch"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn golden_result_and_malformed() {
        let p = Payload::Result { summary: "ok".into(), evidence: vec![] };
        let bytes = encode(&p).unwrap();
        assert_eq!(bytes, vec![1,1,0,2,111,107,0]);
        assert_eq!(decode(&bytes).unwrap(), p);
        for n in 0..bytes.len() { assert!(decode(&bytes[..n]).is_err()); }
        let mut extra = bytes.clone(); extra.push(0); assert!(decode(&extra).is_err());
    }
    #[test]
    fn task_roundtrip_and_binding() {
        let p = Payload::Task { objective: "review".into(), constraints: vec!["read only".into()], budget: Budget { max_tokens: 5, max_millis: 100 } };
        let mut e = Envelope { version: 1, id: "t".into(), sender: "a".into(), recipient: "b".into(), correlation: None, kind: Kind::Task, payload: encode(&p).unwrap() };
        assert_eq!(validate_envelope(&e).unwrap(), p);
        e.kind = Kind::Result; e.correlation = Some("prior".into());
        assert!(validate_envelope(&e).is_err());
    }
}
