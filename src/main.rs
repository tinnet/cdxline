mod footer;

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::time::SystemTime;

const URI: &str = "ui://cdxline/footer";
const STATE: &str = "com.openai/codex-statusline-state";

fn dispatch(
    method: &str,
    params: &Value,
    footer: &mut footer::Footer,
) -> Result<Value, (i32, &'static str)> {
    match method {
        "initialize" => Ok(json!({
          "protocolVersion":"2025-06-18",
          "capabilities":{"tools":{},"resources":{}},
          "serverInfo":{"name":"cdxline","version":env!("CARGO_PKG_VERSION")}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools":[{
            "name":"statusline","title":"cdxline","description":"Display Git and usage information in the Codex footer.",
            "inputSchema":{"type":"object","properties":{}},
            "_meta":{"openai/ui":{"entrypoints":[{"type":"statusline","resourceUri":URI}]}}
        }]})),
        "tools/call" if params["name"] == "statusline" => {
            Ok(json!({"content":[{"type":"text","text":format!("Status line resource: {URI}")}]}))
        }
        "resources/list" => {
            Ok(json!({"resources":[{"name":"footer","uri":URI,"mimeType":"application/json"}]}))
        }
        "resources/templates/list" => Ok(json!({"resourceTemplates":[]})),
        "resources/read" if params["uri"] == URI => {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let tree = footer.render(&params["_meta"][STATE], now);
            Ok(
                json!({"contents":[{"uri":URI,"mimeType":"application/json","text":tree.to_string()}]}),
            )
        }
        "tools/call" | "resources/read" => Err((-32602, "Invalid params")),
        _ => Err((-32601, "Method not found")),
    }
}

fn main() -> io::Result<()> {
    let mut footer = footer::Footer::default();
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let mut id = Value::Null;
        let result = match serde_json::from_str::<Value>(&line?) {
            Err(_) => Err((-32700, "Parse error")),
            Ok(req) => match req["method"].as_str() {
                None => Err((-32600, "Invalid request")),
                Some(_) if req.get("id").is_none() => continue,
                Some(method) => {
                    id = req["id"].clone();
                    dispatch(method, &req["params"], &mut footer)
                }
            },
        };
        let reply = match result {
            Ok(value) => json!({"jsonrpc":"2.0","id":id,"result":value}),
            Err((code, message)) => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
            }
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}
