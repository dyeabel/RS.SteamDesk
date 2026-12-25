//! Minimal WebSocket client for the plain localhost connection Stream Deck offers.
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

#[derive(Clone)]
pub struct Writer(Arc<Mutex<TcpStream>>);

pub struct Reader {
    stream: TcpStream,
    writer: Writer,
}

pub fn connect(port: u16) -> io::Result<(Reader, Writer)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true)?;
    write!(
        stream,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: cnMtc3RlYW1kZXNrLWtleQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )?;
    // Read byte by byte so that no frame data following the header gets swallowed.
    let mut head = Vec::new();
    let mut byte = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
        if head.len() > 16 * 1024 {
            return Err(io::Error::other("handshake too long"));
        }
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err(io::Error::other("handshake refused"));
    }
    let writer = Writer(Arc::new(Mutex::new(stream.try_clone()?)));
    Ok((Reader { stream, writer: writer.clone() }, writer))
}

fn encode(op: u8, body: &[u8]) -> Vec<u8> {
    // Masking is mandatory for clients; on loopback any key will do.
    const KEY: [u8; 4] = [0x5a, 0x17, 0xc3, 0x2e];
    let mut out = Vec::with_capacity(body.len() + 14);
    out.push(0x80 | op);
    match body.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n <= 0xffff => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(KEY);
    out.extend(body.iter().enumerate().map(|(i, b)| b ^ KEY[i & 3]));
    out
}

impl Writer {
    fn frame(&self, op: u8, body: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().write_all(&encode(op, body))
    }

    pub fn text(&self, s: &str) -> io::Result<()> {
        self.frame(TEXT, s.as_bytes())
    }
}

impl Reader {
    /// Next complete text message; `Err` once the connection is gone.
    pub fn next(&mut self) -> io::Result<Vec<u8>> {
        let mut message = Vec::new();
        loop {
            let mut h = [0u8; 2];
            self.stream.read_exact(&mut h)?;
            let len = match h[1] & 127 {
                126 => {
                    let mut b = [0u8; 2];
                    self.stream.read_exact(&mut b)?;
                    u16::from_be_bytes(b) as u64
                }
                127 => {
                    let mut b = [0u8; 8];
                    self.stream.read_exact(&mut b)?;
                    u64::from_be_bytes(b)
                }
                n => n as u64,
            };
            if len > 64 << 20 {
                return Err(io::Error::other("frame too large"));
            }
            let mut body = vec![0; len as usize];
            self.stream.read_exact(&mut body)?;
            match h[0] & 15 {
                CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
                PING => self.writer.frame(PONG, &body)?,
                PONG => {}
                _ => {
                    message.extend(body);
                    if h[0] & 0x80 != 0 {
                        return Ok(message);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_lengths() {
        assert_eq!(encode(TEXT, &[0; 125]).len(), 2 + 4 + 125);
        assert_eq!(encode(TEXT, &[0; 126]).len(), 4 + 4 + 126);
        assert_eq!(encode(TEXT, &[0; 65536]).len(), 10 + 4 + 65536);
        let f = encode(TEXT, b"hello");
        let plain: Vec<u8> = f[6..].iter().enumerate().map(|(i, b)| b ^ f[2 + (i & 3)]).collect();
        assert_eq!(plain, b"hello");
    }
}
