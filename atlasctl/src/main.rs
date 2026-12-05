//! Thin CLI over atlaswm's IPC socket. Output is raw JSON, one line
//! per response/event — bars, jq, and scripts are the audience.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// How long a one-shot request (action, query, default-config) waits for
/// the compositor's answer. A healthy atlaswm answers in milliseconds; a
/// frozen one must not hang every script and bar that calls atlasctl.
/// `subscribe` is a stream and waits as long as it takes.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

const USAGE: &str = "usage:
  atlasctl action <bindable-action>   dispatch an action (e.g. window-width:grow, submap-enter:resize)
  atlasctl query <what>               windows|focused|viewport|submap|mod|version|binds
  atlasctl subscribe                  stream events (one JSON object per line)
  atlasctl default-config             print the annotated default config

socket: $ATLASWM_SOCKET, else the only socket in $XDG_RUNTIME_DIR/atlaswm/
exit: 0 ok, 1 error answered by atlaswm, 2 usage, connection or no reply within 5 s";

fn fail(msg: &str) -> ! {
    eprintln!("atlasctl: {msg}");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let request = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["action", rest @ ..] if !rest.is_empty() => {
            serde_json::json!({"action": rest.join(" ")})
        }
        ["query", what] => serde_json::json!({"query": what}),
        ["subscribe"] => serde_json::json!({"subscribe": true}),
        ["default-config"] => serde_json::json!({"query": "default-config"}),
        _ => fail(USAGE),
    };

    let path = atlas_ipc::discover_socket().unwrap_or_else(|e| fail(&e));
    let mut stream = UnixStream::connect(&path)
        .unwrap_or_else(|e| fail(&format!("cannot connect {}: {e}", path.display())));
    let mut line = serde_json::to_string(&request).expect("request serializes");
    line.push('\n');
    stream.write_all(line.as_bytes()).unwrap_or_else(|e| fail(&format!("write: {e}")));

    if args.first().map(String::as_str) == Some("subscribe") {
        for line in BufReader::new(stream).lines() {
            let line = line.unwrap_or_else(|e| fail(&format!("read: {e}")));
            println!("{line}");
        }
        return; // stream ended (compositor gone): normal exit
    }

    // One-shot: interpret the single response.
    let line = reply_line(stream, REPLY_TIMEOUT).unwrap_or_else(|e| fail(&e));
    match serde_json::from_str::<atlas_ipc::Response>(&line) {
        Ok(atlas_ipc::Response::Ok { ok }) => {
            if args.first().map(String::as_str) == Some("default-config") {
                // unwrap the JSON string for human use
                print!("{}", ok.as_str().unwrap_or_default());
            } else {
                println!("{ok}");
            }
        }
        Ok(atlas_ipc::Response::Err { error }) => {
            eprintln!("atlasctl: {error}");
            std::process::exit(1);
        }
        Err(e) => fail(&format!("bad response: {e}")),
    }
}

/// The compositor's one-line answer, waiting at most `timeout` for it.
fn reply_line(stream: UnixStream, timeout: Duration) -> Result<String, String> {
    stream.set_read_timeout(Some(timeout)).map_err(|e| format!("set timeout: {e}"))?;
    let mut line = String::new();
    match BufReader::new(stream).read_line(&mut line) {
        Ok(0) => Err("connection closed without a response".into()),
        Ok(_) => Ok(line.trim_end_matches('\n').to_string()),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            Err(format!("no reply from atlaswm within {} s (is it frozen?)", timeout.as_secs_f32()))
        }
        Err(e) => Err(format!("read: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_compositor_times_out_instead_of_hanging() {
        // The compositor end accepts the request but never answers (its
        // event loop is stuck): the one-shot read must give up.
        let (ours, _silent) = UnixStream::pair().unwrap();
        let started = std::time::Instant::now();
        let err = reply_line(ours, Duration::from_millis(200)).unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(2), "it waited too long");
        assert!(err.contains("no reply"), "unexpected error: {err}");
    }

    #[test]
    fn a_reply_line_is_returned() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"{\"ok\":null}\n").unwrap();
        assert_eq!(reply_line(ours, Duration::from_secs(1)).unwrap(), "{\"ok\":null}");
    }

    #[test]
    fn a_closed_connection_says_so() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        drop(theirs);
        let err = reply_line(ours, Duration::from_secs(1)).unwrap_err();
        assert!(err.contains("closed"), "unexpected error: {err}");
    }
}
