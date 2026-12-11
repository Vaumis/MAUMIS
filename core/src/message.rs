//! Experimental provider-neutral envelope. Validation is not authentication.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Kind { Task, Result, Review, Clarification, Cancel, Error }
#[derive(Debug,PartialEq,Eq)]
pub struct Envelope {
    pub version:u16,
    pub id:String,
    pub sender:String,
    pub recipient:String,
    pub correlation:Option<String>,
    pub kind:Kind,
    pub payload:Vec<u8>,
}
pub(crate) fn identifier(s:&str)->bool {
    !s.is_empty() && s.len()<=128 && s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'|b':'))
}
impl Envelope {
    pub fn validate(&self)->Result<(),&'static str>{
        if self.version!=1{return Err("unsupported version");}
        if !identifier(&self.id)||!identifier(&self.sender)||!identifier(&self.recipient){return Err("invalid identity");}
        if let Some(c)=&self.correlation {
            if !identifier(c)||c==&self.id{return Err("invalid correlation");}
        }
        if self.kind!=Kind::Task && self.correlation.is_none(){return Err("missing correlation");}
        if self.payload.len()>65536{return Err("payload limit");}
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn task()->Envelope{Envelope{version:1,id:"task-1".into(),sender:"agent.a".into(),recipient:"agent.b".into(),correlation:None,kind:Kind::Task,payload:vec![]}}
    #[test] fn validates(){let mut m=task();assert!(m.validate().is_ok());m.kind=Kind::Result;assert!(m.validate().is_err());m.correlation=Some("prior".into());assert!(m.validate().is_ok());}
    #[test] fn rejects(){let mut m=task();m.version=2;assert!(m.validate().is_err());m.version=1;m.payload=vec![0;65537];assert!(m.validate().is_err());m.payload.clear();m.sender="bad identity".into();assert!(m.validate().is_err());}
}

impl Envelope {
    pub fn encode(&self)->Result<Vec<u8>,&'static str>{
        self.validate()?;
        let mut b=b"VAIL".to_vec();
        b.extend(self.version.to_le_bytes());
        b.push(match self.kind{Kind::Task=>0,Kind::Result=>1,Kind::Review=>2,Kind::Clarification=>3,Kind::Cancel=>4,Kind::Error=>5});
        for s in [&self.id[..],&self.sender[..],&self.recipient[..],self.correlation.as_deref().unwrap_or("")]{
            b.push(s.len() as u8);b.extend(s.as_bytes());
        }
        b.extend((self.payload.len() as u32).to_le_bytes());b.extend(&self.payload);
        Ok(b)
    }
    pub fn decode(mut b:&[u8])->Result<Self,&'static str>{
        fn take<'a>(b:&mut &'a [u8],n:usize)->Result<&'a [u8],&'static str>{
            if n>b.len(){return Err("truncated message");}
            let (a,z)=b.split_at(n);*b=z;Ok(a)
        }
        fn field(b:&mut &[u8])->Result<String,&'static str>{
            let n=take(b,1)?[0] as usize;
            if n>128{return Err("identity limit");}
            Ok(std::str::from_utf8(take(b,n)?).map_err(|_|"invalid UTF8")?.into())
        }
        if b.len()>66063 || take(&mut b,4)?!=b"VAIL"{return Err("invalid envelope");}
        let version=u16::from_le_bytes(take(&mut b,2)?.try_into().unwrap());
        let kind=match take(&mut b,1)?[0]{0=>Kind::Task,1=>Kind::Result,2=>Kind::Review,3=>Kind::Clarification,4=>Kind::Cancel,5=>Kind::Error,_=>return Err("unknown kind")};
        let id=field(&mut b)?;let sender=field(&mut b)?;let recipient=field(&mut b)?;let c=field(&mut b)?;
        let n=u32::from_le_bytes(take(&mut b,4)?.try_into().unwrap()) as usize;
        if n>65536 || b.len()!=n{return Err("invalid payload length");}
        let m=Self{version,id,sender,recipient,correlation:if c.is_empty(){None}else{Some(c)},kind,payload:b.to_vec()};
        m.validate()?;Ok(m)
    }
}
#[test]
fn codec_roundtrip_and_truncation(){
    let m=Envelope{version:1,id:"t1".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![0,255,42]};
    let b=m.encode().unwrap();
    assert_eq!(Envelope::decode(&b).unwrap(),m);
    for n in 0..b.len(){assert!(Envelope::decode(&b[..n]).is_err());}
    let mut extra=b.clone();extra.push(0);assert!(Envelope::decode(&extra).is_err());
}
