//! Talks to the MCP server like an AI client: as a separate program, one JSON message per line.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client(Child, ChildStdin, BufReader<ChildStdout>, u64);

impl Client {
    fn new() -> Client {
        let mut c = Command::new(env!("CARGO_BIN_EXE_findcraft-mcp")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (i, o) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
        Client(c, i, o, 0)
    }
    fn raw(&mut self, line: &str) -> Value {
        writeln!(self.1, "{line}").unwrap();
        let mut s = String::new();
        self.2.read_line(&mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.3 += 1;
        let r = self.raw(&json!({"jsonrpc": "2.0", "id": self.3, "method": method, "params": params}).to_string());
        assert_eq!(r["id"], self.3);
        r
    }
    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let r = self.ask("tools/call", json!({"name": tool, "arguments": args}))["result"].take();
        let text = r["content"][0]["text"].as_str().unwrap().to_string();
        if r["isError"] == true {
            return Err(text);
        }
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), r["structuredContent"]);
        Ok(r["structuredContent"].clone())
    }
}

#[test]
fn protocol() {
    let mut c = Client::new();
    let r = c.ask("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!((&r["result"]["protocolVersion"], &r["result"]["serverInfo"]["version"]), (&json!("2025-06-18"), &json!(env!("CARGO_PKG_VERSION"))));
    assert_eq!(c.ask("initialize", json!({"protocolVersion": "1999"}))["result"]["protocolVersion"], "2025-11-25");
    // a notification gets no answer, so the next line belongs to ping
    writeln!(c.1, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
    assert_eq!(c.ask("ping", json!({}))["result"], json!({}));
    let tools = c.ask("tools/list", json!({}))["result"]["tools"].take();
    assert!(tools.as_array().unwrap().iter().all(|t| t["inputSchema"]["type"] == "object" && t["annotations"]["readOnlyHint"] == true));
    assert_eq!(c.ask("nonsense", json!({}))["error"]["code"], -32601);
    assert_eq!(c.raw("{broken")["error"]["code"], -32700);
    assert_eq!(c.ask("tools/call", json!({"name": "delete"}))["error"]["code"], -32602);
    assert!(c.call("read_file", json!({})).unwrap_err().contains("missing"));
    assert!(c.call("read_file", json!({"path": 1})).unwrap_err().contains("string"));
    assert!(c.call("read_file", json!({"path": "x", "lines": 1})).unwrap_err().contains("unknown argument"));
    drop(c.1);
    assert!(c.0.wait().unwrap().success());
}

/// Paths in the index have backslashes, so the search works on Windows only.
#[cfg(windows)]
#[test]
fn search_and_read() {
    let t = tempfile::tempdir().unwrap();
    let w = |p: &str, b: &[u8]| {
        let f = t.path().join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
    };
    w("a/notes.txt", "one\nTODO grün\nthree TODO\n".as_bytes());
    w("a/big.log", &[b'x'; 5000]);
    w("node_modules/x/todo.txt", b"TODO");
    w("damaged.pdf", b"%PDF-1.4\nno real PDF");
    w("data.bin", b"\0\x01TODO");
    let root = t.path().to_str().unwrap();
    let mut c = Client::new();
    let names = |r: &Value| r["hits"].as_array().unwrap().iter().map(|h| h["path"].as_str().unwrap().rsplit('\\').next().unwrap().to_string()).collect::<Vec<_>>();

    let r = c.call("search_files", json!({"folders": [root], "content": "todo"})).unwrap();
    assert_eq!((names(&r), r["complete"].as_bool(), r["unreadable_files"].as_u64()), (vec!["notes.txt".to_string()], Some(true), Some(1)), "{r}");
    assert_eq!((&r["hits"][0]["matches"], &r["hits"][0]["lines"][0]), (&json!(2), &json!({"line": 2, "text": "TODO grün"})));
    let r = c.call("search_files", json!({"folders": [root], "content": "todo", "skip_dev_folders": false, "max_lines": 0})).unwrap();
    assert_eq!((names(&r).len(), r["hits"][0]["lines"].as_array().unwrap().len()), (2, 0));
    let r = c.call("search_files", json!({"folders": [root], "only": "files", "sort": "largest", "max_results": 1})).unwrap();
    assert_eq!((names(&r), &r["total"], &r["hits"][0]["bytes"]), (vec!["big.log".to_string()], &json!(4), &json!(5000)));
    let r = c.call("search_files", json!({"folders": [root], "only": "folders"})).unwrap();
    assert!(names(&r).contains(&"a".to_string()), "{r}");
    let r = c.call("search_files", json!({"folders": [root], "name": "*.txt", "subfolders": false})).unwrap();
    assert_eq!(r["total"], 0);

    // a new file shows up after refresh
    w("a/new.txt", b"x");
    let r = c.call("search_files", json!({"folders": [root], "name": "new.txt", "refresh": true})).unwrap();
    let path = r["hits"][0]["path"].as_str().unwrap().to_string();
    assert_eq!(c.call("read_file", json!({"path": path})).unwrap()["text"], "x\n");

    assert!(c.call("search_files", json!({"folders": [format!("{root}\\none")]})).unwrap_err().contains("not found"));
    assert!(c.call("search_files", json!({"folders": [root], "name": "(", "name_is_regex": true})).is_err());
    assert!(c.call("search_files", json!({"folders": [root], "max_results": 0})).unwrap_err().contains("1 to 1000"));
    for bad in ["data.bin", "damaged.pdf", "a"] {
        assert!(c.call("read_file", json!({"path": format!("{root}\\{bad}")})).is_err(), "{bad}");
    }
    assert!(!c.call("list_drives", json!({})).unwrap()["drives"].as_array().unwrap().is_empty());
}
