//! What a cloud machine of Cursor (now Grok Build) tells about its agent, over a socket that only
//! this machine reaches. The hooks of an agent's first turn have no prompt, so its name is all there
//! is to call the session by.

use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

const TIMEOUT: Duration = Duration::from_secs(1);
const MAX_ANSWER_BYTES: u64 = 8 * 1024;

pub fn socket_path() -> PathBuf {
    std::env::var_os("CURSOR_AGENT_SOCKET").map_or_else(|| "/run/cursor/api.sock".into(), PathBuf::from)
}

/// The name of the agent `id`. A subagent runs on the same machine, but has no name there.
pub async fn agent_name(socket: &Path, id: &str) -> Option<String> {
    let name = async {
        if read(socket, "agent/id").await? != id {
            return None;
        }
        read(socket, "agent/name").await
    };
    tokio::time::timeout(TIMEOUT, name).await.ok()?
}

async fn read(socket: &Path, key: &str) -> Option<String> {
    let mut stream = UnixStream::connect(socket).await.ok()?;
    // With HTTP/1.0 the answer ends with the connection.
    let request = format!("GET /v1/meta-data/{key} HTTP/1.0\r\nHost: cursor-agent\r\n\r\n");
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut answer = Vec::new();
    stream.take(MAX_ANSWER_BYTES).read_to_end(&mut answer).await.ok()?;
    let answer = String::from_utf8(answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    let is_ok = head.split_whitespace().nth(1) == Some("200");
    Some(body.trim()).filter(|body| is_ok && !body.is_empty()).map(str::to_string)
}
