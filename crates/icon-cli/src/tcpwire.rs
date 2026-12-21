//! ARCNET over IP for `icon-cli serve --hub` / `--join`: a non-blocking TCP
//! socket as an `iplink::Wire`.

use icon_core::iplink::Wire;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;

pub struct TcpWire {
    s: TcpStream,
    out: Vec<u8>,
    open: bool,
}

impl TcpWire {
    pub fn new(s: TcpStream) -> std::io::Result<TcpWire> {
        s.set_nodelay(true)?;
        s.set_nonblocking(true)?;
        Ok(TcpWire { s, out: Vec::new(), open: true })
    }

    fn flush(&mut self) {
        while self.open && !self.out.is_empty() {
            match self.s.write(&self.out) {
                Ok(0) => self.open = false,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.open = false,
            }
        }
    }
}

impl Wire for TcpWire {
    fn write(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        self.flush();
    }

    fn read(&mut self, into: &mut Vec<u8>) -> bool {
        self.flush();
        let mut buf = [0u8; 4096];
        while self.open {
            match self.s.read(&mut buf) {
                Ok(0) => self.open = false,
                Ok(n) => into.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.open = false,
            }
        }
        self.open
    }
}
