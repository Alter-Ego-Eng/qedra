//! The Claude source against a local mock of the Messages API: the request
//! shape (headers, adaptive thinking, cache markers, fallbacks), and an
//! append-only conversation in which each reply, thinking block included,
//! goes back exactly as it came. No network, no credentials.
#![cfg(feature = "claude")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use qed_adapters::{ClaudeSource, PatchSource, Request};
use serde_json::{Value, json};

/// Serve `replies` in order; send each request (headers, body) back.
fn mock(replies: Vec<Value>) -> (String, mpsc::Receiver<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut replies = replies.into_iter();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut head = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 {
                        break;
                    }
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                }
                if head.is_empty() {
                    break;
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                tx.send((head, serde_json::from_slice(&body).unwrap()))
                    .unwrap();
                let Some(reply) = replies.next() else { return };
                let text = reply.to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{text}",
                    text.len()
                )
                .unwrap();
            }
        }
    });
    (url, rx)
}

fn reply(text: &str, signature: &str) -> Value {
    json!({
        "stop_reason": "end_turn",
        "content": [
            {"type": "thinking", "thinking": "", "signature": signature},
            {"type": "text", "text": text},
        ],
        "usage": {"input_tokens": 10, "output_tokens": 20,
                  "cache_read_input_tokens": 3000, "cache_creation_input_tokens": 5},
    })
}

#[test]
fn rounds_are_append_only_and_replies_go_back_unchanged() {
    let (url, rx) = mock(vec![
        reply(
            "```tpatch\nPatch for M, version 1.\n\nRemove A.\n```",
            "sig-1",
        ),
        reply("Patch for M, version 1.\n\nRemove B.\n", "sig-2"),
    ]);
    let mut s = ClaudeSource::new(None, None, &url, "test-key");
    let mut r = Request {
        round: 1,
        change: "remove a class",
        model: "Model M, version 1.\n",
        grammar: "patch = ... ;\n",
        schema: "",
        feedback: None,
    };
    let p = s.propose(&r).unwrap().unwrap();
    assert_eq!(p.patch, "Patch for M, version 1.\n\nRemove A.\n");
    assert_eq!(p.usage.unwrap().cache_read_input_tokens, 3000);
    let (head, first) = rx.recv().unwrap();
    let head = head.to_ascii_lowercase();
    assert!(head.contains("x-api-key: test-key"), "{head}");
    assert!(head.contains("anthropic-version: 2026-10-21"), "{head}");
    assert!(
        head.contains("anthropic-beta: server-side-fallback-2026-07-01"),
        "{head}"
    );
    assert_eq!(first["model"], "claude-opus-5-5");
    assert_eq!(first["thinking"], json!({"type": "adaptive"}));
    assert_eq!(first["output_config"]["effort"], "high");
    assert_eq!(first["fallbacks"], "default");
    assert_eq!(first["cache_control"]["type"], "ephemeral");
    assert_eq!(first["system"][0]["cache_control"]["type"], "ephemeral");
    assert!(
        first["system"][0]["text"]
            .as_str()
            .unwrap()
            .contains("patch = ... ;")
    );
    assert_eq!(first["messages"].as_array().unwrap().len(), 1);

    r.round = 2;
    r.feedback = Some("no class A");
    let p = s.propose(&r).unwrap().unwrap();
    assert_eq!(p.patch, "Patch for M, version 1.\n\nRemove B.\n");
    let (_, second) = rx.recv().unwrap();
    // The second request starts with the first one, byte for byte.
    assert_eq!(second["system"], first["system"]);
    let m = second["messages"].as_array().unwrap();
    assert_eq!(m.len(), 3);
    assert_eq!(m[0], first["messages"][0]);
    assert_eq!(m[1]["role"], "assistant");
    assert_eq!(m[1]["content"][0]["signature"], "sig-1");
    assert!(m[2]["content"].as_str().unwrap().contains("no class A"));
}

#[test]
fn a_declined_request_is_an_error_not_a_patch() {
    let (url, _rx) = mock(vec![json!({
        "stop_reason": "refusal",
        "stop_details": {"type": "refusal", "category": "cyber"},
        "content": [],
        "usage": {},
    })]);
    let mut s = ClaudeSource::new(None, None, &url, "k");
    let r = Request {
        round: 1,
        change: "x",
        model: "Model M, version 1.\n",
        grammar: "",
        schema: "",
        feedback: None,
    };
    let e = s.propose(&r).unwrap_err();
    assert!(e.to_string().contains("declined"), "{e}");
}
