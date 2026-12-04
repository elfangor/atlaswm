//! Thin CLI over atlaswm's IPC socket. Output is raw JSON, one line
//! per response/event — bars, jq, and scripts are the audience.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

const USAGE: &str = "usage:
  atlasctl action <bindable-action>   dispatch an action (e.g. window-width:grow, submap-enter:resize)
  atlasctl query <what>               windows|focused|viewport|submap|mod|version|binds
  atlasctl subscribe                  stream events (one JSON object per line)
  atlasctl default-config             print the annotated default config

socket: $ATLASWM_SOCKET, else the only socket in $XDG_RUNTIME_DIR/atlaswm/";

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

    let reader = BufReader::new(stream);
    let subscribe = args.first().map(String::as_str) == Some("subscribe");
    let default_config = args.first().map(String::as_str) == Some("default-config");
    for line in reader.lines() {
        let line = line.unwrap_or_else(|e| fail(&format!("read: {e}")));
        if subscribe {
            println!("{line}");
            continue; // stream until the socket closes
        }
        // one-shot: interpret the single response
        match serde_json::from_str::<atlas_ipc::Response>(&line) {
            Ok(atlas_ipc::Response::Ok { ok }) => {
                if default_config {
                    // unwrap the JSON string for human use
                    print!("{}", ok.as_str().unwrap_or_default());
                } else {
                    println!("{ok}");
                }
                std::process::exit(0);
            }
            Ok(atlas_ipc::Response::Err { error }) => {
                eprintln!("atlasctl: {error}");
                std::process::exit(1);
            }
            Err(e) => fail(&format!("bad response: {e}")),
        }
    }
    if !subscribe {
        // One-shot: the connection closed before any response line.
        fail("connection closed without a response");
    }
    // subscribe stream ended (compositor gone) — normal exit
}
