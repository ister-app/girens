//! A message as it goes over the line: the `CastMessage` of the protocol,
//! which is small enough to write and read by hand, after its length in
//! four bytes.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::Error;

/// The longest message that is read; the protocol itself stops at 64 KiB.
const LONGEST: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub source: String,
    pub destination: String,
    pub namespace: String,
    /// The payload, which is JSON in every namespace used here.
    pub payload: String,
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn text(out: &mut Vec<u8>, field: u8, value: &str) {
    out.push(field << 3 | 2);
    varint(out, value.len() as u64);
    out.extend_from_slice(value.as_bytes());
}

fn read_varint(bytes: &[u8], at: &mut usize) -> Result<u64, Error> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at).ok_or(Error::Malformed)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::Malformed)
}

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.payload.len() + 96);
        // protocol_version = CASTV2_1_0
        out.extend_from_slice(&[1 << 3, 0]);
        text(&mut out, 2, &self.source);
        text(&mut out, 3, &self.destination);
        text(&mut out, 4, &self.namespace);
        // payload_type = STRING
        out.extend_from_slice(&[5 << 3, 0]);
        text(&mut out, 6, &self.payload);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let mut message = Message {
            source: String::new(),
            destination: String::new(),
            namespace: String::new(),
            payload: String::new(),
        };
        let mut at = 0;
        while at < bytes.len() {
            let key = read_varint(bytes, &mut at)?;
            match key & 7 {
                0 => {
                    read_varint(bytes, &mut at)?;
                }
                1 => at += 8,
                5 => at += 4,
                2 => {
                    let length = read_varint(bytes, &mut at)? as usize;
                    let end = at.checked_add(length).filter(|end| *end <= bytes.len()).ok_or(Error::Malformed)?;
                    let field = &bytes[at..end];
                    at = end;
                    let slot = match key >> 3 {
                        2 => &mut message.source,
                        3 => &mut message.destination,
                        4 => &mut message.namespace,
                        6 => &mut message.payload,
                        // A payload in bytes (7) is for namespaces not spoken here.
                        _ => continue,
                    };
                    *slot = String::from_utf8(field.to_vec()).map_err(|_| Error::Malformed)?;
                }
                _ => return Err(Error::Malformed),
            }
        }
        if at != bytes.len() {
            return Err(Error::Malformed);
        }
        Ok(message)
    }

    pub async fn write(&self, to: &mut (impl AsyncWrite + Unpin)) -> Result<(), Error> {
        let body = self.encode();
        let mut frame = (body.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(&body);
        to.write_all(&frame).await?;
        to.flush().await?;
        Ok(())
    }

    pub async fn read(from: &mut (impl AsyncRead + Unpin)) -> Result<Self, Error> {
        let mut length = [0u8; 4];
        from.read_exact(&mut length).await?;
        let length = u32::from_be_bytes(length) as usize;
        if length > LONGEST {
            return Err(Error::Malformed);
        }
        let mut body = vec![0u8; length];
        from.read_exact(&mut body).await?;
        Self::decode(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Message {
        Message {
            source: "sender-0".into(),
            destination: "receiver-0".into(),
            namespace: "urn:x-cast:com.google.cast.tp.heartbeat".into(),
            payload: r#"{"type":"PING"}"#.into(),
        }
    }

    #[test]
    fn a_message_is_written_as_the_protocol_has_it() {
        let bytes = sample().encode();
        // Checked against what protoc writes for the same message.
        assert_eq!(&bytes[..12], &[0x08, 0x00, 0x12, 0x08, b's', b'e', b'n', b'd', b'e', b'r', b'-', b'0']);
        assert_eq!(Message::decode(&bytes).unwrap(), sample());
    }

    #[test]
    fn a_long_payload_keeps_its_length() {
        let mut message = sample();
        message.payload = "x".repeat(70_000);
        assert_eq!(Message::decode(&message.encode()).unwrap(), message);
    }

    #[test]
    fn what_is_cut_short_is_refused() {
        let bytes = sample().encode();
        assert!(Message::decode(&bytes[..bytes.len() - 3]).is_err());
    }

    #[tokio::test]
    async fn a_message_crosses_a_line() {
        let (mut near, mut far) = tokio::io::duplex(1024);
        sample().write(&mut near).await.unwrap();
        assert_eq!(Message::read(&mut far).await.unwrap(), sample());
    }
}
