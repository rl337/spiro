#![cfg(unix)]

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use tracing::warn;
use uie_core::error::{Error, Result};

use crate::engine::InferenceEngineHost;
use crate::message::IpcMessage;
use crate::transport::{ByteChannel, FramedTransport};

pub struct UnixSocketChannel {
    stream: UnixStream,
}

impl UnixSocketChannel {
    pub fn connect(path: impl AsRef<Path>) -> Result<Self> {
        let stream = UnixStream::connect(path).map_err(|e| Error::Io(e.to_string()))?;
        Ok(Self { stream })
    }
}

impl ByteChannel for UnixSocketChannel {
    fn roundtrip(&mut self, request: &IpcMessage) -> Result<IpcMessage> {
        self.send_message(request)?;
        self.recv_message()
    }

    fn send_bytes(&mut self, frame: &[u8]) -> Result<()> {
        FramedTransport::write_frame(&mut self.stream, frame)
    }

    fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        FramedTransport::read_frame(&mut self.stream)
    }
}

pub struct UnixListenerChannel {
    listener: UnixListener,
    host: InferenceEngineHost,
}

impl UnixListenerChannel {
    pub fn bind(path: impl AsRef<Path>, host: InferenceEngineHost) -> Result<Self> {
        let p = path.as_ref();
        if p.exists() {
            std::fs::remove_file(p).map_err(|e| Error::Io(e.to_string()))?;
        }
        let listener = UnixListener::bind(p).map_err(|e| Error::Io(e.to_string()))?;
        Ok(Self { listener, host })
    }

    pub fn serve_one(&self) -> Result<()> {
        let _release = ConnectionStateGuard { host: &self.host };
        let (mut stream, _) = self
            .listener
            .accept()
            .map_err(|e| Error::Io(e.to_string()))?;
        while let Ok(frame) = FramedTransport::read_frame(&mut stream) {
            let msg = match crate::codec::decode_frame(&frame) {
                Ok(m) => m,
                Err(e) => {
                    warn!(%e, "ipc decode error; closing client session");
                    break;
                }
            };
            let reply = self.host.handle_message(msg);
            let out = match crate::codec::encode_frame(&reply) {
                Ok(f) => f,
                Err(e) => {
                    warn!(%e, "ipc encode error; closing client session");
                    break;
                }
            };
            if let Err(e) = FramedTransport::write_frame(&mut stream, &out) {
                warn!(%e, "ipc write error; closing client session");
                break;
            }
        }
        Ok(())
    }

    pub fn serve_forever(&self) -> Result<()> {
        loop {
            self.serve_one()?;
        }
    }
}

struct ConnectionStateGuard<'a> {
    host: &'a InferenceEngineHost,
}

impl Drop for ConnectionStateGuard<'_> {
    fn drop(&mut self) {
        self.host.release_connection_state();
    }
}
