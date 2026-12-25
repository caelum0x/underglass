//! The other end of the socket.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use crate::proto::{Code, MOST_LINE, Op, Reply, Request, Response, VERSION};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(
        "no daemon answers on {path}: {source}. Start it with `underglass daemon`, or install it with `underglass install`"
    )]
    Connect { path: String, source: io::Error },
    #[error("the daemon: {0}")]
    Socket(#[from] io::Error),
    #[error("the daemon's answer is not one: {0}")]
    Answer(#[from] serde_json::Error),
    #[error("the daemon speaks version {0} of the protocol, this program {VERSION}")]
    Version(u32),
    #[error("{message}")]
    Refused { code: Code, message: String },
}

pub struct Client {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
}

impl Client {
    pub fn connect(path: &Path) -> Result<Self, ClientError> {
        let stream = UnixStream::connect(path).map_err(|source| ClientError::Connect {
            path: path.display().to_string(),
            source,
        })?;
        let reader = BufReader::new(stream.try_clone()?);
        Ok(Self { stream, reader })
    }

    pub fn call(&mut self, op: Op) -> Result<Reply, ClientError> {
        let waits = match &op {
            Op::Scan { wait_ms, .. } | Op::Events { wait_ms, .. } => *wait_ms,
            _ => 0,
        };
        self.stream
            .set_read_timeout(Some(Duration::from_millis(waits) + Duration::from_secs(30)))?;
        let mut line = serde_json::to_vec(&Request { v: VERSION, op })?;
        line.push(b'\n');
        self.stream.write_all(&line)?;

        let mut answer = Vec::new();
        (&mut self.reader)
            .take(MOST_LINE)
            .read_until(b'\n', &mut answer)?;
        if answer.last() != Some(&b'\n') {
            let why = "the daemon closed the connection in the middle of an answer";
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, why).into());
        }
        let response: Response = serde_json::from_slice(&answer)?;
        if response.v != VERSION {
            return Err(ClientError::Version(response.v));
        }
        match serde_json::from_value(response.body)? {
            Reply::Error { code, message } => Err(ClientError::Refused { code, message }),
            reply => Ok(reply),
        }
    }
}
