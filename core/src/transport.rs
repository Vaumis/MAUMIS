//! Experimental transport framing. Does not authenticate peers or encrypt traffic.
use crate::message::Envelope;
use std::io::{self, Read, Write};
/// Maximum encoded envelope: header, identifiers and payload.
pub const MAX_FRAME: usize = 66063;
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
/// Read one length-prefixed envelope. Clean EOF is distinct from a truncated frame.
/// An error is fatal to the stream: discard it rather than attempting resynchronization.
pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Envelope>> {
    let mut prefix = [0u8; 4];
    loop {
        match reader.read(&mut prefix[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    reader.read_exact(&mut prefix[1..])?;
    let size = u32::from_be_bytes(prefix) as usize;
    if !(18..=MAX_FRAME).contains(&size) { return Err(invalid("frame size")); }
    let mut bytes = vec![0u8; size];
    reader.read_exact(&mut bytes)?;
    Envelope::decode(&bytes).map(Some).map_err(invalid)
}
/// Write one complete frame. A partial write failure requires closing the stream.
pub fn write_frame<W: Write>(writer: &mut W, envelope: &Envelope) -> io::Result<()> {
    let bytes = envelope.encode().map_err(invalid)?;
    if bytes.len() > MAX_FRAME { return Err(invalid("frame size")); }
    writer.write_all(&(bytes.len() as u32).to_be_bytes())?;
    writer.write_all(&bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Kind;
    use std::io::Cursor;
    fn envelope() -> Envelope {
        Envelope { version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![] }
    }
    #[test]
    fn concatenated_frames_and_eof() {
        let m = envelope();
        let mut bytes = Vec::new();
        write_frame(&mut bytes,&m).unwrap();
        write_frame(&mut bytes,&m).unwrap();
        let mut stream = Cursor::new(bytes);
        assert_eq!(read_frame(&mut stream).unwrap(),Some(envelope()));
        assert_eq!(read_frame(&mut stream).unwrap(),Some(envelope()));
        assert_eq!(read_frame(&mut stream).unwrap(),None);
    }
    #[test]
    fn truncated_and_oversized_frames_are_rejected() {
        let mut bytes=Vec::new();
        write_frame(&mut bytes,&envelope()).unwrap();
        for n in 1..bytes.len() { assert!(read_frame(&mut &bytes[..n]).is_err()); }
        for size in [0u32,17,(MAX_FRAME as u32)+1,u32::MAX] {
            assert_eq!(read_frame(&mut &size.to_be_bytes()[..]).unwrap_err().kind(),io::ErrorKind::InvalidData);
        }
        bytes[4] ^= 0xff;
        assert!(read_frame(&mut &bytes[..]).is_err());
    }
}
