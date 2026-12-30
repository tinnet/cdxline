use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.wait();
    }
}
fn server() -> impl FnMut(&str, Value) -> Value {
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_cdxline"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut output = BufReader::new(server.0.stdout.take().unwrap());
    let mut id = 0;
    move |method, params| {
        let child = &mut server;
        id += 1;
        writeln!(
            child.0.stdin.as_mut().unwrap(),
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id);
        reply
    }
}

fn read(state: Value) -> Value {
    json!({"uri":"ui://cdxline/footer","_meta":{"com.openai/codex-statusline-state":state}})
}

fn text(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.into();
    }
    value["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join(if value["type"] == "row" { " " } else { "" })
}

fn footer(reply: Value) -> String {
    let content = &reply["result"]["contents"][0];
    assert_eq!(content["mimeType"], "application/json");
    text(&serde_json::from_str(content["text"].as_str().unwrap()).unwrap())
}

#[test]
fn discovery_and_thread_switch() {
    let mut call = server();
    assert_eq!(
        call("initialize", json!({}))["result"]["serverInfo"]["name"],
        "cdxline"
    );
    let tools = call("tools/list", json!({}));
    assert_eq!(
        tools["result"]["tools"][0]["_meta"]["openai/ui"]["entrypoints"],
        json!([{"type":"statusline","resourceUri":"ui://cdxline/footer"}])
    );
    assert_eq!(
        call("resources/read", json!({"uri":"wrong"}))["error"]["code"],
        -32602
    );
    let full = read(
        json!({"thread":{"id":"a","model":{"display_name":"Astra","reasoning_level":"medium"},"usage":{"context":{"used_percentage":33,"context_window_size":1000000},"cost":{"total_cost_usd":0.12}}},"account":{"rate_limits":[{"limit_id":"codex","primary_limit":{"window_minutes":300,"used_percent":50},"secondary_limit":{"window_minutes":10080,"used_percent":84}}]}}),
    );
    assert_eq!(
        footer(call("resources/read", full)),
        "Astra (medium) | 33%/1M ctx | 50%/5h 84%/7d | ~$0.12"
    );
    assert_eq!(
        footer(call(
            "resources/read",
            read(json!({"thread":{"id":"b","model":{"display_name":"Sol"}}}))
        )),
        "Sol"
    );
    drop(call);
}

#[test]
fn git_changes_in_a_running_server() {
    let dir = std::env::temp_dir().join(format!("cdxline-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let repo = git2::Repository::init(&dir).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let mut call = server();
    let params = read(json!({"thread":{"workspace":{"cwd":dir}}}));
    assert!(footer(call("resources/read", params.clone())).ends_with(" | main"));
    std::fs::write(dir.join("new"), "test").unwrap();
    repo.set_head("refs/heads/next").unwrap();
    assert!(footer(call("resources/read", params)).ends_with(" | next*"));
    drop(call);
    drop(repo);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "manual benchmark"]
fn bench_reads() {
    let mut call = server();
    let params = read(
        json!({"thread":{"workspace":{"cwd":std::env::current_dir().unwrap()},"model":{"display_name":"Codex","reasoning_level":"high"}}}),
    );
    footer(call("resources/read", params.clone()));
    let start = Instant::now();
    for _ in 0..500 {
        footer(call("resources/read", params.clone()));
    }
    eprintln!("Mean round trip: {:?}", start.elapsed() / 500);
    drop(call);
}
